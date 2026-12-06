<!--
   - This Source Code Form is subject to the terms of the Mozilla Public
   - License, v. 2.0. If a copy of the MPL was not distributed with this
   - file, You can obtain one at http://mozilla.org/MPL/2.0/.
   -->

# Zen Browser Lite

Low-memory fork of [Zen Browser (`zen-browser/desktop`)](https://github.com/zen-browser/desktop) keeping the **100% authentic Zen Browser interface** while porting hot native modules to zero-dependency Rust and enabling an out-of-the-box low-memory runtime profile across **Linux**, **Windows (`.exe` / `.zip`)**, and **macOS (`.dmg`)**.

## Key Changes Over Upstream Zen Browser

1. **Zero-dependency Rust core linked into Gecko (`src/zen/rust/zen_lite_core`)**
   - Ports the Zen Boosts Oklab duotone color filter & invert pipeline (`boosts_color_filter.rs`) out of `nsZenBoostsColorFilter.cpp` via `ZenLiteRustFFI.h` with `#![forbid(unsafe_code)]` on application logic and zero external crate dependencies.
   - Adds tab-unloading policy + Linux `/proc/self/smaps_rollup` metrics (`tab_unloader.rs`, compiling cleanly across Linux, Windows, and macOS).
   - Linked into `gkrust-shared` (`src/toolkit/library/rust/shared/`, `src/Cargo-lock.patch`).
2. **Design token Rust NAPI port (`rust/tokens-rs`)**
   - Ported `src/zen/tokens/tokens.mjs` (`mergeZenTokens`) with `rust-anything` (`203/203` exact recorded cases + held-out verification, automatic fallback to JS when the native addon is absent).
3. **Low-Memory Layer (`prefs/zen/zen-lite-memory.yaml` + `ZenLiteTabUnloader.sys.mjs`)**
   - Disables process prelaunch (`dom.ipc.processPrelaunch.enabled: false`) and caps site-isolated processes per origin (`dom.ipc.processCount.webIsolated: 1`).
   - Enables background tab unloading (`ZenLiteTabUnloader.sys.mjs` timed sweeper + `browser.tabs.unloadOnLowMemory: true`) across Linux, Windows (`browser.low_commit_space_threshold_mb: 512`), and macOS while protecting pinned/essential/media/active/split-view tabs and flushing session state first.
   - Limits HTTP memory cache (`16 MiB`), image surface cache (`512 MiB`), session history viewers (`2`), and background tab/DNS prefetching.
4. **Cross-Platform Installers & Free GitHub Actions CI**
   - Launchers that isolate Zen Browser Lite from a normal Zen install (`MOZ_APP_REMOTINGNAME=zen-lite` + separate profile) for [Windows](scripts/launchers/install-windows.ps1), [macOS](scripts/launchers/install-macos.sh), and [Linux](scripts/launchers/install-linux.sh).
   - Multi-OS CI in [.github/workflows/zen-lite-ci.yml](.github/workflows/zen-lite-ci.yml) and cross-platform installer builds in [.github/workflows/zen-lite-release.yml](.github/workflows/zen-lite-release.yml).

## Verification

- Rust core tests & clippy (`zen_lite_core` across `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`, `aarch64-apple-darwin`, `x86_64-apple-darwin`)
- Gecko GTests (`./mach gtest "Zen*"` — 22/22 tests passed across `ZenBoostsStyle`, `ZenBoostsResolveStyleColor`, `ZenBoostsColorFilter`, `ZenBoostsAccentCache`)
- Node tests (`scripts/tests/zen_lite_*.test.mjs`), `npm run tokens -- --check`, and `scripts/tests/zen_lite_import.py`

## Upstream

Based on [zen-browser/desktop](https://github.com/zen-browser/desktop) (`MPL-2.0`). Previous branches in this repository are preserved at `archive/zen-browser-lite-v1` and `archive/pure-rust-experiment`.
