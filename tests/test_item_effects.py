"""Synthetic checks of triggered gear, independent of the recording results."""

import unittest
from random import Random

from s19sim import Piece
from s19sim.duel import HZ, Packet, _side
from s19sim.gear import ITEMS, Equip
from s19sim.item_effects import REACTIVE
from s19sim.ordered import ClientEncounter
from s19sim.season import SeasonEncounter
from s19sim.validation.opening_check import GEAR


def setup(*gear, key=27, enemy=7):
    def side(k, right):
        return _side(
            (Piece(k, 1, 3),),
            right,
            4,
            (),
            100,
            frozenset(),
            Random(1),
            roster=ClientEncounter.roster,
        )

    result = SeasonEncounter(
        side(key, False), side(enemy, True), Random(1), tuple(Equip(0, 0, name) for name in gear)
    )
    result.damage_log = []
    return result


def strike(f, damage, basic=False):
    f.resolve(Packet(1, 0, damage, False, basic=basic))


class ReactiveItemTests(unittest.TestCase):
    def test_mappings_and_bonus_points_scale_once_even_after_growth(self):
        self.assertLessEqual(REACTIVE, ITEMS.keys())
        self.assertLessEqual(REACTIVE, set(GEAR.values()))
        self.assertEqual(GEAR["DA_IonicSpark19_Emblem"], "ionic_emblem")
        for gear in [("deathcap", "deathblade", "hand"), ("hand", "deathblade", "deathcap")]:
            u = setup(*gear).units[0]
            for _ in range(5):
                u.reactions.scale(u)
            self.assertEqual((u.potency, u.damage_bonus), (210, 110))
            u.potency += 20
            u.hp = u.maximum // 2
            u.sync_hand()
            u.reactions.scale(u)
            self.assertEqual((u.potency, u.damage_bonus), (212, 89))

    def test_one_shot_edge_drops_focus_and_recovers_missing_hp(self):
        f = setup("edge_of_night")
        u, enemy = f.units
        u.guard = 0
        enemy.target = 0
        u.hp = u.maximum * 40 // 100 + 1
        u.weakened_until = u.stun = u.shred_until = u.sunder_until = 30
        u.burn_source = 1
        u.burn_end = 80
        f.marked_until[0] = 30
        strike(f, 1)
        was = u.maximum * 40 // 100
        self.assertEqual(u.hp, was + (u.maximum - was) * 15 // 100)
        self.assertEqual((u.weakened_until, u.stun, u.shred_until, u.sunder_until), (0, 0, 0, 0))
        self.assertEqual((f.marked_until[0], u.burn_source, enemy.target), (0, -1, -1))
        self.assertEqual(f.available(0), [])
        previous = u.hp
        strike(f, 100)
        self.assertEqual(u.hp, previous)
        f.now = HZ
        self.assertEqual(f.available(0), [0])
        strike(f, 100)
        self.assertEqual(u.hp, previous - 100)
        self.assertEqual(u.recovery_until, HZ)

    def test_lethal_packet_does_not_create_a_shield_or_revive(self):
        f = setup("edge_of_night", "sterak", "bloodthirster")
        strike(f, 99999)
        self.assertEqual((f.units[0].hp, f.units[0].shield), (0, 0))

    def test_bloodthirster_threshold_once(self):
        f = setup("bloodthirster")
        u = f.units[0]
        u.guard = 0
        u.hp = u.maximum // 2 + 2
        strike(f, 1)
        self.assertEqual((u.omnivamp, u.shield), (20, 0))
        strike(f, 1)
        self.assertEqual((u.omnivamp, u.shield), (35, u.maximum // 4))
        strike(f, u.shield + 10)
        self.assertEqual((u.omnivamp, u.shield), (35, 0))

    def test_sterak_decays_without_expiring_another_shield(self):
        f = setup("sterak")
        u = f.units[0]
        u.guard = 0
        u.hp = u.maximum * 60 // 100 + 1
        strike(f, 1)
        initial = u.maximum * 40 // 100
        self.assertEqual(u.shield, initial)
        u.deployment_shield(12, 8 * HZ)
        protected = u.temporary_shield
        strike(f, 5)
        for t in range(1, 4 * HZ + 1):
            f.now = t
            u.reactions.tick(f, 0, HZ)
            self.assertEqual(u.shield, protected + max(0, initial - 5 - initial * t // (4 * HZ)))
        self.assertEqual(u.temporary_shield, protected)
        strike(f, protected + 1)
        self.assertEqual(u.shield, 0)

    def test_radiant_variants_keep_distinct_thresholds_and_stats(self):
        f = setup("radiant_sterak", "radiant_hand")
        u = f.units[0]
        self.assertEqual((u.damage_bonus, u.potency, u.omnivamp), (160, 170, 25))
        u.guard = 0
        u.hp = u.maximum * 60 // 100 + 1
        strike(f, 1)
        self.assertEqual((u.shield, u.reactions.decay_ticks), (u.maximum * 80 // 100, 6 * HZ))
        for t in range(1, 6 * HZ + 1):
            f.now = t
            u.reactions.tick(f, 0, HZ)
        self.assertEqual(u.shield, 0)
        f = setup("radiant_stoneplate", "radiant_edge_of_night")
        u = f.units[0]
        self.assertEqual(u.scaling_armor, 2)
        u.hp = u.maximum // 3
        strike(f, 1)
        self.assertEqual(u.maximum, u.hp)

    def test_evenshroud_aura_uses_distance_and_does_not_duplicate_sunder(self):
        f = setup("evenshroud")
        u, v = f.units
        initial_guard = u.guard
        v.guard = 100
        f.resolve(Packet(0, 1, 50, False))
        self.assertEqual(f.damage_log[-1].resistance, 70)
        v.sunder_until = 20
        f.resolve(Packet(0, 1, 50, False))
        self.assertEqual(f.damage_log[-1].resistance, 70)
        v.cell = 0
        f.now = 15 * HZ
        u.reactions.tick(f, 0, HZ)
        f.resolve(Packet(0, 1, 50, False))
        self.assertEqual((u.guard, f.damage_log[-1].resistance), (initial_guard - 15, 100))

    def test_ionic_cast_cost_and_non_stacking_shred(self):
        f = setup("ionic_spark")
        enemy = f.units[1]
        enemy.resist = 100
        enemy.shred_until = 40
        enemy.mana = 40
        f.now = 1
        f.trigger = "cast"
        f.begin_cast(1, 0)
        hit = f.pending.pop(1)[0]
        self.assertEqual((hit.source, hit.target, hit.raw, hit.trigger), (0, 1, 60, "item"))
        f.settle_hits([hit])
        self.assertEqual(f.damage_log[-1].resistance, 70)
        enemy.cell = 0
        enemy.mana = 40
        f.begin_cast(1, 0)
        self.assertFalse(f.pending)

    def test_sunfire_delays_damage_and_only_schedules_one_burn(self):
        f = setup("sunfire")
        u, v = f.units
        self.assertEqual(u.maximum, (u.stats.hp[0] + 150) * 108 // 100)
        f.now = 2 * HZ - 1
        u.reactions.tick(f, 0, HZ)
        self.assertEqual(v.burn_source, -1)
        f.now += 1
        u.reactions.tick(f, 0, HZ)
        self.assertEqual((v.burn_source, v.burn_next, v.burn_end), (0, 3 * HZ, 12 * HZ))

    def test_bramble_cooldown_only_for_basic_attacks(self):
        f = setup("bramble")
        u = f.units[0]
        u.guard = 0
        strike(f, 100)
        self.assertEqual(f.damage_log[-1].hp_lost, 100)
        self.assertFalse(f.pending)
        strike(f, 100, True)
        self.assertEqual(f.damage_log[-1].hp_lost, 95)
        strike(f, 100, True)
        self.assertEqual([h.raw for h in f.pending[1]], [100])
        f.now = 2 * HZ
        strike(f, 100, True)
        self.assertEqual(len(f.pending[2 * HZ + 1]), 1)
