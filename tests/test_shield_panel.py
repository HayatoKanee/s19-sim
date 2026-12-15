import unittest

from s19sim.formation import Piece
from s19sim.outcomes import Sample, assess
from s19sim.panel import ShieldPanel

PANEL = {"width": 240, "green": 122, "gray": 31, "current": 1833, "maximum": 2503}


class ShieldPanelTests(unittest.TestCase):
    def test_segments_share_a_scale_and_do_not_certify_exact_health(self):
        panel = ShieldPanel(**PANEL)
        self.assertAlmostEqual(panel.decoded_hp + panel.decoded_shield, 1833, delta=1)
        self.assertEqual(panel.bounds(), (1432, 1490))

    def test_separate_later_window_checks_consistency(self):
        panel = ShieldPanel(current=1450, maximum=2425, width=240, green=80, gray=40)
        self.assertEqual(panel.decoded_shield, 485)
        lo, hi = panel.bounds()
        self.assertTrue(lo <= 965 <= hi)

    def test_rejects_ambiguous_or_incompatible_segments(self):
        for update in (
            {"green": True},
            {"green": 215},
            {"gray": 1},
            {"gray": 240},
            {"current": 300},
            {"width": 20},
            {"uncertainty": 0},
        ):
            with self.subTest(update=update), self.assertRaises(ValueError):
                ShieldPanel(**{**PANEL, **update}).bounds()

    def test_total_and_cap_are_checked_separately_from_inferred_health(self):
        samples = [
            Sample(18, (hp, 0), (maximum, 900), (shield, 0))
            for hp, shield, maximum in (
                (1462, 371, 2503),
                (1462, 0, 2503),
                (1833, 0, 2503),
                (1462, 371, 2600),
            )
        ]
        obs = {
            "survivors": {"left": [3], "right": []},
            "vitals": [{"side": "left", "cell": 3, "panel": PANEL}],
        }
        result = assess(samples, (Piece(20, 1, 3),), (Piece(13, 1, 0),), obs, 2)
        self.assertEqual(result["units"][0]["inferred_hp_hits"], 3)
        self.assertEqual(result["joint_hits"], 1)
        self.assertEqual(result["exact_readings"], 0)
        self.assertEqual(result["panel_readings"], 1)
        self.assertNotIn("all_hp_exact", result)
        self.assertNotIn("observed_hp", result["units"][0])

    def test_missing_shield_telemetry_or_duplicate_metric_is_rejected(self):
        left, right = (Piece(20, 1, 3),), (Piece(13, 1, 0),)
        row = {"side": "left", "cell": 3, "panel": PANEL}
        samples = [Sample(18, (1462, 0), (2503, 900))]
        with self.assertRaisesRegex(ValueError, "simulated shields"):
            assess(samples, left, right, {"vitals": [row]}, 2)
        with self.assertRaisesRegex(ValueError, "exactly one"):
            assess(samples, left, right, {"vitals": [{**row, "hp": 1833}]}, 2)
