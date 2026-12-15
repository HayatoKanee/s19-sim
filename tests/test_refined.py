import unittest
from io import StringIO
from random import Random

from s19sim import ROLES_CHEAP_V2, ROLES_V2, Piece
from s19sim.duel import HZ, Encounter, Packet, _side
from s19sim.episodes import play, replay
from s19sim.estimates import EXTRA_KEYS, estimate
from s19sim.gear import Equip
from s19sim.outcomes import sample
from s19sim.policies import make_policy
from s19sim.refined import LIMIT, OVERTIME, RefinedEncounter, duel_v2
from s19sim.stats import TABLE


def team(*keys, away=False):
    return _side(
        tuple(Piece(k, 1, i) for i, k in enumerate(keys)), away, 2, (), 100, frozenset(), Random(8)
    )


def encounter(*keys, events=None, engine=RefinedEncounter):
    return engine(team(*keys), team(10, away=True), Random(1), events=events)


class CombatTimingTests(unittest.TestCase):
    def test_attack_coefficient_does_not_multiply_hp_or_heal(self):
        u = team(29)[0]
        spell = estimate(29)
        baseline = RefinedEncounter.spell_budget(u, spell)
        u.potency += 50
        self.assertEqual(RefinedEncounter.spell_budget(u, spell), baseline)
        u.damage_bonus += 10
        self.assertEqual(RefinedEncounter.spell_budget(u, spell), baseline + 10)

    def test_weaken_expires_and_applies_only_to_the_target(self):
        scene = encounter(6)
        scene.queue_spell(Packet(0, 1, 100, True), 0)
        t, packets = next(iter(scene.pending.items()))
        scene.now = t
        scene.resolve(packets[0])
        self.assertEqual(scene.units[1].weakened_until, t + 5 * HZ)
        self.assertEqual(scene.units[0].weakened_until, 0)
        before = scene.units[0].hp
        scene.resolve(Packet(1, 0, 100, False))
        reduced = before - scene.units[0].hp
        scene.now = t + 5 * HZ
        before = scene.units[0].hp
        scene.resolve(Packet(1, 0, 100, False))
        self.assertGreater(before - scene.units[0].hp, reduced)

    def test_overflow_and_fraction_survive_only_in_new_model(self):
        for engine, expected in [(Encounter, (0, 0)), (RefinedEncounter, (6, 75))]:
            scene = encounter(7, engine=engine)
            u = scene.units[0]
            u.mana = u.cap - 6
            u.gain(1275, 0)
            self.assertEqual(u.mana, u.cap)
            scene.begin_cast(0, 1)
            self.assertEqual((u.mana, u.fraction), expected)
            u.gain(125, u.lock - 1)
            self.assertEqual((u.mana, u.fraction), expected)
            u.gain(125, u.lock)
            self.assertEqual(u.mana, 8 if engine is RefinedEncounter else 1)

    def test_shield_mana_lock_outlasts_attack_lock(self):
        scene = encounter(10)
        u = scene.units[0]
        scene.begin_cast(0, 1)
        self.assertLess(u.action_lock, u.lock)
        self.assertEqual(u.lock, 4 * HZ)
        u.gain(800, u.action_lock)
        self.assertEqual(u.mana, 0)
        u.gain(800, u.lock)
        self.assertEqual(u.mana, 8)

    def test_six_empowered_attacks_do_not_refill_their_own_meter(self):
        scene = encounter(16)
        u = scene.units[0]
        u.target = 1
        scene.cast(0, [1])
        scene.now = 4
        u.gain(500, scene.now)
        for n in range(1, 7):
            scene.now += 1
            scene.basic(0)
            self.assertEqual(u.flurry, 6 - n)
            self.assertEqual(u.mana, 0 if n < 6 else 5)
        scene.basic(0)
        self.assertEqual(u.mana, 15)
        self.assertEqual(sum(map(len, scene.pending.values())), 19)

    def test_opening_cast_intervals_against_measured_fast_marksman(self):
        left = (Piece(10, 1, 8), Piece(14, 2, 16), Piece(16, 1, 21))
        right = (Piece(0, 2, 3), Piece(9, 1, 2), Piece(8, 2, 1))
        equipment = tuple(Equip(0, k, "instrument") for k in (0, 1, 2)) + (
            Equip(0, 2, "gambler", 24),
        )
        events = []
        duel_v2(left, right, 2, Random(0), equipment=equipment, events=events)
        clock = [
            e.tick / HZ for e in events if e.index == 2 and e.kind == "cast" and e.tick <= 22 * HZ
        ]
        self.assertEqual(len(clock), 4)
        for t, measured in zip(clock, (2.6, 8.9, 15.1, 21.3), strict=True):
            self.assertAlmostEqual(t, measured, delta=0.8)

    def test_replacements_and_mana_independent_counters(self):
        scene = encounter(55)
        u = scene.units[0]
        u.target = 1
        packets = [scene.attack_packet(0, 20) for _ in range(4)]
        self.assertGreater(packets[-1].raw, packets[-2].raw)
        self.assertEqual(u.action, "empowered")
        self.assertFalse(scene.ready(0))
        scene = encounter(92)
        scene.units[0].mana = 4
        scene.now = 4 * HZ - 1
        self.assertFalse(scene.ready(0))
        scene.now += 1
        self.assertTrue(scene.ready(0))
        scene = encounter(93)
        scene.basic(0)
        self.assertEqual(scene.pending, {})
        scene._periodic(0, 3 * HZ)
        self.assertEqual(scene.units[0].mana, 30)
        self.assertTrue(scene.pending)

    def test_timed_splits_preserve_pre_mitigation_budget(self):
        scene = encounter(7)
        scene.burst(Packet(0, 1, 101, True), 2, 3)
        self.assertEqual(list(scene.pending), [2, 3, 4])
        self.assertEqual(sum(x[0].raw for x in scene.pending.values()), 101)
        scene = RefinedEncounter(team(93), team(8, 8, 8, away=True), Random(0))
        hits = list(scene.distribute(0, [1, 2, 3], 1, estimate(93), 101))
        self.assertEqual(len(hits), 3)
        self.assertEqual(sum(p for j, p in hits), 101)

    def test_overtime_is_bounded_and_shields_scale_once(self):
        scene = encounter(10)
        scene.step(OVERTIME)
        self.assertEqual(scene.overtime_damage(100), 100)
        scene.step(OVERTIME + 1)
        self.assertEqual(scene.overtime_damage(100), 110)
        scene.units[0].protect(200, scene.now)
        self.assertEqual(scene.units[0].shield, 180)
        scene.step(OVERTIME + 10 * HZ + 1)
        self.assertEqual(scene.units[0].sustain, 30)
        self.assertEqual(LIMIT, 45 * HZ)


