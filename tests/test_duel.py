import json
import unittest
from io import StringIO
from random import Random
from unittest.mock import patch

from s19sim import FULL_MATCH, ROLES, ROLES_CHEAP, TACTICAL, TACTICAL_V2, Piece
from s19sim.arena import DIST, battle
from s19sim.duel import HZ, Encounter, Packet, _side, duel
from s19sim.episodes import play, replay
from s19sim.gear import Equip
from s19sim.parameters import ROLE_BY_KEY
from s19sim.policies import make_policy
from s19sim.probe import _board, _loadout, probe
from s19sim.robustness import neighbors
from s19sim.skirmish import Actor, skirmish
from s19sim.stats import TABLE


def deploy(*keys, right=False):
    return _side(
        tuple(Piece(k, 1, i) for i, k in enumerate(keys)), right, 2, (), 100, frozenset(), Random(4)
    )


class HeadlessTests(unittest.TestCase):
    def test_compact_trace_verifies_all_samples_and_rejects_tampering(self):
        trace = StringIO()
        with patch.object(Actor, "frame", side_effect=AssertionError("saved a frame")):
            result = play(
                17,
                [make_policy("hold", 17, i) for i in range(8)],
                profile=ROLES,
                trace=trace,
                compact=True,
            )
            trace.seek(0)
            self.assertEqual(replay(trace), result)
        records = trace.getvalue().splitlines()
        self.assertIs(json.loads(records[0])["frames"], False)
        for i, line in enumerate(records[1:-1], 1):
            row = json.loads(line)
            if row["fights"]:
                detail = row["fights"][0][-1]
                self.assertEqual(detail[3], [])
                detail[0] += 1
                records[i] = json.dumps(row)
                break
        else:
            self.fail("expected a fight")
        with self.assertRaisesRegex(ValueError, "replay mismatch"):
            replay(StringIO("\n".join(records)))

    def test_summaries_and_random_stream_are_identical(self):
        left = (Piece(8, 1, 3), Piece(7, 2, 21))
        right = (Piece(2, 2, 2), Piece(10, 1, 4))
        for run in (battle, skirmish, duel):
            with self.subTest(engine=run.__name__):
                a, b = Random(5), Random(5)
                x, full = run(left, right, 2, a, capture_frames=True)
                y, result = run(left, right, 2, b, capture_frames=False)
                self.assertTrue(full.frames)
                self.assertEqual((x, full._replace(frames=())), (y, result))
                self.assertEqual(a.getstate(), b.getstate())

    def test_training_skips_frames_and_replays_match(self):
        for profile in (TACTICAL, TACTICAL_V2, FULL_MATCH, ROLES, ROLES_CHEAP):

            def run(stream=None, profile=profile):
                players = [make_policy("hold", 19, i) for i in range(8)]
                return play(19, players, trace=stream, profile=profile, check=True)

            with self.subTest(profile=profile):
                with patch.object(Actor, "frame", side_effect=AssertionError("captured a tick")):
                    result = run()
                trace = StringIO()
                self.assertEqual(run(trace), result)
                trace.seek(0)
                self.assertEqual(replay(trace), result)
                self.assertEqual(sorted(result.placements), list(range(1, 9)))


