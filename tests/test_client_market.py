import unittest
from collections import Counter
from random import Random

from s19sim import CLIENT, END, Game, Piece, Unit
from s19sim.baseline import CLIENT_V3
from s19sim.combat import rating
from s19sim.formation import GUARD
from s19sim.groups import board_unlocks, item_unlocks
from s19sim.market import Market
from s19sim.ordered import duel_client
from s19sim.player import TACTICAL_INDEX, Action, Player
from s19sim.quests import REVIEW_ONLY, Contribution, Progress, reviewed_unlocks
from s19sim.rules import COST, GATED, LEGACY_GATED, OPEN, SUPPLY
from s19sim.stats import CLIENT_TABLE, TABLE


class MarketRevisionTests(unittest.TestCase):
    def test_published_counts_and_legacy_exclusions(self):
        self.assertEqual(Counter(COST[k] for k in OPEN), {1: 14, 2: 13, 3: 14, 4: 13, 5: 8})
        self.assertEqual(Counter(COST[k] for k in GATED), {1: 1, 2: 5, 3: 2, 4: 9, 5: 11, 7: 4})
        self.assertEqual(sum(SUPPLY[k] for k in OPEN), 1199)
        self.assertEqual(sum(SUPPLY), 1615)
        self.assertEqual(LEGACY_GATED - GATED, {26, 28, 40, 46})
        for profile in (CLIENT, CLIENT_V3):
            game = Game(7, profile=profile)
            p = game.players[0]
            p.level = 4
            counts = Counter()
            for _ in range(400):
                game._refresh([p])
                counts.update(p.shop)
            game.check()
            for key in (26, 28, 40, 46):
                self.assertEqual(counts[key] > 0, profile == CLIENT)
            self.assertFalse(set(counts) & p.gated)
            self.assertFalse(p.ignored)

    def test_former_quests_only_in_archived_profile(self):
        tank = [Unit(0), Unit(9), Unit(4), Unit(6)]
        stars = [Unit(10, 2), Unit(14, 2), Unit(48)]
        for key, board in [(40, tank), (46, stars)]:
            self.assertNotIn(key, board_unlocks(board, 7))
            self.assertIn(key, board_unlocks(board, 7, profile=CLIENT_V3))
            with self.assertRaisesRegex(ValueError, "ordinary"):
                Player(0).unlock(key)

    def test_four_star_merge_at_27_keeps_inventory_and_materials(self):
        for profile, stars in [(CLIENT, [4]), (CLIENT_V3, [3, 3, 3])]:
            p = Player(0, gold=27, bag=[], profile=profile)
            m = Market()
            p.board.append(Piece(7, 1, 3, (4,)))
            m.stock[7] -= 1
            for i in range(2, 28):
                p.shop[0] = 7
                m.stock[7] -= 1
                p.buy(0)
                self.assertEqual(sum(u.copies for u in p.inventory()), i)
            self.assertEqual([p.stars for p in p.inventory()], stars)
            self.assertEqual(p.board[0].cell, 3)
            self.assertEqual(p.board[0].items, (4,))
            self.assertGreater(rating(p.board[0]), 0)
            self.assertEqual(sum(x.refund for x in p.inventory()), 27)
            self.assertEqual(m.stock[7], 3)
            m.release(p, leaving=True)
            self.assertEqual(tuple(m.stock), SUPPLY)

    def test_four_star_health_and_current_three_star_data(self):
        self.assertEqual([s.speed for s in (CLIENT_TABLE[59], CLIENT_TABLE[78])], [85, 85])
        self.assertEqual((TABLE[59].speed, TABLE[78].speed), (90, 80))
        for k, s in enumerate(CLIENT_TABLE):
            self.assertEqual(s.hp[2] - TABLE[k].hp[2], {4: 1000, 5: 5000}.get(COST[k], 0))
        for key in range(15):
            initial = []
            duel_client((Piece(key, 4, 0),), (Piece(7, 1, 21),), 2, Random(4), initial=initial)
            # Key 9 also activates its personal team buff (+75 plus a 30% bonus).
            self.assertEqual(
                initial[0].maximum, TABLE[key].hp[0] * 468 // 100 + (97 if key == 9 else 0)
            )
        with self.assertRaisesRegex(ValueError, "star"):
            duel_client((Piece(15, 4, 3),), (), 2, Random(0))

    def test_holder_level_items_and_nonstacking(self):
        for want, holder, minimum in (
            (5, Piece(13, 2, 0, (0,)), 3),
            (47, Piece(15, 2, 0, (4,)), 3),
            (16, Piece(10, 1, 2, (4, 5)), 3),
            (30, Piece(26, 1, 2, (4, 5)), 3),
            (50, Piece(7, 1, 2, (GUARD,)), 7),
            (56, Piece(0, 1, 2, (4, 5, 6)), 7),
        ):
            self.assertIn(want, item_unlocks([holder], minimum))
            self.assertNotIn(
                want, item_unlocks([holder._replace(items=holder.items[:-1])], minimum)
            )
            if minimum == 7:
                self.assertNotIn(want, item_unlocks([holder], 6))
        self.assertFalse(set(item_unlocks([Piece(13, 1, 0, (0,)), Piece(13, 2, 1)], 7)) & {5})
        self.assertNotIn(50, item_unlocks([Piece(0, 1, 2, (GUARD,))], 7))

    def test_one_front_row_member_must_use_local_board_positions(self):
        good = [Piece(7, 1, 13), Piece(13, 1, 14)]
        self.assertIn(88, board_unlocks(good, 8))
        self.assertNotIn(88, board_unlocks(good, 7))
        self.assertNotIn(88, board_unlocks(good + [Piece(1, 1, 12)], 8))

    def test_nine_traits_requires_level_and_counts_highest_star_per_key(self):
        keys = (22, 60, 4, 1, 74, 48, 67, 58, 42)
        team = [Piece(k, 2, i) for i, k in enumerate(keys)]
        self.assertIn(92, board_unlocks(team, 9))
        self.assertNotIn(92, board_unlocks(team, 8))
        self.assertNotIn(92, board_unlocks([p._replace(stars=1) for p in team], 9))

    def test_equipping_during_a_real_turn_queues_a_private_offer(self):
        game = Game(55, profile=CLIENT, capture_frames=False)
        while game.round.label != "1-2":
            game.step({i: game.observe(i).legal[0] for i in game.ready})
        p = game.players[0]
        game.market.release(p, leaving=True)
        p.board = [Piece(13, 2, 3)]
        game.market.stock[13] -= 3
        pick = TACTICAL_INDEX[Action("equip", 0, 0)]
        game.step({i: pick if i == 0 else END for i in game.ready})
        game.check()
        self.assertEqual(p.pending, [5])
        self.assertNotIn(5, game.players[1].unlocked)
        game.step({0: END})
        game.check()
        self.assertEqual(p.shop[-1], 5)
        self.assertNotIn(5, p.pending)

    def test_real_pvp_credits_the_caller_but_never_the_ghost_owner(self):
        game = Game(14, profile=CLIENT, capture_frames=False)
        game.index = next(i for i, r in enumerate(game.schedule) if r.label == "2-1")
        a, b = game.players[:2]
        a.board = [Piece(13, 2, 21), Piece(5, 2, 3)]
        b.board = [Piece(5, 1, 1), Piece(13, 1, 23)]
        game._fight(a, b, True)
        self.assertGreater(a.progress.heat_x2, 0)
        self.assertEqual(b.progress, Progress())
        game._fight(a, b, False)
        self.assertGreater(b.progress.heat_x2, 0)

    def test_pvp_progress_counts_unique_members_and_half_points(self):
        a, b, c = (Piece(k, 1, i) for i, k in enumerate((5, 13, 24)))
        rows = [(a, 0, 10), (b, 90, 100), (c, 20, 5), (Piece(65), 0, 25)]
        stats = [Contribution(1, 0), Contribution(3, 0), Contribution(1, 0), Contribution(7, 1)]
        after = Progress().after_pvp(rows, stats, 2)
        self.assertEqual(after, Progress(5, 2, 27, 140))
        self.assertEqual(Progress().after_pvp([rows[0], rows[0]], stats[:2], 7), Progress())
        nxt = after.after_pvp(rows, stats, 3)
        self.assertEqual(set(nxt.rewards()), {24, 32})
        self.assertEqual(set(Progress(9, 4, 1799, 24999).rewards()), set())
        self.assertEqual(set(Progress(10, 5, 1800, 25000).rewards()), {24, 32, 64, 85})

    def test_progress_recording_never_changes_damage_or_rng(self):
        sides = ((Piece(13, 2, 21), Piece(5, 2, 2)), (Piece(1, 1, 3),))
        stats = []
        a = Random(1)
        b = Random(1)
        self.assertEqual(duel_client(*sides, 2, a, contributions=stats), duel_client(*sides, 2, b))
        self.assertEqual(a.getstate(), b.getstate())
        self.assertEqual(len(stats), 3)
        self.assertGreater(sum(x.takedowns for x in stats), 0)

    def test_evidence_thresholds_and_exclusive_rewards(self):
        p = Player(0, level=10, board=[Piece(k, 1, i) for i, k in enumerate((7, 15, 33, 49, 71))])
        self.assertEqual(reviewed_unlocks(p.board, 10), ())
        gathered = {
            "charm_ms": 275000,
            "earnings": 320,
            "cheers": 250,
            "song_cells": range(5),
            "band_members": 5,
            "strongest_43_damage": 60000,
            "inspirations_pvp": 20,
        }
        self.assertEqual(set(reviewed_unlocks(p.board, 10, **gathered)), REVIEW_ONLY)
        early = {
            "charm_ms": 274999,
            "earnings": 319,
            "cheers": 249,
            "song_cells": range(4),
            "band_members": 4,
            "strongest_43_damage": 60000,
            "inspirations_pvp": 20,
        }
        self.assertEqual(reviewed_unlocks(p.board, 9, **early), ())
        p.unlock(71)
        p.record_review(**gathered)
        p.record_review(**gathered)
        self.assertNotIn(72, p.pending)
        self.assertEqual(set(p.pending), p.unlocked)
        self.assertEqual(len(p.pending), 6)
        with self.assertRaises(ValueError):
            p.record_review(cheers=-1)
