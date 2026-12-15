import unittest
from copy import deepcopy
from typing import ClassVar

from s19sim import Piece
from s19sim.outcomes import Sample, aggregate, assess, distribution
from s19sim.probe import probe


class OutcomeTests(unittest.TestCase):
    left = (Piece(7, 1, 21), Piece(7, 1, 22))
    right = (Piece(10, 1, 21),)
    samples: ClassVar[list[Sample]] = [
        Sample(12, (60, 0, 0), (300, 300, 350)),
        Sample(11, (0, 60, 0), (300, 300, 350)),
        Sample(13, (55, 0, 0), (300, 300, 350)),
        Sample(14, (0, 0, 51), (300, 300, 350)),
    ]
    observed: ClassVar[dict] = {
        "signed": 3,
        "loss": 0,
        "survivors": {"left": [21], "right": []},
        "vitals": [{"side": "left", "cell": 21, "percent": [18, 20]}],
        "seconds": [12, 12.5],
    }

    def compare(self, **updates):
        return assess(self.samples, self.left, self.right, {**self.observed, **updates}, 2)

    def test_duplicate_units_and_equal_counts_are_not_interchangeable(self):
        result = self.compare()
        self.assertEqual(result["survivor_set_exact"], 2)
        self.assertEqual(result["joint_hits"], 2)
        self.assertEqual(result["duration_hits"], 1)
        self.assertEqual(result["joint_with_duration_hits"], 1)
        self.assertEqual(result["exact_readings"], 0)
        self.assertNotIn("all_hp_exact", result)
        self.assertEqual(result["units"][0]["vital_hits"], 2)

    def test_survivor_forecast_keeps_identities_and_modes_without_labels(self):
        forecast = assess(self.samples, self.left, self.right, {}, 2)["survivor_sets"]
        self.assertEqual(forecast, self.compare()["survivor_sets"])
        self.assertEqual(
            forecast,
            [
                {"left": [21], "right": [], "seeds": 2},
                {"left": [], "right": [21], "seeds": 1},
                {"left": [22], "right": [], "seeds": 1},
            ],
        )
        tie = [Sample(20, (0, 0, 0), (300, 300, 350)), self.samples[0]]
        a = assess(tie, self.left, self.right, {}, 2)
        b = assess(tie[::-1], self.left, self.right, {}, 2)
        self.assertEqual(a["survivor_sets"], b["survivor_sets"])
        self.assertEqual(a["survivor_sets"][0], {"left": [], "right": [], "seeds": 1})

    def test_exact_hp_only_when_every_survivor_has_a_numeric_reading(self):
        number = {"side": "left", "cell": 21, "hp": 60}
        exact = self.compare(vitals=[number])
        self.assertEqual(exact["all_hp_exact"], 1)
        partial = self.compare(survivors={"left": [21, 22], "right": []}, signed=4, vitals=[number])
        self.assertNotIn("all_hp_exact", partial)
        self.assertNotIn("joint_with_duration_hits", partial)
        empty = assess(self.samples, self.left, self.right, {}, 2)
        summary = aggregate([{"outcomes": row} for row in (exact, partial, empty)], 4)
        self.assertEqual(summary["all_hp_boards"], 1)
        self.assertEqual(summary["all_hp_rate"], 0.25)
        self.assertIsNone(aggregate([{"outcomes": empty}], 4)["joint_rate"])

    def test_zero_percent_floor_does_not_count_a_dead_unit(self):
        result = self.compare(vitals=[{"side": "left", "cell": 21, "percent": [0, 1]}])
        self.assertEqual(result["vitals_all_hit"], 0)

    def test_reject_inconsistent_or_unknown_measurements(self):
        for updates in (
            {"signed": 4},
            {"seconds": [1, float("inf")]},
            {"seconds": [10, 5]},
            {"survivors": {"left": [21, 21], "right": []}},
            {"survivors": {"left": [2], "right": []}},
            {"vitals": self.observed["vitals"] * 2},
            {"vitals": [{"side": "right", "cell": 21, "hp": 12}]},
            {"vitals": [{"side": "left", "cell": 21, "hp": 0}]},
            {"vitals": [{"side": "left", "cell": 21, "percent": [17, 10]}]},
        ):
            with self.subTest(updates=updates), self.assertRaises(ValueError):
                self.compare(**updates)

    def test_proper_scores_include_draws_and_ties(self):
        result = distribution({-3: 1, 3: 1}, 3)
        self.assertEqual(result["direction_brier"], 0.5)
        self.assertEqual(result["signed_crps"], 1.5)
        self.assertEqual(distribution({0: 5}, 0)["signed_crps"], 0)
        self.assertFalse(distribution({-3: 5}, 0)["signed_in_support"])
        self.assertEqual(distribution({-3: 5}, 0)["direction_brier"], 2)
        with self.assertRaises(ValueError):
            distribution({}, 0)

    def test_assessment_never_changes_predictions_or_uses_labels_as_inputs(self):
        row = {
            "id": "pair",
            "round": "2-1",
            "left": [[7, 1, 21], [7, 1, 22]],
            "right": [[10, 1, 21]],
            "gear": [{"side": "left", "cell": 21, "second": 2, "item": "shojin"}],
        }
        for model in ("roles-v2", "roles", "control"):
            opts = {"model": model}
            if model != "control":
                opts.update(opening_only=True, timings=True)
            labeled = dict(row, observed=deepcopy(self.observed))
            original = deepcopy(labeled)
            a = probe([row], 8, **opts)["cases"][0]
            b = probe([labeled], 8, outcomes=True, **opts)["cases"][0]
            c = probe([dict(row, gear=[])], 8, outcomes=True, **opts)["cases"][0]
            self.assertEqual(labeled, original)
            for key in ("signed_counts", "loss_counts", "dealt_mean", "timings", "seconds_mean"):
                self.assertEqual(a.get(key), b.get(key))
                self.assertEqual(a.get(key), c.get(key))
            self.assertNotIn("survivor_set_exact", c["outcomes"])
            self.assertIn("joint_hits", b["outcomes"])
