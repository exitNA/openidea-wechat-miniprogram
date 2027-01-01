import importlib.util
import json
import tempfile
import unittest
from datetime import datetime, timezone
from pathlib import Path
from unittest.mock import patch
from xml.etree import ElementTree as ET

SCRIPT = Path(__file__).resolve().parents[1] / "scripts/marketplace_downloads.py"
NOW = datetime(2027, 1, 2, 6, 10, tzinfo=timezone.utc)
HEADER = "Sat, 02 Jan 2027 04:00:00 GMT"


def response(downloads=332, version="0.1.2", plugin_id="exitna.wechat-miniprogram"):
    return json.dumps({"plugins": [{"id": plugin_id, "version": version, "downloads": downloads}]}).encode()


class MarketplaceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(dir=SCRIPT.parents[1])
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name)
        self.assertTrue(SCRIPT.is_file(), "marketplace downloads updater has not been implemented")
        spec = importlib.util.spec_from_file_location("marketplace_downloads", SCRIPT)
        self.module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.module)

    def update(self, payload, header=HEADER):
        with patch.object(self.module, "fetch_index", return_value=(payload, header)):
            return self.module.update(self.directory, NOW)

    def snapshot(self):
        return {p.name: p.read_bytes() for p in self.directory.iterdir()}

    def test_first_point_and_repeat_are_idempotent(self):
        self.update(response())
        before = self.snapshot()
        self.update(response())
        self.assertEqual(self.snapshot(), before)
        self.assertIn(b"332", before["downloads.csv"])
        self.assertIn(b"2027-01-02T04:00:00+00:00", before["downloads.csv"])
        root = ET.fromstring(before["downloads.svg"])
        self.assertEqual(root.tag, "{http://www.w3.org/2000/svg}svg")
        self.assertIn("插件市场累计下载次数", before["downloads.zh-CN.svg"].decode())
        self.assertIn(b"Cumulative marketplace downloads", before["downloads.svg"])
        self.assertIn(b"Updated 2027-01-02 04:00:00 UTC", before["downloads.svg"])
        ET.fromstring(before["downloads.zh-CN.svg"])

    def test_real_reduction_and_same_day_new_snapshot_are_retained(self):
        self.update(response())
        self.update(response(330), "Sat, 02 Jan 2027 05:00:00 GMT")
        history = self.module.load_history(self.directory / "downloads.csv")
        self.assertEqual([row["downloads"] for row in history], [332, 330])
        self.assertIn(b"330", self.snapshot()["downloads.svg"])
        self.assertIn(b"Source-reported decrease", self.snapshot()["downloads.svg"])
        self.assertIn("来源数据下调", self.snapshot()["downloads.zh-CN.svg"].decode())
        root = ET.fromstring(self.snapshot()["downloads.svg"])
        self.assertEqual([c.get("class") for c in root.findall(".//{http://www.w3.org/2000/svg}circle")], ["dot", "correction"])

    def test_invalid_response_does_not_modify_last_valid_chart_or_history(self):
        self.update(response())
        before = self.snapshot()
        for bad, header in [
            (b"bad json", HEADER),
            (response(plugin_id="other"), HEADER),
            (response(None), HEADER),
            (response(True), HEADER),
            (response(-1), HEADER),
            (response("300"), HEADER),
            (response(3.2), HEADER),
            (response(version="<script>"), HEADER),
            (response(), "invalid-date"),
            (response(), "Sat, 02 Jan 2027 04:00:00"),
            (response(), "Sun, 03 Jan 2027 06:00:00 GMT"),
            (b'{"plugins":[{"id":"exitna.wechat-miniprogram","version":"0.1.2","downloads":3},{"id":"exitna.wechat-miniprogram","version":"0.1.2","downloads":4}]}', HEADER),
        ]:
            with self.subTest(bad=bad):
                with self.assertRaises(ValueError):
                    self.update(bad, header)
                self.assertEqual(self.snapshot(), before)
        with patch.object(self.module, "fetch_index", side_effect=OSError("network error")):
            with self.assertRaises(OSError):
                self.module.update(self.directory, NOW)
        self.assertEqual(self.snapshot(), before)

    def test_stale_or_conflicting_snapshot_is_not_rewritten(self):
        self.update(response())
        before = self.snapshot()
        self.update(response(300), "Fri, 01 Jan 2027 04:00:00 GMT")
        self.assertEqual(self.snapshot(), before)
        with self.assertRaises(ValueError):
            self.update(response(333))
        self.assertEqual(self.snapshot(), before)

    def test_compatible_versions_share_one_count_and_latest_display_version(self):
        payload = json.dumps({"plugins": [
            {"id": "exitna.wechat-miniprogram", "version": "0.1.2", "downloads": 332},
            {"id": "exitna.wechat-miniprogram", "version": "0.1.10", "downloads": 332},
        ]}).encode()
        self.update(payload)
        history = self.module.load_history(self.directory / "downloads.csv")
        self.assertEqual([(p["version"], p["downloads"]) for p in history], [("0.1.10", 332)])

    def test_corrupted_history_fails_closed(self):
        (self.directory / "downloads.csv").write_text("not valid history\n")
        before = self.snapshot()
        with self.assertRaises(ValueError):
            self.update(response())
        self.assertEqual(self.snapshot(), before)


if __name__ == "__main__":
    unittest.main()
