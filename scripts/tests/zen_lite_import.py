#!/usr/bin/env python3
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.

"""Round-trip the recovered engine files through Zen's source/patch layout."""

import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "src"
TARGETS = ("Cargo.lock", "toolkit/library/rust/shared/Cargo.toml",
           "toolkit/library/rust/shared/lib.rs")
CRATE = Path("zen/rust/zen_lite_core")


def verify(recovered):
    # Derive patch names the same way as the existing Surfer patches.
    patches = [SRC / (target.replace(".", "-") + ".patch") for target in TARGETS]
    with tempfile.TemporaryDirectory(prefix="zen-lite-import-") as tmp:
        engine = Path(tmp) / "engine"
        for target in TARGETS:
            out = engine / target
            out.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(recovered / target, out)

        def apply(*flags):
            subprocess.run(["git", "apply", *flags, *patches], cwd=engine, check=True)

        # Reconstruct the unpatched base without touching the recovery files.
        apply("--reverse")
        assert all(b"zen_lite_core" not in (engine / target).read_bytes() for target in TARGETS)
        shutil.copytree(SRC / CRATE, engine / CRATE, ignore=shutil.ignore_patterns("target"))
        apply("--check")
        apply()
        for target in TARGETS:
            assert (engine / target).read_bytes() == (recovered / target).read_bytes(), target

        manifest = engine / TARGETS[1]
        shared = tomllib.loads(manifest.read_text())
        dependency = shared["dependencies"]["zen_lite_core"]["path"]
        crate = (manifest.parent / dependency).resolve(strict=True)
        assert crate == engine / CRATE
        package = tomllib.loads((crate / "Cargo.toml").read_text())["package"]
        locked = tomllib.loads((engine / "Cargo.lock").read_text())["package"]
        entries = {p["name"]: p for p in locked}
        assert entries[package["name"]]["version"] == package["version"]
        assert package["name"] in entries[shared["package"]["name"]]["dependencies"]
        assert "extern crate zen_lite_core;" in (engine / TARGETS[2]).read_text()
        for source in (
            "lib.rs",
            "ffi.rs",
            "boosts_accent_cache.rs",
            "boosts_color_filter.rs",
            "boosts_style.rs",
            "mouse_bounds.rs",
            "tab_unloader.rs",
        ):
            assert (crate / "src" / source).read_bytes() == (SRC / CRATE / "src" / source).read_bytes()


if __name__ == "__main__":
    verify(Path(sys.argv[1]).resolve())
    print("Three engine patches round-tripped; workspace path, lock and sources match.")
