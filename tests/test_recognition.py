import unittest
from copy import deepcopy
from importlib.util import find_spec
from pathlib import Path
from tempfile import TemporaryDirectory

from s19sim.baseline import PATCH
from s19sim.validation.identity import DIM, Gallery, centre, save_gallery, select_cell
from s19sim.validation.opening_check import assemble, check, compare
from s19sim.validation.recognition import first_clock
from s19sim.validation.sources import digest, save, sha
from s19sim.validation.symbols import ItemReader

KEYS = ["one", "two"]
CHAMPIONS = {k: {"name": k} for k in KEYS}
SWORD = "DA_SpearOfShojin"
ITEMS = {k: {"name": k} for k in (SWORD, "DA_TitansResolve", "DA_GuinsoosRageblade")}


class OpeningTests(unittest.TestCase):
    def setUp(self):
        self.registry = {
            "recordings": [
                {
                    "game": "x",
                    "frames": 200,
                    "split": "holdout",
                    "fps": 60,
                    "patch": PATCH,
                    "sha256": "c" * 64,
                }
            ],
            "reference": {"sha256": "b" * 64},
            "patch": PATCH,
            "development": ["dev"],
        }
        self.scans = {
            "registry_sha256": digest(self.registry),
            "games": {
                "x": {
                    "candidates": [
                        {"round": "2-1", "frame": 120, "combat_clock": True},
                        {"round": "2-1", "frame": 100, "combat_clock": False},
                    ]
                }
            },
        }
        self.review = {
            "game": "x",
            "frame": 120,
            "round": "2-1",
            "left": [[0, 2, 0]],
            "right": [[1, 1, 0]],
            "items": [{"side": "right", "cell": 0, "slot": 0, "id": SWORD}],
            "evidence": {"left": "portraits", "right": "visual estimate", "items": "HUD"},
        }
        self.pred = {
            "game": "x",
            "frame": 120,
            "round": "2-1",
            "clock": "automatic",
            "count_flags": [],
            "units": [
                {
                    "side": "left",
                    "cell": 0,
                    "stars": 2,
                    "key": 0,
                    "slots": 0,
                    "items": [],
                    "candidates": [{"key": 0}],
                },
                {
                    "side": "right",
                    "cell": 0,
                    "stars": 1,
                    "key": 1,
                    "slots": 1,
                    "items": [{"id": SWORD, "candidates": [[SWORD, 0.9]]}],
                    "candidates": [{"key": 1}],
                },
            ],
        }

    def score(self):
        return compare(self.review, self.pred, KEYS, CHAMPIONS, ITEMS)

    def package(self):
        forecast = {
            "status": "unreviewed",
            "patch": PATCH,
            "registry": self.registry,
            "scans_sha256": digest(self.scans),
            "boards": [self.pred],
        }
        return assemble(forecast, {"boards": [self.review]}, self.scans, KEYS, CHAMPIONS, ITEMS)

    def test_export_matches_both_sides_at_the_same_cell(self):
        result = self.package()
        self.assertEqual(result["assessment"]["exact"], 1)
        board = result["openings"]["boards"][0]
        self.assertEqual([u["id"] for u in board["units"]], KEYS)
        self.assertEqual(board["units"][1]["items"][0]["id"], SWORD)
        self.assertEqual(
            result["plan"]["openings"][0]["gear"], [{"side": "right", "cell": 0, "item": "shojin"}]
        )

    def test_abstention_not_credit_for_correct_candidate(self):
        u = self.pred["units"][1]
        u["key"] = None
        u["items"][0]["id"] = None
        _rows, counts, changes, exact = self.score()
        self.assertFalse(exact)
        self.assertEqual(len(changes), 1)
        self.assertEqual(counts["right"]["identified"], 0)
        self.assertEqual(counts["right"]["accepted"], 0)
        self.assertEqual(counts["right"]["top1"], 1)
        self.assertEqual(counts["right"]["item_top1"], 1)
        self.assertEqual(counts["right"]["named_items"], 0)

    def test_count_loss_wrong_stars_and_ambiguous_cell(self):
        self.pred["units"][0]["stars"] = 1
        self.pred["units"][1]["cell"] = None
        _rows, counts, changes, exact = self.score()
        self.assertFalse(exact)
        self.assertEqual(counts["left"]["stars"], 0)
        self.assertEqual(counts["right"]["missed"], 1)
        self.assertEqual(counts["right"]["unplaced_or_extra"], 1)
        self.assertEqual(counts["right"]["items"], 1)
        self.assertEqual(len(changes), 2)

    def test_unknown_item_count_is_not_empty(self):
        self.pred["units"][0]["slots"] = None
        self.assertFalse(self.score()[-1])
        self.assertEqual(self.score()[1]["left"]["slot_counts"], 0)

    def test_extra_detection_adds_no_credit(self):
        other = deepcopy(self.pred["units"][1])
        other["cell"] = 1
        self.pred["units"].append(other)
        _, counts, _, exact = self.score()
        self.assertFalse(exact)
        self.assertEqual(counts["right"]["accepted_items"], 2)
        self.assertEqual(counts["right"]["named_items"], 1)

    def test_refuse_invalid_or_incomplete_input(self):
        for override in (
            {"cell": 1},
            {"cell": False},
            {"slot": 1},
            {"slot": -1},
            {"id": "unknown"},
            {"second": 1},
        ):
            with self.subTest(override=override), self.assertRaises(ValueError):
                self.review["items"] = [
                    {"side": "right", "cell": 0, "slot": 0, "id": SWORD, **override}
                ]
                self.score()

    def test_reject_duplicates_and_future_state(self):
        self.review["items"] *= 2
        with self.assertRaises(ValueError):
            self.score()
        self.review["items"] = []
        self.review["winner"] = "left"
        with self.assertRaises(ValueError):
            self.score()

    def test_observed_equipment_preserves_source_slots(self):
        for i, k in enumerate(("DA_TitansResolve", "DA_GuinsoosRageblade"), 1):
            self.review["items"].append({"side": "right", "cell": 0, "slot": i, "id": k})
        r = self.package()
        plan = r["plan"]["openings"][0]
        self.assertEqual([g["item"] for g in plan["gear"]], ["shojin", "titan", "rageblade"])
        self.assertNotIn("right_speed", plan)
        self.assertNotIn("omitted", " ".join(plan["limitations"]))
        self.assertEqual(len(r["openings"]["boards"][0]["units"][1]["items"]), 3)

    def test_clock_override_bound_to_recorded_candidates(self):
        self.assertEqual(first_clock(self.scans, "x", "2-1", {}), (120, "automatic"))
        for override in ({"frame": 100, "reason": ""}, {"frame": 99, "reason": "HUD"}):
            with self.assertRaises(ValueError):
                first_clock(self.scans, "x", "2-1", {"x": override})
        self.pred["frame"] = 100
        with self.assertRaises(ValueError):
            self.package()
        self.review["frame"] = 100
        with self.assertRaises(ValueError):
            self.package()
        self.pred["clock"] = "Checked on the clock strip"
        row = self.package()["reviewed-scans"]["games"]["x"]["candidates"][1]
        self.assertTrue(row["combat_clock"])
        self.assertFalse(row["raw_combat_clock"])
        self.assertFalse(self.scans["games"]["x"]["candidates"][1]["combat_clock"])

    def test_corroborated_clock_requires_unique_reset_and_never_displaces_strict_match(self):
        c = self.scans["games"]["x"]["candidates"]
        c[1].update(
            prior_guess="2-1", prior_match=0.91, clock="30", reset_match=0.73, setup_steps=4
        )

        def frame():
            return first_clock(self.scans, "x", "2-1", {}, setup_clock=True)[0]

        self.assertEqual(frame(), 120)
        c[0]["combat_clock"] = False
        self.assertIsNone(first_clock(self.scans, "x", "2-1", {})[0])
        self.assertEqual(frame(), 100)
        c[1]["clock"] = "28"
        self.assertIsNone(frame())
        c[1]["clock"] = "30"
        c.append({**c[1], "frame": 130})
        self.assertIsNone(frame())

    def test_seals_checked_before_any_export(self):
        with TemporaryDirectory() as d:
            p = Path(d) / "record.json"
            save(p, {"prediction_sha256": "different"})
            for a, b in [(sha(p), "bad"), ("bad", sha(p)), (sha(p), sha(p))]:
                with self.assertRaises(ValueError):
                    check(p, p, p, p, p, a, b)

    def test_outside_board_is_unplaced(self):
        x, y = centre("left", 0)
        a = {"side": "left", "cells": [0], "x": x, "y": y}
        self.assertEqual(select_cell(a), 0)
        self.assertIsNone(select_cell({**a, "x": x + 150}))


