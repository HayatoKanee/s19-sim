import gzip
import json
import tempfile
import unittest
from copy import deepcopy
from importlib.util import find_spec
from pathlib import Path
from unittest.mock import patch

from s19sim.calibration import calibrate
from s19sim.probe import probe
from s19sim.tracking import OVERLAY, Bar
from s19sim.validation.freeze import freeze, prepare, verify
from s19sim.validation.inventory import draft
from s19sim.validation.measurement import endpoints, signal
from s19sim.validation.review import approve
from s19sim.validation.review import draft as draft_review
from s19sim.validation.scoring import aggregate, meters, paired, score
from s19sim.validation.sources import digest, fetch, metadata, read, register, save, sha

GAME = "abcde123456"
DONOR = "dev-1234567"


def meta():
    return {
        "id": GAME,
        "channel": "Synthetic",
        "channel_id": "test",
        "live_status": "not_live",
        "upload_date": "20261210",
        "duration": 30,
        "title": "Recorded 19.1C game",
        "description": "",
    }


def fixture():
    source = {
        "game": GAME,
        "split": "holdout",
        "fps": 60,
        "frames": 1800,
        "sha256": "a",
        "patch": "19.1C",
        "url": "test",
        "channel": "test",
        "pbe_hashtag": False,
    }
    registry = {"development": [DONOR], "reference": {"sha256": "b"}, "recordings": [source]}
    candidate = {
        "round": "2-1",
        "frame": 180,
        "setup_steps": 4,
        "opening": [
            {"side": "left", "cells": [2], "stars": 1},
            {"side": "right", "cells": [1, 7], "stars": 2},
        ],
    }
    scans = {"registry_sha256": digest(registry), "games": {GAME: {"candidates": [candidate]}}}
    plan = draft(registry, scans, ["2-1"])
    plan["openings"][0].update(left=[[9, 1, 2]], right=[[0, 2, 1]])
    return registry, scans, plan


class SourceTest(unittest.TestCase):
    def test_explicit_version_and_description_only_evidence(self):
        tagged = metadata({**meta(), "title": "Recorded", "description": "Patch 19.1c\n#pbe"}, GAME)
        self.assertEqual(tagged["tag_source"], "description")
        self.assertTrue(tagged["pbe_hashtag"])
        self.assertNotIn("description", tagged)
        self.assertEqual(metadata(meta(), GAME)["tag_source"], "title")

    def test_reject_ambiguous_version_or_future_source(self):
        for title in (
            "19.1b",
            "19.1",
            "19.1c PBE",
            "19.1b to 19.1c",
            "119.1C",
            "19.1Combo",
            "2026-12-11",
        ):
            with self.subTest(title=title), self.assertRaises(ValueError):
                metadata({**meta(), "title": title}, GAME)
        with self.assertRaises(ValueError):
            metadata({**meta(), "live_status": "is_live"}, GAME)
        with self.assertRaises(ValueError):
            metadata(meta(), DONOR)

    def test_fetch_rejects_invalid_metadata_before_media_request(self):
        with (
            tempfile.TemporaryDirectory() as folder,
            patch("s19sim.validation.sources.subprocess.run") as run,
        ):
            run.return_value.stdout = json.dumps(
                {**meta(), "title": "Patch 19.1B", "unneeded": "transient"}
            )
            [row] = fetch([GAME], folder)
            self.assertIn("error", row)
            self.assertEqual(run.call_count, 1)
            self.assertNotIn("unneeded", read(Path(folder) / f"{GAME}.json"))

    def test_register_rejects_same_bytes_different_id_and_short_video(self):
        with (
            tempfile.TemporaryDirectory() as root,
            patch("s19sim.validation.sources._inspect") as inspect,
        ):
            p = Path(root)
            save(p / "m.json", meta())
            cfg = {
                "reference": {"id": DONOR, "path": "ref"},
                "sources": [{"id": GAME, "path": "match", "metadata": "m.json"}],
            }
            for new in ({"sha256": "a", "seconds": 30}, {"sha256": "b", "seconds": 24}):
                inspect.side_effect = [{"sha256": "a"}, new]
                with self.assertRaises(ValueError):
                    register(cfg, p)

    def test_preserve_unresolved_identity_and_fail_closed(self):
        reg, scan, _ = fixture()
        plan = draft(reg, scan, ["2-1", "2-2"])
        self.assertEqual(plan["openings"][0]["right"], [[None, 2, None]])
        self.assertEqual(plan["excluded"][0]["round"], "2-2")
        with self.assertRaises(ValueError):
            prepare(reg, scan, plan)

    def test_no_labels_late_events_or_unaccounted_games(self):
        reg, scan, plan = fixture()
        for extra in (
            {"observed": {}},
            {"outcomes": 1},
            {"winner": "left"},
            {"split": "development"},
            {"gear": [{"side": "left", "cell": 2, "item": "belt", "second": 1}]},
            {"frame": 181},
        ):
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                prepare(reg, scan, {**plan, "openings": [{**plan["openings"][0], **extra}]})
        for bad in ({"rounds": ["2-1", "2-2"]}, {"openings": plan["openings"] * 2}):
            with self.assertRaises(ValueError):
                prepare(reg, scan, {**plan, **bad})
        reg["development"].append(GAME)
        scan["registry_sha256"] = digest(reg)
        with self.assertRaises(ValueError):
            prepare(reg, scan, plan)


