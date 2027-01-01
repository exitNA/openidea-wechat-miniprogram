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
        self.assertIn("累计下载次数", before["downloads.zh-CN.svg"].decode())
        self.assertIn(b"Cumulative downloads", before["downloads.svg"])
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

    def test_equivalent_utc_timestamp_is_idempotent(self):
        self.update(response())
        path = self.directory / "downloads.csv"
        history = self.module.load_history(path)
        history[0]["as_of"] = "2027-01-02T04:00:00Z"
        path.write_text(self.module.history_csv(history))
        before = self.snapshot()
        self.assertFalse(self.update(response()))
        self.assertEqual(self.snapshot(), before)
        with self.assertRaises(ValueError):
            self.update(response(333))

    def test_exact_historical_and_latest_sources_are_idempotent(self):
        self.update(response())
        path = self.directory / "downloads.csv"
        history = self.module.load_history(path)
        history[0]["source"] = "https://github.com/l0ng-ai/openidea/releases/download/v0.1.63/plugins-index.json"
        path.write_text(self.module.history_csv(history))
        before = self.snapshot()
        self.assertFalse(self.update(response()))
        self.assertEqual(self.snapshot(), before)
        with self.assertRaises(ValueError):
            self.update(response(version="0.1.3"))

    def test_compatible_versions_share_one_count_and_latest_display_version(self):
        payload = json.dumps({"plugins": [
            {"id": "exitna.wechat-miniprogram", "version": "0.1.2", "downloads": 332},
            {"id": "exitna.wechat-miniprogram", "version": "0.1.10", "downloads": 332},
        ]}).encode()
        self.update(payload)
        history = self.module.load_history(self.directory / "downloads.csv")
        self.assertEqual([(p["version"], p["downloads"]) for p in history], [("0.1.10", 332)])

    def test_historical_exact_source_retains_date_only_source_without_fake_order(self):
        historical_url = "https://github.com/l0ng-ai/openidea/releases/download/v0.1.63/plugins-index.json"
        rows = [
            {"as_of": "2026-12-29", "observed_at": NOW.isoformat(), "downloads": 172,
             "version": "0.1.1", "source": self.module.CATALOG},
            {"as_of": "2026-12-29T14:32:52+00:00", "observed_at": NOW.isoformat(), "downloads": 175,
             "version": "0.1.1", "source": historical_url},
        ]
        path = self.directory / "downloads.csv"
        path.write_text(self.module.history_csv(rows))
        self.update(response())
        history = self.module.load_history(path)
        self.assertEqual([entry["downloads"] for entry in history], [172, 175, 332])
        root = ET.fromstring(self.snapshot()["downloads.svg"])
        labels = [e.text for e in root.findall(".//{http://www.w3.org/2000/svg}text")]
        self.assertNotIn("175", labels)
        self.assertNotIn("172", labels)
        points = root.findall(".//{http://www.w3.org/2000/svg}circle")
        self.assertEqual(len(points), 2)
        first_y, last_y = [float(p.get("cy")) for p in points]
        baseline = 286
        self.assertAlmostEqual((baseline - first_y) / (baseline - last_y), 175 / 332, places=3)

    def test_historical_source_rejects_nonofficial_paths_and_invalid_precision(self):
        valid = {
            "as_of": "2026-12-29T14:32:52+00:00", "observed_at": NOW.isoformat(),
            "downloads": 175, "version": "0.1.1",
            "source": "https://github.com/l0ng-ai/openidea/releases/download/v0.1.63/plugins-index.json",
        }
        path = self.directory / "downloads.csv"
        for changes in (
            {"source": valid["source"] + "?foo=bar"},
            {"source": valid["source"].replace("github.com", "example.com")},
            {"source": valid["source"].replace("/v0.1.63/", "/latest/")},
            {"source": valid["source"].replace("plugins-index.json", "other.json")},
            {"source": valid["source"].replace("https", "http")},
            {"as_of": "2026-12-29"},
            {"source": self.module.INDEX, "as_of": "2026-12-29"},
            {"source": self.module.CATALOG},
        ):
            with self.subTest(changes=changes):
                path.write_text(self.module.history_csv([{**valid, **changes}]))
                with self.assertRaises(ValueError):
                    self.module.load_history(path)

    def test_minimal_chart_highlights_current_value_without_a_card_or_point_labels(self):
        self.update(response(250))
        self.update(response(332), "Sat, 02 Jan 2027 05:00:00 GMT")
        for filename in ("downloads.svg", "downloads.zh-CN.svg"):
            root = ET.fromstring(self.snapshot()[filename])
            ns = {"svg": "http://www.w3.org/2000/svg"}
            self.assertFalse(root.findall(".//svg:rect", ns))
            self.assertEqual(root.get("height"), "340")
            labels = [e.text for e in root.findall(".//svg:text", ns)]
            self.assertEqual(labels.count("332"), 1)
            self.assertNotIn("250", labels)
            self.assertIn("0", labels)
            self.assertTrue("Cumulative downloads" in labels or "累计下载次数" in labels)
            value = root.find(".//svg:text[@class='value']", ns)
            markers = root.findall(".//svg:circle", ns)
            marker = markers[-1]
            self.assertGreater(float(value.get("x")), float(marker.get("cx")))
            self.assertLess(abs(float(value.get("y")) - float(marker.get("cy"))), 12)
            self.assertFalse(any("Official index" in t or "官方索引" in t for t in labels))
            self.assertTrue(any("01-02 05:00 UTC" in t for t in labels))
            self.assertEqual(len(markers), 2)
            curve = root.find(".//svg:path[@class='series']", ns)
            self.assertIn("C", curve.get("d"))
            self.assertTrue(curve.get("d").endswith(marker.get("cx") + "," + marker.get("cy")))

    def test_pchip_preserves_each_segment_and_never_overshoots(self):
        for points in (
            [(0, 0)], [(0, 0), (1, 10)], [(0, 0), (1, 0), (100, 20)],
            [(0, 0), (100, 10), (101, 10.1)], [(0, 10), (1, 0), (20, 30)],
            [(0, 0), (1, 30), (10000, 31)], [(0, 10), (1, 10), (2, 10)],
        ):
            with self.subTest(points=points):
                segments = self.module.pchip_controls(points)
                self.assertEqual(len(segments), len(points) - 1)
                for p, (c1, c2, q), target in zip(points, segments, points[1:]):
                    self.assertEqual(q, target)
                    old = p[1]
                    for i in range(1, 1001):
                        t = i / 1000
                        u = 1 - t
                        y = u**3*p[1] + 3*u*u*t*c1[1] + 3*u*t*t*c2[1] + t**3*q[1]
                        self.assertGreaterEqual(y, min(p[1], q[1]) - 1e-9)
                        self.assertLessEqual(y, max(p[1], q[1]) + 1e-9)
                        self.assertGreaterEqual((y-old)*(q[1]-p[1]), -1e-9)
                        old = y
        with self.assertRaises(ValueError):
            self.module.pchip_controls([(0, 1), (0, 2)])

    def test_long_span_and_extreme_counts_bound_ticks_and_label(self):
        history = [
            {"as_of": "2020-01-01T00:00:00+00:00", "downloads": 0},
            {"as_of": "2027-01-01T00:00:00+00:00", "downloads": 10**12},
        ]
        ns = {"svg": "http://www.w3.org/2000/svg"}
        root = ET.fromstring(self.module.chart(history))
        self.assertLessEqual(len(root.findall(".//svg:text[@class='tick date']", ns)), 6)
        self.assertLessEqual(len(root.findall(".//svg:line", ns)), 5)
        self.assertEqual(root.find(".//svg:text[@class='value']", ns).text, "1,000,000,000,000")
        self.assertEqual(len(root.findall(".//svg:circle", ns)), 2)

    def test_corrupted_history_fails_closed(self):
        (self.directory / "downloads.csv").write_text("not valid history\n")
        before = self.snapshot()
        with self.assertRaises(ValueError):
            self.update(response())
        self.assertEqual(self.snapshot(), before)


if __name__ == "__main__":
    unittest.main()
