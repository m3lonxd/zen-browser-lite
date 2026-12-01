#!/usr/bin/env bash
# Installer tests: install, update in place, switch tier, use an existing profile,
# refuse foreign folders, uninstall. Runs in a throwaway HOME; no browser is started.
#
# Usage: tests/test_install.sh ZEN_TARBALL

set -euo pipefail

tarball="$(realpath -- "${1:?usage: test_install.sh ZEN_TARBALL}")"
repo="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/zen-lite-install-test.XXXXXXXX")"
trap 'rm -rf -- "$work"' EXIT

export HOME="$work/home"
export XDG_DATA_HOME="$HOME/.local/share"
mkdir -p "$HOME"
prefix="$HOME/.local/opt/zen-lite"
apps="$XDG_DATA_HOME/applications"
passed=0

fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }
ok() { passed=$((passed + 1)); printf 'ok %d - %s\n' "$passed" "$*"; }
install_zen-lite() { bash "$repo/install.sh" --zen-tarball "$tarball" "$@" >"$work/out.log" 2>&1; }

# 1. Fresh install with menu entry.
install_zen-lite --tier lite || { cat "$work/out.log"; fail "fresh install failed"; }
[[ -x "$prefix/zen" ]] || fail "zen binary missing"
[[ -f "$prefix/defaults/pref/autoconfig.js" ]] || fail "autoconfig.js missing"
[[ -f "$prefix/zen-lite.cfg" ]] || fail "zen-lite.cfg missing"
cmp -s "$prefix/browser/defaults/preferences/zen-lite-prefs.js" "$repo/src/prefs/lite.js" || fail "lite prefs not installed"
grep -qx "tier=lite" "$prefix/.zen-lite-install" || fail "marker lacks tier"
[[ -x "$HOME/.local/bin/zen-lite" ]] || fail "launcher missing"
grep -q -- "--class zen-lite" "$HOME/.local/bin/zen-lite" || fail "launcher lacks window class"
grep -qx "Exec=$HOME/.local/bin/zen-lite %u" "$apps/zen-lite.desktop" || fail "desktop entry Exec wrong"
grep -qx "Icon=$prefix/browser/chrome/icons/default/default128.png" "$apps/zen-lite.desktop" || fail "desktop entry does not use Zen's icon"
[[ -f "$prefix/browser/chrome/icons/default/default128.png" ]] || fail "Zen icon missing in build"
ok "fresh install places Zen, Zen Browser Lite files, launcher, menu entry with Zen's icon"

# 1b. --status reports install details without modifying anything.
bash "$repo/install.sh" --status >"$work/out.log" 2>&1 || { cat "$work/out.log"; fail "--status failed"; }
grep -qF "$prefix" "$work/out.log" || fail "--status missing prefix"
grep -qE "tier:[[:space:]]+lite" "$work/out.log" || fail "--status missing tier"
grep -qE "zen-lite:[[:space:]]+" "$work/out.log" || fail "--status missing zen-lite version"
grep -qE "zen:[[:space:]]+" "$work/out.log" || fail "--status missing zen version"
grep -qE "release:[[:space:]]+local" "$work/out.log" || fail "--status missing release"
grep -qE "installed:[[:space:]]+[0-9T:-]+Z" "$work/out.log" || fail "--status missing timestamp"
grep -qF "$HOME/.local/bin/zen-lite (present)" "$work/out.log" || fail "--status missing launcher presence"
grep -qF "$apps/zen-lite.desktop (present)" "$work/out.log" || fail "--status missing desktop presence"
ok "--status reports installed path, tier, versions, timestamp, and launcher"

# 2. Re-run switches tier in place and keeps nothing stale.
touch "$prefix/stale-file"
install_zen-lite --tier max || { cat "$work/out.log"; fail "update failed"; }
cmp -s "$prefix/browser/defaults/preferences/zen-lite-prefs.js" "$repo/src/prefs/max.js" || fail "max prefs not installed"
[[ ! -e "$prefix/stale-file" ]] || fail "old install folder was not replaced"
compgen -G "$prefix.old.*" >/dev/null && fail "temporary old folder left behind"
grep -q "site isolation" "$work/out.log" || fail "max tier did not warn about site isolation"
ok "re-running updates in place, switches tier and warns for max"

# 3. Existing profile is passed to the launcher; a non-profile folder is refused.
mkdir -p "$work/my profile"
touch "$work/my profile/prefs.js"
install_zen-lite --profile "$work/my profile" --no-desktop || { cat "$work/out.log"; fail "--profile install failed"; }
grep -qF -- "-profile $(printf '%q' "$work/my profile")" "$HOME/.local/bin/zen-lite" || fail "launcher lacks quoted -profile"
mkdir -p "$work/empty"
if install_zen-lite --profile "$work/empty"; then fail "accepted a folder that is not a profile"; fi
grep -q "does not look like a browser profile" "$work/out.log" || fail "wrong error for bad profile"
ok "--profile is quoted into the launcher; non-profile folders are refused"