class DuelTests(unittest.TestCase):
    def test_spell_ray_intercepts_and_basic_target_stays_sticky(self):
        (a,) = deploy(14)
        b, c, d = deploy(9, 1, 7, right=True)
        fight = Encounter([a], [b, c, d], Random(1))
        a.cell, b.cell, c.cell, d.cell = 28, 29, 31, 34
        a.target = 1
        self.assertEqual(fight.spell_target(0, [1, 2, 3]), 1)
        b.cell = 35
        self.assertEqual(fight.spell_target(0, [1, 2, 3]), 2)
        c.cell = 37
        self.assertEqual(fight.spell_target(0, [1, 2, 3]), 3)
        self.assertEqual(a.target, 1)

    def test_first_growth_and_repeat_heal_differ_from_permanent_gain(self):
        for key, gain, repeat in ((0, 280, 0), (29, 180, 180)):
            with self.subTest(key=key):
                (a,) = deploy(key)
                fight = Encounter([a], deploy(9, right=True), Random(0))
                initial = a.maximum
                a.target = 1
                fight.cast(0, [1])
                self.assertEqual(a.maximum, initial + gain)
                a.hp -= 200
                fight.cast(0, [1])
                self.assertEqual(a.maximum, initial + gain + repeat)
                self.assertGreater(a.hp, initial + gain - 200)

    def test_burn_refresh_is_single_and_heal_recovers_after_expiry(self):
        (a,) = deploy(14)
        (b,) = deploy(9, right=True)
        fight = Encounter([a], [b], Random(0), (Equip(0, 0, "morello"),))
        a.stun = b.stun = 1000
        attack = Packet(0, 1, 200, True)
        fight.resolve(attack)
        fight.step(1)
        fight.resolve(attack)
        old = b.hp
        b.restore(100, 1)
        self.assertEqual(b.hp, old + 67)
        for t in range(2, HZ + 1):
            fight.step(t)
        self.assertEqual(b.hp, old + 67 - b.maximum // 100)
        for t in range(HZ + 1, 12 * HZ):
            fight.step(t)
        self.assertEqual(b.hp, old + 67 - 10 * (b.maximum // 100))
        old = b.hp
        b.restore(100, 12 * HZ)
        self.assertEqual(b.hp, old + 100)

    def test_bow_upgrade_does_not_double_speed_and_gambler_has_a_cap(self):
        a, b, c, d = deploy(14, 14, 14, 14)
        a.equip("bow", 0)
        a.equip("upgrade_bow", 3)
        b.equip("kraken", 0)
        self.assertEqual((a.tempo, a.damage_bonus, a.resist), (b.tempo, b.damage_bonus, b.resist))
        c.equip("gambler", 0, 30)
        d.equip("gambler", 0, 100)
        self.assertEqual(c.tempo, d.tempo)

    def test_rewind_accelerates_only_outstanding_heal(self):
        (a,) = deploy(7)
        (b,) = deploy(38, right=True)
        fight = Encounter([a], [b], Random(0))
        b.target = 0
        fight.resolve(Packet(0, 1, 450, True))
        old = b.hp
        expected = (b.maximum - old) * 30 // 100
        self.assertEqual(sum(b.rewind.values()), expected)
        fight.cast(1, [0])
        self.assertEqual(b.hp, old + expected + 125)
        self.assertFalse(b.rewind)

    def test_catalog_coverage(self):
        self.assertEqual(set(ROLE_BY_KEY), set(range(len(TABLE))))
        for k in ROLE_BY_KEY:
            p = Piece(k, 3, 3)
            with self.subTest(key=k):
                _, result = duel((p,), (Piece(19, 2, 3),), 4, Random(k))
                self.assertFalse(result.frames)
                self.assertGreater(result.ticks, 0)
                self.assertGreaterEqual(result.left[0][1], 0)

    def test_sticky_target_and_priority_at_equal_distance(self):
        (a,) = deploy(7)
        b, c = deploy(11, 9, right=True)
        a.cell, b.cell, c.cell = 30, 22, 23
        self.assertEqual(DIST[a.cell][b.cell], DIST[a.cell][c.cell])
        fight = Encounter([a], [b, c], Random(7))
        occupied = {a.cell, b.cell, c.cell}
        fight.aim(0, [1, 2], occupied)
        self.assertEqual(a.target, 2)
        a.target = 1
        fight.aim(0, [1, 2], occupied)
        self.assertEqual(a.target, 1)
        b.hp = 0
        fight.aim(0, [2], occupied)
        self.assertEqual(a.target, 2)

    def test_mana_lock_does_not_freeze_attack_clock(self):
        (a,) = deploy(7)
        fight = Encounter([a], deploy(9, right=True), Random(1))
        a.lock = 4
        start = a.charge
        fight.step(1)
        self.assertEqual(a.mana, 0)
        self.assertGreater(a.charge, start)
        self.assertEqual(a.action, "idle")
        for t in range(4, 4 + HZ):
            a.stun = 99
            fight.step(t)
        self.assertEqual(a.mana, 2)

    def test_equipment_on_moving_holder_and_health_threshold(self):
        a, b = deploy(9, 7)
        b.hp -= 50
        fight = Encounter([a, b], deploy(10, right=True), Random(3), (Equip(2, 1, "frontman"),))
        original = b.maximum
        fight.step(1)
        self.assertEqual(b.maximum, original)
        b.cell = 55
        fight.step(2)
        self.assertGreater(b.maximum, original + 200)
        self.assertEqual(b.maximum - b.hp, 50)
        self.assertGreater(a.growth, 0)
        self.assertGreater(b.growth, 0)
        self.assertEqual(b.emblem_ready, 2 + 5 * HZ)
        self.assertEqual(a.emblem_ready, 0)

    def test_vow_triggers_once_and_prevents_damage(self):
        (a,) = deploy(11)
        (b,) = deploy(9, right=True)
        fight = Encounter([a], [b], Random(2), (Equip(0, 1, "vow"),))
        self.assertEqual(b.mana, TABLE[9].start + 20)
        b.hp = b.maximum * 2 // 5
        hit = Packet(0, 1, 50, False)
        fight.resolve(hit)
        self.assertFalse(b.emergency_shield)
        remaining, absorbed = b.hp, b.shield
        fight.resolve(hit)
        self.assertEqual(b.hp, remaining)
        self.assertTrue(0 < b.shield < absorbed)
        self.assertEqual(b.absorbed, absorbed - b.shield)

    def test_recovery_once_and_periodic_lethal(self):
        (a,) = deploy(7)
        (b,) = deploy(8, right=True)
        events = []
        fight = Encounter([a], [b], Random(4), events=events)
        hit = Packet(0, 1, 100000, True)
        fight.resolve(hit)
        self.assertTrue(b.fading)
        self.assertFalse(fight.available(1))
        fight.resolve(hit)
        self.assertEqual(b.hp, b.maximum)
        fight.now = HZ
        self.assertEqual([1], fight.available(1))
        fight.resolve(hit)
        self.assertEqual(b.hp, 0)
        self.assertEqual([e.kind for e in events], ["recover", "out"])

    def test_queued_hit_lands_after_source_dies_without_reviving_source(self):
        (a,) = deploy(21)
        (b,) = deploy(9, right=True)
        fight = Encounter([a], [b], Random(4))
        a.target = 1
        fight.cast(0, [1])
        a.hp = 0
        fight.step(1)
        self.assertEqual(b.hp, b.maximum)
        fight.step(2)
        self.assertLess(b.hp, b.maximum)
        self.assertEqual(a.hp, 0)
        self.assertEqual(a.dealt, b.maximum - b.hp)

    def test_timed_equipment_does_not_revive(self):
        (a,) = deploy(9)
        (b,) = deploy(10, right=True)
        fight = Encounter([a], [b], Random(0), (Equip(1, 0, "flail"),))
        a.hp = 0
        fight.step(1)
        self.assertFalse(a.flail)
        self.assertEqual(a.hp, 0)

    def test_zero_armies_are_a_draw(self):
        margin, summary = duel((), (), 2, Random(1))
        self.assertEqual((margin, summary.draw_loss, summary.ticks), (0, 2, 0))


class LineupTests(unittest.TestCase):
    def test_opening_only_ignores_later_items_even_in_neighbors(self):
        with_later = {
            **self.row,
            "gear": [
                *self.row["gear"],
                {"cell": 21, "side": "left", "item": "upgrade_vest", "second": 1.25},
            ],
        }

        def forecast(row):
            return probe([row], 2, model="roles", opening_only=True, timings=True, sensitivity=True)

        self.assertEqual(forecast(self.row), forecast(with_later))
        with self.assertRaises(ValueError):
            probe([self.row], 2, opening_only=True)

    def test_one_hex_sweep_moves_equipment_without_moving_instruments(self):
        self.row["left_speed"] = [21]
        self.row["observed"] = {"signed": -3, "loss": 3}
        original = json.dumps(self.row)
        checks = list(neighbors(self.row))
        self.assertTrue(checks)
        for move, case in checks:
            self.assertNotIn("observed", case)
            self.assertEqual(case["left_instruments"], [15])
            if move["side"] == "left" and move["from"] == 21:
                self.assertEqual(case["gear"][0]["cell"], move["to"])
                self.assertEqual(case["left_speed"], [move["to"]])
        a = probe([self.row], 2, model="roles", equipment=True, sensitivity=True)["cases"][0]
        self.assertEqual(len(a["sensitivity"]["neighbors"]), len(checks))
        self.assertEqual(a["sensitivity"]["original"]["signed_counts"], a["signed_counts"])
        self.assertEqual(json.dumps(self.row), original)

    def test_draw_has_zero_signed_margin_and_base_damage(self):
        self.row["observed"] = {"loss": 2, "signed": 0}
        result = probe([self.row], 2)
        self.assertEqual(result["signed_checked"], 1)
        self.row["observed"]["loss"] = 0
        with self.assertRaises(ValueError):
            probe([self.row], 2)

    def setUp(self):
        self.row = {
            "round": "2-1",
            "id": "alpha",
            "left": [[29, 1, 8], [10, 1, 16], [14, 1, 21]],
            "right": [[7, 1, 1]],
            "gear": [{"side": "left", "cell": 21, "item": "vest"}],
            "left_instruments": [15],
        }

    def test_posthoc_score_has_no_effect_on_predictions(self):
        def run(row, timings=True):
            return probe([row], 4, model="roles", equipment=True, timings=timings)

        blind = run(self.row)
        labelled = run({**self.row, "observed": {"loss": 0, "signed": 5, "dealt": [10, 20, 30]}})
        for field in ("timings", "seconds_mean", "signed_counts", "loss_counts", "dealt_mean"):
            self.assertEqual(blind["cases"][0][field], labelled["cases"][0][field])
        self.assertIsNone(blind["signed_mae"])
        self.assertEqual(labelled["direction_rate"], 1)
        self.assertEqual(labelled["cases"][0]["direction_exact"], 4)
        self.assertTrue(blind["cases"][0]["timings"])
        without = run(self.row, False)
        del blind["cases"][0]["timings"]
        self.assertEqual(blind, without)

    def test_instrument_is_mirrored_and_nonstacking(self):
        rows = [*self.row["left"], [16, 1, 9], [46, 1, 0]]
        board = _board(rows)
        items = _loadout(
            {"left_instruments": [15, 22], "right_instruments": [15, 22]}, board, board
        )
        indices = [e.index for e in items]
        self.assertEqual(len(indices), len(set(indices)))
        self.assertEqual({i for i in indices if i < 5}, {i - 5 for i in indices if i >= 5})
        self.assertNotIn(4, indices)
        self.assertIn(2, indices)

    def test_invalid_measurements_fail_early(self):
        valid = self.row["gear"][0]
        for patch_row in (
            {"gear": [valid, valid]},
            {"gear": [{**valid, "item": "gambler"}]},
            {"gear": [{**valid, "item": "gambler", "gold": -1}]},
            {"gear": [{**valid, "item": "upgrade_bow"}]},
            {"gear": [{**valid, "gold": False}]},
            {"gear": [{**valid, "item": "upgrade_vest"}]},
            {"gear": [{**valid, "cell": 0}]},
            {"gear": [{**valid, "item": "unknown"}]},
            {"gear": [{**valid, "second": 1.1}]},
            {"gear": [{**valid, "second": 60}]},
            {"left_instruments": [8]},
            {"left_instruments": [15, 15]},
            {"right_instruments": [15]},
            {"left_instruments": [-1]},
            {"observed": {"loss": 3, "signed": 3}},
            {"observed": {"dealt": [1]}},
        ):
            with self.subTest(row=patch_row), self.assertRaises(ValueError):
                probe([{**self.row, **patch_row}], 1, model="roles", equipment=True)
        with self.assertRaises(ValueError):
            probe([self.row, self.row], 1)
        with self.assertRaises(ValueError):
            probe([self.row], 1, timings=True)
