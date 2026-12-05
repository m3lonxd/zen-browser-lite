<h1 align="center">Zen Browser Lite (Pure Rust)</h1>

<p align="center">
  <a href="https://github.com/m3lonxd/zen-browser-lite/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/m3lonxd/zen-browser-lite/ci.yml?branch=main&style=flat-square&label=CI" alt="CI status"></a>
  <img src="https://img.shields.io/badge/rust-100%25%20safe%20(%23!%5Bforbid(unsafe_code)%5D)-f76f53?style=flat-square" alt="100% Safe Rust">
  <img src="https://img.shields.io/badge/platform-Linux%20(Wayland%20%2F%20X11)%20%7C%20macOS%20%7C%20Windows-6287f5?style=flat-square" alt="Platform">
  <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MPL--2.0-7a7870?style=flat-square" alt="License: MPL-2.0"></a>
</p>

<p align="center"><b>English</b> · <a href="./README.tr.md">Türkçe</a></p>

**Zen Browser Lite** is an ultra-fast, low-memory web browser written **100% in pure Rust** (`#![forbid(unsafe_code)]`) with zero C++ browser engine, zero Electron, and zero system WebView wrappers.

> Looking for the original v1 official-Zen low-memory overlay scripts? They remain preserved on the [`archive/zen-browser-lite-v1`](../../tree/archive/zen-browser-lite-v1) branch.

---

## Pure Rust Architecture

| Layer | Rust Crates | Responsibility |
| --- | --- | --- |
| **HTML5 / CSS3 / Layout / Text** | `blitz-html` + `blitz-dom` (`html5ever` + `Stylo` + `Taffy` + `Parley`) | Standards-compliant parsing, parallel CSS styling, Flexbox/Grid layout, and text shaping |
| **2D / SVG Rasterization** | `blitz-paint` + `anyrender_vello_cpu` | Multithreaded SIMD CPU rasterizer; zero redraw work when tabs are idle |
| **JavaScript Engine** | `boa_engine` | Sandboxed pure-Rust ECMAScript engine with loop-iteration and recursion limits |
| **Ad & Tracker Shield** | `adblock` (Brave engine) | 182+ built-in EasyList/EasyPrivacy rules + custom `.txt` filter directory, dropping trackers pre-network |
| **Networking & TLS** | `reqwest` (`rustls-tls`) + LRU Cache | Pure-Rust HTTP/2 & TLS 1.3 (no OpenSSL) with a strict 16 MiB bounded LRU cache |
| **Desktop Shell** | `eframe` / `egui` (`glow`) | Zen-inspired dark UI: vertical tabs, workspaces, split view, compact mode, command palette |

### Workspace Crates

| Crate | Purpose |
| --- | --- |
| `crates/zen-adblock` | Thread-safe `AdblockShield`, built-in rules, custom filter folder loader, host allowlist, per-tab stats |
| `crates/zen-memory` | `MemoryTier` (`Lite` / `Max`), pressure thresholds, Linux `/proc/self/smaps_rollup` PSS/RSS capture |
| `crates/zen-tabs` | `BrowserState`, workspaces, session back/forward history, `SplitViewLayout`, LRU/idle `TabSuspender` |
| `crates/zen-net` | `ZenNetClient`, URL/DuckDuckGo omnibar normalization, 16 MiB `BoundedResourceCache`, `ZenNetProvider` |
| `crates/zen-js` | Safe two-phase `boa_engine` DOM bridge (`document`, `window`, `console`, strict execution limits) |
| `crates/zen-engine` | `WebPageView`, dirty-only rasterization, `ZenNavigationProvider`, built-in `zen://*` pages |
| `crates/zen-browser` | `zen-lite` binary, `eframe` GUI shell, headless PNG renderer (`--render-png`), and `--headless-bench` |

---

## Key Features

- **Vertical Tabs & Pinned Essentials** — Clean left rail with essential tile grid, workspace accent highlights, and per-tab controls.
- **Workspaces** — Isolated tab groups (*Genel*, *Geliştirme*, *Araştırma*, or custom workspaces via `+` / `Ctrl+1..9`).
- **Command Palette (`Ctrl+K`)** — Instant fuzzy switching across open tabs, workspaces, browser actions, URLs, and DuckDuckGo HTML search.
- **Split View (`Ctrl+Shift+S`)** — Side-by-side or stacked panes with a draggable resize divider and pane swap.
- **Compact Mode (`Alt+S` / `Ctrl+B`)** — Collapses the sidebar into a slim edge rail to maximize viewport space.
- **Aggressive Tab Suspender (`Lite` & `Max` tiers)** — Drops `WebPageView`, DOM, layout, and pixel buffers of idle background tabs (while preserving title, history, and scroll position) and protects active, split-visible, `zen://`, and pinned tabs.
- **Live Memory Monitor (`zen://memory`)** — Real-time process PSS/RSS pill in the toolbar + full per-tab lifecycle table.
- **Built-in Ad & Tracker Shield** — Multi-threaded Rust `adblock` engine with per-tab blocked request inspector and host allowlisting.

---

## Measured Performance (`--headless-bench`)

Measured on Debian 13 (`x86_64`) with `./target/release/zen-lite --headless-bench`:

| Metric | Measured Result |
| --- | --- |
| Stripped release binary (`target/release/zen-lite`) | **35 MB** |
| Startup baseline memory | **5.9 MB PSS** / **11.5 MB RSS** |
| 7 full HTML/CSS/SVG/JS tabs (1280×800) rendered | **85.4 MB PSS** / **109.2 MB RSS** in **314.7 ms** |
| After suspending 6 background tabs (`Lite` tier) | **60.4 MB PSS** / **70.6 MB RSS** (**−29.2% PSS**, **−35.3% RSS**) |
| Pure-Rust `adblock` filter throughput | **646,857 checks/sec** (182 rules) |

---

## Build & Run

Requires Rust (`edition = "2024"`, tested on `rustc 1.97.0`):

```bash
# Build & launch the GUI browser
cargo run --release --bin zen-lite

# Launch directly in ultra-low-memory Max tier
cargo run --release --bin zen-lite -- --tier max --url https://en.wikipedia.org/wiki/Rust_(programming_language)

# Render any URL headlessly to a 1280x800 PNG
./target/release/zen-lite --render-png /tmp/zen-newtab.png --url zen://newtab

# Run the built-in multi-tab memory & adblock benchmark
./target/release/zen-lite --headless-bench
```

Custom filter lists (`.txt` EasyList files) placed in `~/.config/zen-browser-lite/filters/` are loaded automatically at startup.

---

## Keyboard Shortcuts

| Action | Shortcut |
| --- | --- |
| Command Palette | `Ctrl+K` |
| Focus Address Bar | `Ctrl+L` |
| New Tab / Close Tab | `Ctrl+T` / `Ctrl+W` |
| Reopen Closed Tab | `Ctrl+Shift+T` |
| Toggle Split View | `Ctrl+Shift+S` |
| Toggle Compact Mode | `Alt+S` or `Ctrl+B` |
| Suspend All Background Tabs | `Ctrl+Alt+Z` |
| Switch Workspace | `Ctrl+1..9` |
| Back / Forward / Reload | `Alt+←` / `Alt+→` / `Ctrl+R` (`F5`) |
| Zoom In / Out / Reset | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Close Overlay / Palette | `Escape` |
