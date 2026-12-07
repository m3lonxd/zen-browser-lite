#!/usr/bin/env python3
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.
"""Sign Zen Browser Lite MAR updates and build AUS update.xml manifests."""

from __future__ import annotations

import argparse
import base64
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

PLATFORMS: dict[str, dict] = {
    "linux-x86_64": {
        "mar_filename": "linux.mar",
        "targets": ["Linux_x86_64-gcc3"],
    },
    "windows-x86_64": {
        "mar_filename": "windows.mar",
        "targets": ["WINNT_x86_64-msvc", "WINNT_x86_64-msvc-x64"],
    },
    "windows-arm64": {
        "mar_filename": "windows-arm64.mar",
        "targets": ["WINNT_aarch64-msvc-aarch64"],
    },
    "macos-aarch64": {
        "mar_filename": "macos-aarch64.mar",
        "targets": ["Darwin_aarch64-gcc3"],
    },
    "macos-x64": {
        "mar_filename": "macos-x64.mar",
        "targets": [
            "Darwin_x86_64-gcc3",
            "Darwin_x86_64-gcc3-u-i386-x86_64",
            "Darwin_x86-gcc3",
            "Darwin_x86-gcc3-u-i386-x86_64",
        ],
    },
}


def sha512_file(path: Path) -> str:
    h = hashlib.sha512()
    with path.open("rb") as fh:
        while True:
            chunk = fh.read(1024 * 1024)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def find_surfer_metadata(update_root: Path) -> dict[str, str]:
    xml_candidates = sorted(update_root.rglob("update.xml")) if update_root.is_dir() else []
    if not xml_candidates:
        raise FileNotFoundError(f"No Surfer update.xml found under {update_root}")
    tree = ET.parse(xml_candidates[0])
    root = tree.getroot()
    update_el = root.find("update")
    if update_el is None:
        raise ValueError(f"Missing <update> element in {xml_candidates[0]}")

    meta = {
        "type": update_el.attrib.get("type", "minor"),
        "displayVersion": update_el.attrib.get("displayVersion", ""),
        "appVersion": update_el.attrib.get("appVersion", ""),
        "platformVersion": update_el.attrib.get("platformVersion", ""),
        "buildID": update_el.attrib.get("buildID", ""),
    }
    for key in ("displayVersion", "appVersion", "platformVersion", "buildID"):
        if not meta[key]:
            raise ValueError(f"Missing attribute {key!r} in {xml_candidates[0]}")
    return meta


def signmar_env(signmar_path: Path) -> dict[str, str]:
    env = os.environ.copy()
    lib_dir = str(signmar_path.resolve().parent)
    existing = env.get("LD_LIBRARY_PATH", "")
    env["LD_LIBRARY_PATH"] = f"{lib_dir}:{existing}" if existing else lib_dir
    return env


def run_cmd(cmd: list[str], env: dict[str, str] | None = None) -> str:
    res = subprocess.run(cmd, env=env, text=True, capture_output=True, check=False)
    if res.returncode != 0:
        raise RuntimeError(
            f"Command failed ({res.returncode}): {' '.join(cmd)}\n"
            f"stdout:\n{res.stdout}\nstderr:\n{res.stderr}"
        )
    return res.stdout + res.stderr


