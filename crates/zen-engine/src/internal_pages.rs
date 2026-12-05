#![forbid(unsafe_code)]

use zen_memory::{MemorySnapshot, format_bytes};
use zen_tabs::{BrowserState, TabLifecycle};

/// Live context injected into `zen://*` internal HTML/CSS pages.
pub struct InternalPageContext<'a> {
    pub state: &'a BrowserState,
    pub memory: MemorySnapshot,
    pub cache_bytes: usize,
    pub cache_cap_bytes: usize,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub total_blocked: u64,
    pub adblock_enabled: bool,
    pub adblock_rules: usize,
    pub filter_dir: String,
}

const BASE_CSS: &str = r#"
* { box-sizing: border-box; }
html, body {
  margin: 0;
  padding: 0;
  background: #111215;
  color: #e6e8ef;
  font-family: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
  line-height: 1.5;
}
.wrap {
  max-width: 980px;
  margin: 0 auto;
  padding: 36px 28px 56px;
}
.hero {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 16px;
  padding: 24px 28px;
  border-radius: 14px;
  background: #17191f;
  border: 1px solid #262a35;
  margin-bottom: 24px;
}
.brand {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.badge-row {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
}
.badge {
  display: inline-block;
  padding: 4px 10px;
  border-radius: 12px;
  font-size: 12px;
  font-weight: 600;
  background: #1f2430;
  color: #93b4ff;
  border: 1px solid #2e364a;
}
.badge-green { color: #6ee7b7; border-color: #24473c; background: #152822; }
.badge-amber { color: #fcd34d; border-color: #4b3d1e; background: #261f12; }
h1 { margin: 0; font-size: 26px; font-weight: 700; color: #f8fafc; }
h2 { margin: 22px 0 12px; font-size: 16px; font-weight: 600; color: #cbd5e1; }
p { margin: 0; color: #9ca3af; font-size: 14px; }
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
  gap: 12px;
  margin-top: 12px;
}
.card {
  display: block;
  text-decoration: none;
  padding: 16px 18px;
  border-radius: 12px;
  background: #17191f;
  border: 1px solid #262a35;
  color: #e6e8ef;
}
.card:hover {
  border-color: #6287f5;
  background: #1c202a;
}
.card-title {
  font-size: 15px;
  font-weight: 600;
  color: #f3f4f6;
  margin-bottom: 4px;
}
.card-sub {
  font-size: 12px;
  color: #8b93a7;
}
.stats {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: 12px;
  margin-bottom: 20px;
}
.stat-box {
  padding: 16px;
  border-radius: 12px;
  background: #17191f;
  border: 1px solid #262a35;
}
.stat-label { font-size: 12px; color: #8b93a7; margin-bottom: 4px; }
.stat-val { font-size: 20px; font-weight: 700; color: #f8fafc; }
table {
  width: 100%;
  border-collapse: collapse;
  background: #17191f;
  border: 1px solid #262a35;
  border-radius: 12px;
  overflow: hidden;
  font-size: 13px;
}
th, td {
  text-align: left;
  padding: 10px 14px;
  border-bottom: 1px solid #222630;
}
th { color: #94a3b8; font-weight: 600; background: #1b1e26; }
td { color: #e2e8f0; }
.shortcuts {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 8px 18px;
  background: #17191f;
  border: 1px solid #262a35;
  border-radius: 12px;
  padding: 16px 20px;
  font-size: 13px;
}
.sc-row {
  display: flex;
  justify-content: space-between;
  padding: 4px 0;
  border-bottom: 1px solid #20242e;
}
code {
  background: #232734;
  color: #a5b4fc;
  padding: 2px 7px;
  border-radius: 5px;
  font-size: 12px;
}
"#;

pub fn is_internal_url(url: &str) -> bool {
    url.starts_with("zen://")
}

pub fn render_internal_page(url: &str, ctx: &InternalPageContext<'_>) -> String {
    if url == "zen://memory" {
        render_memory_page(ctx)
    } else if url == "zen://settings" {
        render_settings_page(ctx)
    } else if url == "zen://about" {
        render_about_page(ctx)
    } else {
        render_newtab_page(ctx)
    }
}

pub fn render_error_page(url: &str, message: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="tr">
<head><meta charset="utf-8"><title>Bağlantı Hatası</title><style>{BASE_CSS}</style></head>
<body>
  <div class="wrap">
    <div class="hero">
      <div class="brand">
        <div class="badge-row"><span class="badge badge-amber">Sayfa Yüklenemedi</span></div>
        <h1>Bu sayfaya ulaşılamıyor</h1>
        <p>Hedef: <code>{url_esc}</code></p>
      </div>
    </div>
    <div class="stat-box">
      <div class="stat-label">Hata Ayrıntısı</div>
      <p style="color:#fca5a5;font-size:14px;margin-top:6px;">{msg_esc}</p>
    </div>
    <div class="grid" style="margin-top:18px;">
      <a class="card" href="{url_esc}"><div class="card-title">↻ Tekrar Dene</div><div class="card-sub">Sayfayı yeniden yükle</div></a>
      <a class="card" href="zen://newtab"><div class="card-title">⌂ Yeni Sekme</div><div class="card-sub">Başlangıç ekranına dön</div></a>
    </div>
  </div>
</body>
</html>"#,
        url_esc = escape_html(url),
        msg_esc = escape_html(message)
    )
}

fn render_newtab_page(ctx: &InternalPageContext<'_>) -> String {
    let pss = format_bytes(ctx.memory.effective_bytes());
    let rss = format_bytes(ctx.memory.rss_bytes);
    let tier = ctx.state.tier.label();
    let pressure = ctx.memory.pressure(ctx.state.tier).label();
    let total_tabs = ctx.state.tabs.len();
    let suspended_tabs = ctx.state.tabs.iter().filter(|t| t.is_suspended()).count();

    format!(
        r#"<!doctype html>
<html lang="tr">
<head><meta charset="utf-8"><title>Zen Browser Lite — Yeni Sekme</title><style>{BASE_CSS}</style></head>
<body>
  <div class="wrap">
    <div class="hero">
      <div class="brand">
        <div class="badge-row">
          <span class="badge">100% Pure Rust</span>
          <span class="badge badge-green">Mod: {tier} · {pressure}</span>
          <span class="badge badge-amber">Adblock: {blocked} Engellendi</span>
        </div>
        <h1>Zen Browser Lite</h1>
        <p>Sıfır C++ motoru, sıfır Electron şişkinliği — Blitz + Vello CPU + Boa JS + Adblock Rust + Rustls.</p>
      </div>
      <div style="text-align:right;">
        <div class="stat-label">Canlı Bellek (PSS / RSS)</div>
        <div class="stat-val">{pss}</div>
        <p>RSS: {rss} · {total_tabs} sekme ({suspended_tabs} uyuyor)</p>
      </div>
    </div>

    <h2>Hızlı Başlat</h2>
    <div class="grid">
      <a class="card" href="https://en.wikipedia.org/wiki/Rust_(programming_language)">
        <div class="card-title">Wikipedia · Rust</div>
        <div class="card-sub">en.wikipedia.org</div>
      </a>
      <a class="card" href="https://news.ycombinator.com/">
        <div class="card-title">Hacker News</div>
        <div class="card-sub">news.ycombinator.com</div>
      </a>
      <a class="card" href="https://www.rust-lang.org/">
        <div class="card-title">Rust Lang</div>
        <div class="card-sub">rust-lang.org</div>
      </a>
      <a class="card" href="https://html.duckduckgo.com/html/">
        <div class="card-title">DuckDuckGo HTML</div>
        <div class="card-sub">Hafif ve gizli arama</div>
      </a>
      <a class="card" href="https://example.com/">
        <div class="card-title">Example Domain</div>
        <div class="card-sub">example.com</div>
      </a>
      <a class="card" href="zen://memory">
        <div class="card-title">Bellek Monitörü</div>
        <div class="card-sub">zen://memory</div>
      </a>
      <a class="card" href="zen://settings">
        <div class="card-title">Ayarlar & Kalkan</div>
        <div class="card-sub">zen://settings</div>
      </a>
      <a class="card" href="zen://about">
        <div class="card-title">Saf Rust Mimarisi</div>
        <div class="card-sub">zen://about</div>
      </a>
    </div>

    <h2>Klavye Kısayolları</h2>
    <div class="shortcuts">
      <div class="sc-row"><span>Komut Paleti / Adres Çubuğu</span><code>Ctrl+K / Ctrl+L</code></div>
      <div class="sc-row"><span>Yeni Sekme / Sekme Kapat</span><code>Ctrl+T / Ctrl+W</code></div>
      <div class="sc-row"><span>Kapatılan Sekmeyi Aç</span><code>Ctrl+Shift+T</code></div>
      <div class="sc-row"><span>Split View Aç/Kapat</span><code>Ctrl+Shift+S</code></div>
      <div class="sc-row"><span>Kompakt Mod (Kenar Çubuğu)</span><code>Alt+S / Ctrl+B</code></div>
      <div class="sc-row"><span>Arka Plan Sekmelerini Uyut</span><code>Ctrl+Alt+Z</code></div>
      <div class="sc-row"><span>Çalışma Alanı Değiştir</span><code>Ctrl+1..9</code></div>
      <div class="sc-row"><span>Geri / İleri / Yenile</span><code>Alt+← / Alt+→ / Ctrl+R</code></div>
    </div>
  </div>
</body>
</html>"#,
        blocked = ctx.total_blocked,
    )
}

fn render_memory_page(ctx: &InternalPageContext<'_>) -> String {
    let pss = format_bytes(ctx.memory.effective_bytes());
    let rss = format_bytes(ctx.memory.rss_bytes);
    let cache = format_bytes(ctx.cache_bytes as u64);
    let cache_cap = format_bytes(ctx.cache_cap_bytes as u64);
    let tier = ctx.state.tier.label();
    let timeout = ctx.state.tier.idle_timeout_secs();
    let cap = ctx.state.tier.max_loaded_inactive();

    let mut rows = String::new();
    for tab in &ctx.state.tabs {
        let ws_name = ctx
            .state
            .workspace(tab.workspace_id)
            .map(|w| w.name.as_str())
            .unwrap_or("-");
        let state_label = match tab.lifecycle {
            TabLifecycle::Active => "🟢 Aktif",
            TabLifecycle::Loaded { .. } => "🟡 Yüklü (Arka Plan)",
            TabLifecycle::Suspended { .. } => "💤 Uyutulmuş (0 MB DOM)",
        };
        let pin_label = if tab.pinned { "📌" } else { "-" };
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            escape_html(ws_name),
            escape_html(tab.display_title()),
            escape_html(&tab.short_host()),
            state_label,
            pin_label,
            tab.dom_nodes_estimate
        ));
    }

    format!(
        r#"<!doctype html>
<html lang="tr">
<head><meta charset="utf-8"><title>Bellek Monitörü — zen://memory</title><style>{BASE_CSS}</style></head>
<body>
  <div class="wrap">
    <div class="hero">
      <div class="brand">
        <div class="badge-row"><span class="badge badge-green">Canlı Süreç Ölçümü</span></div>
        <h1>Bellek & Kaynak Monitörü</h1>
        <p>Mod: <strong>{tier}</strong> · Uyutma süresi: {timeout}s · Maksimum arka plan sekme: {cap}</p>
      </div>
      <div><a class="badge" href="zen://newtab" style="text-decoration:none;">← Yeni Sekme</a></div>
    </div>

    <div class="stats">
      <div class="stat-box"><div class="stat-label">PSS Bellek</div><div class="stat-val">{pss}</div></div>
      <div class="stat-box"><div class="stat-label">RSS Bellek</div><div class="stat-val">{rss}</div></div>
      <div class="stat-box"><div class="stat-label">HTTP LRU Önbellek</div><div class="stat-val">{cache}</div><p>Sınır: {cache_cap} ({hits} hit / {misses} miss)</p></div>
      <div class="stat-box"><div class="stat-label">Engellenen İzleyici</div><div class="stat-val">{blocked}</div><p>{rules} aktif filtre kuralı</p></div>
    </div>

    <h2>Sekme Yaşam Döngüsü</h2>
    <table>
      <thead><tr><th>Alan</th><th>Başlık</th><th>Adres</th><th>Durum</th><th>Sabit</th><th>DOM Düğümü</th></tr></thead>
      <tbody>{rows}</tbody>
    </table>
  </div>
</body>
</html>"#,
        hits = ctx.cache_hits,
        misses = ctx.cache_misses,
        blocked = ctx.total_blocked,
        rules = ctx.adblock_rules,
    )
}

fn render_settings_page(ctx: &InternalPageContext<'_>) -> String {
    let adblock_state = if ctx.adblock_enabled {
        "Aktif"
    } else {
        "Devre Dışı"
    };
    let tier = ctx.state.tier.label();
    let timeout = ctx.state.tier.idle_timeout_secs();
    let max_bg = ctx.state.tier.max_loaded_inactive();
    let budget = format_bytes(ctx.state.tier.soft_budget_bytes());

    format!(
        r#"<!doctype html>
<html lang="tr">
<head><meta charset="utf-8"><title>Ayarlar — zen://settings</title><style>{BASE_CSS}</style></head>
<body>
  <div class="wrap">
    <div class="hero">
      <div class="brand">
        <div class="badge-row"><span class="badge">Yapılandırma</span></div>
        <h1>Zen Browser Lite Ayarları</h1>
        <p>Bellek modu ve reklam engelleyici ayarları üst araç çubuğundan anlık değiştirilebilir.</p>
      </div>
      <div><a class="badge" href="zen://newtab" style="text-decoration:none;">← Yeni Sekme</a></div>
    </div>

    <div class="stats">
      <div class="stat-box"><div class="stat-label">Bellek Profili</div><div class="stat-val">{tier}</div><p>Hedef bütçe: {budget}</p></div>
      <div class="stat-box"><div class="stat-label">Otomatik Uyutma</div><div class="stat-val">{timeout}s</div><p>Arka plan sınırı: {max_bg} sekme</p></div>
      <div class="stat-box"><div class="stat-label">Reklam Kalkanı</div><div class="stat-val">{adblock_state}</div><p>{rules} kural yüklü</p></div>
      <div class="stat-box"><div class="stat-label">Önbellek Sınırı</div><div class="stat-val">{cap}</div><p>Sıkı LRU tahliye politikası</p></div>
    </div>

    <div class="stat-box">
      <div class="stat-label">Özel Filtre Klasörü (.txt EasyList dosyaları)</div>
      <p style="margin-top:6px;"><code>{filter_dir}</code></p>
    </div>
  </div>
</body>
</html>"#,
        rules = ctx.adblock_rules,
        cap = format_bytes(ctx.cache_cap_bytes as u64),
        filter_dir = escape_html(&ctx.filter_dir),
    )
}

fn render_about_page(ctx: &InternalPageContext<'_>) -> String {
    format!(
        r#"<!doctype html>
<html lang="tr">
<head><meta charset="utf-8"><title>Hakkında — zen://about</title><style>{BASE_CSS}</style></head>
<body>
  <div class="wrap">
    <div class="hero">
      <div class="brand">
        <div class="badge-row"><span class="badge badge-green">v0.1.0 · #![forbid(unsafe_code)]</span></div>
        <h1>Zen Browser Lite — %100 Saf Rust</h1>
        <p>C++ tarayıcı motoru veya sistem WebView olmadan sıfırdan modüler Rust mimarisi.</p>
      </div>
      <div><a class="badge" href="zen://newtab" style="text-decoration:none;">← Yeni Sekme</a></div>
    </div>

    <table>
      <thead><tr><th>Katman</th><th>Rust Crate Yığını</th><th>Amaç</th></tr></thead>
      <tbody>
        <tr><td>HTML5 / CSS3 / Düzen / Metin</td><td><code>blitz-html + blitz-dom (Stylo + Taffy + Parley)</code></td><td>Modern paralel stil çözümleme, Flexbox/Grid ve metin şekillendirme</td></tr>
        <tr><td>2D / SVG Rasterizasyon</td><td><code>blitz-paint + anyrender_vello_cpu</code></td><td>Çok iş parçacıklı SIMD CPU boyama, yalnızca değişiklikte çizim</td></tr>
        <tr><td>JavaScript Motoru</td><td><code>boa_engine</code></td><td>Döngü ve özyineleme limitli güvenli saf Rust ECMAScript sandbox</td></tr>
        <tr><td>Reklam & İzleyici Kalkanı</td><td><code>adblock</code></td><td>Ağ katmanında erken düşürme ({rules} dahili kural)</td></tr>
        <tr><td>Ağ & TLS</td><td><code>reqwest + rustls</code></td><td>OpenSSL'siz saf Rust HTTP/2 + TLS 1.3 + 16 MiB LRU önbellek</td></tr>
        <tr><td>Masaüstü Arayüz</td><td><code>eframe / egui (glow)</code></td><td>Dikey sekmeler, çalışma alanları, Split View, Kompakt Mod, Komut Paleti</td></tr>
      </tbody>
    </table>
  </div>
</body>
</html>"#,
        rules = ctx.adblock_rules,
    )
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}
