"""Impact accounting and an opt-in, measured change of resource cap."""

import unittest
from random import Random

from s19sim.calibration import calibrate
from s19sim.duel import Packet
from s19sim.formation import Piece
from s19sim.gear import Equip
from s19sim.ordered import OrderedEncounter, duel_v3
from s19sim.rulecheck import _scene


class ImpactAccounting(unittest.TestCase):
    def test_absorption_and_overkill(self):
        fight = _scene(OrderedEncounter)
        fight.damage_log = []
        defender = fight.units[1]
        defender.guard = 100
        defender.shield = 30
        defender.hp = 15
        defender.extra_reduction = defender.reduction = 0
        fight.units[0].amp = 100
        fight.resolve(Packet(0, 1, 120, False, stun=3))
        (hit,) = fight.damage_log
        self.assertEqual((hit.kind, hit.amplified, hit.resistance), ("physical", 120, 100))
        self.assertEqual((hit.mitigated, hit.absorbed, hit.hp_lost, hit.overkill), (60, 30, 15, 15))
        self.assertEqual(hit.stun_until, 3)
        fight.resolve(Packet(0, 1, 1000, True))
        self.assertEqual(len(fight.damage_log), 1)

    def test_ledger_preserves_rng_and_dealt_totals(self):
        left = (Piece(2, 2, 3), Piece(45, 1, 2), Piece(7, 2, 21))
        right = (Piece(10, 2, 3), Piece(9, 2, 2), Piece(0, 2, 4), Piece(16, 2, 21))
        a, b = Random(1), Random(1)
        log = []
        before = duel_v3(left, right, 2, a, capture_frames=True)
        after = duel_v3(left, right, 2, b, capture_frames=True, damage_log=log)
        self.assertEqual(before, after)
        self.assertEqual(a.getstate(), b.getstate())
        self.assertTrue(any(h.trigger == "cast" for h in log))
        self.assertTrue(any(h.tick > h.launched for h in log))
        self.assertTrue(
            all(
                0 <= h.launched <= h.tick and h.mitigated == h.hp_lost + h.absorbed + h.overkill
                for h in log
            )
        )
        for i, (_, _, dealt) in enumerate(after[1].left + after[1].right):
            self.assertEqual(sum(h.hp_lost for h in log if h.source == i), dealt)

    def test_one_illustrative_seed_is_not_pooled(self):
        board = {
            "id": "fight",
            "game": "g",
            "round": "2-1",
            "split": "development",
            "left": [[2, 1, 3]],
            "right": [[0, 2, 3]],
        }
        one = calibrate([board], 1, details=True)["cases"][0]
        many = calibrate([board], 4, details=True)["cases"][0]
        self.assertEqual(one["impacts"], many["impacts"])
        self.assertEqual(many["example_seed"], 0)
        self.assertNotIn("impacts", calibrate([board], 1)["cases"][0])


class UtilityCastTests(unittest.TestCase):
    def scene(self):
        f = _scene(OrderedEncounter, ((34, 3),))
        f.events = []
        f.units[0].target = 1
        return f

    def test_observed_cap_and_non_damaging_cast(self):
        f = self.scene()
        f.equip(Equip(0, 0, "horn"))
        u = f.units[0]
        self.assertEqual((u.mana, u.cap), (20, 210))
        f.basic(0)
        self.assertEqual(u.mana, 32)
        f.pending.clear()
        u.mana = u.cap
        f.cast(0, [1])
        self.assertEqual((u.mana, u.action, u.cap), (0, "utility", 210))
        self.assertFalse(f.pending)
        self.assertEqual(f.events[-1].target, -1)
        self.assertTrue(u.horn)

    def test_without_annotation_and_after_overtime_cast(self):
        plain = self.scene()
        self.assertEqual((plain.units[0].mana, plain.units[0].cap), (20, 80))
        plain.cast(0, [1])
        self.assertTrue(plain.pending)
        f = self.scene()
        f.equip(Equip(0, 0, "horn"))
        f.now = f.overtime + 1
        f.cast(0, [1])
        u = f.units[0]
        self.assertEqual((u.horn, u.cap, u.mana_on_hit), (False, 80, 0))
        self.assertFalse(f.pending)
        f.cast(0, [1])
        self.assertTrue(f.pending)

    def test_reject_inapplicable_or_unmeasured_use(self):
        f = self.scene()
        with self.assertRaises(ValueError):
            f.equip(Equip(0, 1, "horn"))
        f.equip(Equip(0, 0, "horn"))
        with self.assertRaises(ValueError):
            f.equip(Equip(0, 0, "horn"))
        for key, stars, t in [(34, 1, 0.5), (34, 2, 0), (1, 1, 0)]:
            board = {
                "id": "one",
                "game": "g",
                "round": "2-1",
                "split": "development",
                "left": [[key, stars, 3]],
                "right": [[0, 1, 3]],
                "gear": [{"item": "horn", "cell": 3, "side": "left", "second": t}],
            }
            with self.assertRaises(ValueError):
                calibrate([board], 1)
