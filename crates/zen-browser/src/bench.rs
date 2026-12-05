#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Instant;

use image::{ImageBuffer, Rgba};
use serde_json::json;
use zen_adblock::AdblockShield;
use zen_engine::{InternalPageContext, WebPageView, is_internal_url, render_internal_page};
use zen_memory::{MemoryPressure, MemorySnapshot, MemoryTier, format_bytes};
use zen_net::{BoundedResourceCache, ZenNetClient, normalize_user_input};
use zen_tabs::{BrowserState, TabId, UnloaderPolicy, select_tabs_with_policy};

pub fn render_url_to_png(raw_url: &str, out_path: &Path, tier: MemoryTier) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| format!("tokio runtime error: {e}"))?;

    let adblock = Arc::new(AdblockShield::new());
    let cache = Arc::new(BoundedResourceCache::default());
    let net_client = ZenNetClient::new(
        Arc::clone(&adblock),
        Arc::clone(&cache),
        runtime.handle().clone(),
    )
    .map_err(|e| format!("net client error: {e}"))?;

    let normalized = normalize_user_input(raw_url);
    let state = BrowserState::new(tier);
    let snap = MemorySnapshot::capture();

    let html = if is_internal_url(&normalized) {
        let ctx = InternalPageContext {
            state: &state,
            memory: snap,
            cache_bytes: cache.current_bytes(),
            cache_cap_bytes: cache.max_bytes(),
            cache_hits: cache.hits(),
            cache_misses: cache.misses(),
            total_blocked: adblock.total_blocked(),
            adblock_enabled: adblock.is_enabled(),
            adblock_rules: adblock.rule_count(),
            filter_dir: "~/.config/zen-browser-lite/filters".to_string(),
        };
        render_internal_page(&normalized, &ctx)
    } else {
        net_client
            .fetch_page(1, &normalized)
            .map_err(|e| format!("fetch failed: {e}"))?
            .html
    };

    let (nav_tx, _nav_rx) = mpsc::channel();
    let mut view = WebPageView::new_from_html(
        1,
        &normalized,
        &html,
        1280,
        800,
        1.0,
        Some(&net_client),
        nav_tx,
        Arc::new(|| {}),
    );

    if !is_internal_url(&normalized) {
        std::thread::sleep(std::time::Duration::from_millis(250));
        view.poll_resources();
    }

    let (pixels, width, height) = view
        .render_if_dirty()
        .ok_or_else(|| "render_if_dirty returned no frame".to_string())?;

    let buf: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(width, height, pixels.to_vec())
        .ok_or_else(|| "invalid pixel buffer dimensions".to_string())?;
    buf.save(out_path)
        .map_err(|e| format!("failed saving PNG {}: {e}", out_path.display()))?;

    Ok(())
}

pub fn run_headless_bench(tier: MemoryTier) -> Result<(), String> {
    let bench_start = Instant::now();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| format!("tokio runtime error: {e}"))?;

    let adblock = Arc::new(AdblockShield::new());
    let cache = Arc::new(BoundedResourceCache::default());
    let net_client = ZenNetClient::new(
        Arc::clone(&adblock),
        Arc::clone(&cache),
        runtime.handle().clone(),
    )
    .map_err(|e| format!("net client error: {e}"))?;

    let baseline_mem = MemorySnapshot::capture();

    let mut state = BrowserState::new(tier);
    let pages = sample_benchmark_pages();
    let ws = state.active_workspace;
    let (nav_tx, _nav_rx) = mpsc::channel();
    let mut views: HashMap<TabId, WebPageView> = HashMap::new();

    let active_id = state.active_tab_id().unwrap();
    let mut tab_ids = vec![active_id];
    for (idx, (url, _)) in pages.iter().enumerate().skip(1) {
        let tid = state.open_tab_in_workspace(ws, *url, false, 10 + idx as u64);
        tab_ids.push(tid);
    }

    let render_start = Instant::now();
    for (tid, (url, html)) in tab_ids.iter().zip(pages.iter()) {
        if let Some(t) = state.tab_mut(*tid) {
            t.url = (*url).to_string();
        }
        let mut view = WebPageView::new_from_html(
            tid.0,
            *url,
            html,
            1280,
            800,
            1.0,
            Some(&net_client),
            nav_tx.clone(),
            Arc::new(|| {}),
        );
        let _ = view.render_if_dirty();
        if let Some(t) = state.tab_mut(*tid) {
            t.dom_nodes_estimate = view.dom_node_count();
            if let Some(title) = view.page_title() {
                t.title = title;
            }
        }
        views.insert(*tid, view);
    }
    let render_all_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    let loaded_mem = MemorySnapshot::capture();

    // Simulate idle elapsed beyond tier timeout and trigger TabSuspender
    let sweep_now = 10 + tier.idle_timeout_secs() + 30;
    let policy = UnloaderPolicy::from_tier(tier);
    let victims = select_tabs_with_policy(&state, &policy, sweep_now, MemoryPressure::Normal);
    for vid in &victims {
        let (sx, sy) = views
            .get(vid)
            .map(WebPageView::scroll_position)
            .unwrap_or((0.0, 0.0));
        views.remove(vid);
        if let Some(tab) = state.tab_mut(*vid) {
            tab.mark_suspended(sx, sy, sweep_now);
        }
    }
    views.shrink_to_fit();

    let post_suspend_mem = MemorySnapshot::capture();

    // Benchmark adblock throughput over 50,000 checks
    let ad_start = Instant::now();
    let sample_urls = [
        (
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "script",
        ),
        ("https://www.google-analytics.com/analytics.js", "script"),
        ("https://en.wikipedia.org/static/images/logo.png", "image"),
        ("https://connect.facebook.net/en_US/fbevents.js", "script"),
        ("https://doc.rust-lang.org/std/index.html", "document"),
    ];
    let checks = 50_000usize;
    let mut blocked_hits = 0u64;
    for i in 0..checks {
        let (u, kind) = sample_urls[i % sample_urls.len()];
        if adblock
            .should_block(999, u, "https://news.example.com/", kind)
            .is_blocked()
        {
            blocked_hits += 1;
        }
    }
    let ad_secs = ad_start.elapsed().as_secs_f64().max(1e-6);
    let checks_per_sec = (checks as f64 / ad_secs) as u64;

    let loaded_pss = loaded_mem.effective_bytes();
    let post_pss = post_suspend_mem.effective_bytes();
    let delta_pct = if loaded_pss > 0 {
        ((loaded_pss as f64 - post_pss as f64) / loaded_pss as f64) * 100.0
    } else {
        0.0
    };

    let report = json!({
        "tier": tier.label(),
        "tabs_opened": tab_ids.len(),
        "tabs_suspended": victims.len(),
        "tabs_remaining_live": views.len(),
        "render_7_pages_ms": (render_all_ms * 10.0).round() / 10.0,
        "baseline_pss_bytes": baseline_mem.effective_bytes(),
        "baseline_rss_bytes": baseline_mem.rss_bytes,
        "loaded_7_tabs_pss_bytes": loaded_pss,
        "loaded_7_tabs_rss_bytes": loaded_mem.rss_bytes,
        "post_suspend_pss_bytes": post_pss,
        "post_suspend_rss_bytes": post_suspend_mem.rss_bytes,
        "pss_reduction_pct": (delta_pct * 10.0).round() / 10.0,
        "adblock_checks": checks,
        "adblock_blocked": blocked_hits,
        "adblock_checks_per_sec": checks_per_sec,
        "total_bench_ms": bench_start.elapsed().as_millis(),
    });

    println!("=== Zen Browser Lite (Pure Rust) Headless Benchmark ===");
    println!(
        "Baseline        : {} PSS / {} RSS",
        format_bytes(baseline_mem.effective_bytes()),
        format_bytes(baseline_mem.rss_bytes)
    );
    println!(
        "7 tabs rendered : {} PSS / {} RSS ({:.1} ms total)",
        format_bytes(loaded_pss),
        format_bytes(loaded_mem.rss_bytes),
        render_all_ms
    );
    println!(
        "After suspend   : {} PSS / {} RSS ({} suspended, {:.1}% PSS delta)",
        format_bytes(post_pss),
        format_bytes(post_suspend_mem.rss_bytes),
        victims.len(),
        delta_pct
    );
    println!(
        "Adblock Rust    : {} checks/sec ({} rules)",
        checks_per_sec,
        adblock.rule_count()
    );
    println!("{}", serde_json::to_string_pretty(&report).unwrap());

    Ok(())
}

