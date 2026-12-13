import io
import json
import unittest
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from s19sim import (
    ACTIONS,
    END,
    RECIPES,
    TACTICAL,
    TACTICAL_ACTIONS,
    TACTICAL_INDEX,
    Action,
    Game,
    Piece,
)
from s19sim.arena import DIST, LIMIT, battle
from s19sim.episodes import play, replay
from s19sim.formation import (
    GUARD,
    POWER,
    TEMPO,
    VITALITY,
    attach,
    check_layout,
)
from s19sim.player import Player
from s19sim.policies import baseline
from s19sim.report import build_report, render
from s19sim.rules import SUPPLY


class TacticalTest(unittest.TestCase):
    def setUp(self):
        self.game = Game(19, profile=TACTICAL)

    def act(self, *args):
        actions = dict.fromkeys(self.game.ready, END)
        actions[0] = TACTICAL_INDEX[Action(*args)]
        self.game.step(actions)
        self.game.check()
        return self.game.observe(0)

    def test_compatible_prefix_and_private_bag(self):
        self.assertEqual(TACTICAL_ACTIONS[:137], ACTIONS)
        self.assertEqual(len(TACTICAL_ACTIONS), 497)
        self.assertEqual([TACTICAL_INDEX[a] for a in TACTICAL_ACTIONS], list(range(497)))
        initial = self.game.observe(0)
        self.assertEqual(len(initial.bag), 2)
        self.assertFalse(hasattr(initial.opponents[0], "bag"))
        self.assertEqual(initial.opponents[0].board, self.game.observe(1).board)
        self.assertEqual(initial.shop, Game(19).observe(0).shop)
        self.assertTrue(all(i < 137 for i in Game(19).observe(0).legal))
        self.assertIsNone(Game(19).observe(0).bag)
        with self.assertRaises(ValueError):
            Game(19, profile="other")

    def test_mask_excludes_no_op_and_missing_items(self):
        obs = self.game.observe(0)
        actions = [TACTICAL_ACTIONS[n] for n in obs.legal]
        self.assertEqual(sum(a.kind == "move" for a in actions), 3 * 27)
        self.assertEqual(sum(a.kind == "equip" for a in actions), 3 * 2)
        for invalid in (Action("move", 0, obs.board[0].cell), Action("equip", 2, 0)):
            with self.assertRaisesRegex(ValueError, "invalid action"):
                self.act(*invalid)
            self.assertEqual(self.game.observe(0), obs)

    def test_equipment_follows_unit_and_sale_returns_it(self):
        before = self.game.observe(0)
        first, second = before.board[:2]
        self.act("equip", 0, 0)
        with_item = self.act("equip", 0, 0)
        item = RECIPES.index(tuple(sorted(before.bag)))
        self.assertEqual(with_item.board[0].items, (item,))
        self.assertEqual(before.board[0].items, ())
        swapped = self.act("move", 0, second.cell)
        self.assertEqual(swapped.board[0], first._replace(cell=second.cell, items=(item,)))
        self.assertEqual(swapped.board[1], second._replace(cell=first.cell))
        recalled = self.act("recall", 0)
        self.assertEqual(recalled.bench[0].cell, -1)
        replaced = self.act("swap", 0, 0)
        self.assertEqual(replaced.board[0], first._replace(items=(item,)))
        self.act("recall", 0)
        fielded = self.act("field", 1)
        self.assertEqual(fielded.board[-1].cell, 0)
        stock = self.game.market.stock[first.key]
        after = self.act("sell_board", len(fielded.board) - 1)
        self.assertEqual(after.bag, (item,))
        self.assertEqual(self.game.market.stock[first.key], stock + 1)

    def test_recipes_and_full_slots(self):
        self.assertEqual(len(RECIPES), 14)
        for index, (a, b) in enumerate(RECIPES[4:], 4):
            self.assertEqual(attach((b,), a), (index,))
            self.assertEqual(attach((a,), b), (index,))
        p = Player(0, board=[Piece(0, cell=4, items=(4, 5, TEMPO))], bag=[GUARD, 6])
        self.assertIn(TACTICAL_INDEX[Action("equip", 0, 0)], p.legal())
        self.assertNotIn(TACTICAL_INDEX[Action("equip", 1, 0)], p.legal())
        full = attach(p.board[0].items, GUARD)
        self.assertEqual(full, (4, 5, RECIPES.index((GUARD, TEMPO))))
        self.assertIsNone(attach(full, POWER))

    def test_merge_keeps_anchor_and_refunds_overflow_on_full_bench(self):
        p = Player(0, bag=[], shop=[0, None, None, None, None])
        p.board = [Piece(0, cell=17, items=(4, 5)), Piece(0, cell=3, items=(6, 7))]
        p.bench = [Piece(k) for k in range(1, 10)]
        self.assertIn(TACTICAL_INDEX[Action("buy", 0)], p.legal())
        p.buy(0)
        self.assertEqual(p.board, [Piece(0, 2, 17, (4, 5, 6))])
        self.assertEqual(p.bag, [7])
        check_layout(p.board, p.bench, p.bag, [POWER] * 5 + [GUARD, VITALITY, TEMPO])
        with self.assertRaisesRegex(AssertionError, "lost"):
            check_layout(p.board, p.bench, [], [POWER] * 5 + [GUARD, VITALITY, TEMPO])
        with self.assertRaisesRegex(AssertionError, "overlapping"):
            check_layout(p.board * 2, [], [], [])

    def test_grants_and_ghost_fights(self):
        ghosts = 0
        while not self.game.done:
            before = [p.hp for p in self.game.players]
            for i in self.game.ready:
                self.assertEqual(len(self.game.observe(i).bag), self.game.round.stage)
            fights = self.game.step(dict.fromkeys(self.game.ready, END))
            for f in fights:
                if f.ghost:
                    ghosts += 1
                if f.damage < 0:
                    before[f.left] += f.damage
                elif not f.ghost:
                    before[f.right] -= f.damage
            self.assertEqual(before, [p.hp for p in self.game.players])
            self.game.check()
        self.assertGreater(ghosts, 0)
        self.assertEqual(tuple(self.game.market.stock), SUPPLY)


