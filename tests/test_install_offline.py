import io
import os
import stat
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def _build_synthetic_tarball(path: Path) -> None:
    with tarfile.open(path, "w:xz") as tf:
        for d in ("zen", "zen/defaults", "zen/defaults/pref", "zen/browser", "zen/browser/chrome/icons/default"):
            di = tarfile.TarInfo(d)
            di.type = tarfile.DIRTYPE
            di.mode = 0o755
            tf.addfile(di)
        files = [
            ("zen/zen", b"#!/bin/sh\nexit 0\n", 0o755),
            ("zen/application.ini", b"[App]\nVersion=1.25b-test\n", 0o644),
            ("zen/browser/chrome/icons/default/default128.png", b"\x89PNG\r\n\x1a\n", 0o644),
        ]
        for rel, data, mode in files:
            ti = tarfile.TarInfo(rel)
            ti.size = len(data)
            ti.mode = mode
            tf.addfile(ti, io.BytesIO(data))


class InstallOfflineTests(unittest.TestCase):
    def test_install_sh_suite_passes_offline_with_synthetic_tarball(self):
        with tempfile.TemporaryDirectory() as tmp:
            tb = Path(tmp) / "zen.tar.xz"
            _build_synthetic_tarball(tb)
            r = subprocess.run(["bash", str(ROOT / "tests" / "test_install.sh"), str(tb)],
                               capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stdout + "\n" + r.stderr)

    def test_install_macos_help_and_linux_guard(self):
        help_res = subprocess.run(["bash", str(ROOT / "install-macos.sh"), "--help"],
                                  capture_output=True, text=True)
        self.assertEqual(help_res.returncode, 0)
        self.assertIn("Zen Browser Lite", help_res.stdout)

        guard_res = subprocess.run(["bash", str(ROOT / "install-macos.sh")],
                                   capture_output=True, text=True)
        self.assertNotEqual(guard_res.returncode, 0)
        self.assertIn("macOS", guard_res.stderr)

    def _make_shim(self, directory: Path, name: str, body: str) -> None:
        p = directory / name
        p.write_text(f"#!/bin/sh\n{body}\n")
        p.chmod(p.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)

    def test_install_sh_dry_run_makes_no_fs_changes_or_network_calls(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            home = root / "home"
            tmp_work = root / "tmp_work"
            shims = root / "shims"
            home.mkdir()
            tmp_work.mkdir()
            shims.mkdir()
            self._make_shim(shims, "curl", "echo 'unexpected network call' >&2; exit 99")

            env = os.environ.copy()
            env["HOME"] = str(home)
            env["XDG_DATA_HOME"] = str(home / ".local" / "share")
            env["TMPDIR"] = str(tmp_work)
            env["PATH"] = f"{shims}:{env['PATH']}"

            # 1. Release install preview
            r1 = subprocess.run(
                ["bash", str(ROOT / "install.sh"), "--dry-run", "--tier", "max", "--zen-version", "1.24.1b"],
                capture_output=True, text=True, env=env,
            )
            self.assertEqual(r1.returncode, 0, r1.stdout + r1.stderr)
            self.assertIn("action:    install", r1.stdout)
            self.assertIn("tier:      max", r1.stdout)
            self.assertIn(str(home / ".local" / "opt" / "zen-lite"), r1.stdout)
            self.assertIn(str(home / ".local" / "bin" / "zen-lite"), r1.stdout)
            self.assertIn(str(home / ".local" / "share" / "applications" / "zen-lite.desktop"), r1.stdout)
            self.assertIn("release 1.24.1b", r1.stdout)
            self.assertEqual(list(home.iterdir()), [])
            self.assertEqual(list(tmp_work.iterdir()), [])

            # 2. Local tarball + --no-desktop preview
            tb = root / "zen.tar.xz"
            _build_synthetic_tarball(tb)
            r2 = subprocess.run(
                ["bash", str(ROOT / "install.sh"), "--dry-run", "--zen-tarball", str(tb), "--no-desktop"],
                capture_output=True, text=True, env=env,
            )
            self.assertEqual(r2.returncode, 0, r2.stdout + r2.stderr)
            self.assertIn("action:    install", r2.stdout)
            self.assertIn("tier:      lite", r2.stdout)
            self.assertIn("none (--no-desktop)", r2.stdout)
            self.assertIn(f"local archive ({tb})", r2.stdout)
            self.assertEqual(list(home.iterdir()), [])
            self.assertEqual(list(tmp_work.iterdir()), [])

            # 3. Uninstall preview
            r3 = subprocess.run(
                ["bash", str(ROOT / "install.sh"), "--dry-run", "--uninstall"],
                capture_output=True, text=True, env=env,
            )
            self.assertEqual(r3.returncode, 0, r3.stdout + r3.stderr)
            self.assertIn("action:    uninstall", r3.stdout)
            self.assertIn("source:    none", r3.stdout)
            self.assertEqual(list(home.iterdir()), [])
            self.assertEqual(list(tmp_work.iterdir()), [])

            # 4. Invalid arguments still fail under --dry-run
            for bad_args in (
                ["--dry-run", "--tier", "turbo"],
                ["--dry-run", "--zen-tarball", str(root / "missing.tar.xz")],
                ["--dry-run", "--prefix", "/"],
            ):
                bad = subprocess.run(
                    ["bash", str(ROOT / "install.sh"), *bad_args],
                    capture_output=True, text=True, env=env,
                )
                self.assertNotEqual(bad.returncode, 0, f"expected failure for {bad_args}")
                self.assertEqual(list(home.iterdir()), [])
                self.assertEqual(list(tmp_work.iterdir()), [])

    def test_install_macos_sh_dry_run_makes_no_fs_changes_or_network_calls(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            home = root / "home"
            tmp_work = root / "tmp_work"
            shims = root / "shims"
            home.mkdir()
            tmp_work.mkdir()
            shims.mkdir()
            self._make_shim(shims, "uname", "echo Darwin")
            self._make_shim(shims, "curl", "echo 'unexpected network call' >&2; exit 99")

            env = os.environ.copy()
            env["HOME"] = str(home)
            env["TMPDIR"] = str(tmp_work)
            env["PATH"] = f"{shims}:{env['PATH']}"

            # 1. Release install preview with non-existent parent dir
            r1 = subprocess.run(
                ["bash", str(ROOT / "install-macos.sh"), "--dry-run", "--tier", "max",
                 "--zen-version", "1.24.1b", "--prefix", str(home / "CustomApps")],
                capture_output=True, text=True, env=env,
            )
            self.assertEqual(r1.returncode, 0, r1.stdout + r1.stderr)
            self.assertIn("action:    install", r1.stdout)
            self.assertIn("tier:      max", r1.stdout)
            self.assertIn("Zen Browser Lite.app", r1.stdout)
            self.assertIn(str(home / ".local" / "bin" / "zen-lite"), r1.stdout)
            self.assertIn("release 1.24.1b (zen.macos-universal.dmg)", r1.stdout)
            self.assertEqual(list(home.iterdir()), [])
            self.assertEqual(list(tmp_work.iterdir()), [])

            # 2. Local dmg + uninstall preview
            dmg = root / "zen.dmg"
            dmg.write_bytes(b"dmg")
            r2 = subprocess.run(
                ["bash", str(ROOT / "install-macos.sh"), "--dry-run", "--zen-dmg", str(dmg)],
                capture_output=True, text=True, env=env,
            )
            self.assertEqual(r2.returncode, 0, r2.stdout + r2.stderr)
            self.assertIn(f"local archive ({dmg})", r2.stdout)

            r3 = subprocess.run(
                ["bash", str(ROOT / "install-macos.sh"), "--dry-run", "--uninstall"],
                capture_output=True, text=True, env=env,
            )
            self.assertEqual(r3.returncode, 0, r3.stdout + r3.stderr)
            self.assertIn("action:    uninstall", r3.stdout)
            self.assertIn("source:    none", r3.stdout)
            self.assertEqual(list(home.iterdir()), [])
            self.assertEqual(list(tmp_work.iterdir()), [])

            # 3. Invalid arguments still fail under --dry-run
            bad = subprocess.run(
                ["bash", str(ROOT / "install-macos.sh"), "--dry-run", "--tier", "turbo"],
                capture_output=True, text=True, env=env,
            )
            self.assertNotEqual(bad.returncode, 0)
            self.assertEqual(list(home.iterdir()), [])
            self.assertEqual(list(tmp_work.iterdir()), [])

    def test_install_macos_sh_status_offline(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            home = root / "home"
            tmp_work = root / "tmp_work"
            shims = root / "shims"
            home.mkdir()
            tmp_work.mkdir()
            shims.mkdir()
            self._make_shim(shims, "uname", "echo Darwin")
            self._make_shim(shims, "curl", "echo 'unexpected network call' >&2; exit 99")

            env = os.environ.copy()
            env["HOME"] = str(home)
            env["TMPDIR"] = str(tmp_work)
            env["PATH"] = f"{shims}:{env['PATH']}"

            # 1. Missing prefix / non-existent parent dir must fail without creating directories
            missing = home / "MissingParent" / "Apps"
            r_missing = subprocess.run(
                ["bash", str(ROOT / "install-macos.sh"), "--status", "--prefix", str(missing)],
                capture_output=True, text=True, env=env,
            )
            self.assertNotEqual(r_missing.returncode, 0)
            self.assertIn("not installed", r_missing.stderr)
            self.assertEqual(list(home.iterdir()), [])
            self.assertEqual(list(tmp_work.iterdir()), [])

            # 2. Foreign app without marker must fail
            foreign_app = home / "Applications" / "Zen Browser Lite.app"
            foreign_app.mkdir(parents=True)
            r_foreign = subprocess.run(
                ["bash", str(ROOT / "install-macos.sh"), "--status"],
                capture_output=True, text=True, env=env,
            )
            self.assertNotEqual(r_foreign.returncode, 0)
            self.assertIn(".zen-lite-install", r_foreign.stderr)

            # 3. Valid marker prints all fields and launcher state
            res = foreign_app / "Contents" / "Resources"
            res.mkdir(parents=True)
            (res / ".zen-lite-install").write_text(
                "zen-lite=0.2.0\ntier=max\nzen=1.25b-test\nrelease=1.25b\ninstalled=2026-11-30T12:00:00Z\n"
            )
            r_ok_no_launcher = subprocess.run(
                ["bash", str(ROOT / "install-macos.sh"), "--status"],
                capture_output=True, text=True, env=env,
            )
            self.assertEqual(r_ok_no_launcher.returncode, 0, r_ok_no_launcher.stdout + r_ok_no_launcher.stderr)
            self.assertIn("tier:      max", r_ok_no_launcher.stdout)
            self.assertIn("zen-lite:  0.2.0", r_ok_no_launcher.stdout)
            self.assertIn("zen:       1.25b-test", r_ok_no_launcher.stdout)
            self.assertIn("release:   1.25b", r_ok_no_launcher.stdout)
            self.assertIn("installed: 2026-11-30T12:00:00Z", r_ok_no_launcher.stdout)
            self.assertIn(f"{home / '.local' / 'bin' / 'zen-lite'} (missing)", r_ok_no_launcher.stdout)

            launcher = home / ".local" / "bin" / "zen-lite"
            launcher.parent.mkdir(parents=True)
            launcher.write_text("#!/bin/bash\n# zen-lite-launcher\n")
            launcher.chmod(0o755)
            r_ok_launcher = subprocess.run(
                ["bash", str(ROOT / "install-macos.sh"), "--status"],
                capture_output=True, text=True, env=env,
            )
            self.assertEqual(r_ok_launcher.returncode, 0, r_ok_launcher.stdout + r_ok_launcher.stderr)
            self.assertIn(f"{launcher} (present)", r_ok_launcher.stdout)


if __name__ == "__main__":
    unittest.main()