fn sample_benchmark_pages() -> Vec<(&'static str, String)> {
    let specs = [
        (
            "https://en.wikipedia.org/wiki/Rust",
            "Wikipedia — Rust",
            "#1f2937",
        ),
        ("https://news.ycombinator.com/", "Hacker News", "#ff6600"),
        (
            "https://www.rust-lang.org/",
            "Rust Programming Language",
            "#b7410e",
        ),
        ("https://docs.rs/", "Docs.rs — Pure Rust Crates", "#2563eb"),
        (
            "https://github.com/m3lonxd/zen-browser-lite",
            "GitHub — zen-browser-lite",
            "#111827",
        ),
        (
            "https://html.duckduckgo.com/html/",
            "DuckDuckGo Search",
            "#de5833",
        ),
        ("https://example.org/", "Example Domain", "#0f766e"),
    ];

    specs
        .into_iter()
        .map(|(url, title, accent)| {
            let mut cards = String::new();
            for i in 1..=18 {
                cards.push_str(&format!(
                    r#"<article class="card"><h3>Bölüm {i}: {title}</h3><p>Saf Rust HTML5/CSS3 Taffy Grid ve Stylo motoru ile paralel yerleşim ve Vello CPU rasterizasyon örneği #{i}.</p></article>"#
                ));
            }
            let html = format!(
                r##"<!doctype html>
<html>
<head>
  <meta charset="utf-8">
  <title>{title}</title>
  <style>
    * {{ box-sizing: border-box; }}
    body {{ margin: 0; font-family: sans-serif; background: #f8fafc; color: #0f172a; }}
    header {{ display: flex; justify-content: space-between; align-items: center; padding: 20px 32px; background: {accent}; color: #fff; }}
    main {{ max-width: 1120px; margin: 24px auto; padding: 0 24px; }}
    .grid {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 16px; }}
    .card {{ background: #fff; border: 1px solid #e2e8f0; border-radius: 10px; padding: 16px; }}
    h3 {{ margin: 0 0 8px; font-size: 16px; }}
    p {{ margin: 0; font-size: 13px; color: #475569; line-height: 1.5; }}
  </style>
</head>
<body>
  <header>
    <div><strong>{title}</strong></div>
    <svg width="28" height="28" viewBox="0 0 28 28"><circle cx="14" cy="14" r="12" fill="#ffffff" fill-opacity="0.25"/><path d="M9 14h10M14 9v10" stroke="#fff" stroke-width="2"/></svg>
  </header>
  <main>
    <h1 id="heading">{title}</h1>
    <div class="grid">{cards}</div>
  </main>
  <script>
    const h = document.getElementById("heading");
    if (h) {{ h.setAttribute("data-rendered", "rust"); }}
  </script>
</body>
</html>"##
            );
            (url, html)
        })
        .collect()
}
