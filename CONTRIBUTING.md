# Contributing to Zen Browser Lite

Thanks for contributing to Zen Browser Lite.

## Before You Contribute (Star Requirement)

Before requesting assignment on an issue or opening a pull request, please **star this repository** on GitHub.

- **Claiming an issue:** Issue claims are verified against repository stargazers before assignment. Star the repo first, then comment on the issue with a brief summary of your approach.
- **Pull requests:** External pull requests are automatically checked by [`.github/workflows/star-check.yml`](.github/workflows/star-check.yml) (`star-check`).

## Repository Layout

- `src/autoconfig.js`, `src/zen-lite.cfg` — Firefox AutoConfig entrypoint and timed tab unloader (`zenLiteUnloader`)
- `src/prefs/lite.js`, `src/prefs/max.js` — Default preference profiles for `lite` and `max`
- `install.sh`, `install-macos.sh`, `install.ps1` — Linux, macOS, and Windows installers/uninstallers
- `tests/` — Offline Python unit suites (`test_*.py`), installer test suites (`test_install.sh`, `test_install_macos.sh`, `test_install.ps1`) and tab unloader E2E tests (`test_unloader.sh`, `e2e_unloader.py`)
- `tools/` — Preference validator (`check_prefs.py`) and benchmark SVG generator (`render_assets.py`)
- `bench/` — Memory benchmark runner (`measure.py`) and recorded results (`results.json`)

## Running Tests Locally

CI (`.github/workflows/check.yml`) validates every push to `main`, every pull request, and a weekly schedule against the latest official Zen Browser release.

### 1. Shell Lint & Preference Checks (Linux)

```bash
bash -n install.sh install-macos.sh tests/*.sh
shellcheck -S style install.sh install-macos.sh tests/*.sh
python3 tools/check_prefs.py /path/to/unpacked/zen src/prefs/lite.js src/prefs/max.js
```

`tools/check_prefs.py` extracts pref names from `libxul.so`, default pref files, and both `omni.ja` archives to verify that every preference in `src/prefs/lite.js` and `src/prefs/max.js` exists in the target Zen build.

### Offline Python unit tests

The Python suites run completely offline and do not require a Zen Browser
tarball, a display server, or `xvfb-run`:

```bash
python3 -m unittest discover -s tests -p 'test_*.py' -v
```

These tests cover preference and configuration integrity, installer dry-runs,
benchmark helpers, asset generation, and the unloader decision logic.

### 2. Linux Install & Unloader E2E Tests

Requires `tar`, `xz`, `sha256sum`, `python3`, and `xvfb-run` (for `test_unloader.sh`):

```bash
bash tests/test_install.sh /path/to/zen.linux-x86_64.tar.xz
bash tests/test_unloader.sh /path/to/zen.linux-x86_64.tar.xz lite
bash tests/test_unloader.sh /path/to/zen.linux-x86_64.tar.xz max
```

### 3. macOS Install & Unloader E2E Tests

Requires a local `zen.macos-universal.dmg` disk image and `python3`:

```bash
/bin/bash tests/test_install_macos.sh /path/to/zen.macos-universal.dmg

tmp_home="$(mktemp -d)"
for tier in lite max; do
  HOME="$tmp_home/$tier" /bin/bash install-macos.sh --zen-dmg /path/to/zen.macos-universal.dmg --tier "$tier"
  app="$tmp_home/$tier/Applications/Zen Browser Lite.app"
  python3 tests/e2e_unloader.py --cfg "$app/Contents/Resources/zen-lite.cfg" --exe "$app/Contents/MacOS/zen" --tier "$tier"
done
```

### 4. Windows Install & Unloader E2E Tests

Run from Windows PowerShell 5.1+ with a local `zen.installer.exe`:

```powershell
$env:ZENLITE_NO_SETTINGS = "1"
.\tests\test_install.ps1 -ZenInstaller path\to\zen.installer.exe -Extractor 7z
.\tests\test_install.ps1 -ZenInstaller path\to\zen.installer.exe -Extractor tar
.\tests\test_install.ps1 -ZenInstaller path\to\zen.installer.exe -Extractor 7zr

foreach ($tier in @("lite", "max")) {
  $p = Join-Path $env:TEMP "zl-$tier"
  .\install.ps1 -ZenInstaller path\to\zen.installer.exe -Prefix $p -NoShortcut -Tier $tier
  python tests\e2e_unloader.py --cfg "$p\zen-lite.cfg" --exe "$p\zen.exe" --tier $tier
}
```

## Running Benchmarks & Regenerating Assets

`bench/measure.py` unpacks an official Linux Zen tarball, launches each variant (`stock`, `lite`, `max`) under `xvfb-run` against 7 websites, and sums `PSS + SwapPss` across all browser processes (`loaded` at 90s and `idle` at 240s with a 120s benchmark unloader timeout).

```bash
python3 bench/measure.py /path/to/zen.linux-x86_64.tar.xz --rounds 3
python3 tools/render_assets.py
```

`tools/render_assets.py` reads `bench/results.json` and regenerates `docs/assets/banner.svg` and `docs/assets/memory-chart.svg`.

## Conventions & Pull Request Guidelines

- Keep `install-macos.sh` compatible with macOS `/bin/bash` (bash 3.2) and `install.ps1` compatible with Windows PowerShell 5.1 (`Set-StrictMode -Version 3`).
- Keep `tests/e2e_unloader.py` limited to the Python standard library.
- Keep `shellcheck -S style` clean across `install.sh`, `install-macos.sh`, and `tests/*.sh`.
- Verify any changes to `src/prefs/*.js` against `tools/check_prefs.py` and keep `README.md` / `README.tr.md` documentation aligned with behavior and defaults.
- Use focused branches and atomic pull requests summarizing the change and observed local/CI test results.

