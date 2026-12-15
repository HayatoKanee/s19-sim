import io
import json
import unittest

from s19sim import END, LOCK, ROLL, Game, Unit, group_counts
from s19sim.episodes import play, replay
from s19sim.groups import board_unlocks
from s19sim.player import Player
from s19sim.policies import make_policy
from s19sim.rules import MAX_ACTIONS, ROUNDS, SUPPLY


class MatchTest(unittest.TestCase):
    def test_partial_or_invalid_batches_do_not_even_advance_rng(self):
        g = Game(17)
        for batch in (
            {0: ROLL},
            {**dict.fromkeys(g.ready, ROLL), 7: -1},
            dict.fromkeys(g.ready, True),
        ):
            with self.assertRaises(ValueError):
                g.step(batch)
        other = Game(17)
        for game in (g, other):
            game.step(dict.fromkeys(game.ready, ROLL))
        for i in g.ready:
            self.assertEqual(g.observe(i), other.observe(i))

    def test_snapshot_excludes_private_information(self):
        g = Game(42)
        obs = g.observe(0)
        self.assertEqual(len(obs.opponents), 7)
        for field in ("shop", "gold", "bench", "xp", "pending", "stock"):
            self.assertFalse(hasattr(obs.opponents[0], field))
        with self.assertRaises(AttributeError):
            obs.gold = 0
        g.step({i: END if i else ROLL for i in g.ready})
        self.assertEqual(obs.gold, 10)
        self.assertEqual(g.observe(0).gold, 8)
        with self.assertRaises(ValueError):
            g.observe(1)

    def test_cap_stops_policy_cycles(self):
        g = Game(2)
        for _ in range(MAX_ACTIONS):
            g.step(dict.fromkeys(g.ready, LOCK))
        self.assertEqual(g.round.label, "2-2")
        g.check()

    def test_horizon_and_non_combat_rounds(self):
        g = Game(37, resolve=lambda left, right, stage, rng: 1)
        while not g.done:
            pvp = g.round.pvp
            fights = g.step(dict.fromkeys(g.ready, END))
            self.assertEqual(len(fights), 4 if pvp else 0)
            g.check()
        self.assertEqual(g.round, ROUNDS[-1])
        self.assertEqual(sorted(g.placements), list(range(1, 9)))
        self.assertEqual(tuple(g.market.stock), SUPPLY)
        with self.assertRaises(ValueError):
            g.step({})

    def test_ghost_cannot_change_donor_twice(self):
        damages = iter((100,) + (2,) * 7)
        g = Game(8, resolve=lambda a, b, stage, rng: next(damages))
        g.step(dict.fromkeys(g.ready, END))
        self.assertEqual(len(g.ready), 7)
        g.check()
        before = [p.hp for p in g.players]
        fights = g.step(dict.fromkeys(g.ready, END))
        self.assertEqual(sum(f.ghost for f in fights), 1)
        self.assertEqual(sum(before) - sum(p.hp for p in g.players), 6)
        self.assertEqual(len(g.ready), 7)
        g.check()

    def test_group_quests_count_highest_copy_once(self):
        board = [Unit(6), Unit(6, 2), Unit(7)]
        self.assertEqual(group_counts(board)[10], 2)
        self.assertNotIn(39, set(board_unlocks(board, 3)))
        self.assertIn(39, set(board_unlocks(board + [Unit(27)], 4)))
        stars = [Unit(10, 2), Unit(10, 2), Unit(14, 2)]
        self.assertNotIn(46, set(board_unlocks(stars, 3)))
        self.assertNotIn(46, set(board_unlocks(stars + [Unit(48)], 4)))
        tank = [Unit(0), Unit(9), Unit(4), Unit(6)]
        self.assertNotIn(40, set(board_unlocks(tank, 6)))
        self.assertNotIn(40, set(board_unlocks(tank, 7)))

    def test_player_thresholds(self):
        p = Player(0, level=8, gold=85, board=[Unit(65)])
        for _ in range(5):
            p.record_interest(5)
            p.record_combat(True, 8)
        self.assertEqual(p.unlocked, {76, 77, 82, 91})
        self.assertEqual(len(p.pending), 4)
        q = Player(1, level=7)
        for _ in range(3):
            q.record_combat(False, 0)
        q.level = 8
        q.record_combat(False, 0)
        self.assertNotIn(91, q.unlocked)
        for _ in range(2):
            q.record_combat(False, 0)
        self.assertIn(91, q.unlocked)

    def test_replay_with_rejected_corruption(self):
        f = io.StringIO()
        agents = [make_policy("baseline", 19, i) for i in range(8)]
        result = play(19, agents, trace=f, check=True)
        data = f.getvalue()
        self.assertEqual(replay(io.StringIO(data)), result)
        lines = data.splitlines()
        turn = json.loads(lines[1])
        turn["samples"][0]["observation"]["gold"] += 1
        lines[1] = json.dumps(turn)
        for bad in ("\n".join(lines), data + "{}", data[: len(data) // 2]):
            with self.assertRaises(ValueError):
                replay(io.StringIO(bad))

    def test_seed_sweep(self):
        for seed in range(8):
            agents = [make_policy(("hold", "baseline", "random")[i % 3], seed, i) for i in range(8)]
            result = play(seed, agents, check=True)
            self.assertEqual(sorted(result.placements), list(range(1, 9)))
            self.assertLessEqual(result.decisions, len(ROUNDS) * 8 * MAX_ACTIONS)