@unittest.skipUnless(find_spec("numpy"), "numpy not installed")
class BankTests(unittest.TestCase):
    def test_development_id_and_reencoded_source_exclusion(self):
        import numpy as np

        with TemporaryDirectory() as d:
            path = Path(d) / "bank.npz"
            row = {"game": "x", "key": 1, "row": 0, "side": "left", "dy": 0}
            save_gallery(path, [(row, np.ones((2, DIM)))], {"x": "a" * 64})
            refs = Gallery(path)
            for game, h in [("x", "b"), ("new", "a")]:
                with self.assertRaises(ValueError):
                    refs.check_split({"recordings": [{"game": game, "sha256": h * 64}]})
            refs.check_split({"recordings": [{"game": "new", "sha256": "b" * 64}]})

    def test_similar_items_retain_both_candidates(self):
        import numpy as np

        bank = ItemReader.__new__(ItemReader)
        bank.names = ["one", "two"]
        a = bank.identify([np.array([0.90, 0.85])] * 3)
        self.assertIsNone(a["id"])
        self.assertEqual(a["candidates"][0][0], "one")
        self.assertIsNone(bank.identify([np.array([0.90, 0.50])])["id"])
        self.assertEqual(bank.identify([np.array([0.90, 0.50])] * 2)["id"], "one")