class FormationTests(unittest.TestCase):
    def test_unique_membership_and_dynamic_last_guard(self):
        a = encounter(9, 3, 3)
        b = encounter(9, 3)
        self.assertEqual(a.units[0].maximum, b.units[0].maximum)
        self.assertEqual(a.units[0].damage_bonus, 7)
        self.assertEqual(a.units[2].missing_vamp, 0)
        self.assertEqual(encounter(3, 2).units[0].missing_vamp, 8)
        self.assertEqual(encounter(5, 13).units[1].maximum, TABLE[13].hp[0] + 100)
        scene = encounter(4, 6, 13)
        self.assertEqual(scene.units[2].guard, TABLE[13].armor + 15)
        for idx in (0, 1):
            scene.resolve(Packet(3, idx, 20000, True))
            self.assertEqual(scene.units[2].guard, TABLE[13].armor + (15 if idx == 0 else 0))

    def test_reordering_input_preserves_outputs_and_following_random_state(self):
        left = (Piece(14, 2, 21), Piece(10, 1, 3), Piece(14, 1, 22), Piece(8, 1, 1))
        right = (Piece(43, 2, 17), Piece(10, 1, 4), Piece(2, 2, 2), Piece(13, 2, 21))

        def run(a, b):
            ids = tuple((0, p.cell) for p in a) + tuple((1, p.cell) for p in b)
            gear = (Equip(0, ids.index((0, 21)), "rod"), Equip(6, ids.index((1, 2)), "shojin"))
            events = []
            maximum = []
            rng = Random(8)
            score, d = duel_v2(
                a, b, 2, rng, equipment=gear, events=events, maximums=maximum, capture_frames=True
            )
            self.assertEqual(tuple(x[0] for x in d.left + d.right), a + b)
            by_id = {
                ids[i]: (hp, dealt, maximum[i]) for i, (_, hp, dealt) in enumerate(d.left + d.right)
            }

            def identity(i):
                return ids[i] if i >= 0 else None

            trace = [(e.tick, ids[e.index], e.kind, identity(e.target)) for e in events]
            snapshots = [
                {ids[i]: (v.cell, v.hp, identity(v.target)) for i, v in enumerate(row)}
                for row in d.frames
            ]
            return score, d.ticks, by_id, trace, snapshots, rng.getstate()

        self.assertEqual(run(left, right), run(left[::-1], right[1:] + right[:1]))

    def test_every_key_has_a_finite_headless_and_traced_result(self):
        self.assertEqual(len(EXTRA_KEYS), 63)
        for k in range(len(TABLE)):
            with self.subTest(k=k):
                estimate(k)
                a, b = Random(4), Random(4)
                sides = ((Piece(k, 2, 1), Piece(4, 1, 7)), (Piece(19, 3, 1), Piece(10, 2, 2)))
                maximum = []
                score, d = duel_v2(*sides, 2, a, maximums=maximum)
                score2, full = duel_v2(*sides, 2, b, capture_frames=True)
                self.assertEqual(score, score2)
                self.assertEqual(d, full._replace(frames=()))
                self.assertEqual(len(full.frames), d.ticks + 1)
                self.assertLessEqual(d.ticks, LIMIT)
                self.assertEqual(a.getstate(), b.getstate())
                self.assertEqual(sample(d, HZ, maximum).hp, tuple(u.hp for u in full.frames[-1]))

    def test_new_profiles_replay_compact_matches(self):
        for profile in (ROLES_V2, ROLES_CHEAP_V2):
            trace = StringIO()
            result = play(
                19,
                [make_policy("hold", 19, i) for i in range(8)],
                profile=profile,
                compact=True,
                trace=trace,
            )
            trace.seek(0)
            self.assertEqual(replay(trace), result)