def sign_and_verify_mars(
    mar_paths: list[Path],
    signmar_path: Path,
    public_key_path: Path,
    expected_channel: str,
) -> None:
    if not signmar_path.is_file():
        raise FileNotFoundError(f"signmar binary not found: {signmar_path}")
    if not public_key_path.is_file():
        raise FileNotFoundError(f"public key DER not found: {public_key_path}")

    cert_b64 = os.environ.get("ZEN_SIGNING_CERT_PEM_BASE64", "").strip()
    key_b64 = os.environ.get("ZEN_SIGNING_PRIVATE_KEY_PEM_BASE64", "").strip()
    password = os.environ.get("ZEN_MAR_SIGNING_PASSWORD", "").strip()
    if not cert_b64 or not key_b64:
        raise RuntimeError(
            "ZEN_SIGNING_CERT_PEM_BASE64 and ZEN_SIGNING_PRIVATE_KEY_PEM_BASE64 must be set"
        )

    signmar_path.chmod(signmar_path.stat().st_mode | 0o111)
    env = signmar_env(signmar_path)

    with tempfile.TemporaryDirectory(prefix="zen-mar-sign-") as tmp_str:
        tmp = Path(tmp_str)
        cert_pem = tmp / "cert.pem"
        key_pem = tmp / "private_key.pem"
        p12_file = tmp / "signing.p12"
        pw_file = tmp / "password.txt"
        nss_sign = tmp / "nss_sign"
        nss_verify = tmp / "nss_verify"

        cert_pem.write_bytes(base64.b64decode(cert_b64))
        key_pem.write_bytes(base64.b64decode(key_b64))
        pw_file.write_text(f"{password}\n", encoding="utf-8")
        key_pem.chmod(0o600)
        pw_file.chmod(0o600)

        nss_sign.mkdir(parents=True, exist_ok=True)
        nss_verify.mkdir(parents=True, exist_ok=True)
        empty_pw = tmp / "empty_pw.txt"
        empty_pw.write_text("", encoding="utf-8")

        run_cmd(["certutil", "-N", "-d", str(nss_sign), "-f", str(pw_file)])
        run_cmd(
            [
                "openssl",
                "pkcs12",
                "-export",
                "-inkey",
                str(key_pem),
                "-in",
                str(cert_pem),
                "-name",
                "mar_sig",
                "-passout",
                f"file:{pw_file}",
                "-out",
                str(p12_file),
            ]
        )
        run_cmd(
            [
                "pk12util",
                "-i",
                str(p12_file),
                "-d",
                str(nss_sign),
                "-w",
                str(pw_file),
                "-k",
                str(pw_file),
            ]
        )

        # Separate verify DB containing ONLY the committed public_key.der.
        run_cmd(["certutil", "-N", "-d", str(nss_verify), "-f", str(empty_pw)])
        run_cmd(
            [
                "certutil",
                "-A",
                "-d",
                str(nss_verify),
                "-n",
                "mar_sig",
                "-t",
                "CT,C,C",
                "-i",
                str(public_key_path),
            ]
        )

        for mar_path in mar_paths:
            signed_tmp = mar_path.with_suffix(".mar.signed")
            run_cmd(
                [str(signmar_path), "-d", str(nss_sign), "-n", "mar_sig", "-s", str(mar_path), str(signed_tmp)],
                env=env,
            )
            os.replace(signed_tmp, mar_path)

            run_cmd(
                [str(signmar_path), "-d", str(nss_verify), "-n", "mar_sig", "-v", str(mar_path)],
                env=env,
            )
            info = run_cmd([str(signmar_path), "-T", str(mar_path)], env=env)
            sig_matches = re.findall(
                r"^\s*Signature block found with (\d+) signature", info, flags=re.MULTILINE
            )
            if sig_matches != ["1"]:
                raise RuntimeError(f"Expected 1 signature block with 1 signature in {mar_path}, got: {info}")
            ch_match = re.search(r"MAR channel (?:name|id)\s*:\s*(\S+)", info, flags=re.IGNORECASE)
            if not ch_match or ch_match.group(1).strip() != expected_channel:
                raise RuntimeError(
                    f"MAR channel mismatch in {mar_path}: got {ch_match.group(1) if ch_match else None!r}, "
                    f"expected {expected_channel!r}"
                )