class WindowTest(unittest.TestCase):
    def test_signal_never_starts_before_loss_and_rejects_temporary_gap(self):
        rows = [[t * 100, 3, 2] for t in range(115)]
        for i in [31, 32, *range(40, 50), *range(77, 115)]:
            rows[i][2] = 0
        self.assertEqual(signal(rows)["ms"], 7700)
        self.assertIsNone(signal(rows[:77]))
        self.assertIsNone(signal([[k, 0, 0] for k in range(100)]))

    def test_endpoints_require_stability_and_exclude_overlay(self):
        a = Bar(90, 600, 410, 1, 63, 0)
        b = Bar(90, 820, 401, 2, 30, 0, OVERLAY)
        candidate = {"ms": 0, "side": "left"}
        result = endpoints([[b, a]] * 15, candidate)
        self.assertEqual([r["hp_percent"] for r in result], [100, None])
        self.assertEqual(endpoints([[a]] * 6 + [[a._replace(x=650)]] * 5, candidate), [])
        self.assertFalse(endpoints([[a]] * 15, None))

    @unittest.skipUnless(find_spec("cv2") and find_spec("numpy"), "optional scanner")
    def test_sample_times_stay_locked_to_opening_for_fractional_rates(self):
        from s19sim.validation.capture import PRE, bars

        class Cap:
            def set(self, p, n):
                self.frame = n - 1
                return True

            def grab(self):
                self.frame += 1
                return True

            def retrieve(self):
                return True, self.frame

            def scan(self, img):
                return img

        for rate in (60, 30, 30000 / 1001, 60000 / 1001):
            c = Cap()
            times = bars(c, rate, c, 305, 445)
            self.assertEqual(times, [305 + round(k * rate / 10) for k in range(-PRE, 446)])

    @unittest.skipUnless(find_spec("cv2") and find_spec("numpy"), "optional scanner")
    def test_clock_gate_requires_stage_and_slow_combat_bar(self):
        from s19sim.validation.capture import resets

        values = [125, 105, 85, 65, 45, 25, 5, 0, 430, 426, 423, 420, 417, 414]
        trace = [(i * 12, x, "2-1", 0.95, 0.1) for i, x in enumerate(values)]
        [x] = resets(trace, 60)
        self.assertGreaterEqual(x["setup_steps"], 2)
        trace[8] = (96, 430, "2-1", 0.8, 0.1)
        self.assertFalse(list(resets(trace, 60)))


class BlindTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.folder = self.root / "frozen"
        reg, scan, plan = fixture()
        for row, path in zip([reg["reference"], reg["recordings"][0]], ["a", "b"], strict=True):
            local = self.root / path
            local.write_text(path, encoding="utf-8")
            row.update(path=str(local), sha256=sha(local))
        scan["registry_sha256"] = digest(reg)
        self.args = reg, scan, plan
        self.seal = freeze(*self.args, self.folder, 5, 3)
        self.opening = verify(self.folder, self.seal)["openings"][0]
        self.measured = self.root / "measured.json"
        self.timeline = [
            {"side": "left", "cell": 2, "ms": t, "hp": 75, "mana": 50, "confidence": 94}
            for t in (0, 100, 200, 300)
        ]
        save(
            self.measured,
            {
                "seal": self.seal,
                "windows": [
                    {
                        "game": GAME,
                        "frame": 180,
                        "review": {"ms": 5000, "side": "right"},
                        "endpoints": [{"hp_percent": 72}],
                    }
                ],
                "cases": [
                    {
                        "id": self.opening["id"],
                        "frame": 180,
                        "timeline": self.timeline,
                        "tracking": {"matched": 2},
                    }
                ],
            },
        )
        self.review = draft_review(self.measured)
        self.review["cases"][0].update(
            evidence="Checked visible result", accept_endpoint=True, signed=-3, cells_by_x=[1]
        )

    def test_no_destructive_repeat_tampering_or_new_protocol(self):
        with self.assertRaises(FileExistsError):
            freeze(*self.args, self.folder, 5, 3)
        with self.assertRaises(ValueError):
            verify(self.folder, "wrong")
        item = next(self.folder.glob("*.gz"))
        original = item.read_bytes()
        item.write_bytes(original + b" ")
        with self.assertRaises(ValueError):
            verify(self.folder, self.seal)
        item.write_bytes(original)
        with (self.folder / "protocol.json").open("a") as f:
            f.write(" ")
        with self.assertRaises(ValueError):
            verify(self.folder, self.seal)

    def test_trace_matches_live_probe_and_calibration(self):
        for study in ("nearby", "cadence"):
            with gzip.open(self.folder / f"{self.opening['id']}-{study}.json.gz", "rt") as f:
                raw = json.load(f)
            o = {**self.opening, "observed": {"timeline": self.timeline}}
            original = probe(
                [o], 5, model="client", combat_study=study, opening_only=True, outcomes=True
            )
            self.assertEqual(
                raw["summary"]["signed_counts"],
                json.loads(json.dumps(original["cases"][0]["signed_counts"])),
            )
            reference = calibrate([o], 3, model="client", combat_study=study, details=True)
            actual = meters(o, raw["trace"], self.timeline)
            self.assertEqual(actual["series"], reference["cases"][0]["series"])

    def test_season_pair_uses_same_board_and_separated_scores(self):
        pair = self.root / "season-pair"
        seal = freeze(*self.args, pair, 5, 3, comparison="season")
        spec = verify(pair, seal)
        self.assertEqual(spec["studies"], ["client", "season"])
        opening = spec["openings"][0]
        for model in spec["studies"]:
            with gzip.open(pair / f"{opening['id']}-{model}.json.gz", "rt") as f:
                raw = json.load(f)
            actual = probe([opening], 5, model=model, opening_only=True, outcomes=True)
            self.assertEqual(
                raw["summary"]["signed_counts"],
                {str(k): v for k, v in actual["cases"][0]["signed_counts"].items()},
            )
            self.assertEqual(len(raw["trace"]), 3)
        measured = self.root / "season-observed.json"
        save(measured, {**read(self.measured), "seal": seal})
        review = draft_review(measured)
        review["cases"][0].update(
            evidence="Recorded", accept_endpoint=True, signed=-3, cells_by_x=[1]
        )
        labels = self.root / "season-labels.json"
        save(labels, approve(measured, review))
        with patch("s19sim.validation.freeze._predict", side_effect=AssertionError("new forecast")):
            result = score(pair, seal, measured, labels, self.root / "paired-report")
        self.assertEqual(set(result["cases"][0]["models"]), {"client", "season"})
        self.assertEqual(result["by_stage"]["2"]["hp"]["n_cases"], 1)
        self.assertNotIn("nearby", result["scores"]["signed_hit"])
        with self.assertRaises(ValueError):
            score(self.folder, self.seal, measured, labels, self.root / "wrong-pair")

    def test_lobby_facts_require_season_pair_and_never_accept_labels(self):
        from s19sim.season_rules import COLLABS

        row = self.args[2]["openings"][0]
        row.update(collab=list(COLLABS[0]), left_band=[1, 4])
        self.assertEqual(prepare(*self.args, comparison="season")[0]["left_band"], [1, 4])
        with self.assertRaises(ValueError):
            prepare(*self.args)
        for change in ({"observed": {"winner": "left"}}, {"left_band": [1, 1]}, {"collab": [0, 1]}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                prepare(
                    *self.args[:2],
                    {**self.args[2], "openings": [{**row, **change}]},
                    comparison="season",
                )

    def test_score_never_repredicts_or_mutates_the_seal(self):
        labels = approve(self.measured, self.review)
        self.assertEqual(labels["cases"][0]["observed"]["vitals"][0]["percent"], [69, 75])
        file = self.root / "labels.json"
        save(file, labels)
        with patch("s19sim.validation.freeze._predict", side_effect=AssertionError("recomputed")):
            result = score(self.folder, self.seal, self.measured, file, self.root / "reports")
        self.assertEqual(sha(self.folder / "seal.json"), self.seal)
        self.assertEqual(result["scores"]["games"], 1)
        self.assertEqual(result["cases"][0]["paired"]["hp"]["all"]["count"], 4)
        with self.measured.open("a") as f:
            f.write(" ")
        with self.assertRaises(ValueError):
            score(self.folder, self.seal, self.measured, file, self.root / "reports2")

    def test_confirmation_needs_consistent_side_and_unchanged_measurement(self):
        for extra in (
            {"bars": []},
            {"signed": 3},
            {"evidence": ""},
            {"accept_endpoint": False},
            {"candidate": {}},
        ):
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                a = deepcopy(self.review)
                a["cases"][0].update(extra)
                approve(self.measured, a)

    def test_common_timestamps_only_and_game_weighting(self):
        def entry(t, n, err):
            return {
                "meter": "hp",
                "side": "left",
                "cell": 2,
                "ms": t,
                "available_seeds": n,
                "observed": 0,
                "predicted_median": err,
            }

        p = paired(
            {
                "cadence": {"series": [entry(100, 8, 12), entry(200, 10, 40)]},
                "nearby": {"series": [entry(100, 9, 4), entry(200, 7, 11)]},
            },
            10,
        )
        self.assertEqual(p["hp"]["all"], {"count": 1, "cadence": 12, "nearby": 4})

        def case(game, yes):
            return {
                "game": game,
                "paired": p,
                "models": {k: {"winner_hit": yes} for k in ("nearby", "cadence")},
            }

        s = aggregate([case("x", True)] * 3 + [case("y", False)])
        self.assertEqual(s["winner_hit"]["cadence"], 0.5)
        self.assertIsNone(s["mana"]["cadence"])


class FullCaptureTest(unittest.TestCase):
    def test_round_and_clock_check_override_slope_and_protect_freeze(self):
        reg, scans, plan = fixture()
        candidate = scans["games"][GAME]["candidates"][0]
        candidate["combat_clock"] = False
        self.assertFalse(draft(reg, scans, ["2-1"])["openings"])
        with self.assertRaisesRegex(ValueError, "Unconfirmed start"):
            prepare(reg, scans, plan)
        candidate.update(setup_steps=0, combat_clock=True)
        self.assertEqual(len(prepare(reg, scans, plan)), 1)
        scans["games"][GAME]["candidates"].append(dict(candidate, frame=350))
        self.assertEqual(
            draft(reg, scans, ["2-1"])["excluded"][0]["reason"], "Ambiguous clock resets"
        )

    def test_incomplete_window_is_recomputed_and_valid_stream_reused(self):
        from unittest.mock import Mock

        from s19sim.validation.measurement import _cached_bars

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "x.json.gz"
            frames = [[Bar(78, 80, 120, 1, 60, 30)], []]
            read_frames = Mock(return_value=frames)

            def get(frame=30):
                return _cached_bars(path, {"frame": frame}, 2, read_frames)

            self.assertEqual(get(), frames)
            self.assertEqual(get()[0][0].stars, 1)
            self.assertEqual(read_frames.call_count, 1)
            path.write_bytes(path.read_bytes()[:-6])
            self.assertEqual(get(), frames)
            self.assertEqual(read_frames.call_count, 2)
            self.assertEqual(get(50), frames)
            self.assertEqual(read_frames.call_count, 3)
            path.write_bytes(b"bad gzip")
            path.with_suffix(".sha256").write_text(sha(path), encoding="ascii")
            self.assertEqual(get(), frames)
            self.assertEqual(read_frames.call_count, 4)

    @patch("s19sim.validation.inventory.verify_files")
    def test_inventory_resume_refuses_mixed_sources_and_damaged_completed_index(self, _verify):
        from s19sim.validation.inventory import inventory

        reg, scans, _ = fixture()
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "out"

            def run(job):
                filename = f"{GAME}-180.json.gz"
                raw = dest / filename
                raw.write_bytes(b"archive")
                return [
                    {
                        "game": GAME,
                        "round": "2-1",
                        "frame": 180,
                        "file": filename,
                        "sha256": sha(raw),
                        "review": None,
                        "samples": 451,
                        "bar_readings": 25,
                        "endpoints": [],
                    }
                ], []

            with (
                patch("s19sim.validation.measurement._job", side_effect=OSError("stopped")),
                self.assertRaisesRegex(OSError, "stopped"),
            ):
                inventory(reg, scans, dest)
            self.assertTrue((dest / "run.json").is_file())
            with self.assertRaisesRegex(ValueError, "fresh directory"):
                inventory(reg, {**scans, "changed": True}, dest)
            with patch("s19sim.validation.measurement._job", side_effect=run) as call:
                digest1 = inventory(reg, scans, dest)
                self.assertEqual(digest1, inventory(reg, scans, dest))
                self.assertEqual(call.call_count, 1)
            from s19sim.validation.inventory import export_windows

            out = dest / "queue.csv"
            export_windows(reg, scans, dest, out)
            self.assertIn(
                "test&t=2s,1,1,1,451,25,,,,0,unreviewed", out.read_text(encoding="utf-8-sig")
            )
            (dest / f"{GAME}-180.json.gz").write_bytes(b"damaged")
            with self.assertRaisesRegex(ValueError, "Inventory file changed"):
                inventory(reg, scans, dest)

    def test_exported_bars_omit_preroll_keep_empty_intervals_and_preserve_pixels(self):
        import csv

        from s19sim.validation.inventory import _export_bars

        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            data = {
                "columns": list(Bar._fields),
                "frame": 100,
                "hz": 10,
                "zero_index": 1,
                "fps": 29.97,
                "frames": [[Bar(10, 1, 1, 1, 63, 0)], [], [Bar(80, 2, 3, -1, 39, 11)]],
            }
            (p / "raw.gz").write_bytes(gzip.compress(json.dumps(data).encode()))
            window = {
                "file": "raw.gz",
                "samples": 2,
                "bar_readings": 1,
                "game": GAME,
                "round": "2-1",
                "frame": 100,
            }
            _export_bars(p, [window], p / "rows.csv.gz")
            with gzip.open(p / "rows.csv.gz", "rt", encoding="utf-8") as f:
                [row] = list(csv.DictReader(f))
            self.assertEqual((row["sample_frame"], row["elapsed_ms"]), ("103", "100"))
            self.assertEqual((row["stars"], row["hp"], row["mana"]), ("-1", "39", "11"))
