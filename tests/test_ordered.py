import json
import unittest
from contextlib import redirect_stdout
from io import StringIO
from random import Random
from unittest.mock import patch

from s19sim import ROLES_CHEAP_V2, ROLES_CHEAP_V3, ROLES_V2, ROLES_V3, Game, Piece
from s19sim.__main__ import main
from s19sim.arena import DIST
from s19sim.duel import HZ, SWING, Packet
from s19sim.episodes import play, replay
from s19sim.gear import Equip
from s19sim.ordered import OrderedEncounter, duel_v3
from s19sim.policies import make_policy
from s19sim.probe import probe
from s19sim.refined import LIMIT, RefinedEncounter, duel_v2
from s19sim.rulecheck import _scene, audit_rules
from s19sim.rules import thresholds
from s19sim.stats import TABLE


class SimultaneousTests(unittest.TestCase):
    def test_same_tick_lethal_drain_is_not_a_first_player_advantage(self):
        for engine, expected in ((RefinedEncounter, [100, 0]), (OrderedEncounter, [0, 0])):
            for seed in range(12):
                f = _scene(engine, seed=seed)
                for u in f.units:
                    u.hp, u.maximum, u.guard, u.crit, u.omnivamp = 100, 500, 0, 0, 100
                    u.charge, u.attack = SWING, 100
                f.step(1)
                self.assertEqual([u.hp for u in f.units], expected)
                self.assertEqual([u.dealt for u in f.units], [100, 100])

    def test_survivor_drains_only_dealt_damage_not_shields_or_overkill(self):
        for reverse in (False, True):
            f = _scene(OrderedEncounter)
            a, b = f.units
            a.hp, b.hp, b.shield, a.guard, b.guard = 250, 70, 20, 0, 0
            hits = [Packet(0, 1, 110, False, lifesteal=50), Packet(1, 0, 50, False)]
            f.settle_hits(hits[::-1] if reverse else hits)
            self.assertEqual((a.hp, b.hp, a.dealt, b.absorbed), (235, 0, 70, 20))
            self.assertFalse(f.heals)

    def test_separate_ticks_heal_immediately_and_can_prevent_death(self):
        f = _scene(OrderedEncounter)
        for unit in f.units:
            unit.hp, unit.guard, unit.omnivamp = 100, 0, 100
        f.settle_hits([Packet(0, 1, 100, False)])
        self.assertEqual(f.units[0].hp, 200)
        f.settle_hits([Packet(1, 0, 100, False)])
        self.assertEqual([u.hp for u in f.units], [100, 0])

    def test_guard_aura_and_focus_survive_through_the_hit_batch(self):
        for seed in range(24):
            f = _scene(OrderedEncounter, ((6, 2), (21, 3), (14, 21)), ((10, 2), (10, 3)), seed=seed)
            first, last, ally, attacker, other = f.units
            first.hp = 0
            last.hp = 1
            last.target = 3
            attacker.scaling_armor = True
            self.assertEqual(ally.guard_aura, 15)
            start = ally.hp
            f.settle_hits(
                [Packet(3, 1, 300, False), Packet(4, 2, 200, False), Packet(1, 3, 150, False)]
            )
            self.assertEqual(ally.guard_aura, 0)
            self.assertEqual(start - ally.hp, 20000 // (100 + ally.guard + 15))
            self.assertEqual(last.dealt, 15000 // (100 + attacker.guard + 10))
            self.assertEqual(f.attackers(3), 0)
            self.assertEqual(other.dealt, start - ally.hp)
            f.settle_hits([Packet(4, 2, 200, False)])
            self.assertEqual(
                other.dealt, 20000 // (100 + ally.guard + 15) + 20000 // (100 + ally.guard)
            )

    def test_a_living_second_guard_preserves_the_aura(self):
        f = _scene(OrderedEncounter, ((6, 2), (21, 3), (14, 21)))
        f.settle_hits([Packet(3, 0, 5000, True), Packet(3, 2, 15, True)])
        self.assertEqual(f.units[2].guard_aura, 15)

    def test_recovery_skips_subsequent_hits_and_does_not_emit_death(self):
        f = _scene(OrderedEncounter, ((8, 3),))
        f.events = []
        f.now = 3
        f.settle_hits([Packet(1, 0, 3000, False)] * 2)
        u = f.units[0]
        self.assertEqual((u.hp, u.recovery_until), (u.maximum, 3 + HZ))
        self.assertEqual([x.kind for x in f.events], ["recover"])


class MovementAndTimingTests(unittest.TestCase):
    def test_move_arbitration_is_independent_of_claim_order_and_noncontested_moves(self):
        for seed in range(20):

            def result(invert, seed=seed):
                f = _scene(OrderedEncounter, ((10, 2), (10, 3), (10, 6)), seed=seed)
                f.settle_moves({26: [2], 23: [1, 0]} if invert else {23: [0, 1]})
                cells = [u.cell for u in f.units]
                self.assertEqual(cells.count(23), 1)
                self.assertEqual(len(set(cells)), len(cells))
                return cells[:2]

            self.assertEqual(result(True), result(False))

    def test_unrelated_rolls_cannot_shift_basic_spell_or_counter_draws(self):
        a, b = (_scene(OrderedEncounter) for _ in range(2))
        for _ in range(80):
            b.counter_gain(1)
            b.critical(1)
            b.critical(1, spell=True)
            b.movement.random()
            b.impacts.random()
            self.assertEqual(a.counter_gain(0), b.counter_gain(0))
            self.assertEqual(a.critical(0), b.critical(0))
            self.assertEqual(a.critical(0, spell=True), b.critical(0, spell=True))

    def test_already_in_range_keeps_target_until_it_is_unavailable(self):
        f = _scene(OrderedEncounter, ((14, 16),), ((2, 4), (9, 5)))
        shooter, a, b = f.units
        self.assertEqual(DIST[shooter.cell][a.cell], DIST[shooter.cell][b.cell])
        shooter.target = 1
        occupied = {u.cell for u in f.units}
        self.assertIsNone(f.aim(0, [1, 2], occupied))
        self.assertEqual(shooter.target, 1)
        a.hp = 0
        self.assertIsNone(f.aim(0, [2], occupied))
        self.assertEqual(shooter.target, 2)

    def test_ranged_basic_travel_does_not_delay_melee_or_spells(self):
        f = _scene(OrderedEncounter, ((16, 21), (10, 3)))
        archer, tank, enemy = f.units
        archer.target = tank.target = 2
        self.assertEqual(DIST[archer.cell][enemy.cell], 5)
        f.basic(0)
        f.basic(1)
        f.queue_spell(Packet(0, 2, 50, True), 2)
        self.assertEqual(
            {k: [h.source for h in v] for k, v in f.pending.items()}, {1: [0], 0: [1], 2: [0]}
        )
        self.assertEqual(RefinedEncounter.flight_ticks(5), 3)

    def test_same_opening_prefix_is_independent_of_late_items(self):
        board = (Piece(10, 1, 3), Piece(14, 1, 21))
        runs = [
            duel_v3(board, board, 2, Random(6), equipment=gear, capture_frames=True)[1]
            for gear in ((), (Equip(32, 0, "bow"),))
        ]
        self.assertEqual(runs[0].frames[:32], runs[1].frames[:32])
        self.assertGreater(runs[0].ticks, 32)

    def test_stage_schedule_only_affects_fighters(self):
        for stage in range(1, 8):
            f = _scene(OrderedEncounter, ((2, 3), (14, 21)), stage=stage)
            self.assertEqual(f.units[1].tempo, TABLE[14].speed)
            self.assertEqual(
                OrderedEncounter.fighter_percent(stage), [5, 5, 10, 20, 30, 30, 30][stage - 1]
            )


class TwoHitTests(unittest.TestCase):
    def test_primary_gets_both_hits_adjacent_only_the_splash(self):
        for tier, (first, last) in enumerate(((120, 240), (180, 360), (285, 610))):
            f = _scene(OrderedEncounter, ((2, 3),), ((10, 3), (10, 4), (10, 26)))
            u = f.units[0]
            u.tier, u.target, u.charge, u.overflow = tier, 1, 97, 8
            f.now = 11
            f.cast(0, [1, 2, 3])
            self.assertEqual(
                f.pending,
                {
                    11: [Packet(0, 1, first, True), Packet(0, 2, first, True)],
                    14: [Packet(0, 1, last, True)],
                },
            )
            self.assertEqual((u.charge, u.mana, u.lock, u.action_lock), (0, 8, 15, 15))
            u.gain(100, 14)
            self.assertEqual(u.mana, 8)
            u.gain(100, 15)
            self.assertEqual(u.mana, 9)

    def test_no_retarget_if_splash_defeats_primary(self):
        f = _scene(OrderedEncounter, ((2, 3),), ((10, 3), (10, 4)))
        caster, main, other = f.units
        caster.target, main.hp = 1, 1
        f.cast(0, [1, 2])
        f.settle_hits(f.pending.pop(0))
        self.assertEqual(main.hp, 0)
        before = other.hp
        self.assertLess(before, other.maximum)
        caster.target = 2
        f.now = 3
        f.settle_hits(f.pending.pop(3))
        self.assertEqual(other.hp, before)

    def test_scaling_and_spell_crit_applied_once_to_total(self):
        f = _scene(OrderedEncounter, ((2, 3),))
        caster = f.units[0]
        caster.target, caster.tier, caster.potency = 1, 1, 118
        caster.spell_crit, caster.crit = True, 100
        f.cast(0, [1])
        self.assertEqual(
            sum(p.raw for hits in f.pending.values() for p in hits), 540 * 118 // 100 * 14 // 10
        )

    def test_other_spells_keep_their_own_clocks_and_charge(self):
        f = _scene(OrderedEncounter, ((7, 3),))
        u = f.units[0]
        u.charge = 123
        f.begin_cast(0, 1)
        self.assertEqual((u.charge, u.lock, u.action_lock), (123, 3, 3))


class RuleProfileTests(unittest.TestCase):
    def test_audit_distinguishes_public_history_video_and_assumptions(self):
        report = audit_rules()
        self.assertEqual((report["passed"], report["total"]), (13, 13))
        self.assertEqual(
            {x["basis"] for x in report["checks"]},
            {"historical_patch", "published_summary", "recording_window", "simulation"},
        )
        self.assertTrue(report["unverified"])
        past = audit_rules("roles-v2")
        self.assertEqual(
            {x["rule"] for x in past["checks"] if not x["passed"]},
            {
                "fighter_tempo_stages_2_to_6",
                "first_two_casts",
                "area_then_primary",
                "first_ranged_release_and_impact",
                "same_tick_lethal_healing",
                "independent_crit_stream",
            },
        )
        with self.assertRaises(ValueError):
            audit_rules("unregistered")

    def test_audit_cli_check_exit(self):
        for version in ("roles-v2", "roles-v3"):
            with (
                patch("sys.argv", ["s19sim", "audit-rules", "--model", version, "--check"]),
                redirect_stdout(StringIO()) as stream,
            ):
                if version == "roles-v3":
                    main()
                else:
                    with self.assertRaises(SystemExit) as error:
                        main()
                    self.assertEqual(error.exception.code, 1)
            self.assertEqual(json.loads(stream.getvalue()), audit_rules(version))

    def test_models_and_economies_are_explicit(self):
        self.assertIs(Game(profile=ROLES_V2).resolve, duel_v2)
        for old, new in ((ROLES_V2, ROLES_V3), (ROLES_CHEAP_V2, ROLES_CHEAP_V3)):
            self.assertIs(Game(profile=new).resolve, duel_v3)
            self.assertEqual(thresholds(old), thresholds(new))
        self.assertNotEqual(thresholds(ROLES_V3), thresholds(ROLES_CHEAP_V3))
        b = {"round": "2-1", "left": [[33, 1, 0]], "right": [[9, 1, 2]]}
        p = probe([b], 2, model="roles-v3", timings=True)
        self.assertEqual(p["profile"], ROLES_V3)
        self.assertEqual(p["cases"][0]["role_fallback_keys"], [])

    def test_both_schedules_replay(self):
        for profile in (ROLES_V3, ROLES_CHEAP_V3):
            trace = StringIO()
            result = play(
                19,
                [make_policy("hold", 19, i) for i in range(8)],
                profile=profile,
                compact=True,
                trace=trace,
                check=True,
            )
            trace.seek(0)
            self.assertEqual(replay(trace), result)

    def test_all_keys_mirror_and_replay(self):
        for key in range(len(TABLE)):
            with self.subTest(key=key):
                a = (Piece(key, 2, 1), Piece(4, 1, 7))
                b = (Piece(19, 3, 1), Piece(10, 2, 2))
                seeds = [Random(4) for _ in range(3)]
                score, d = duel_v3(a, b, 4, seeds[0])
                mirror, rev = duel_v3(b, a, 4, seeds[1])
                traced, full = duel_v3(a, b, 4, seeds[2], capture_frames=True)
                self.assertEqual(
                    (score, d.left, d.right, d.ticks, d.draw_loss),
                    (-mirror, rev.right, rev.left, rev.ticks, rev.draw_loss),
                )
                self.assertEqual(d, full._replace(frames=()))
                self.assertEqual(traced, score)
                self.assertLessEqual(d.ticks, LIMIT)
                self.assertEqual(len({r.getstate() for r in seeds}), 1)