def format_update_xml(meta: dict[str, str], mar_url: str, sha512_hex: str, size_bytes: int) -> str:
    root = ET.Element("updates")
    update_el = ET.SubElement(
        root,
        "update",
        {
            "type": meta["type"],
            "displayVersion": meta["displayVersion"],
            "appVersion": meta["appVersion"],
            "platformVersion": meta["platformVersion"],
            "buildID": meta["buildID"],
        },
    )
    ET.SubElement(
        update_el,
        "patch",
        {
            "type": "complete",
            "URL": mar_url,
            "hashFunction": "sha512",
            "hashValue": sha512_hex,
            "size": str(size_bytes),
        },
    )
    ET.indent(root, space="  ")
    return '<?xml version="1.0" encoding="UTF-8"?>\n' + ET.tostring(root, encoding="unicode") + "\n"


def verify_site_manifests(
    site_dir: Path,
    expected_records: dict[str, dict],
    channel: str = "release",
) -> None:
    if not expected_records:
        raise ValueError("expected_records must not be empty")

    for json_name in ("latest.json", "health.json"):
        jpath = site_dir / json_name
        if not jpath.is_file():
            raise FileNotFoundError(f"Missing metadata file: {jpath}")
        json.loads(jpath.read_text(encoding="utf-8"))

    for platform_key, record in expected_records.items():
        mar_path = Path(record["mar_path"])
        if not mar_path.is_file():
            raise FileNotFoundError(f"Missing MAR file for {platform_key}: {mar_path}")

        actual_hash = sha512_file(mar_path)
        actual_size = str(mar_path.stat().st_size)

        for target in record["targets"]:
            xml_path = site_dir / "updates" / "browser" / target / channel / "update.xml"
            if not xml_path.is_file():
                raise FileNotFoundError(f"Missing update manifest for {platform_key}/{target}: {xml_path}")
            tree = ET.parse(xml_path)
            root = tree.getroot()
            if root.tag != "updates":
                raise ValueError(f"Invalid XML root {root.tag!r} in {xml_path}")
            update_el = root.find("update")
            if update_el is None:
                raise ValueError(f"Missing <update> element in {xml_path}")
            patch_el = update_el.find("patch")
            if patch_el is None:
                raise ValueError(f"Missing <patch> element in {xml_path}")

            if patch_el.attrib.get("URL") != record["url"]:
                raise ValueError(
                    f"URL mismatch in {xml_path}: {patch_el.attrib.get('URL')!r} != {record['url']!r}"
                )
            if patch_el.attrib.get("hashFunction") != "sha512":
                raise ValueError(f"Unexpected hashFunction in {xml_path}")
            if patch_el.attrib.get("hashValue") != actual_hash:
                raise ValueError(
                    f"hashValue mismatch in {xml_path}: {patch_el.attrib.get('hashValue')} != {actual_hash}"
                )
            if patch_el.attrib.get("size") != actual_size:
                raise ValueError(
                    f"size mismatch in {xml_path}: {patch_el.attrib.get('size')} != {actual_size}"
                )


