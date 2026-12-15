import json
import unittest
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory
from unittest.mock import patch

from s19sim.__main__ import main
from s19sim.approach import ApproachStudy, approach, within
from s19sim.arena import DIST, NEIGHBORS
from s19sim.calibration import calibrate
from s19sim.duel import HZ, Packet, _side
from s19sim.gear import Equip
from s19sim.mechanics import STUDIES, CarryStudy, CombinedStudy, RecoveryStudy, ReleaseStudy
from s19sim.ordered import ClientEncounter, ClientEncounterV3
from s19sim.probe import _board, _loadout, probe
from s19sim.rulecheck import _scene


def opening():
    return {
        "id": "test",
        "game": "A",
        "round": "2-2",
        "split": "development",
        "patch": "19.1C",
        "left": [[20, 1, 2], [25, 1, 21], [7, 2, 22], [9, 1, 23]],
        "right": [[9, 2, 4], [45, 1, 19], [3, 1, 25], [18, 1, 27]],
        "gear": [
            {"item": name, "side": "left", "cell": 2}
            for name in ("belt", "promised_vow", "promised_vow")
        ],
    }


def encounter(cls=CombinedStudy, row=None, seed=0):
    row = row or opening()
    left, right = _board(row["left"]), _board(row["right"])
    rng = Random(seed)
    teams = [
        _side(board, reverse, 2, (), 100, frozenset(), rng, fighter_percent=cls.fighter_percent(2))
        for board, reverse in ((left, False), (right, True))
    ]
    f = cls(*teams, rng, _loadout(row, left, right), [])
    f.damage_log = []
    return f


class ApproachTests(unittest.TestCase):
    def test_diagonal_limit_and_rotation(self):
        self.assertEqual(DIST[38][5], DIST[38][6])
        self.assertTrue(within(38, 5, 4))
        self.assertFalse(within(38, 6, 4))
        for a in range(56):
            for b in range(56):
                self.assertEqual(within(a, b, 4), within(55 - a, 55 - b, 4))
                self.assertEqual(within(a, b, 1), DIST[a][b] <= 1)

    def test_blocked_destinations_and_mirrored_detour(self):
        sealed = frozenset({0, 30, *NEIGHBORS[30]})
        self.assertIsNone(approach(0, 30, 1, sealed, False))
        blocked = frozenset({0, 7, 15, 30})
        cost, hop = approach(0, 30, 1, blocked, False)
        self.assertIn(hop, NEIGHBORS[0])
        self.assertNotIn(hop, blocked)
        flipped = frozenset(55 - x for x in blocked)
        self.assertEqual((cost, 55 - hop), approach(55, 25, 1, flipped, True))

    def test_in_range_target_stays_until_unavailable(self):
        f = _scene(ApproachStudy, ((25, 0),), ((9, 6), (10, 4)))
        u = f.units[0]
        u.target = 1
        occupied = {x.cell for x in f.units}
        self.assertIsNone(f.aim(0, [2, 1], occupied))
        self.assertEqual(u.target, 1)
        f.aim(0, [2], occupied)
        self.assertEqual(u.target, 2)
        f.aim(0, [], occupied)
        self.assertEqual(u.target, -1)

    def test_route_emerges_from_the_deployment(self):
        f = encounter()
        for tick in range(1, 9):
            f.step(tick)
        self.assertEqual([u.cell for u in f.units], [30, 49, 50, 31, 23, 22, 29, 0])
        self.assertEqual(f.units[6].target, 0)

    def test_rotation_and_input_order_preserve_a_full_trace(self):
        row = opening()
        reverse = {
            **row,
            "left": row["right"][::-1],
            "right": row["left"][::-1],
            "gear": [{**g, "side": "right"} for g in row["gear"]],
        }
        for seed in range(3):
            a, b = encounter(seed=seed), encounter(row=reverse, seed=seed)
            self.assert_rotated_trace(a, b)

    def test_seeded_rotations_include_duplicates_and_unequal_teams(self):
        rng = Random(15012)
        roster = (3, 4, 5, 6, 7, 9, 10, 12, 13, 18, 19, 20, 21, 24, 25, 32, 37, 45)

        def lineup():
            cells = rng.sample(range(28), rng.randint(2, 6))
            return [[rng.choice(roster), rng.choice((1, 2)), c] for c in cells]

        for seed in range(120):
            left, right = lineup(), lineup()
            for profile in ("compound", "timeline", "cadence", "projected"):
                with self.subTest(seed=seed, profile=profile):
                    engine = STUDIES[profile]
                    a = encounter(engine, {"left": left, "right": right}, seed)
                    b = encounter(engine, {"left": right[::-1], "right": left[::-1]}, seed)
                    self.assert_rotated_trace(a, b)

    def assert_rotated_trace(self, a, b):
        for tick in range(1, a.limit + 1):
            a.step(tick)
            b.step(tick)
            live = [u.cell for u in a.units if u.hp]
            self.assertEqual(len(live), len(set(live)))
            self.assertTrue(all(cell in range(56) for cell in live))
            for u, v in zip(a.units, reversed(b.units), strict=True):
                self.assertTrue(0 <= u.hp <= u.maximum and min(u.mana, u.shield) >= 0)
                self.assertEqual(
                    (u.cell, u.hp, u.mana, u.shield), (55 - v.cell, v.hp, v.mana, v.shield)
                )
            if not a.available(0) or not a.available(1):
                break


