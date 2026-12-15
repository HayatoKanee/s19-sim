import unittest
from copy import deepcopy

from s19sim.validation.freeze import STUDIES, simulate
from s19sim.validation.scoring import _metrics, by_stage
from s19sim.validation.settlements import audit_settlements


def settlement(**changes):
    return {
        "patch": "19.1C",
        "game": "A",
        "round": "4-1",
        "winner": "left",
        "survivors": 3,
        "loser_before": 92,
        "loser_after": 82,
        "board_evidence": "three surviving health bars at 14 s",
        "hp_evidence": "scoreboard at 18 s",
        **changes,
    }


class StageAudit(unittest.TestCase):
    def test_include_exclusions_and_equal_game_weight(self):
        rows = [
            settlement(),
            settlement(round="4-2"),
            settlement(game="B", loser_after=80),
            {"game": "C", "round": "5-1", "patch": "19.1C", "excluded": "HUD cutoff"},
        ]
        original = deepcopy(rows)
        result = audit_settlements(rows)
        self.assertEqual(result["summary"]["exact"], 2)
        self.assertEqual(result["summary"]["game_mean_absolute_error"], 1)
        self.assertEqual(result["by_stage"]["4"]["implied_base_counts"], {7: 2, 9: 1})
        self.assertIsNone(result["by_stage"]["5"]["game_mean_absolute_error"])
        self.assertEqual(result["by_stage"]["5"]["excluded"], 1)
        self.assertEqual(rows, original)

    def test_decline_clipped_hp_wrong_patches_and_duplicate_cases(self):
        for changes in (
            {"loser_after": 0},
            {"round": "3-4"},
            {"survivors": True},
            {"patch": "19.1B"},
            {"board_evidence": ""},
            {"winner": "draw"},
            {"hp_evidence": "three surviving health bars at 14 s"},
            {"game": ""},
            {"excluded": "not scored"},
        ):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                audit_settlements([settlement(**changes)])
        with self.assertRaises(ValueError):
            audit_settlements([settlement(), settlement()])

    def test_winner_only_probability_and_stage_counts(self):
        opening = {"id": "T", "left": [[21, 1, 3]], "right": [[14, 1, 3]], "round": "3-1"}
        raw = simulate(opening, "nearby", 4, 1)
        raw["summary"]["signed_counts"] = {"7": 2, "-7": 1, "0": 1}
        metrics = _metrics(raw, opening, {"winner": "left"})
        self.assertEqual(metrics["direction_brier"], 0.375)
        self.assertFalse(metrics["majority_issued"])
        self.assertNotIn("signed_crps", metrics)
        empty = {"hp": {}, "mana": {}}
        for meter in empty.values():
            for window in ("all", "first_10s"):
                meter[window] = {s: None for s in STUDIES}
        case = {
            "game": "a",
            "round": "3-1",
            "models": {s: metrics for s in STUDIES},
            "paired": empty,
            "limitations": ["unverified units"],
        }
        stages = by_stage([case], [{"round": "5-1"}, {"round": "3-2"}])
        self.assertEqual(stages["3"]["registered"], 2)
        self.assertEqual(stages["3"]["without_known_limitations"], 0)
        self.assertEqual(stages["3"]["direction_brier"]["n_cases"], 1)
        self.assertEqual(stages["3"]["signed_crps"]["n_cases"], 0)
        self.assertEqual(stages["5"]["excluded"], 1)
        self.assertIsNone(stages["5"]["winner_hit"]["nearby"])
