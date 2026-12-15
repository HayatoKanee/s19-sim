"""Control every extra effect using local openings rather than a final result."""

import unittest
from random import Random

from s19sim import SEASON, Piece
from s19sim.arena import DIST
from s19sim.duel import HZ, Packet, _side
from s19sim.forecast import forecast
from s19sim.gear import Equip
from s19sim.probe import probe
from s19sim.season import SeasonEncounter, duel_season, instrument_effects
from s19sim.season_rules import COLLABS, CombatTotals, SeasonState, recorded_season


def board(*keys):
    return tuple(
        Piece(k if isinstance(k, int) else k[0], 1 if isinstance(k, int) else k[1], c)
        for k, c in zip(keys, (3, 4, 2, 5, 9, 11, 17, 18, 19, 25))
    )


def side(lineup, right=False):
    return _side(lineup, right, 4, (), 100, frozenset(), Random(1), roster=SeasonEncounter.roster)


def scene(a, b=(9,), gear=(), **options):
    return SeasonEncounter(
        side(board(*a)), side(board(*b), True), Random(3), tuple(gear), **options
    )


class CombatSignals(unittest.TestCase):
    def test_damage_events_require_resolved_packet_and_active_group(self):
        fight = scene([10, 17, 18], collab=COLLABS[0])
        u, v = fight.units[0], fight.units[3]
        initial = u.damage_bonus, u.potency
        v.shield = 10000
        for _ in range(7):
            fight.resolve(Packet(0, 3, 20, False))
        self.assertEqual(fight.totals[0].inspirations, 0)
        self.assertEqual(v.hp, v.maximum)
        fight.resolve(Packet(3, 0, 20, True))
        self.assertEqual(fight.totals[0].inspirations, 1)
        self.assertEqual((u.damage_bonus, u.potency), (initial[0] + 12, initial[1] + 12))
        v.hp = 0
        for _ in range(8):
            fight.resolve(Packet(0, 3, 20, True))
        self.assertEqual(fight.totals[0].inspirations, 1)
        for keys, group in (([10, 10, 17], COLLABS[0]), ([10, 17, 18], ())):
            fight = scene(keys, collab=group)
            for _ in range(8):
                fight.resolve(Packet(0, 3, 1, True))
            self.assertEqual(fight.totals[0].inspirations, 0)

    def test_overlap_counts_living_target_seconds_once(self):
        f = scene([2, 55], [9, 4, 10])
        f.resolve(Packet(0, 2, 10, True, trigger="cast"))
        f.resolve(Packet(1, 2, 10, False, trigger="attack"))
        f.resolve(Packet(1, 3, 10, False, trigger="attack"))
        self.assertEqual(f.marked_until[2:], [8 * HZ, 4 * HZ, 0])
        f.units[3].hp = 0
        amp = f.units[0].amp
        for t in range(1, 10 * HZ + 1):
            f._clock(0, t)
        self.assertEqual(f.totals[0].captivated_ticks, 8 * HZ)
        self.assertEqual(f.units[0].amp, amp + 1)
        self.assertEqual(f.totals[1], CombatTotals())
        f = scene([2, 2])
        f.resolve(Packet(0, 2, 10, True, trigger="cast"))
        self.assertEqual(f.marked_until[2], 0)

    def test_field_rechecks_range_and_max_hp(self):
        f = scene([26, 2], [7, 9])
        f.units[2].maximum = f.units[0].maximum - 1
        f.units[3].maximum = f.units[0].maximum
        f.units[3].cell = 25
        f.state[0].next_heal = HZ
        f.state[0].last_heal = 5 * HZ
        f.now = HZ
        f._periodic(0, HZ)
        hits = f.pending.pop(HZ)
        self.assertEqual([(h.target, h.raw) for h in hits], [(2, 30), (3, 30)])
        f.settle_hits(hits)
        self.assertEqual(f.marked_until[2:], [2 * HZ, 0])
        f.units[2].cell = 0
        f.now = 2 * HZ
        f._periodic(0, 2 * HZ)
        self.assertEqual([h.target for h in f.pending[2 * HZ]], [3])

    def test_toxin_priority_budget_and_duration(self):
        f = scene([(28, 2), 2], [7, (6, 2), 9, 18])
        f.toxin_until[3] = 999
        f.emit_spell(0, [2, 3, 4, 5], 2, f.ability(28), 480)
        self.assertEqual(f.marked_until[2:], [6 * HZ, 0, 6 * HZ, 6 * HZ])
        for j, expected in enumerate((480, 0, 240, 240), 2):
            self.assertEqual(
                sum(hit.raw for row in f.pending.values() for hit in row if hit.target == j),
                expected,
            )
        f.emit_spell(0, [3], 3, f.ability(28), 480)
        self.assertEqual(f.marked_until[3], 3 * HZ)
        self.assertEqual(len(f.pending), 15)

    def test_critical_and_four_star_packets(self):
        f = scene([30, 2])
        f.units[0].crit = 100
        self.assertTrue(f.critical(0, spell=True))
        f.emit_spell(0, [2], 2, f.ability(30), 491)
        hits = [h for row in f.pending.values() for h in row]
        self.assertEqual((len(hits), sum(h.raw for h in hits)), (10, 491))
        self.assertTrue(all(h.critical_hit for h in hits))
        f.resolve(hits[0])
        self.assertEqual(f.marked_until[2], 7 * HZ)
        f = scene([(2, 4), 55])
        power = f.spell_budget(f.units[0], f.ability(2))
        f.emit_spell(0, [2], 2, f.ability(2), power)
        self.assertEqual([f.pending[t][0].raw for t in (0, 3)], [485, 1040])

    def test_cheering_and_emblem_never_count_dead_units(self):
        f = scene([0, 12, 16], gear=[Equip(0, 2, "ionic_emblem")])
        base = scene([0, 12, 16])
        self.assertEqual(f.rules[0].ionic, 3)
        self.assertEqual(f.units[2].maximum - base.units[2].maximum, 100)
        f._clock(0, 4 * HZ - 1)
        self.assertEqual(f.totals[0].cheers, 0)
        f.units[1].hp = 0
        f._clock(0, 4 * HZ)
        self.assertEqual(f.totals[0].cheers, 2)
        base._clock(0, 4 * HZ)
        self.assertEqual(base.totals[0].cheers, 0)

    def test_song_shields_refresh_and_expire_independently(self):
        lineup = [(6, 3), (7, 2), (19, 2)]
        f = scene(lineup, gear=[Equip(0, 0, "crownguard")])
        u = f.units[0]
        self.assertEqual(u.cap, 92)
        self.assertEqual(u.shield, u.received(u.maximum * 12 // 100))
        first = u.shield
        u.deployment_shield(20, 8 * HZ)
        u.reserved_shield = 73
        u.shield += 73
        fast = u.tempo
        f._songs(0, 4 * HZ)
        self.assertLess(u.tempo, fast)
        f._songs(0, 8 * HZ)
        self.assertEqual((u.shield, u.tempo), (first + 73, fast))
        f._songs(0, 16 * HZ)
        self.assertEqual(f.music_speed[0], 0)
        self.assertEqual(f.units[2].boost_percent, 112)
        self.assertEqual(scene([(6, 3), (6, 2)]).units[0].shield, 0)

    def test_high_guard_and_instrument_breakpoint(self):
        team = board(10, 29, 46, 54, 70)
        gear = instrument_effects(team, (10, 16), 0)
        self.assertEqual(len({e.index for e in gear}), len(gear))
        f = SeasonEncounter(side(team), side(board(4), True), Random(2), gear)
        self.assertEqual(f.units[0].instrument_mana, 9)
        f = scene([4, 6, 21, 26, 28])
        self.assertEqual([u.guard_aura for u in f.units[:5]], [70] * 4 + [15])
        for j in range(4):
            f.units[j].hp = 0
            f.eliminated(j)
        self.assertEqual(f.units[4].guard_aura, 0)

    def test_true_damage_once_and_no_double_credit_for_overkill(self):
        f = scene([4, 27, 38, 43], [9], strongest=(3, None))
        victim = f.units[4]
        victim.guard = 100
        f.resolve(Packet(1, 4, 100, False))
        self.assertEqual(victim.maximum - victim.hp, 68)
        victim.hp = 5
        f.resolve(Packet(3, 4, 10000, True))
        f.resolve(Packet(3, 4, 10000, True))
        self.assertEqual(f.totals[0].damage43, 5)
        self.assertEqual(f.totals[1].damage43, 0)

    def test_ambush_is_targetable_after_losing_an_ally(self):
        f = scene([39, 6, 7, 19], [9, 4])
        u = f.units[0]
        start = u.cell
        f._ambush(1)
        self.assertNotEqual(start, u.cell)
        self.assertEqual(DIST[u.cell][f.units[u.target].cell], 1)
        self.assertEqual(len({a.cell for a in f.units}), 6)
        self.assertTrue(0 in f.shrouded)
        self.assertEqual(u.extra_reduction, 50)
        f.units[4].target = 0
        f.aim(4, list(range(4)), {u.cell for u in f.units})
        self.assertNotEqual(f.units[4].target, 0)
        f.units[1].hp = 0
        f._ambush(2)
        self.assertNotIn(0, f.shrouded)
        self.assertEqual(u.extra_reduction, 0)

    def test_channel_notes_use_only_deployed_three_star_evidence(self):
        for counts, packets, raw in [(0, 10, 550), (1, 16, 670), (4, 18, 760)]:
            lineup = [31, *[(k, 3) for k in (1, 5, 10, 9)[:counts]]]
            f = scene(lineup, [3, 4])
            f.emit_spell(0, list(f.sides[1]), len(lineup), f.ability(31), 550)
            self.assertEqual(max(f.pending), 10)
            hits = [h for batch in f.pending.values() for h in batch]
            self.assertEqual((len(hits), sum(h.raw for h in hits)), (packets, raw))

    def test_scoped_configuration_and_shared_roll_symmetry(self):
        left = board(39, 2, 26, 28, 43, 30)
        right = board(7, 6, 19, 31, 10, 17, 18)
        states = SeasonState(COLLABS[0], (1, 3)), SeasonState(COLLABS[0])
        base = (CombatTotals(), CombatTotals())
        a, detail = duel_season(left, right, 4, Random(1), season=states, totals=base)
        logs = []
        other = (CombatTotals(), CombatTotals())
        b, check = duel_season(
            left, right, 4, Random(1), season=states, totals=other, damage_log=logs
        )
        self.assertTrue(logs)
        self.assertEqual((a, detail, base), (b, check, other))
        self.assertEqual(base[0].damage43, detail.left[4][2])
        self.assertGreater(base[0].captivated_ticks, 0)
        reverse = (CombatTotals(), CombatTotals())
        c, inverted = duel_season(right, left, 4, Random(1), season=states[::-1], totals=reverse)
        self.assertEqual(
            (a, detail.left, detail.right, base), (-c, inverted.right, inverted.left, reverse[::-1])
        )

    def test_recorded_effects_are_explicit_and_never_randomized(self):
        self.assertIsNone(recorded_season({}, "season"))
        for value in ([], [2, 4, 6], [True, *COLLABS[0]]):
            with self.assertRaises(ValueError):
                recorded_season({"collab": value}, "season")
        for value in (None, [5, 5], [0], [1, True]):
            with self.assertRaises(ValueError):
                recorded_season({"left_band": value}, "season")
        row = {
            "patch": "19.1C",
            "round": "4-1",
            "left": [[10, 1, 3], [17, 1, 4], [18, 1, 5], [43, 1, 25]],
            "right": [[26, 2, 3]],
            "left_band": [1, 3],
            "collab": list(COLLABS[0]),
            "right_augments": ["ascension"],
        }
        result = forecast(row, 2, model="season")
        self.assertEqual(result["profile"], SEASON)
        self.assertEqual(result["cases"][0]["seeds"], 2)
        with self.assertRaisesRegex(ValueError, "season"):
            forecast(row, 2)
        with self.assertRaises(ValueError):
            probe([dict(row, patch="19.1B")], 2, model="season")
