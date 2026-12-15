import json
import unittest
from copy import deepcopy
from random import Random

from s19sim.calibration import calibrate
from s19sim.formation import Piece
from s19sim.ordered import duel_v3
from s19sim.probe import probe


def board(**fields):
    return {
        "id": "one",
        "round": "2-1",
        "game": "game-a",
        "split": "development",
        "left": [[9, 1, 0], [7, 1, 21]],
        "right": [[0, 2, 3]],
        **fields,
    }


def read(ms, **changes):
    return {"side": "left", "cell": 0, "ms": ms, "hp": 1, "confidence": 95, **changes}


class CalibrationTest(unittest.TestCase):
    def evaluate(self, *points, **opts):
        return calibrate([board(observed={"timeline": list(points)})], seeds=3, **opts)["cases"][0]

    def test_telemetry_cannot_change_result_or_random_sequence(self):
        a = (Piece(9, 1, 0), Piece(7, 1, 21))
        b = (Piece(0, 2, 3),)
        rng, other = Random(591), Random(591)
        original = duel_v3(a, b, 2, rng, capture_frames=True)
        caps, initial, final = [], [], []
        actual = duel_v3(
            a, b, 2, other, capture_frames=True, health_caps=caps, initial=initial, maximums=final
        )
        self.assertEqual(actual, original)
        self.assertEqual(rng.getstate(), other.getstate())
        self.assertEqual(len(caps), len(actual[1].frames))
        self.assertEqual(caps[0], tuple(o.maximum for o in initial))
        self.assertEqual(caps[-1], tuple(final))
        for frame, maxima in zip(actual[1].frames, caps, strict=True):
            self.assertTrue(all(0 <= f.hp <= b for f, b in zip(frame, maxima, strict=True)))

    def test_compares_deployment_only_and_ignores_outcome_labels(self):
        row = board(
            gear=[
                {"side": "left", "cell": 21, "item": "shojin"},
                {"side": "left", "cell": 21, "item": "bow", "second": 2.25},
            ]
        )
        before = deepcopy(row)
        reference = probe([row], 7, model="roles-v3", opening_only=True)["cases"][0]
        actual = calibrate([row], 7)["cases"][0]
        self.assertEqual(row, before)
        row["observed"] = {"loss": 3, "signed": -3, "timeline": [read(100), read(0)]}
        changed = calibrate([row], 7)["cases"][0]
        for key in (
            "signed_counts",
            "loss_counts",
            "seconds_mean",
            "dealt_mean",
            "survivor_counts",
        ):
            self.assertEqual(actual[key], changed[key])
            self.assertEqual(actual[key], reference[key])
        self.assertEqual(changed["excluded_late_gear"], 1)
        self.assertEqual(changed["observed_loss"], 3)
        self.assertIsNone(actual["observed_loss"])

    def test_first_persistent_error_and_timing(self):
        case = self.evaluate(read(300), read(100), read(200), read(0, hp=100), details=True)
        d = case["first_divergence"]
        self.assertEqual((d["ms"], d["confirmed_ms"], d["key"], d["direction"]), (100, 300, 9, 1))
        self.assertEqual(d["above"], 3)
        self.assertEqual(case["series"][0]["predicted_median"], 100)
        self.assertEqual(case["meters"]["hp"]["compared"], 4)

    def test_missing_or_uncertain_meter_does_not_mean_death(self):
        case = self.evaluate(read(100), read(200, confidence=79), read(300), read(400), read(60000))
        self.assertIsNone(case["first_divergence"])
        self.assertEqual(case["low_confidence_skipped"], 1)
        self.assertNotIn("series", case)
        self.assertEqual(case["meters"]["hp"]["compared"], 3)
        self.assertIsNone(case["meters"]["mana"]["median_prediction_mae_pp"])

    def test_split_and_no_silent_combination(self):
        labels = {"signed": 3, "loss": 0}
        out = calibrate([board(observed=labels), board(id="two", game="other", split="holdout")], 2)
        self.assertEqual(out["splits"]["development"]["winner_checked"], 1)
        self.assertEqual(out["splits"]["holdout"]["winner_checked"], 0)
        self.assertIsNone(out["splits"]["holdout"]["loss_mae"])
        self.assertEqual(out["splits"]["development"]["positive_loss_checked"], 0)
        json.dumps(out, allow_nan=False)
        with self.assertRaisesRegex(ValueError, "both splits"):
            calibrate([board(), board(id="other", round="2-2", split="holdout")])
        with self.assertRaisesRegex(ValueError, "repeated"):
            calibrate([board(), board(id="other")])

    def test_winner_without_opponent_damage(self):
        row = board(observed={"winner": "left", "loss": 0})
        report = calibrate([row], 3)
        scores = report["splits"]["development"]
        self.assertEqual(scores["winner_checked"], 1)
        self.assertEqual(scores["signed_checked"], 0)
        self.assertEqual(report["cases"][0]["observed_winner"], 1)
        for change in ({"loss": 3}, {"winner": "draw"}, {"signed": -4}, {"winner": "unknown"}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                calibrate([board(observed={**row["observed"], **change})], 1)

    def test_invalid_evidence(self):
        for p in [
            [read(0), read(0)],
            [read(0, cell=True)],
            [read(-1)],
            [read(0, hp=101)],
            [read(0, confidence=101)],
            [read(0, cell=1)],
            [read(0, mana=False)],
        ]:
            with self.subTest(p=p), self.assertRaises(ValueError):
                self.evaluate(*p)
        with self.assertRaises(ValueError):
            self.evaluate(model="control")
        with self.assertRaises(ValueError):
            calibrate([board(observed={"loss": 0, "signed": -3})], 1)
