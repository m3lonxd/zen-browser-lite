#!/usr/bin/env python3
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.

from __future__ import annotations

import json
from pathlib import Path
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET

SCRIPTS_DIR = Path(__file__).resolve().parents[1]
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import zen_lite_mar_release as mar_release  # noqa: E402


def write_sample_platform(
    mar_dir: Path,
    platform_key: str,
    mar_filename: str,
    payload: bytes,
    version: str = "1.25.2b-lite",
    platform_version: str = "162.0",
    build_id: str = "20261207120000",
) -> None:
    pdir = mar_dir / platform_key
    udir = pdir / "update" / "browser" / "Placeholder" / "release"
    udir.mkdir(parents=True, exist_ok=True)
    (pdir / mar_filename).write_bytes(payload)
    (udir / "update.xml").write_text(
        f"""<?xml version="1.0" encoding="UTF-8"?>
<updates>
  <update type="minor" displayVersion="{version}" appVersion="{version}" platformVersion="{platform_version}" buildID="{build_id}">
    <patch type="complete" URL="https://example.invalid/old.mar" hashFunction="sha512" hashValue="deadbeef" size="8"/>
  </update>
</updates>
""",
        encoding="utf-8",
    )


class ZenLiteMarReleaseTests(unittest.TestCase):
    def test_multi_platform_manifests_separate_macos_arches_and_detect_tampering(self) -> None:
        with tempfile.TemporaryDirectory() as tmp_str:
            tmp = Path(tmp_str)
            mar_dir = tmp / "in-mar"
            out_mar_dir = tmp / "out-mar"
            out_site_dir = tmp / "out-site"

            write_sample_platform(mar_dir, "linux-x86_64", "linux.mar", b"LINUX-MAR-BYTES-01")
            write_sample_platform(mar_dir, "windows-x86_64", "windows.mar", b"WIN-MAR-BYTES-02")
            write_sample_platform(mar_dir, "macos-aarch64", "macos-aarch64.mar", b"MAC-ARM64-BYTES-03")
            write_sample_platform(mar_dir, "macos-x64", "macos-x64.mar", b"MAC-X64-BYTES-04")

            tag = "v1.25.2b-lite"
            records = mar_release.process_release(
                tag=tag,
                repo="m3lonxd/zen-browser-lite",
                mar_dir=mar_dir,
                out_mar_dir=out_mar_dir,
                out_site_dir=out_site_dir,
                signmar_path=None,
                public_key_path=Path("build/signing/public_key.der"),
                hostname="zen-updates.nexguard.duckdns.org",
                channel="release",
                skip_signing=True,
            )

            self.assertEqual(
                set(records.keys()),
                {"linux-x86_64", "windows-x86_64", "macos-aarch64", "macos-x64"},
            )

            arm_xml = ET.parse(
                out_site_dir / "updates" / "browser" / "Darwin_aarch64-gcc3" / "release" / "update.xml"
            ).getroot()
            arm_patch = arm_xml.find("./update/patch")
            self.assertIsNotNone(arm_patch)
            self.assertEqual(
                arm_patch.attrib["URL"],
                f"https://github.com/m3lonxd/zen-browser-lite/releases/download/{tag}/macos-aarch64.mar",
            )

            x64_xml = ET.parse(
                out_site_dir / "updates" / "browser" / "Darwin_x86_64-gcc3" / "release" / "update.xml"
            ).getroot()
            x64_patch = x64_xml.find("./update/patch")
            self.assertIsNotNone(x64_patch)
            self.assertEqual(
                x64_patch.attrib["URL"],
                f"https://github.com/m3lonxd/zen-browser-lite/releases/download/{tag}/macos-x64.mar",
            )

            latest = json.loads((out_site_dir / "latest.json").read_text(encoding="utf-8"))
            self.assertEqual(latest["tag"], tag)
            self.assertIn("macos-aarch64", latest["platforms"])
            self.assertIn("macos-x64", latest["platforms"])

            # Tampering with a packaged MAR file after manifest generation must fail verification.
            tampered_mar = out_mar_dir / "linux.mar"
            tampered_mar.write_bytes(b"TAMPERED-BYTES")
            with self.assertRaises(ValueError):
                mar_release.verify_site_manifests(out_site_dir, records, channel="release")


if __name__ == "__main__":
    unittest.main()