class BattleTest(unittest.TestCase):
    def test_fronts_are_adjacent_and_back_rows_have_to_move(self):
        for column in range(7):
            _, fight = battle((Piece(0, cell=column),), (Piece(0, cell=6 - column),), 4, Random(1))
            left, right = fight.frames[0]
            self.assertEqual(DIST[left[0]][right[0]], 1)
            self.assertGreater(fight.frames[1][0][2], 0)
        rear = (Piece(0, cell=24),)
        _, fight = battle(rear, rear, 4, Random(1))
        left, right = fight.frames[0]
        self.assertEqual(DIST[left[0]][right[0]], 7)
        self.assertNotEqual(fight.frames[1][0][0], left[0])
        self.assertEqual(fight.frames[1][0][2], 0)

    def test_tempo_changes_second_tick(self):
        slow = (Piece(0, cell=3),)
        fast = (Piece(0, cell=3, items=(RECIPES.index((TEMPO, TEMPO)),)),)
        _, base = battle(slow, slow, 4, Random(19))
        _, buffed = battle(fast, slow, 4, Random(19))
        self.assertEqual(base.frames[1], buffed.frames[1])
        self.assertGreater(buffed.frames[2][0][2], base.frames[2][0][2])

    def test_collision_and_damage_accounting(self):
        board = tuple(Piece(i, cell=21 + i) for i in range(7))
        for seed in range(10):
            _, fight = battle(board, board, 5, Random(seed))
            self.assertLessEqual(fight.ticks, LIMIT)
            self.assertEqual(len(fight.frames), fight.ticks + 1)
            for frame in fight.frames:
                cells = [c for c, hp, _ in frame if hp > 0]
                self.assertEqual(len(cells), len(set(cells)))
                self.assertTrue(all(c in range(56) for c in cells))
                for i, j in ((slice(7), slice(7, None)), (slice(7, None), slice(7))):
                    loss = sum(f[1] for f in fight.frames[0][i]) - sum(f[1] for f in frame[i])
                    self.assertEqual(loss, sum(f[2] for f in frame[j]))
            self.assertEqual(
                tuple(v[1:] for v in fight.left + fight.right),
                tuple(v[1:] for v in fight.frames[-1]),
            )

    def test_no_survivor_or_empty_side(self):
        self.assertNotEqual(battle((), (), 2, Random(0))[0], 0)
        damage, fight = battle((), (Piece(0, cell=0),), 2, Random(0))
        self.assertLess(damage, 0)
        self.assertEqual(fight.ticks, 0)
        self.assertEqual(len(fight.frames), 1)


class TraceTest(unittest.TestCase):
    def test_tactical_round_trip_and_corruption(self):
        stream = io.StringIO()
        result = play(19, [baseline] * 8, profile=TACTICAL, trace=stream, check=True)
        self.assertEqual(result.placements, (1, 6, 3, 7, 8, 2, 4, 5))
        self.assertEqual((result.decisions, result.rounds, result.capped), (1083, 33, 0))
        stream.seek(0)
        self.assertEqual(replay(stream), result)
        with TemporaryDirectory() as directory:
            path = Path(directory) / "game.jsonl"
            path.write_text(stream.getvalue(), encoding="utf-8")
            report = build_report(path, start="4-1")
        self.assertTrue(report["tactical"])
        current = report["rounds"][report["start"]]
        self.assertIn("bag", current["steps"][0][0])
        self.assertEqual(len(current["fights"][0]), 5)
        self.assertNotIn("/*__", render(report))
        lines = stream.getvalue().splitlines()
        self.assertEqual(json.loads(lines[0])["schema"], "s19sim/2")
        for n, line in enumerate(lines[1:], 1):
            turn = json.loads(line)
            if turn["fights"]:
                frames = turn["fights"][0][4][3]
                frames[1][0][1] += 1
                lines[n] = json.dumps(turn)
                break
        with self.assertRaisesRegex(ValueError, "replay mismatch"):
            replay(io.StringIO("\n".join(lines)))
