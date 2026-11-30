import io
import json
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import render_assets


class RenderAssetsTests(unittest.TestCase):
    def setUp(self):
        self.sample = {
            "zen_version": "1.24b & dev",
            "date": "2026-11-30",
            "method": {"sites": ["https://example.com"], "rounds": 3},
            "summary": {
                "stock": {"loaded_mb": 1000.0, "idle_mb": 900.0, "loaded_processes": 12, "idle_processes": 10},
                "lite": {"loaded_mb": 800.0, "idle_mb": 360.0, "loaded_processes": 8, "idle_processes": 5},
                "max": {"loaded_mb": 700.0, "idle_mb": 300.0, "loaded_processes": 6, "idle_processes": 4},
            },
        }
    def test_saving_and_fmt_mb_helpers(self):
        self.assertEqual(render_assets.saving(1000.0, 400.0), 60)
        self.assertEqual(render_assets.saving(0.0, 100.0), 0)
        self.assertEqual(render_assets.fmt_mb(512.0), "512 MB")
        self.assertEqual(render_assets.fmt_mb(1536.0), "1.50 GB")

    def test_render_chart_and_banner_emit_valid_svg(self):
        chart_svg = render_assets.render_chart(self.sample)
        ET.fromstring(chart_svg)
        self.assertIn("1.24b &amp; dev", chart_svg)
        self.assertIn("-60%", chart_svg)

        banner_svg = render_assets.render_banner(self.sample)
        ET.fromstring(banner_svg)
        self.assertIn("-60% RAM when idle", banner_svg)

    def test_render_chart_omits_optional_max_variant(self):
        del self.sample["summary"]["max"]
        chart = render_assets.render_chart(self.sample)
        ET.fromstring(chart)
        self.assertIn("Zen (stock)", chart)
        self.assertIn("Lite tier", chart)
        self.assertNotIn("Max tier", chart)

    def test_main_writes_both_svg_assets(self):
        with tempfile.TemporaryDirectory() as tmp:
            results = Path(tmp) / "results.json"
            results.write_text(json.dumps(self.sample), encoding="utf-8")
            output = Path(tmp) / "new" / "assets"
            with redirect_stdout(io.StringIO()):
                self.assertEqual(render_assets.main(["render_assets.py", str(results), str(output)]), 0)
            for name in ("memory-chart.svg", "banner.svg"):
                with self.subTest(asset=name):
                    self.assertEqual(ET.parse(output / name).getroot().tag, "{http://www.w3.org/2000/svg}svg")

    def test_main_rejects_missing_required_variant(self):
        for variant in ("stock", "lite"):
            with self.subTest(variant=variant), tempfile.TemporaryDirectory() as tmp:
                sample = {**self.sample, "summary": dict(self.sample["summary"])}
                del sample["summary"][variant]
                results = Path(tmp) / "results.json"
                results.write_text(json.dumps(sample), encoding="utf-8")
                output = Path(tmp) / "assets"
                with redirect_stderr(io.StringIO()) as errors:
                    self.assertEqual(render_assets.main(["render_assets.py", str(results), str(output)]), 1)
                self.assertIn(f"results lack variants: {variant}", errors.getvalue())
                self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
