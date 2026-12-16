import json
import unittest
from base64 import b64decode
from pathlib import Path
from tempfile import TemporaryDirectory

from s19sim.episodes import play
from s19sim.groups import GROUPS
from s19sim.policies import baseline
from s19sim.report import TRAIT_IDS, build_report, export_view, render


class ReportTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temp = TemporaryDirectory()
        cls.addClassCleanup(temp.cleanup)
        cls.source = Path(temp.name) / "episode.jsonl"
        with cls.source.open("w", encoding="utf-8") as trace:
            cls.result = play(19, [baseline] * 8, trace=trace)

    def test_retains_every_seat_and_decision(self):
        payload = build_report(self.source, start="5-6")
        rounds = payload["rounds"]
        self.assertEqual(len(rounds), self.result.rounds)
        self.assertEqual(sum(len(p) for r in rounds for p in r["steps"]), self.result.decisions)
        self.assertEqual(len(TRAIT_IDS), len(GROUPS))
        self.assertEqual(len(set(TRAIT_IDS)), len(GROUPS))
        current = rounds[payload["start"]]
        self.assertEqual(current["label"], "5-6")
        self.assertEqual(len(current["steps"]), 8)
        self.assertEqual(len(current["fights"]), 4)
        first, after = current["steps"][0][:2]
        self.assertEqual((first["gold"], after["gold"]), (39, 36))
        self.assertEqual(first["shop"][3], 42)
        self.assertIsNone(after["shop"][3])
        self.assertIn([42, 2], after["bench"])
        self.assertEqual(payload["languages"], {})

    def test_template_escapes_untrusted_text(self):
        payload = {"name": "</script><script>alert(1)</script>"}
        html = render(payload)
        self.assertNotIn(payload["name"], html)
        self.assertNotIn("__REPORT_DATA__", html)
        data = html.split('id="data">', 1)[1].split("</script>", 1)[0]
        self.assertEqual(json.loads(data), payload)

    def test_portraits_are_self_contained_and_opt_in(self):
        out = self.source.with_name("portraits.html")
        pack = out.parent / "private-portraits"
        pack.mkdir()
        with self.assertRaisesRegex(ValueError, "No matching portraits"):
            export_view(self.source, out, portrait_dir=pack)
        self.assertFalse(out.exists())
        pixel = (
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk"
            "+A8AAQUBAScY42YAAAAASUVORK5CYII="
        )
        (pack / "1.png").write_bytes(b64decode(pixel))
        export_view(self.source, out, portrait_dir=pack)
        html = out.read_text(encoding="utf-8")
        self.assertNotIn(pack.name, html)
        data = json.loads(html.split('id="data">', 1)[1].split("</script>", 1)[0])
        self.assertEqual(data.pop("portraits"), {"icon": {"1": "data:image/png;base64," + pixel}})
        self.assertEqual(data, json.loads(json.dumps(build_report(self.source))))

    def test_requires_verified_episode(self):
        path = self.source.with_name("truncated.jsonl")
        path.write_text(self.source.read_text()[:-50], encoding="utf-8")
        out = path.with_suffix(".html")
        with self.assertRaises(ValueError):
            export_view(path, out)
        self.assertFalse(out.exists())

    def test_invalid_round_and_existing_output(self):
        with self.assertRaisesRegex(ValueError, "round"):
            build_report(self.source, start="1-2")
        out = self.source.with_suffix(".html")
        export_view(self.source, out)
        with self.assertRaises(FileExistsError):
            export_view(self.source, out)