def process_release(
    tag: str,
    repo: str,
    mar_dir: Path,
    out_mar_dir: Path,
    out_site_dir: Path,
    signmar_path: Path | None,
    public_key_path: Path,
    hostname: str,
    channel: str,
    skip_signing: bool,
) -> dict[str, dict]:
    out_mar_dir.mkdir(parents=True, exist_ok=True)
    out_site_dir.mkdir(parents=True, exist_ok=True)

    discovered: dict[str, tuple[Path, dict[str, str], dict]] = {}
    for platform_key, spec in PLATFORMS.items():
        plat_dir = mar_dir / platform_key
        mar_src = plat_dir / spec["mar_filename"]
        if not mar_src.is_file():
            continue
        meta = find_surfer_metadata(plat_dir / "update")
        mar_dst = out_mar_dir / spec["mar_filename"]
        if mar_src.resolve() != mar_dst.resolve():
            shutil.copy2(mar_src, mar_dst)
        discovered[platform_key] = (mar_dst, meta, spec)

    if not discovered:
        raise FileNotFoundError(f"No platform MAR inputs found under {mar_dir}")

    if not skip_signing:
        if signmar_path is None:
            raise ValueError("--signmar is required unless --skip-signing is specified")
        sign_and_verify_mars(
            [item[0] for item in discovered.values()],
            signmar_path=signmar_path,
            public_key_path=public_key_path,
            expected_channel=channel,
        )

    expected_records: dict[str, dict] = {}
    platforms_json: dict[str, dict] = {}

    for platform_key, (mar_dst, meta, spec) in discovered.items():
        mar_url = f"https://github.com/{repo}/releases/download/{tag}/{spec['mar_filename']}"
        mar_hash = sha512_file(mar_dst)
        mar_size = mar_dst.stat().st_size
        xml_text = format_update_xml(meta, mar_url, mar_hash, mar_size)

        for target in spec["targets"]:
            xml_path = out_site_dir / "updates" / "browser" / target / channel / "update.xml"
            xml_path.parent.mkdir(parents=True, exist_ok=True)
            xml_path.write_text(xml_text, encoding="utf-8")

        expected_records[platform_key] = {
            "mar_path": str(mar_dst),
            "url": mar_url,
            "targets": list(spec["targets"]),
            "sha512": mar_hash,
            "size": mar_size,
        }
        platforms_json[platform_key] = {
            "mar": spec["mar_filename"],
            "url": mar_url,
            "sha512": mar_hash,
            "size": mar_size,
            "displayVersion": meta["displayVersion"],
            "appVersion": meta["appVersion"],
            "platformVersion": meta["platformVersion"],
            "buildID": meta["buildID"],
            "targets": list(spec["targets"]),
        }

    latest_payload = {
        "tag": tag,
        "repo": repo,
        "channel": channel,
        "generatedAt": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": platforms_json,
    }
    health_payload = {
        "service": "zen-browser-lite-updates",
        "status": "ok",
        "hostname": hostname,
        "latestTag": tag,
    }
    (out_site_dir / "latest.json").write_text(
        json.dumps(latest_payload, indent=2) + "\n", encoding="utf-8"
    )
    (out_site_dir / "health.json").write_text(
        json.dumps(health_payload, indent=2) + "\n", encoding="utf-8"
    )

    verify_site_manifests(out_site_dir, expected_records, channel=channel)
    return expected_records


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", required=True, help="GitHub Release tag (e.g. v1.25.2b-lite)")
    parser.add_argument("--repo", default="m3lonxd/zen-browser-lite", help="GitHub repository slug")
    parser.add_argument("--mar-dir", type=Path, required=True, help="Input directory per platform")
    parser.add_argument("--out-mar-dir", type=Path, required=True, help="Output directory for signed MARs")
    parser.add_argument("--out-site-dir", type=Path, required=True, help="Output directory for update.xml tree")
    parser.add_argument("--signmar", type=Path, default=None, help="Path to signmar binary")
    parser.add_argument(
        "--public-key",
        type=Path,
        default=Path("build/signing/public_key.der"),
        help="Path to public_key.der certificate",
    )
    parser.add_argument(
        "--hostname",
        default="zen-updates.nexguard.duckdns.org",
        help="Public update hostname",
    )
    parser.add_argument("--channel", default="release", help="Update channel (default: release)")
    parser.add_argument(
        "--skip-signing",
        action="store_true",
        help="Skip signmar signing/signature verification (for manifest unit tests)",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    records = process_release(
        tag=args.tag,
        repo=args.repo,
        mar_dir=args.mar_dir,
        out_mar_dir=args.out_mar_dir,
        out_site_dir=args.out_site_dir,
        signmar_path=args.signmar,
        public_key_path=args.public_key,
        hostname=args.hostname,
        channel=args.channel,
        skip_signing=args.skip_signing,
    )
    print(f"Prepared and verified {len(records)} MAR platform(s) for tag {args.tag}:")
    for key, info in sorted(records.items()):
        print(f"  - {key}: {info['mar_path']} ({info['size']} bytes) -> {info['url']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
