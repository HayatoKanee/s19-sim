import unittest
from math import inf, nan

from s19sim.probe import probe


class MeasuredOpeningTests(unittest.TestCase):
    def setUp(self):
        self.board = {
            "round": "2-1",
            "left": [[14, 1, 21], [14, 2, 22]],
            "right": [[8, 1, 21]],
            "gear": [
                {"side": "left", "cell": 21, "item": "blue", "second": 0},
                {"side": "left", "cell": 22, "item": "vow", "second": 1.25},
            ],
        }

    def report(self, rows, **kwargs):
        return probe(
            [{**self.board, "observed": {"opening": rows}}], 5, model="roles-v3", **kwargs
        )["cases"][0]

    def test_starting_gear_only_and_each_deployed_cell(self):
        rows = [
            {
                "side": "left",
                "cell": 21,
                "mana_percent": [27, 28],
                "reach": [4, 4],
                "max_hp": [500, 500],
            },
            {"side": "left", "cell": 22, "mana_percent": [16, 17], "max_hp": [900, 900]},
        ]
        actual = self.report(rows, equipment=True)["opening_check"]
        self.assertEqual(actual, self.report(rows, opening_only=True)["opening_check"])
        self.assertEqual((actual["conflicts"], len(actual["checks"])), (0, 5))
        self.assertEqual(self.report(rows)["opening_check"]["conflicts"], 1)

    def test_readings_never_enter_the_resolver_or_select_seeds(self):
        expected = probe([self.board], 5, model="roles-v3", opening_only=True, timings=True)[
            "cases"
        ][0]
        result = self.report(
            [{"side": "left", "cell": 22, "reach": [1, 1], "mana_percent": [55, 70]}],
            opening_only=True,
            timings=True,
        )
        self.assertEqual(result.pop("opening_check")["conflicts"], 2)
        self.assertEqual(expected, result)

    def test_absent_mana_bar_is_not_zero_percent(self):
        audit = self.report([{"side": "right", "cell": 21, "mana_percent": [0, 0]}])[
            "opening_check"
        ]
        self.assertEqual(audit["conflicts"], 1)
        self.assertIsNone(audit["checks"][0]["actual"])

    def test_reject_invalid_measurements(self):
        reading = {"side": "left", "cell": 21, "mana_percent": [1, 3]}
        invalid = [
            None,
            [],
            [None],
            [reading, reading],
            [dict(reading, cell=True)],
            [dict(reading, side="home")],
            [dict(reading, cell=20)],
            [dict(reading, reach=[0, 1])],
            [dict(reading, star=1)],
            [{"side": "left", "cell": 21}],
        ]
        invalid.extend(
            [
                [dict(reading, mana_percent=value)]
                for value in ([0], [True, 1], [5, 4], [0, 101], [0, inf], [nan, 90], 100)
            ]
        )
        for rows in invalid:
            with self.subTest(rows=rows), self.assertRaises((ValueError, TypeError)):
                self.report(rows)
        with self.assertRaisesRegex(ValueError, "roles model"):
            probe([{**self.board, "observed": {"opening": [reading]}}], 1)
