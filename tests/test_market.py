import unittest
from collections import Counter
from random import Random

from s19sim import COST, END, INDEX, LOCK, ROLL, Action, Game, Unit
from s19sim.market import Market
from s19sim.player import Player
from s19sim.rules import GATED, ODDS, OPEN, ROUNDS, SUPPLY, TIER, Round, income


class EconomyTest(unittest.TestCase):
    def test_profile(self):
        self.assertEqual(Counter(COST), {1: 15, 2: 18, 3: 16, 4: 22, 5: 19, 7: 4})
        self.assertEqual(len(GATED), 32)
        self.assertEqual(len(OPEN), 62)
        self.assertEqual(TIER[91], 5)
        self.assertEqual(SUPPLY[91], 9)
        self.assertTrue(all(sum(row) == 100 for row in ODDS.values()))
        self.assertEqual(sum(r.pvp for r in ROUNDS), 35)

    def test_xp_carry_cap_and_interest(self):
        p = Player(0, level=7, xp=58)
        p.add_xp(4)
        self.assertEqual((p.level, p.xp), (8, 2))
        p.add_xp(200)
        self.assertEqual((p.level, p.xp), (10, 0))
        self.assertNotIn(INDEX[Action("xp")], p.legal())
        self.assertEqual(income(9, 0), (5, 0))
        self.assertEqual(income(50, -6), (13, 5))
        self.assertEqual(income(90, 5), (12, 5))

    def test_lock_holds_exactly_one_refresh(self):
        g = Game(1)
        original = g.observe(0).shop
        g.step({i: LOCK if i == 0 else END for i in g.ready})
        g.step({0: END})
        self.assertEqual(g.observe(0).shop, original)
        self.assertFalse(g.observe(0).locked)
        g.step(dict.fromkeys(g.ready, END))
        self.assertNotEqual(g.observe(0).shop, original)
        g.check()

    def test_full_bench_cascade_and_sale(self):
        g = Game(11)
        p = g.players[0]
        g.market.release(p, leaving=True)
        p.board = [Unit(1, 2), Unit(1, 2), Unit(1)]
        p.bench = [Unit(1)] + [Unit(k) for k in (0, 2, 3, 4, 6, 7, 8, 9)]
        p.shop = [1, 2, None, None, None]
        for unit in p.inventory():
            g.market.stock[unit.key] -= unit.copies
        g.market.stock[1] -= 1
        g.market.stock[2] -= 1
        g.check()
        self.assertNotIn(INDEX[Action("buy", 1)], p.legal())
        buy = INDEX[Action("buy", 0)]
        g.step({i: buy if i == 0 else END for i in g.ready})
        self.assertEqual(p.board, [Unit(1, 3)])
        self.assertEqual(p.gold, 9)
        g.check()
        before = g.market.stock[1]
        g.step({0: INDEX[Action("sell_board", 0)]})
        self.assertEqual(g.market.stock[1], before + 9)
        self.assertEqual(p.gold, 18)
        g.check()

    def test_no_locked_draws_and_empty_market(self):
        market = Market()
        p = Player(0, level=10)
        rng = Random(8)
        for _ in range(100):
            market.fill(p, rng, Counter())
            self.assertTrue(set(p.shop) <= OPEN)
            market.release(p)
        self.assertEqual(tuple(market.stock), SUPPLY)
        market.stock = [0] * len(COST)
        market.fill(p, rng, Counter())
        self.assertEqual(p.shop, [None] * 5)

    def test_early_roll_unlock_is_private_and_not_retroactive(self):
        g = Game(19)
        for _ in range(4):
            g.step({i: ROLL if i == 0 else END for i in g.ready})
        self.assertEqual(g.observe(0).pending, (31,))
        self.assertNotIn(31, g.observe(0).shop)
        g.step({0: ROLL})
        self.assertEqual(g.observe(0).shop[-1], 31)
        self.assertEqual(g.observe(0).pending, ())
        self.assertNotIn(31, g.players[1].unlocked)
        g.check()
        p = Player(0)
        for _ in range(4):
            p.record_roll(Round(2, 5))
        self.assertNotIn(31, p.unlocked)

    def test_forced_slot_and_stock_exhaustion(self):
        m = Market()
        rng = Random(9)
        p, q = Player(0), Player(1)
        p.unlock(91)
        q.unlock(91)
        m.stock[91] = 1
        m.fill(p, rng, Counter())
        m.fill(q, rng, Counter())
        self.assertEqual(p.shop[-1], 91)
        self.assertNotIn(91, q.shop)
        self.assertEqual(q.pending, [91])
        m.release(p)
        m.release(q)
        m.fill(q, rng, Counter())
        self.assertEqual(q.shop[-1], 91)
        self.assertEqual(m.stock[91], 0)

    def test_ignored_offers_and_contested_weights(self):
        p, m = Player(0), Market()
        p.unlock(91)
        p.ignored[91] = 4
        self.assertEqual(m.weight(91, p, Counter(), Counter()), 20 * 9)
        owned = Counter({91: 3})
        self.assertEqual(m.weight(91, p, owned, Counter({91: 3})), 50 * 9)
        self.assertEqual(m.weight(91, p, owned, Counter({91: 4})), 100 * 9)