class ResourceTests(unittest.TestCase):
    def test_compound_scaling_starts_only_in_overtime_and_leaves_sustain_alone(self):
        a, b = (_scene(STUDIES[k]) for k in ("nearby", "compound"))
        for scene in (a, b):
            for u in scene.units:
                u.stun = scene.limit + 1
        for tick in range(1, a.overtime + 30):
            a.step(tick)
            b.step(tick)
            self.assertEqual(a.units[0].sustain, b.units[0].sustain)
            if tick <= a.overtime + 4:
                self.assertEqual(a.overtime_scale(101), b.overtime_scale(101))
            if tick == a.overtime + 5:
                self.assertEqual((a.overtime_damage(101), b.overtime_damage(101)), (121, 122))
        self.assertEqual(b.units[0].sustain, 30)
        self.assertEqual(b.overtime_damage(1000), 2143)

    def test_solo_bias_only_scales_the_explicit_recipient(self):
        row = {**opening(), "right_heart_bias": 9}
        regular = encounter(row=row)
        stronger = encounter(row={**row, "right_big_solo": True})
        self.assertEqual([i for i, u in enumerate(stronger.units) if u.solo_bias], [4])
        a, b = regular.units[4], stronger.units[4]
        self.assertEqual((a.maximum, b.maximum), (1768, 1935))
        self.assertEqual(
            (b.base_health - a.base_health, b.damage_bonus - a.damage_bonus, b.crit - a.crit),
            (112, 10, 15),
        )
        for i in (0, 1, 2, 3, 5, 6, 7):
            self.assertEqual(regular.units[i], stronger.units[i])
        reverse = encounter(
            row={
                "left": row["right"],
                "right": row["left"],
                "left_heart_bias": 9,
                "left_big_solo": True,
            }
        )
        self.assertEqual(reverse.units[0].maximum, b.maximum)
        self.assertFalse(reverse.units[7].solo_bias)

    def test_solo_requires_a_known_holder_and_single_choice_threshold(self):
        base = {**opening(), "right_big_solo": True}
        for row in [
            base,
            {**base, "right_heart_bias": 9, "right_big_solo": 1},
            {**base, "right_heart_bias": 9, "right": [*base["right"], [41, 1, 2], [51, 1, 3]]},
            {**base, "right_heart_bias": 9, "right": base["right"][:2]},
            {**opening(), "gear": [{"item": "solo_health_bias", "side": "right", "cell": 4}]},
        ]:
            with self.subTest(row=row), self.assertRaises((ValueError, TypeError)):
                encounter(row=row)

    def test_solo_keeps_later_belt_upgrade_separate(self):
        row = {**opening(), "right_big_solo": True, "right_heart_bias": 9}
        row["gear"].extend(
            {"side": "right", "cell": 4, "item": item, "second": t}
            for item, t in (("belt", 1.75), ("upgrade_belt", 3.5))
        )
        f = encounter(row=row)
        holder = f.units[4]
        by_tick = {}
        for tick in range(1, 33):
            f.step(tick)
            by_tick[tick] = holder.maximum
        self.assertEqual([by_tick[i] for i in (6, 16, 32)], [1935, 2384, 2624])
        strict = probe([row], seeds=5, model="client", combat_study="combined", opening_only=True)
        start = probe(
            [{**row, "gear": row["gear"][:3]}],
            seeds=5,
            model="client",
            combat_study="combined",
            opening_only=True,
        )
        self.assertEqual(strict, start)

    def test_carry_changes_only_the_attack_clock_during_caster_lock(self):
        observations = []
        for cls in (CombinedStudy, CarryStudy):
            f = _scene(cls, ((7, 0),))
            u = f.units[0]
            u.charge = 389
            f.begin_cast(0, 1)
            observations.append((u.charge, f.can_charge(u), u.mana, u.action_lock))
        self.assertEqual(observations[0][:2], (CombinedStudy.initial_charge, False))
        self.assertEqual(observations[1][:2], (389, True))
        self.assertEqual(observations[0][2:], observations[1][2:])

    def test_first_guard_tier_adds_the_shared_aura_once(self):
        team = ((6, 2), (4, 1), (21, 0), (7, 22))
        old = _scene(ClientEncounterV3, right=team)
        new = _scene(CombinedStudy, right=team)
        self.assertEqual([u.guard_aura for u in old.units[1:]], [22, 22, 22, 15])
        self.assertEqual([u.guard_aura for u in new.units[1:]], [37, 37, 37, 15])
        new.damage_log = []
        for target, packet in ((1, 120), (1, 105), (3, 160)):
            new.resolve(Packet(0, target, packet, True))
        self.assertEqual([h.mitigated for h in new.damage_log], [67, 59, 85])
        for j in (1, 2, 3):
            new.units[j].hp = 0
            new.eliminated(j)
        self.assertEqual((new.units[4].guard, new.units[4].resist), (25, 25))
        new.refresh_aura(1)
        self.assertEqual(new.units[4].guard_aura, 0)

    def test_single_item_stack_per_observed_release_without_attack_mana(self):
        for engine, after in ((ReleaseStudy, 6), (ClientEncounter, 5)):
            f = _scene(engine, ((13, 0),))
            u = f.units[0]
            u.equip("flickerblades", 0)
            for _ in range(5):
                f.stack_flicker(u)
            u.mana = u.cap
            f.begin_cast(0, 1)
            self.assertEqual((u.flicker_attacks, u.mana), (after, 0))
            self.assertEqual(u.potency, 110 + 2 * (after // 3))
            self.assertEqual(f.pending, {})

    def test_ceiling_preserves_missing_health_and_recomputes_growth(self):
        for name, db, expected in (("belt", False, (1869, 2032)), ("visage", True, (2326, 2503))):
            row = opening()
            row["gear"][0]["item"] = name
            if db:
                row["left_health_db"] = 10
                row["left"][1][0] = 37
            f = encounter(RecoveryStudy, row)
            u = f.units[0]
            self.assertEqual(u.maximum, expected[0])
            u.hp -= 300
            f.begin_cast(0, 4)
            self.assertEqual((u.maximum, u.hp), (expected[1], expected[1] - 300))
            u.update_health(2)
            self.assertEqual((u.maximum, u.hp), (expected[1], expected[1] - 300))
        self.assertEqual(encounter(ClientEncounter).units[0].maximum, 1868)

    def test_two_distinct_members_and_no_double_counting(self):
        f = encounter(RecoveryStudy)
        self.assertEqual([u.regen for u in f.units[:4]], [3, 5, 5, 1])
        duplicate = _scene(RecoveryStudy, ((7, 0), (7, 1)))
        self.assertEqual([u.regen for u in duplicate.units[:2]], [2, 2])

    def test_regeneration_fills_after_the_action_and_cast_starts_next_tick(self):
        f = _scene(RecoveryStudy, ((7, 0),))
        u = f.units[0]
        u.mana, u.fraction = u.cap - 1, 50
        f.step(1)
        self.assertEqual(u.mana, u.cap)
        f.step(2)
        self.assertEqual(u.mana, 0)
        self.assertFalse(u.first_cast)

    def test_two_threshold_crossings_spend_one_shield_each(self):
        f = encounter(RecoveryStudy)
        u = f.units[0]
        u.hp, u.maximum, u.mana = 401, 1000, 0
        hit = Packet(4, 0, 5, False, burn=True)
        f.resolve(hit)
        self.assertEqual((u.hp, u.shield, u.emergency_shield, u.mana), (396, 200, 1, 21))
        f.resolve(hit._replace(raw=202))
        self.assertEqual((u.hp, u.shield, u.emergency_shield), (394, 0, 1))
        u.restore(10, f.now)
        f.resolve(hit)
        self.assertEqual((u.hp, u.shield, u.emergency_shield), (399, 200, 0))

    def test_immediate_self_heal_precedes_delayed_damage(self):
        f = encounter()
        f.now = 1
        u = f.units[0]
        u.target, u.first_cast, u.growth, u.hp = 4, False, 0, 47
        f.cast(0, [4, 5, 6, 7])
        self.assertEqual((u.mana, u.hp), (0, 347))
        self.assertEqual(min(f.pending), 4)

    def test_periodic_heal_respects_liveness_and_cap(self):
        f = encounter(row={**opening(), "right_heart_bias": 9})
        for u in f.units:
            u.stun = 200
        v = f.units[4]
        v.hp = v.maximum // 2
        before = v.hp
        f.step(4 * HZ - 1)
        self.assertEqual(v.hp, before)
        f.step(4 * HZ)
        self.assertEqual(v.hp, before + (2 * v.maximum - before) * 4 // 100)
        v.hp = v.maximum - 1
        f.step(8 * HZ)
        self.assertEqual(v.hp, v.maximum)
        v.hp = 0
        f.step(12 * HZ)
        self.assertEqual(v.hp, 0)


class TimelineTests(unittest.TestCase):
    def test_only_the_grant_crossing_capacity_can_carry(self):
        f = encounter(STUDIES["timeline"])
        u = f.units[1]
        u.mana = u.cap - 1
        u.gain(250, 1)
        u.gain(800, 1)
        u.gain(700, 2, from_damage=True)
        self.assertEqual((u.mana, u.overflow, u.fraction), (u.cap, 1, 50))
        f.begin_cast(1, 4)
        self.assertEqual((u.mana, u.overflow, u.fraction), (1, 0, 50))
        u.gain(500, u.lock - 1)
        self.assertEqual((u.mana, u.fraction), (1, 50))

    def test_incoming_damage_finishes_bar_before_attack_grant(self):
        for name, expected in (("timeline", 0), ("compound", 8)):
            f = encounter(STUDIES[name])
            u = f.units[0]
            u.mana, u.fraction, u.regen, u.mana_gain_percent = u.cap - 1, 70, 0, 0
            f.attack_mana(0, 500)
            f.pending[1] = [Packet(4, 0, 100, False, burn=True)]
            for v in f.units:
                v.stun = 5
            f.step(1)
            self.assertEqual((u.mana, u.overflow), (u.cap, expected))
            if name == "timeline":
                self.assertEqual(u.fraction, 0)
                self.assertFalse(f.pending_mana)

    def test_fractional_damage_survives_resistance_change_but_never_moves_to_another_unit(self):
        f = encounter(STUDIES["timeline"])
        self.assertEqual(f.damage_points(0, 5, 3), 1)
        self.assertEqual(f.damage_points(0, -11, 3), 1)
        self.assertEqual(f.damage_points(1, 4, 3), 1)
        self.assertEqual(f.damage_points(0, 8, 6), 2)
        self.assertEqual(f.damage_points(0, 4, 3), 1)
        self.assertEqual(f.damage_points(1, 5, 3), 2)

    def test_post_mitigation_points_are_conserved_through_shield_and_burn(self):
        f = encounter(STUDIES["timeline"])
        u = f.units[3]
        u.shield, u.resist = 16, 30
        before = u.hp
        for i in range(13):
            f.resolve(Packet(4, 3, 18, True))
            if i == 3:
                f.resolve(Packet(4, 3, 3, False, burn=True))
        self.assertEqual((u.shield, before - u.hp), (0, 180 + 3 - 16))
        self.assertEqual(sum(h.mitigated for h in f.damage_log), 183)
        self.assertEqual([h.displayed for h in f.damage_log], [13] * 4 + [3] + [13] * 9)
        for h in f.damage_log:
            self.assertEqual(h.absorbed + h.hp_lost + h.overkill, h.mitigated)

    def test_beam_reallocates_once_if_either_branch_is_lost_in_flight(self):
        for gone in (1, 2):
            f = _scene(STUDIES["timeline"], ((25, 21),), ((20, 0), (10, 1)))
            f.damage_log, f.trigger, f.now = [], "cast", 2
            f.emit_spell(0, [1, 2], 1, f.ability(25), 300)
            self.assertEqual(list(f.pending), [5])
            f.units[gone].hp = 0
            f.units[3 - gone].resist = 87
            f.now = 5
            f.settle_hits(f.pending.pop(5))
            self.assertEqual(len(f.damage_log), 1)
            h = f.damage_log[0]
            self.assertEqual((h.launched, h.tick, h.trigger), (2, 5, "cast"))
            self.assertEqual((h.target, h.packet, h.mitigated), (3 - gone, 460, 245))

    def test_overtime_split_uses_two_defenses_and_no_third_hit_on_primary_death(self):
        f = _scene(STUDIES["timeline"], ((25, 21),), ((20, 0), (10, 1)))
        f.damage_log, f.trigger, f.now = [], "cast", 2
        f.units[1].hp = 1
        f.units[1].resist, f.units[2].resist = 50, 35
        f.emit_spell(0, [1, 2], 1, f.ability(25), 300)
        f.now, f.speed_bonus = 5, 60
        f.settle_hits(f.pending.pop(5))
        self.assertEqual([(h.target, h.mitigated) for h in f.damage_log], [(1, 354), (2, 209)])

    def test_no_recipients_and_no_logging(self):
        f = _scene(STUDIES["timeline"], ((25, 21),), ((20, 0),))
        f.now = 1
        f.emit_spell(0, [1], 1, f.ability(25), 300)
        f.units[1].hp = 0
        f.now = 4
        f.settle_hits(f.pending.pop(4))
        self.assertEqual(f.units[0].dealt, 0)
        a, b = (encounter(STUDIES["timeline"]) for _ in range(2))
        b.damage_log = None
        for tick in range(1, a.limit + 1):
            a.step(tick)
            b.step(tick)
            self.assertEqual(a.units, b.units)
            if not a.available(0) or not a.available(1):
                break
        self.assertEqual(a.events, b.events)


class CadenceTests(unittest.TestCase):
    def test_front_line_impact_moves_without_shortening_the_mana_lock(self):
        for name, delay in (("timeline", 3), ("cadence", 2), ("projected", 2)):
            f = encounter(STUDIES[name])
            f.now, f.trigger = 4, "cast"
            f.begin_cast(0, 4)
            f.queue_spell(Packet(0, 4, 120, True), round(f.ability(20).delay * HZ))
            self.assertEqual(f.units[0].lock, 9)
            self.assertEqual(list(f.pending), [4 + delay])
            self.assertEqual(f.pending[4 + delay][0].launched, 4)

    def test_item_grant_belongs_only_to_the_filling_hit_and_is_released_once(self):
        for initial, expected in ((89, 21), (90, 0), (80, 14)):
            f = encounter(STUDIES["cadence"])
            f.now = 1
            for u in f.units:
                u.stun = 100
            u = f.units[0]
            u.hp, u.maximum, u.growth, u.regen, u.mana = 430, 1000, 0, 0, initial
            f.resolve(Packet(4, 0, 55, False, burn=True))
            self.assertEqual((u.mana, u.overflow, u.shield), (90, expected, 200))
            f.begin_cast(0, 4)
            for tick in range(2, u.lock):
                f.step(tick)
                self.assertEqual(u.mana, 0)
            f.step(u.lock)
            f.step(u.lock + 1)
            self.assertEqual(u.mana, expected)
            self.assertFalse(f.locked_mana)

    def test_projected_shield_only_changes_the_trigger(self):
        for name, expected in (("cadence", 0), ("projected", 200)):
            f = encounter(STUDIES[name])
            u = f.units[0]
            u.hp, u.maximum = 505, 1000
            f.resolve(Packet(4, 0, 140, False))
            self.assertEqual((u.hp, u.shield), (434, expected))
            self.assertEqual(f.damage_log[-1].absorbed, 0)
            if expected:
                f.resolve(Packet(4, 0, 155, True))
                self.assertEqual((u.hp, u.emergency_shield), (434, 1))
                f.resolve(Packet(4, 0, 2000, True))
                self.assertEqual((u.hp, u.shield, u.emergency_shield), (0, 0, 1))

    def test_timed_upgrade_removes_component_and_keeps_the_intermediate_cap(self):
        for loss in (10, 400):
            row = {**opening(), "right_heart_bias": 9, "right_big_solo": True}
            f = encounter(STUDIES["cadence"], row)
            v = f.units[4]
            others = [x.maximum for x in f.units]
            self.assertEqual(v.maximum, 1935)
            f.now = 7
            f.equip(Equip(7, 4, "belt"))
            self.assertEqual(v.maximum, 2160)
            v.hp -= loss
            f.now = 14
            f.equip(Equip(14, 4, "upgrade_belt"))
            self.assertEqual(v.maximum, 2384)
            self.assertEqual(v.hp, 2384 - max(0, loss - 225))
            self.assertEqual((v.next_regen, v.regen, v.extra_reduction), (18, 2, 10))
            for i, u in enumerate(f.units):
                if i != 4:
                    self.assertEqual(u.maximum, others[i])

    def test_two_pulses_per_second_only_for_the_transformed_aura(self):
        for key, ticks in ((45, [2, 4, 6, 8]), (4, [4, 8])):
            f = _scene(STUDIES["cadence"], ((key, 3),))
            f.damage_log = []
            a, b = f.units
            a.stun = b.stun = 100
            a.pulse, b.mana, b.regen = 20, 0, 0
            for tick in range(1, 9):
                f.step(tick)
            self.assertEqual([h.tick for h in f.damage_log], ticks)
            self.assertEqual(b.mana, 0)
            f.resolve(Packet(0, 1, 100, True))
            self.assertGreater(b.mana, 0)

    def test_follow_up_contact_keeps_odd_remainder_and_uses_half_second_gap(self):
        f = encounter(STUDIES["cadence"])
        f.now = 8
        f.burst(Packet(3, 4, 169, False), 2, 2)
        self.assertEqual([(t, q[0].raw) for t, q in f.pending.items()], [(10, 84), (12, 85)])

    def test_cumulative_clock_rounding_and_shared_travel_time(self):
        f = _scene(STUDIES["projected"], ((13, 0),), ((9, 0), (10, 2)))
        u = f.units[0]
        u.target = 1
        u.cell, f.units[1].cell, f.units[2].cell = 31, 0, 30
        duration = 0
        for n in range(1, 11):
            f.state[0].casts = n
            f.now = n * HZ
            f.begin_cast(0, 1)
            duration += u.lock - f.now
            self.assertTrue(0 <= duration * 5 - n * 3 * HZ < 5)
        f.queue_spell(Packet(0, 1, 155, True), 1)
        f.queue_spell(Packet(0, 2, 70, True), 1)
        self.assertEqual(list(f.pending), [f.now + 2])
        self.assertEqual(len(f.pending[f.now + 2]), 2)


class PacketTests(unittest.TestCase):
    def test_nearby_bounds_second_branch_around_primary_not_source(self):
        for name in ("carry", "nearby"):
            f = encounter(STUDIES[name])
            f.units[1].cell = 51
            f.units[4].cell = 23
            f.units[6].cell = 2
            f.units[7].cell = 0
            self.assertEqual(DIST[23][2], 3)
            self.assertEqual(DIST[23][0], 4)
            self.assertEqual(
                list(f.distribute(1, [4, 6], 4, f.ability(25), 300)), [(4, 300), (6, 160)]
            )
            other = list(f.distribute(1, [4, 7], 4, f.ability(25), 300))
            self.assertEqual(other, [(4, 300)] if name == "nearby" else [(4, 300), (7, 160)])

    def test_beam_keeps_primary_even_with_two_closer_targets(self):
        f = encounter()
        for tick in range(1, 9):
            f.step(tick)
        targets = list(f.distribute(1, [5, 6, 4, 7], 4, f.ability(25), 300))
        self.assertEqual(targets, [(4, 300), (6, 160)])
        self.assertEqual(list(f.distribute(1, [4], 4, f.ability(25), 300)), [(4, 300)])

    def test_line_only_hits_collinear_cells(self):
        f = encounter()
        f.units[5].cell, f.units[6].cell = 17, 16
        self.assertEqual(
            list(f.distribute(0, [4, 5, 6], 4, f.ability(20), 120)), [(4, 120), (5, 120)]
        )

    def test_same_opening_distinct_release_times(self):
        f = encounter()
        for tick in range(1, 23):
            f.step(tick)
        self.assertEqual(
            [e.tick for e in f.events if e.kind == "cast" and e.index in (1, 2)], [17, 17]
        )
        delays = {
            j: [h.tick - h.launched for h in f.damage_log if h.trigger == "cast" and h.source == j]
            for j in (1, 2)
        }
        self.assertEqual(delays, {1: [4, 4], 2: [2, 3, 4]})
        self.assertEqual(ClientEncounter.clocks[25].effect, 1)
        self.assertEqual(ReleaseStudy.clocks[25].effect, 4)

    def test_shared_packet_is_conserved_and_reselects_on_death(self):
        f = _scene(CombinedStudy, ((37, 21),), ((20, 0), (10, 1)))
        f.damage_log, f.trigger, f.now = [], "cast", 2
        f.emit_spell(0, [1, 2], 1, f.ability(37), 577)
        self.assertEqual(sorted(f.pending), [6, 8, 10, 12, 14, 16])
        for tick in sorted(f.pending):
            if tick == 8:
                f.units[1].hp = 0
            f.now = tick
            f.settle_hits(f.pending[tick])
        self.assertEqual(sum(h.packet for h in f.damage_log), 577)
        self.assertEqual({h.target for h in f.damage_log if h.tick > 6}, {2})
        self.assertEqual({h.launched for h in f.damage_log}, {2})

    def test_logging_is_read_only(self):
        row = {**opening(), "left": [[37, 1, 21], [7, 2, 20]], "gear": []}
        a, b = encounter(row=row), encounter(row=row)
        b.damage_log = None
        for tick in range(1, 90):
            a.step(tick)
            b.step(tick)
            self.assertEqual([u.frame() for u in a.units], [u.frame() for u in b.units])


class StudyBoundaryTests(unittest.TestCase):
    def test_client_only_and_rejects_mixed_studies(self):
        for name in STUDIES:
            with self.assertRaises(ValueError):
                probe([opening()], 1, model="roles-v3", combat_study=name)
            with self.assertRaises(ValueError):
                calibrate([{**opening(), "patch": "19.1B"}], 1, model="client", combat_study=name)
        with self.assertRaises(ValueError):
            calibrate([opening()], 1, model="client", combat_study="recovery", timing_study="fixed")
        with self.assertRaises(ValueError):
            probe([opening()], 1, model="client", combat_study="undocumented")

    def test_deployment_does_not_learn_from_future_inputs(self):
        row = opening()
        late = {"item": "belt", "side": "right", "cell": 4, "second": 2}
        annotated = {**row, "gear": [*row["gear"], late], "observed": {"signed": -4}}
        for name in STUDIES:
            options = {"model": "client", "combat_study": name}
            a = probe([row], 2, opening_only=True, outcomes=True, **options)
            b = calibrate([annotated], 2, **options)
            self.assertEqual(a["combat_study"], b["combat_study"])
            self.assertEqual(b["cases"][0]["excluded_late_gear"], 1)
            for field in ("signed_counts", "dealt_mean", "seconds_mean"):
                self.assertEqual(a["cases"][0][field], b["cases"][0][field])

    def test_cli_runs_both_commands_and_defaults_are_unchanged(self):
        self.assertNotIn("combat_study", probe([opening()], 1, model="client"))
        with TemporaryDirectory() as folder:
            path = Path(folder) / "board.json"
            path.write_text(json.dumps([opening()]), encoding="utf-8")
            for command, opts in (("probe", ["--lineups", "--opening-only"]), ("calibrate", [])):
                argv = [
                    "s19sim",
                    command,
                    str(path),
                    "--seeds",
                    "1",
                    "--combat-study",
                    "combined",
                    *opts,
                ]
                with patch("sys.argv", argv), redirect_stdout(StringIO()) as output:
                    main()
                self.assertEqual(json.loads(output.getvalue())["combat_study"], "combined")
