"""Recorded opening modifiers, independent of score labels or hidden outcomes."""

import unittest
from itertools import permutations
from random import Random

from s19sim.calibration import calibrate
from s19sim.duel import HZ, Encounter, Packet, _side
from s19sim.gear import Equip
from s19sim.ordered import ClientEncounter
from s19sim.probe import _board, _loadout, probe
from s19sim.stats import TABLE


def item(name, second=0, cell=2, side="left"):
    return {"side": side, "cell": cell, "item": name, "second": second}


def board(*gear, **overrides):
    return {
        "patch": "19.1C",
        "game": "fixture",
        "id": "first",
        "round": "2-1",
        "split": "development",
        "left": [[20, 1, 2], [9, 1, 23]],
        "right": [[13, 2, 27]],
        "gear": list(gear),
        **overrides,
    }


def setup(row, engine=ClientEncounter):
    left, right = _board(row["left"]), _board(row["right"])
    sides = [
        _side(pieces, reverse, 2, (), 100, frozenset(), Random(7))
        for pieces, reverse in ((left, False), (right, True))
    ]
    return engine(*sides, Random(2), _loadout(row, left, right))


class ObservedGearTests(unittest.TestCase):
    def test_all_opening_modifiers_precede_start_grants(self):
        for order in set(permutations(("promised_vow", "promised_vow", "belt"))):
            with self.subTest(order=order):
                u = setup(board(*map(item, order))).units[0]
                self.assertEqual((u.mana, u.cap, u.mana_gain_percent), (86, 90, 40))
                self.assertEqual((u.maximum, u.growth), (1868, 162))
                self.assertEqual((u.emergency_shield, u.regen), (2, 2))
                self.assertEqual(u.guard, TABLE[20].armor + 50)
                self.assertEqual(u.resist, TABLE[20].resist + 50)
                u.mana = 0
                for _ in range(4):
                    u.gain(125, 1)
                self.assertEqual((u.mana, u.fraction), (7, 0))

    def test_unmodified_vows_and_standalone_equip(self):
        for n in (1, 2):
            u = setup(board(*([item("vow")] * n))).units[0]
            self.assertEqual((u.mana, u.mana_gain_percent), (30 + 20 * n, 0))
            self.assertEqual(u.emergency_shield, n)
        f = setup(board())
        f.equip(Equip(0, 0, "promised_vow"))
        self.assertEqual((f.units[0].mana, f.units[0].mana_gain_percent), (54, 20))

    def test_shields_stack_once_without_triggering_on_a_lethal_hit(self):
        for name, bonus in (("vow", 30), ("promised_vow", 42)):
            f = setup(board(item(name), item(name)), Encounter)
            u = f.units[0]
            u.mana = u.fraction = 0
            u.hp = 2 * u.maximum // 5 + 1
            hit = Packet(2, 0, 1, False, burn=True)
            f.resolve(hit)
            self.assertEqual((u.mana, u.emergency_shield), (bonus, 0))
            self.assertEqual(u.shield, 2 * (u.maximum // 5))
            self.assertEqual(u.reserved_shield, u.shield)
            shield = u.shield
            f.resolve(hit)
            self.assertEqual(u.shield, shield - 1)
            dead = setup(board(item(name)), Encounter)
            dead.resolve(hit._replace(raw=9999))
            self.assertEqual((dead.units[0].hp, dead.units[0].shield), (0, 0))

    def test_upgrade_keeps_missing_hp_and_delays_regeneration_one_second(self):
        f = setup(board(item("belt"), item("upgrade_belt", 0.25)), Encounter)
        u = f.units[0]
        u.hp -= 500
        for unit in f.units:
            unit.stun = 100
        target = setup(board(item("visage")), Encounter).units[0]
        for tick in range(1, HZ + 1):
            f.step(tick)
            self.assertEqual(u.maximum, target.maximum)
            self.assertEqual(u.maximum - u.hp, 500)
        self.assertEqual((u.extra_reduction, u.regen, u.missing_hp_regen), (10, 2, 2))
        f.step(HZ + 1)
        self.assertEqual(u.maximum - u.hp, 490)
        self.assertEqual(u.next_regen, 2 * HZ + 1)

    def test_mix_is_optional_team_scoped_and_does_not_use_a_slot(self):
        row = board(
            item("visage"),
            item("promised_vow"),
            item("promised_vow"),
            left=[[20, 1, 2], [9, 2, 23], [37, 1, 21]],
            left_health_db=10,
        )
        a, b, c, enemy = setup(row).units
        self.assertEqual(
            (a.mix_health, b.mix_health, c.mix_health, enemy.mix_health), (16, 8, 16, 0)
        )
        self.assertEqual((a.maximum, a.growth), (2325, 177))
        self.assertEqual(setup({**row, "left_health_db": 0}).units[0].mix_health, 0)
        other = setup(board(right=row["left"], right_health_db=10))
        self.assertEqual([u.mix_health for u in other.units], [0, 0, 16, 8, 16])

    def test_heart_bias_is_never_inferred_from_the_board(self):
        row = board(right=[[3, 1, 25], [9, 2, 4], [18, 1, 27]])
        self.assertFalse(any(u.health_bias for u in setup(row).units))
        f = setup({**row, "right_heart_bias": 9})
        self.assertEqual([i for i, u in enumerate(f.units) if u.health_bias], [3])
        for u in f.units:
            u.stun = 100
        holder = f.units[3]
        holder.hp -= 500
        before = holder.hp
        for tick in range(1, 4 * HZ):
            f.step(tick)
        self.assertEqual(holder.hp, before)
        f.step(4 * HZ)
        self.assertEqual(holder.hp - before, (holder.maximum + 500) * 4 // 100)
        holder.hp = 0
        f.step(8 * HZ)
        self.assertEqual(holder.hp, 0)

    def test_attack_stacks_count_launches_not_extra_damage_packets(self):
        f = setup(board(item("flickerblades", cell=27, side="right")), Encounter)
        u = f.units[2]
        u.target = 0
        speed = TABLE[u.key].speed
        self.assertEqual((u.tempo, u.potency), (speed + round(speed * 0.2), 110))
        start = u.tempo
        for n in range(1, 8):
            f.basic(2)
            self.assertEqual(u.flicker_attacks, n)
            self.assertEqual(u.tempo, start + round(speed * n * 4 / 100))
            self.assertEqual((u.damage_bonus, u.potency), (2 * (n // 3), 110 + 2 * (n // 3)))

    def test_future_equipment_does_not_change_opening_forecasts(self):
        start = board(item("belt"))
        later = board(item("belt"), item("upgrade_belt", 3.5), item("promised_vow", 1.75))
        opts = {
            "seeds": 4,
            "model": "client",
            "opening_only": True,
            "timings": True,
            "outcomes": True,
        }
        forecast = probe([start], **opts)
        self.assertEqual(probe([later], **opts), forecast)
        case = calibrate([later], seeds=4, model="client")["cases"][0]
        self.assertEqual(case["excluded_late_gear"], 2)
        for key in ("signed_counts", "seconds_mean", "dealt_mean"):
            self.assertEqual(case[key], forecast["cases"][0][key])

    def test_invalid_measurements_are_rejected(self):
        for row in (
            board(item("upgrade_belt")),
            board(item("belt"), item("upgrade_belt", 1, 23)),
            board(item("belt"), item("visage"), item("upgrade_belt", 2)),
            board(item("belt"), item("belt")),
            board(item("vow"), item("promised_vow")),
            board(item("promised_vow"), item("vest"), item("upgrade_vest", 1)),
            board(item("belt"), item("vow"), item("vow"), item("vow")),
            board(item("health_mix")),
            board(left_health_db=True),
            board(left_health_db=7),
            board(left_health_db=10),
            board(left_health_db=10, left=[[20, 1, 2], [20, 1, 3]]),
            board(item("health_bias")),
            board(left_heart_bias=9),
            board(left_heart_bias=True),
            board(left_heart_bias=9, left=[[9, 1, 2], [18, 1, 5], [18, 2, 7]]),
            board(left_heart_bias=9, left=[[3, 1, 2], [18, 1, 5], [41, 1, 7]]),
            board(left_heart_bias=3, left=[[3, 1, 2], [18, 1, 5], [9, 1, 7]]),
            board(left_heart_bias=9, left=[[9, 2, 4], [9, 1, 2], [18, 1, 5], [3, 1, 7]]),
        ):
            with self.subTest(row=row), self.assertRaises(ValueError):
                setup(row)
