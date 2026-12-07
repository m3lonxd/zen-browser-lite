<!--
   - This Source Code Form is subject to the terms of the Mozilla Public
   - License, v. 2.0. If a copy of the MPL was not distributed with this
   - file, You can obtain one at http://mozilla.org/MPL/2.0/.
   -->

<div align="center">

<img src="docs/media/zen-lite-hero.gif" alt="Zen Browser Lite Hero Preview" width="100%" />

# Zen Browser Lite

**100% authentic [Zen Browser](https://github.com/zen-browser/desktop) interface, lighter memory footprint, and hot native modules ported to zero-dependency Rust.**

> **Unofficial, non-commercial community fork.** Not affiliated with, endorsed by, or sponsored by the Zen Browser team or Mozilla.

[![Website](https://img.shields.io/badge/website-zenbrowserlite.vercel.app-E37664)](https://zenbrowserlite.vercel.app/)
[![Zen Lite CI](https://github.com/m3lonxd/zen-browser-lite/actions/workflows/zen-lite-ci.yml/badge.svg)](https://github.com/m3lonxd/zen-browser-lite/actions/workflows/zen-lite-ci.yml)
[![Cross-Platform Builds](https://github.com/m3lonxd/zen-browser-lite/actions/workflows/zen-lite-release.yml/badge.svg)](https://github.com/m3lonxd/zen-browser-lite/actions/workflows/zen-lite-release.yml)
[![Latest Release](https://img.shields.io/github/v/release/m3lonxd/zen-browser-lite?color=E37664&label=release)](https://github.com/m3lonxd/zen-browser-lite/releases/latest)

Live website & downloads: **[zenbrowserlite.vercel.app](https://zenbrowserlite.vercel.app/)**

</div>

---

## Downloads (Latest Release)

Pre-built cross-platform packages are published on [GitHub Releases](https://github.com/m3lonxd/zen-browser-lite/releases/latest):

| Platform | Architecture | Package | Isolated Launcher |
| --- | --- | --- | --- |
| Windows | `x86_64` | [zen-lite-win-x86_64-installer.exe](https://github.com/m3lonxd/zen-browser-lite/releases/latest/download/zen-lite-win-x86_64-installer.exe) · [portable .zip](https://github.com/m3lonxd/zen-browser-lite/releases/latest/download/zen-lite-win-x86_64-portable.zip) | [install-windows.ps1](scripts/launchers/install-windows.ps1) / [zen-lite.ps1](scripts/launchers/zen-lite.ps1) |
| macOS | Apple Silicon (`aarch64`) | [zen-lite-macos-aarch64.dmg](https://github.com/m3lonxd/zen-browser-lite/releases/latest/download/zen-lite-macos-aarch64.dmg) | [install-macos.sh](scripts/launchers/install-macos.sh) |
| macOS | Intel (`x86_64`) | [zen-lite-macos-x86_64.dmg](https://github.com/m3lonxd/zen-browser-lite/releases/latest/download/zen-lite-macos-x86_64.dmg) | [install-macos.sh](scripts/launchers/install-macos.sh) |
| Linux | `x86_64` | [zen-lite-linux-x86_64.tar.xz](https://github.com/m3lonxd/zen-browser-lite/releases/latest/download/zen-lite-linux-x86_64.tar.xz) | [install-linux.sh](scripts/launchers/install-linux.sh) |
| Checksums | All | [SHA256SUMS.txt](https://github.com/m3lonxd/zen-browser-lite/releases/latest/download/SHA256SUMS.txt) | — |

---

## Pure-Rust Core Linked Into Gecko (`zen_lite_core` + `tokens-rs` + `scripts-rs`)

<div align="center">
<img src="docs/media/zen-lite-rust-core.gif" alt="Zen Lite Rust Architecture" width="100%" />
</div>

`zen_lite_core` compiles directly into Gecko `libxul` via `gkrust-shared` (`#![forbid(unsafe_code)]` on application logic, zero external crate dependencies):

| Upstream C++ / JS Module | Ported Rust Implementation | Bridge |
| --- | --- | --- |
| [nsZenBoostsColorFilter.cpp](src/zen/boosts/nsZenBoostsColorFilter.cpp) | [boosts_color_filter.rs](src/zen/rust/zen_lite_core/src/boosts_color_filter.rs) · [boosts_accent_cache.rs](src/zen/rust/zen_lite_core/src/boosts_accent_cache.rs) (Oklab duotone filter, smart invert & 4-slot thread-local cache) | `extern "C"` ([ZenLiteRustFFI.h](src/zen/boosts/ZenLiteRustFFI.h)) |
| [nsZenBoostsStyle.cpp](src/zen/boosts/nsZenBoostsStyle.cpp) | [boosts_style.rs](src/zen/rust/zen_lite_core/src/boosts_style.rs) (HSL-to-RGB accent packing & hue sextant extraction) | `extern "C"` ([ZenLiteRustFFI.h](src/zen/boosts/ZenLiteRustFFI.h)) |
| [ZenMouseTracker.cpp](src/zen/compact-mode/ZenMouseTracker.cpp) | [mouse_bounds.rs](src/zen/rust/zen_lite_core/src/mouse_bounds.rs) (HiDPI compact-mode sidebar edge bounds geometry) | `extern "C"` ([ZenLiteRuntimeFFI.h](src/zen/toolkit/common/ZenLiteRuntimeFFI.h)) |
| [ZenLiteTabUnloader.sys.mjs](src/zen/tabs/ZenLiteTabUnloader.sys.mjs) | [tab_unloader.rs](src/zen/rust/zen_lite_core/src/tab_unloader.rs) (14 safety bitflags & `/proc/self/smaps_rollup` metrics) | `Services.zen` XPIDL ([nsIZenCommonUtils.idl](src/zen/toolkit/common/nsIZenCommonUtils.idl) / [ZenCommonUtils.cpp](src/zen/toolkit/common/ZenCommonUtils.cpp)) |
| [tokens.mjs](src/zen/tokens/tokens.mjs) | [rust/tokens-rs](rust/tokens-rs/src/lib.rs) (N-API design-token compiler, `203/203` exact cases + JS fallback) | N-API |
| [tokens_studio.mjs](scripts/tokens_studio.mjs) | [rust/scripts-rs](rust/scripts-rs/src/lib.rs) (Tokens Studio CLI/theme parser, `6/6` Rust tests, `19/19` parity gate + JS fallback) | N-API |

---

## Low-Memory Layer & Budget Tab Unloader

<div align="center">
<img src="docs/media/zen-lite-memory.gif" alt="Zen Lite Low-Memory Tab Unloader" width="100%" />
</div>

Built-in defaults in [prefs/zen/zen-lite-memory.yaml](prefs/zen/zen-lite-memory.yaml) and [ZenLiteTabUnloader.sys.mjs](src/zen/tabs/ZenLiteTabUnloader.sys.mjs):

- **Site-isolated process discipline:** Disables background content prelaunch (`dom.ipc.processPrelaunch.enabled: false`), caps `dom.ipc.processCount.webIsolated` at `1`, and sets `dom.ipc.keepProcessesAlive.*: 0` while keeping Fission site isolation active.
- **Timed + LRU + budget tab unloader:** Checks background tabs across all workspaces every `30s` (`zenlite.unloader.check-seconds: 30`), sleeps tabs idle past `300s` (5 min), caps live idle background tabs at `4` (`max-live-tabs: 4`, `min-idle-seconds: 30`), enforces `soft-budget-mb: 650` / `hard-budget-mb: 1000` process-tree budgets with `minimize-memory: true` (`120s` cooldown), evaluates all 14 protection flags (`Services.zen.shouldUnloadTab`), and calls `TabStateFlusher.flush()` before a non-forced `discardBrowser`. Active, media-playing, PiP, screen-sharing, busy, Glance, essential, and pinned tabs remain protected.
- **Low-memory pressure & capped caches:** Enables `browser.tabs.unloadOnLowMemory: true` (`512 MB` Windows/Linux commit-space threshold, `15%` Linux threshold), caps `browser.cache.memory.capacity` at `8 MB` (`8192 KB`), `image.mem.surfacecache.max_size_kb` at `64 MB` (`65536 KB`), `media.memory_caches_combined_limit_kb` at `64 MB` (`5%` RAM), sets `browser.sessionhistory.max_total_viewers: 0`, tunes SpiderMonkey `javascript.options.mem.high_water_mark: 48`, and turns off speculative tab/DNS prefetching.

---

## Memory Comparison (Reproducible Benchmark)

Measured on Linux with [scripts/bench_memory_compare.py](scripts/bench_memory_compare.py) (`8` distinct `127.0.0.1` origins with ~2,000 DOM nodes, SVG + 2D canvas, and retained JS objects each) comparing stock Zen defaults vs unmodified **Zen Browser Lite** defaults in headless clean profiles using `/proc/<pid>/smaps_rollup`:

| Snapshot (8 distinct origins, headless) | Stock Zen defaults | Zen Browser Lite defaults | Delta |
| --- | ---: | ---: | ---: |
| `T=20s` loaded (PSS / RSS / processes) | `825.8 MiB` / `2210.5 MiB` (`19`) | `712.2 MiB` / `1598.8 MiB` (`14`) | **`-13.8%` PSS** (`-27.7%` RSS) |
| `T=70s` idle + unloader sweep (PSS / RSS / processes) | `426.6 MiB` / `702.2 MiB` (`20`) | `323.6 MiB` / `620.7 MiB` (`15`) | **`-24.1%` PSS** (`-11.6%` RSS) |

*Methodology note: Running the same `v1.25.1b-lite` binary in headless mode removes GPU/WebRender surface variance so the difference reflects `webIsolated=1`, process lifecycle caps, memory/surface cache limits, and the initial unloader sweep (`check-seconds=30`, `min-idle-seconds=30`, `max-live-tabs=4`); longer multi-tab GUI sessions amplify the gap further as tabs pass `after-seconds=300`.*

```bash
python3 scripts/bench_memory_compare.py --binary <path-to-zen>
```

---

## Self-Hosted Signed Auto-Updates

- **Own MAR Update Server:** Builds target [`https://zen-updates.nexguard.duckdns.org`](https://zen-updates.nexguard.duckdns.org/health.json) (`surfer.json` `updateHostname`) with static `update.xml` manifests and **4096-bit RSA signed `.mar` archives** ([public_key.der](build/signing/public_key.der)) served from `m3lonxd/zen-browser-lite` GitHub Releases, built & verified by [scripts/zen_lite_mar_release.py](scripts/zen_lite_mar_release.py).
- **Low-overhead update prefs:** `app.update.auto: true` and `zen.updates.show-update-notification: true` keep Lite builds updated automatically (without overwriting your separate profile/cookies), while `app.update.background.enabled: false` avoids spawning an idle background updater service when the browser is closed.
- **Automated upstream tracking:** [.github/workflows/zen-lite-upstream-watch.yml](.github/workflows/zen-lite-upstream-watch.yml) checks `zen-browser/desktop` every 12 hours and opens a sync PR (preserving `public_key.der` and Lite's `surfer.json` update config) or a conflict tracking issue.

---

## Side-by-Side Isolated Installation

All three OS installers isolate `Zen Browser Lite` (`MOZ_APP_REMOTINGNAME=zen-lite` + a separate profile folder) so an existing Zen Browser installation stays untouched:

- **Windows (PowerShell):** Run `zen-lite-win-x86_64-installer.exe` or extract the portable `.zip` and run `.\scripts\launchers\install-windows.ps1` (launches with `-P zen-lite` / separate profile via `zen-lite.ps1`). **Windows SmartScreen note:** Since free community CI builds do not pay for an EV code-signing certificate, Defender SmartScreen may prompt on first run (*More info -> Run anyway*); you can audit the open-source CI workflow and verify every binary against `SHA256SUMS.txt` (`Get-FileHash <file> -Algorithm SHA256`).
- **macOS:** Open the matching `.dmg` (`aarch64` for Apple Silicon or `x86_64` for Intel) and run `./scripts/launchers/install-macos.sh`. For ad-hoc signed CI builds on first launch, right-click the app -> **Open** (or clear quarantine if prompted: `xattr -dr com.apple.quarantine "/Applications/Zen Browser Lite.app"`).
- **Linux:** Extract `zen-lite-linux-x86_64.tar.xz` and run `./scripts/launchers/install-linux.sh` to create `~/.local/bin/zen-lite` and a desktop entry (`StartupWMClass=zen-lite`).

---

## Verification & Workflows

- **Rust unit tests & Clippy:** `31/31` tests passing in [zen_lite_core](src/zen/rust/zen_lite_core) (`--offline --locked`, `0` clippy warnings with `-D warnings`), verified across all 5 targets (`x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`, `aarch64-apple-darwin`, `x86_64-apple-darwin`), plus `6/6` tests passing in [rust/scripts-rs](rust/scripts-rs).
- **Gecko GTests (C++ -> Rust FFI):** `22/22` tests passing across `ZenBoostsStyle`, `ZenBoostsResolveStyleColor`, `ZenBoostsColorFilter`, and `ZenBoostsAccentCache`.
- **JS / Token / MAR / Cross-platform checks:** `16/16` Node tests in `scripts/tests/zen_lite_*.test.mjs`, `203/203` `tokens-rs` cases, `19/19` `scripts-rs` parity gate, `npm run tokens -- --check`, and `1/1` Python MAR manifest test in [test_zen_lite_mar_release.py](scripts/tests/test_zen_lite_mar_release.py).
- **Free GitHub Actions Pipelines:** Multi-OS verification in [.github/workflows/zen-lite-ci.yml](.github/workflows/zen-lite-ci.yml), cross-platform signed releases in [.github/workflows/zen-lite-release.yml](.github/workflows/zen-lite-release.yml), and upstream release watching in [.github/workflows/zen-lite-upstream-watch.yml](.github/workflows/zen-lite-upstream-watch.yml).

## Credits, Trademark & License

- **Upstream Zen Browser:** Built on [zen-browser/desktop](https://github.com/zen-browser/desktop) ([zen-browser.app](https://zen-browser.app/)) by **The Zen Browser team**, licensed under the [Mozilla Public License 2.0 (MPL-2.0)](LICENSE).
- **Mozilla / Firefox (Gecko):** Built atop Mozilla's Firefox / Gecko platform under **MPL-2.0**.
- **Zen Browser Logo & Icons:** Official Zen icon assets are sourced unmodified from [zen-browser/branding-archive](https://github.com/zen-browser/branding-archive) under **Creative Commons Attribution-NonCommercial-ShareAlike 4.0 (`CC BY-NC-SA 4.0`)** — see [website/assets/ZEN-LOGO-NOTICE.txt](website/assets/ZEN-LOGO-NOTICE.txt). Used strictly non-commercially, with no claim of official affiliation or endorsement.
- **Trademarks (MPL-2.0 §2.3):** "Zen Browser" and "Firefox" names and trademarks belong to their respective owners. This repository does not grant any trademark license; any upstream request to modify or remove branding will be respected promptly.
- **Archive branches:** Earlier experiments in this repository are preserved at `archive/zen-browser-lite-v1` and `archive/pure-rust-experiment`.
