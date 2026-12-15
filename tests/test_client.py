"""One patch for current runs, archived profiles for historical traces."""

import json
import unittest
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import Mock, patch

from s19sim import CLIENT, PATCH, TFT_BUILD, Game
from s19sim.__main__ import main
from s19sim.baseline import audit_client, check_sources
from s19sim.calibration import CLIENT_STUDIES, calibrate
from s19sim.episodes import replay
from s19sim.forecast import forecast as opening_forecast
from s19sim.ordered import ClientEncounter, duel_client
from s19sim.probe import probe
from s19sim.reference import compare
from s19sim.rulecheck import _scene
from s19sim.rules import MATCH_ROUNDS


def cli(*args):
    with patch("sys.argv", ["s19sim", *args]), redirect_stdout(StringIO()) as output:
        main()
    return json.loads(output.getvalue())


def board(**fields):
    return {
        "id": "sample",
        "game": "synthetic",
        "split": "development",
        "round": "2-1",
        "left": [[7, 2, 21], [7, 1, 22], [19, 1, 1]],
        "right": [[9, 1, 0]],
        "patch": "19.1C",
        **fields,
    }


class ClientTests(unittest.TestCase):
    def test_release_file_pins_build_but_does_not_prove_hotfix(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            path = root / "TFT/Engine/Build/Build.version"
            path.parent.mkdir(parents=True)
            with self.assertRaises(FileNotFoundError):
                audit_client(root)
            for build in ("Shipping.rls-19.1.0.6110176", "", None):
                path.write_text(json.dumps({"BuildVersion": build}), encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "TFT build"):
                    audit_client(root)
            path.write_text(json.dumps({"BuildVersion": TFT_BUILD}), encoding="utf-8-sig")
            info = cli("audit-client", folder)
            self.assertEqual(info["installed_build"], "Shipping.rls-19.1.0.6110175")
            self.assertEqual((info["patch"], info["patch_basis"]), ("19.1C", "inferred"))

    def test_default_run_and_replay_reject_changed_target(self):
        self.assertIs(Game(profile=CLIENT).resolve, duel_client)
        with TemporaryDirectory() as folder:
            path = Path(folder) / "client.jsonl"
            out = cli("run", "--trace", str(path), "--compact", "--check")
            self.assertEqual(out["profile"], CLIENT)
            result = cli("replay", str(path))
            self.assertEqual(result["placements"], out["placements"])
            self.assertEqual(result["patch"], PATCH)
            header = json.loads(path.read_text(encoding="utf-8").splitlines()[0])
            self.assertEqual(header["patch"], PATCH)
            self.assertEqual(header["client_build"], TFT_BUILD)
            for field, value in (("patch", "19.1B"), ("client_build", "other")):
                with self.assertRaisesRegex(ValueError, "header"):
                    replay(StringIO(json.dumps({**header, field: value})))

    def test_all_default_experiments_use_one_discount(self):
        for engine in (ClientEncounter, *CLIENT_STUDIES.values()):
            with self.subTest(engine=engine):
                f = _scene(engine, ((7, 3), (19, 4), (42, 2)), ((7, 3), (7, 4), (19, 2)))
                self.assertEqual([u.cap for u in f.units], [37, 74, 28, 40, 40, 80])
        row = board(observed={"opening": [{"side": "left", "cell": 1, "mana_percent": [40, 41]}]})
        with TemporaryDirectory() as folder:
            path = Path(folder) / "board.json"
            path.write_text(json.dumps([row]), encoding="utf-8")
            p = cli("probe", str(path), "--lineups", "--seeds", "2")
            self.assertEqual(p["cases"][0]["opening_check"]["conflicts"], 0)
            c = cli("calibrate", str(path), "--seeds", "2")
            self.assertEqual(c["cases"][0]["signed_counts"], p["cases"][0]["signed_counts"])
            self.assertEqual({p["profile"], c["profile"]}, {CLIENT})
            for name in ("fixed", "distance"):
                study = cli("calibrate", str(path), "--seeds", "1", "--timing-study", name)
                self.assertEqual(study["study"], f"first-casts-19.1c-{name}")

    def test_measure_inherits_verified_patch_and_rejects_mixed_manifests(self):
        vision = Mock()
        vision.extract.return_value = [{"id": "recorded"}]
        with TemporaryDirectory() as folder, patch.dict("sys.modules", {"s19sim.vision": vision}):
            src = Path(folder) / "manifest.json"
            dst = Path(folder) / "measured.json"
            args = ["s19sim", "measure", str(src), "--out", str(dst)]
            with patch("sys.argv", args):
                manifest = {"patch": PATCH, "fights": [{"patch": "19.1B"}]}
                src.write_text(json.dumps(manifest), encoding="utf-8")
                with redirect_stderr(StringIO()), self.assertRaises(SystemExit):
                    main()
                vision.extract.assert_not_called()
                self.assertFalse(dst.exists())
                del manifest["fights"][0]["patch"]
                src.write_text(json.dumps(manifest), encoding="utf-8")
                with redirect_stdout(StringIO()):
                    main()
                self.assertEqual(json.loads(dst.read_text(encoding="utf-8"))[0]["patch"], PATCH)

    def test_no_partial_scoring_before_rejecting_mixed_boards(self):
        untagged = board()
        del untagged["patch"]
        for bad in (untagged, board(patch="19.1B"), board(patch="19.1"), board(patch=None)):
            for score in (probe, calibrate, opening_forecast):
                with (
                    self.subTest(score=score, tag=bad.get("patch")),
                    patch("s19sim.probe._predict") as predict,
                    patch("s19sim.calibration._forecast") as forecast,
                ):
                    with self.assertRaisesRegex(ValueError, r"board\[1\] requires patch"):
                        options = {} if score is opening_forecast else {"model": "client"}
                        score([board(), bad], 1, **options)
                    predict.assert_not_called()
                    forecast.assert_not_called()

    def test_nested_tags_and_reference_inheritance(self):
        check_sources({"patch": "19.1c", "fights": [{}]})
        with self.assertRaisesRegex(ValueError, "TFT build"):
            check_sources([board(client_build="different")])
        with self.assertRaisesRegex(ValueError, "patch"):
            check_sources({"patch": PATCH, "fights": [board(patch="19.1B")]})
        rows = [
            {"round": r.label, "second": 10 * i, "hp": 100} for i, r in enumerate(MATCH_ROUNDS[:5])
        ]
        lineup = {"time": 39, "left": [[7, 1, 21]], "right": [[9, 1, 2]]}
        rows[-1].update(lineup=lineup, fight={"time": 49, "survivors": 1})
        ref = {"patch": PATCH, "rounds": rows, "start": 0, "terminal_hp": 97}
        report = probe(ref, 1, model="client", sensitivity=True)
        self.assertTrue(report["cases"][0]["sensitivity"]["neighbors"])
        lineup["patch"] = "19.1B"
        with self.assertRaisesRegex(ValueError, "lineup requires patch"):
            probe(ref, 1, model="client")
        with self.assertRaisesRegex(ValueError, "lineup requires patch"):
            compare({"profile": CLIENT, "fullMatch": True}, ref)

    def test_audit_excludes_historical_video_windows(self):
        report = cli("audit-rules", "--check")
        self.assertEqual(report["patch"], PATCH)
        self.assertEqual(report["passed"], report["total"])
        self.assertIn("XKVncSFquRs", report["sources"]["panel"])
        hp = [c["actual"] for c in report["checks"] if c["basis"] == "observed_survivors"]
        self.assertEqual(hp, [100, 96])
        self.assertNotIn("DL-G1oYvEd8", str(report))


if __name__ == "__main__":
    unittest.main()
