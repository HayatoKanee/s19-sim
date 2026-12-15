import json
import unittest
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from s19sim import CHEAP_LEVELS, FULL_MATCH, Piece
from s19sim.reference import compare, read_reference, score_settlements
from s19sim.rules import (
    CHEAP_LEVELS_V1,
    FULL_MATCH_V1,
    MATCH_ROUNDS,
    SEATS,
    damage_schedule,
    player_loss,
)
from s19sim.skirmish import skirmish


class PlayerDamageTests(unittest.TestCase):
    def test_profile_version_controls_damage(self):
        for profile in (FULL_MATCH, CHEAP_LEVELS, FULL_MATCH_V1, CHEAP_LEVELS_V1):
            schedule = damage_schedule(profile)
            expected = (
                (0, 2, 6, 7, 10, 12, 17, 150)
                if profile in (FULL_MATCH, CHEAP_LEVELS)
                else (0, 2, 4, 6, 9, 12, 18, 30)
            )
            self.assertEqual(schedule[1:], expected)
            for stage, base in enumerate(expected, 1):
                board = (Piece(0, cell=0),)
                for left, right, loss in [
                    (board, (), base + 1),
                    ((), board, -base - 1),
                    ((), (), 0),
                ]:
                    amount, detail = skirmish(left, right, stage, Random(42), schedule=schedule)
                    self.assertEqual(amount, loss)
                    self.assertEqual(detail.draw_loss, base if not loss else 0)
                self.assertEqual(player_loss(base, 0), 0)
                self.assertEqual(player_loss(base, 4), base + 4)


class EvidenceTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.path = Path(temp.name) / "observations.json"
        self.rows = [
            {"round": r.label, "second": i * 10, "hp": 100 if i < 5 else 94}
            for i, r in enumerate(MATCH_ROUNDS[:6])
        ]
        self.rows[4]["fight"] = {"time": 49.2, "survivors": 4}
        self.rows[5]["fight"] = {
            "time": 57,
            "survivors": 2,
            "possible_summons": 1,
            "first_count": 3,
            "first_time": 55.5,
        }
        self.sample = {
            "version": 1,
            "video_id": "a_B4-6789ab",
            "patch": "demo",
            "context": "test",
            "start": 0,
            "finish": 60,
            "terminal_second": 59,
            "terminal_hp": 91,
            "placement": 1,
            "rounds": self.rows,
        }

    def read(self):
        self.path.write_text(json.dumps(self.sample), encoding="utf-8")
        return read_reference(self.path)

    def test_counts_hypotheses_and_no_hp_resets(self):
        score = score_settlements(self.read(), FULL_MATCH)
        self.assertEqual((score["checked"], score["exact"], score["alternative_exact"]), (2, 1, 2))
        self.assertEqual(
            [score["rounds"][1][k] for k in ("initial_loss", "loss", "alternative_loss")], [5, 4, 3]
        )
        self.assertEqual(score["projected_final_hp"], 90)
        self.rows[-1]["hp"] = 85
        self.assertEqual(score_settlements(self.read(), FULL_MATCH)["projected_final_hp"], 90)
        del self.rows[4]["fight"]
        incomplete = score_settlements(self.read(), FULL_MATCH)
        self.assertIsNone(incomplete["projected_final_hp"])
        self.assertEqual((incomplete["pvp_rounds"], incomplete["annotated"]), (2, 1))

    def test_missing_terminal_and_ghost_defense_do_not_count(self):
        self.sample["terminal_inferred"] = True
        rounds = []
        for row in self.rows:
            rounds.append(
                {
                    "label": row["round"],
                    "steps": [[{"hp": 100, "gold": 0, "level": 3, "xp": 0}]],
                    "settlement": [{"seat": 0, "hp": 94}],
                    "fights": [
                        (2, 0, True, 1, None),
                        (1, 0, False, 6, (1, [(None, 1, 0)] * 4, [])),
                    ],
                }
            )
        report = {
            "fullMatch": True,
            "profile": FULL_MATCH,
            "rounds": rounds,
            "result": {"placements": list(range(1, SEATS + 1))},
        }
        c = compare(report, self.read())
        self.assertEqual((c["pvp_overlap"], c["pvp_hp_drop_exact"]), (1, 1))
        self.assertEqual((c["pvp_positive_losses"], c["pvp_positive_exact"]), (1, 1))
        self.assertEqual((c["pvp_zero_losses"], c["pvp_zero_exact"]), (0, 0))
        self.assertEqual((c["settlement"]["checked"], c["settlement"]["annotated"]), (1, 2))
        self.assertIsNone(c["points"][-1]["next_hp"])
        self.assertIsNone(c["settlement"]["rounds"][-1]["observed_loss"])
        self.assertEqual(c["points"][-2]["simulated"]["survivors"], 4)
        self.rows[4]["fight"]["survivors"] = 1
        self.assertEqual(
            compare(report, self.read())["points"][-2]["simulated"], c["points"][-2]["simulated"]
        )

    def test_bad_evidence(self):
        for field, value in (
            ("survivors", -1),
            ("survivors", True),
            ("possible_summons", 4),
            ("first_time", 48),
            ("time", 50),
            ("time", 39),
            ("draw", True),
        ):
            with self.subTest(field=field, value=value):
                self.rows[4]["fight"] = {"time": 49, "survivors": 4, field: value}
                with self.assertRaises(ValueError):
                    self.read()
        self.rows[0]["fight"] = self.rows[4].pop("fight")
        with self.assertRaisesRegex(ValueError, "PvP"):
            self.read()