class ReviewAidTests(unittest.TestCase):
    def test_single_remaining_portrait_requires_compatible_mana(self):
        from s19sim.validation.portraits import reconcile

        a = {"side": "left", "key": 8, "cell": 1, "candidates": [{"key": 8}], "mana": 0}
        b = {"side": "left", "key": 9, "cell": 2, "candidates": [{"key": 9}], "mana": 21}
        board = {"units": [a, b], "count_flags": []}
        original = deepcopy(board)
        result = reconcile(board, [10, 8])
        self.assertEqual(result["suggestions"][0]["suggested"], 10)
        self.assertEqual(board, original)
        b["mana"] = 0
        self.assertEqual(reconcile(board, [10, 8])["status"], "ambiguous")
        self.assertEqual(reconcile(board, [8, 8])["status"], "uncertain_panel")
        self.assertEqual(reconcile(board, [8])["status"], "check_count_or_cells")
        self.assertFalse(reconcile(board, [None, 8])["suggestions"])

    def test_only_stable_late_detections_are_recovered(self):
        from s19sim.tracking import Bar
        from s19sim.validation.occlusion import late_anchors

        bar = Bar(90, 1090, 127, -1, 63, 0)
        samples = [[bar], [bar], [bar]]
        stable = late_anchors(samples, [])
        self.assertEqual(len(stable), 1)
        self.assertFalse(late_anchors(samples, stable))
        self.assertFalse(late_anchors(samples[:-1], []))
        self.assertFalse(late_anchors([*samples[:2], [bar._replace(stars=-2)]], []))
        self.assertFalse(late_anchors([*samples[:2], [bar._replace(x=1134)]], []))
        self.assertFalse(late_anchors([*samples[:2], [bar._replace(hp=20)]], []))

    @unittest.skipUnless(find_spec("numpy") and find_spec("cv2"), "vision not installed")
    def test_persistent_partial_meter_is_only_a_review_flag(self):
        import numpy as np

        from s19sim.tracking import Anchor
        from s19sim.validation.occlusion import partial_bars

        flag = np.zeros((1080, 1920, 3), np.uint8)
        flag[606:610, 554:601, 1] = 180
        self.assertFalse(partial_bars([flag] * 2, []))
        result = partial_bars([flag] * 5, [])
        self.assertEqual(result[0]["possible_cell"], 21)
        self.assertNotIn("stars", result[0])
        self.assertFalse(partial_bars([flag] * 5, [Anchor(536, 606, 1, 0, 5, 90, 16)]))

    def test_item_lift_is_one_occupied_cell_per_side(self):
        from s19sim.validation.occlusion import distinct_flags

        first = {"reason": "unmatched_bar", "side": "right", "possible_cell": 2}
        opposite = {**first, "side": "left"}
        neighbour = {**first, "possible_cell": 1}
        count = {"side": "right", "anchored": 1, "repeated": 2}
        flags = [first, opposite, neighbour, count]
        self.assertEqual(
            distinct_flags(flags, [{"side": "right", "cell": 2}]), [opposite, neighbour, count]
        )
        self.assertEqual(distinct_flags(flags, [{"side": "right", "cell": None}]), flags)