# 4. A folder Zen Browser Lite did not create is never overwritten or removed.
mkdir -p "$work/foreign"
touch "$work/foreign/important"
if install_zen-lite --prefix "$work/foreign"; then fail "installed over a foreign folder"; fi
if bash "$repo/install.sh" --uninstall --prefix "$work/foreign" >"$work/out.log" 2>&1; then
  fail "uninstalled a foreign folder"
fi
if bash "$repo/install.sh" --status --prefix "$work/foreign" >"$work/out.log" 2>&1; then
  fail "--status succeeded on a foreign folder"
fi
grep -qE '\.zen-lite-install|not look like' "$work/out.log" || fail "wrong error for --status on foreign folder"
if bash "$repo/install.sh" --status --prefix "$work/missing" >"$work/out.log" 2>&1; then
  fail "--status succeeded on a missing folder"
fi
grep -q "not installed" "$work/out.log" || fail "wrong error for --status on missing folder"
[[ -f "$work/foreign/important" ]] || fail "foreign folder was modified"
ok "foreign and missing folders are refused for install, uninstall, and status"

# 5. Bad arguments and unsafe prefixes.
if bash "$repo/install.sh" --tier turbo >"$work/out.log" 2>&1; then fail "accepted --tier turbo"; fi
if bash "$repo/install.sh" --bogus >"$work/out.log" 2>&1; then fail "accepted unknown option"; fi
if bash "$repo/install.sh" --tier >"$work/out.log" 2>&1; then fail "accepted --tier without a value"; fi
grep -q "requires a value" "$work/out.log" || fail "missing error for --tier without a value"
for bad_prefix in "/" "$HOME"; do
  if bash "$repo/install.sh" --prefix "$bad_prefix" >"$work/out.log" 2>&1; then
    fail "accepted unsafe prefix $bad_prefix"
  fi
  grep -q "refusing to use" "$work/out.log" || fail "wrong error for unsafe prefix $bad_prefix"
done
ok "invalid options, missing flag values, and unsafe prefixes are rejected"

# 6. Switching max -> lite, prefix with spaces, and preserving custom launcher on uninstall.
space_prefix="$work/my zen install"
install_zen-lite --tier max --prefix "$space_prefix" --no-desktop || { cat "$work/out.log"; fail "spaced prefix max install failed"; }
install_zen-lite --tier lite --prefix "$space_prefix" --no-desktop || { cat "$work/out.log"; fail "max -> lite switch failed"; }
bash "$repo/install.sh" --status --prefix "$space_prefix" >"$work/out.log" 2>&1 || { cat "$work/out.log"; fail "spaced prefix --status failed"; }
grep -qF "$space_prefix" "$work/out.log" || fail "spaced prefix --status missing prefix"
grep -qE "tier:[[:space:]]+lite" "$work/out.log" || fail "spaced prefix --status wrong tier"
cmp -s "$space_prefix/browser/defaults/preferences/zen-lite-prefs.js" "$repo/src/prefs/lite.js" || fail "lite prefs not restored on max -> lite switch"
if grep -q "site isolation" "$work/out.log"; then fail "lite tier warned about site isolation"; fi
grep -qF -- "$(printf '%q' "$space_prefix/zen")" "$HOME/.local/bin/zen-lite" || fail "launcher lacks quoted spaced prefix"
printf '#!/usr/bin/env bash\necho custom\n' >"$HOME/.local/bin/zen-lite"
bash "$repo/install.sh" --uninstall --prefix "$space_prefix" >"$work/out.log" 2>&1 || { cat "$work/out.log"; fail "spaced prefix uninstall failed"; }
[[ ! -e "$space_prefix" ]] || fail "spaced install folder still there"
[[ -f "$HOME/.local/bin/zen-lite" ]] || fail "uninstall removed a foreign launcher lacking marker"
ok "max -> lite switch, spaced --prefix, and foreign launcher preservation work"

# 7. Uninstall removes Zen Browser Lite and keeps profiles.
install_zen-lite --tier lite || { cat "$work/out.log"; fail "reinstall before uninstall check failed"; }
mkdir -p "$HOME/.zen/keep.profile"
bash "$repo/install.sh" --uninstall >"$work/out.log" 2>&1 || { cat "$work/out.log"; fail "uninstall failed"; }
[[ ! -e "$prefix" ]] || fail "install folder still there"
[[ ! -e "$HOME/.local/bin/zen-lite" ]] || fail "launcher still there"
[[ ! -e "$apps/zen-lite.desktop" ]] || fail "desktop entry still there"
[[ -d "$HOME/.zen/keep.profile" ]] || fail "uninstall touched profiles"
if bash "$repo/install.sh" --status >"$work/out.log" 2>&1; then
  fail "--status succeeded after uninstall"
fi
ok "uninstall removes Zen Browser Lite and keeps profiles"

echo "PASS: $passed installer checks"
