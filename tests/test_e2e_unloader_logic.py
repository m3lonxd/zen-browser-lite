import unittest

from e2e_unloader import evaluate


class UnloaderEvaluationTests(unittest.TestCase):
    def setUp(self):
        self.report = {
            "tabs": [
                {"url": "http://127.0.0.1:12345/active.html", "loaded": True, "pinned": False},
                {"url": "http://127.0.0.1:12345/pinned.html", "loaded": True, "pinned": True},
                {"url": "http://127.0.0.1:12345/unsaved.html", "loaded": True, "pinned": False},
                {"url": "http://127.0.0.1:12345/idle-a.html", "loaded": False, "pinned": False},
                {"url": "http://127.0.0.1:12345/idle-b.html", "loaded": False, "pinned": False},
            ],
            "prefs": {
                "dom.ipc.processCount.webIsolated": 1,
                "dom.ipc.processPrelaunch.enabled": False,
                "browser.tabs.unloadOnLowMemory": True,
                "zenlite.unloader.after-seconds": 10,
                "fission.autostart": True,
            },
        }

    def test_expected_tab_states_and_tier_prefs_pass(self):
        self.assertEqual(evaluate(self.report, "lite"), [])
        self.report["prefs"]["fission.autostart"] = False
        self.assertEqual(evaluate(self.report, "max"), [])

    def test_reports_missing_and_unexpected_tab_states(self):
        active, pinned, unsaved, idle_a, _ = self.report["tabs"]
        active["loaded"] = False
        idle_a["loaded"] = True
        self.report["tabs"] = [active, pinned, unsaved, idle_a]
        self.assertCountEqual(evaluate(self.report, "lite"), [
            "active.html: loaded=False, expected True",
            "idle-a.html: loaded=True, expected False",
            "idle-b.html: tab missing",
        ])

    def test_reports_mismatched_and_missing_prefs(self):
        del self.report["prefs"]["browser.tabs.unloadOnLowMemory"]
        self.report["prefs"]["zenlite.unloader.after-seconds"] = 60
        self.assertCountEqual(evaluate(self.report, "max"), [
            "pref browser.tabs.unloadOnLowMemory=None, expected True",
            "pref zenlite.unloader.after-seconds=60, expected 10",
            "pref fission.autostart=True, expected False",
        ])


if __name__ == "__main__":
    unittest.main()
