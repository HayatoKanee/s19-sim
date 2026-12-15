import itertools
import unittest
from random import Random

from s19sim import Piece
from s19sim.probe import probe
from s19sim.rules import MATCH_ROUNDS
from s19sim.skirmish import Trial, skirmish


class ProbeTests(unittest.TestCase):
    def setUp(self):
        self.rows = [
            {"round": r.label, "second": 10 * i, "hp": 100} for i, r in enumerate(MATCH_ROUNDS[:5])
        ]
        self.lineup = {"time": 39, "left": [[1, 1, 21]], "right": [[0, 3, 2]], "left_speed": [21]}
        self.rows[-1].update(lineup=self.lineup, fight={"time": 49, "survivors": 1, "dealt": [100]})
        self.ref = {"rounds": self.rows, "start": 0, "terminal_hp": 97}

    def test_predictions_do_not_see_results(self):
        a = probe(self.ref, 3)
        self.rows[-1]["fight"].update(survivors=6, dealt=[999])
        self.ref["terminal_hp"] = 92
        b = probe(self.ref, 3)
        for key in ("dealt_mean", "loss_counts", "survivor_counts", "seconds_mean"):
            self.assertEqual(a["cases"][0][key], b["cases"][0][key])
        self.assertNotEqual(a["loss_mae"], b["loss_mae"])
        self.ref["terminal_inferred"] = True
        unseen = probe(self.ref, 3)
        self.assertIsNone(unseen["cases"][0]["exact"])
        self.assertEqual(unseen["checked"], 0)
        self.assertIsNone(unseen["loss_mae"])

    def test_cards_and_cells_checked(self):
        for key, val in [
            ("left", []),
            ("left", [[1, 0, 2]]),
            ("right", [[99, 1, 0]]),
            ("left", [[1, 1, 0], [10, 1, 0]]),
            ("right", [[1, 1, 28]]),
            ("right_speed", [4]),
            ("time", 49),
        ]:
            with self.subTest(key=key, val=val):
                self.rows[-1]["lineup"] = {**self.lineup, key: val}
                with self.assertRaises(ValueError):
                    probe(self.ref, 2)
        with self.assertRaises(ValueError):
            probe(self.ref, 0)

    def test_counter_is_advanced_only_by_attacks(self):
        args = ((Piece(1, 1, 21),), (Piece(0, 3, 0),), 2)

        def play(trial):
            return [
                f[0]
                for f in skirmish(*args, Random(0), trial=trial, perks=(("focus",), ()))[1].frames
            ]

        control = play(Trial())
        self.assertIn("bolt", [f.action for f in control])
        frames = play(Trial(True))
        attacks = [f for f in frames if f.action in ("attack", "empowered")]
        self.assertEqual([f.mana for f in attacks[:3]], [1, 2, 0])
        self.assertEqual(attacks[2].action, "empowered")
        self.assertEqual(frames[0].mana, 0)
        self.assertNotIn("bolt", [f.action for f in frames])
        for prev, cur in itertools.pairwise(frames):
            if cur.action not in ("attack", "empowered"):
                self.assertEqual(cur.mana, prev.mana)
        faster = play(Trial(True, frozenset([21])))
        self.assertLess(
            [f.action for f in faster].index("empowered"),
            [f.action for f in frames].index("empowered"),
        )
        self.assertEqual(play(Trial(True, right_speed=frozenset([21]))), frames)
        self.assertEqual(play(Trial()), control)
