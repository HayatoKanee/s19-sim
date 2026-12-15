"""The opt-in profile must earn its six extra signals inside the simulator."""

import io
import json
import unittest
from collections import Counter
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from s19sim import (
    CLIENT,
    COLLECT,
    END,
    MATCH_ACTIONS,
    SEASON,
    SEASON_ACTIONS,
    Game,
    Piece,
    scout_odds,
)
from s19sim.augments import COMBAT
from s19sim.duel import HZ
from s19sim.episodes import play, replay
from s19sim.groups import board_unlocks
from s19sim.policies import baseline
from s19sim.quests import REVIEW_ONLY
from s19sim.report import build_report
from s19sim.rules import MATCH_ROUNDS, SHOP
from s19sim.season_rules import (
    COLLABS,
    CombatTotals,
    SeasonState,
    choose_instruments,
    deployment_unlocks,
    empowered_cells,
    strongest_43,
)


def board(*keys):
    return [Piece(k, 1, c) for k, c in zip(keys, (3, 4, 9, 11, 17, 18, 6, 27, 1, 0))]


def match():
    game = Game(19, profile=SEASON, capture_frames=False)
    game.match.queue.clear()
    game.match.offers.clear()
    game.index = MATCH_ROUNDS.index((2, 2))
    for p in game.players:
        p.level = 7
        p.season = SeasonState(COLLABS[0])
    return game, game.players[0], game.players[1]


class SeasonEconomy(unittest.TestCase):
    def test_collab_is_shared_reproducible_and_separate_from_first_draft(self):
        self.assertEqual(len(set(COLLABS)), 40)
        for group in COLLABS:
            self.assertIn(len(group), (5, 6))
            self.assertEqual(tuple(sorted(set(group))), group)
            self.assertNotIn(93, group)
        lobby = set()
        for seed in (7, 19, 123, 321, 222):
            a, b = Game(seed, profile=SEASON), Game(seed, profile=CLIENT)
            self.assertEqual(a.match.offers, b.match.offers)
            self.assertEqual(a.match.queue, b.match.queue)
            members = a.players[0].season.collab
            self.assertEqual({p.season.collab for p in a.players}, {members})
            self.assertEqual(Game(seed, profile=SEASON).players[1].season.collab, members)
            self.assertIsNone(b.players[0].season)
            lobby.add(members)
        self.assertGreater(len(lobby), 1)
        self.assertEqual(SEASON_ACTIONS[:-1], MATCH_ACTIONS)
        self.assertEqual(SEASON_ACTIONS[COLLECT].kind, "collect")

    def test_dynamic_group_only_counts_toward_nine_when_present(self):
        lineup = board(9, 7, 45, 38, 28, 23, 27, 60, 44)
        self.assertNotIn(92, board_unlocks(lineup, 9, profile=CLIENT, collab=COLLABS[21]))
        self.assertNotIn(92, board_unlocks(lineup, 9, profile=SEASON))
        self.assertIn(92, board_unlocks(lineup, 9, profile=SEASON, collab=COLLABS[21]))

    def test_thresholds_and_minimum_level(self):
        progress = SeasonState(
            COLLABS[0],
            band=(1, 2, 3, 4, 5),
            captivated_ticks=275 * HZ - 1,
            bling=319,
            cheers=249,
            damage43=59999,
            inspirations=19,
        )
        self.assertEqual(progress.rewards(10, HZ), ())
        for field, value, key in (
            ("captivated_ticks", 275 * HZ, 62),
            ("bling", 320, 72),
            ("cheers", 250, 75),
            ("damage43", 60000, 90),
            ("inspirations", 20, 93),
        ):
            ready = progress._replace(**{field: value})
            self.assertEqual(ready.rewards(10, HZ), (key,))
            if key == 90:
                self.assertNotIn(key, ready._replace(band=(1, 2, 3, 4)).rewards(10, HZ))
            if key == 93:
                self.assertNotIn(key, ready.rewards(9, HZ))

    def test_a_side_earnings_and_choice_lock(self):
        game, p, _ = match()
        state = p.season
        for keys, win, expected in (
            ((4, 4, 27), True, 0),
            ((4, 27, 38), True, 21),
            ((4, 27, 38), False, 6),
            ((4, 27, 38, 44, 66), True, 32),
            ((4, 27, 38, 44, 66), False, 12),
        ):
            result = state.after_pvp(board(*keys), CombatTotals(), 3, win)
            self.assertEqual(result.bling, expected)
        p.unlock(71)
        p.season = state._replace(bling=320)
        game._season_rewards(p)
        self.assertNotIn(72, p.unlocked)
        other = game.players[1]
        other.season = p.season
        game._season_rewards(other)
        other.unlock(71)
        self.assertEqual(other.pending, [72])

    def test_placement_counts_occupants_by_tier_without_using_order(self):
        team = board(10, 29, 46, 54, 74)
        self.assertEqual(choose_instruments(team), (10,))
        self.assertEqual(choose_instruments(team[::-1]), (10,))
        self.assertEqual(deployment_unlocks(team, 5), (84,))
        self.assertEqual(deployment_unlocks(board(10, 29, 46, 54, 54), 5), ())
        self.assertEqual(deployment_unlocks(board(10, 25, 37, 54, 74), 5), ())
        self.assertEqual(deployment_unlocks(team[:-1] + [Piece(74, 1, 26)], 5), ())
        ensemble = board(10, 29, 46, 54, 70, 74)
        cells = choose_instruments(ensemble)
        self.assertEqual(len(cells), 2)
        self.assertEqual(len(empowered_cells(ensemble, cells)), len(ensemble))

    def test_owner_only_band_purchase_conserves_shops_and_stock(self):
        game, p, q = match()
        p.board = board(43)
        game.market.stock[43] -= 1
        p.gold = 6
        game._refresh([p])
        self.assertIsNotNone(p.season.offer)
        self.assertIsNone(q.season.offer)
        self.assertEqual(len(p.shop), SHOP)
        self.assertIn(COLLECT, game.observe(0).legal)
        self.assertNotIn(COLLECT, game.observe(1).legal)
        state, stock, offered = p.season, game.market.stock.copy(), p.shop.copy()
        original = p.gold
        p.gold = state.offer - 1
        self.assertNotIn(COLLECT, game.observe(0).legal)
        with self.assertRaises(ValueError):
            state.purchase(p.board, p.gold)
        p.gold = original
        self.assertFalse(state.can_collect([], p.gold))
        game.match.upgrades[0] = COMBAT[:3]
        self.assertNotIn(COLLECT, game.observe(0).legal)
        game.match.upgrades[0] = ()
        game.step({s: END if s else COLLECT for s in game.ready})
        self.assertEqual(p.gold, original - state.offer)
        self.assertEqual(p.season.band, (state.offer,))
        self.assertEqual((p.shop, game.market.stock), (offered, stock))
        self.assertNotIn(COLLECT, game.observe(0).legal)
        self.assertIsNone(p.season.offer)
        self.assertFalse(p.season.can_collect(p.board, p.gold))
        self.assertEqual(q.season.band, ())

    def test_band_collection_can_complete_through_refresh_and_buy(self):
        game, p, _ = match()
        p.level = 10
        p.board = board(43)
        p.gold = 20
        p.season = p.season._replace(damage43=60000)
        for _ in range(250):
            game._refresh([p])
            if p.season.offer is not None:
                self.assertNotIn(90, p.unlocked)
                game.step({s: END if s else COLLECT for s in game.ready})
                if len(p.season.band) == 5:
                    break
        self.assertEqual(p.season.band, (1, 2, 3, 4, 5))
        self.assertEqual(p.gold, 5)
        self.assertIn(90, p.pending)
        game._refresh([p])
        self.assertIsNone(p.season.offer)
        self.assertEqual(p.shop[-1], 90)
        self.assertIsNone(p.season.refresh([], 10, Random(3)).offer)

    def test_strongest_is_selected_before_damage(self):
        lineup = [Piece(43, 1, 3, (4, 5)), Piece(43, 2, 8), Piece(43, 2, 7)]
        self.assertEqual(strongest_43(lineup), 2)
        lineup[1] = Piece(43, 2, 8, (6,))
        self.assertEqual(strongest_43(lineup), 1)
        self.assertIsNone(strongest_43(board(44)))

    def test_all_six_emit_from_simulated_transitions(self):
        earned = set()
        for key, team, progress in (
            (62, board(2, 26, 55), {"captivated_ticks": 275 * HZ - 1}),
            (72, board(4, 27, 38, 44, 66), {"bling": 319}),
            (75, board(0, 12, 15, 25), {"cheers": 249}),
            (90, board(43), {"band": (1, 2, 3, 4, 5), "damage43": 59999}),
            (93, board(10, 17, 18, 44), {"inspirations": 19}),
        ):
            with self.subTest(key=key):
                game, p, q = match()
                p.level = 10
                p.board = team
                p.season = p.season._replace(**progress)
                q.board = board(0) if key == 72 else [Piece(9, 3, 3), Piece(9, 3, 4)]
                self.assertNotIn(key, p.unlocked)
                game._fight(p, q, False)
                self.assertIn(key, p.pending)
                earned.add(key)
        game, p, _ = match()
        p.board = board(10, 29, 46, 54, 74)
        game._advance()
        self.assertIn(84, p.unlocked)
        earned.add(84)
        self.assertEqual(earned, REVIEW_ONLY)

    def test_five_cumulative_signals_reachable_from_zero_on_fixed_boards(self):
        # This isolates progression at level ten. It makes no claim that a
        # natural shop, budget or player would reach these particular boards.
        def team(keys, stars=2):
            cells = (3, 5, 1, 2, 18, 25, 23, 6, 17, 19)
            return [Piece(k, stars, c) for k, c in zip(keys, cells)]

        for key, keys in (
            (62, [2, 26, 4, 9, 28, 55]),
            (72, [4, 27, 38, 44, 66]),
            (75, [0, 15, 25, 36, 12, 52, 61]),
            (90, [9, 4, 21, 20, 43]),
            (93, [10, 17, 4, 9, 18, 44]),
        ):
            with self.subTest(key=key):
                game = Game(19, profile=SEASON, capture_frames=False)
                p, q = game.players[:2]
                p.level = q.level = 10
                p.gold = 70
                p.board = team(keys)
                q.board = team([9, 20, 0, 4, 6, 18, 37], 1 if key == 72 else 2)
                if key == 90:
                    p.board[-1] = Piece(43, 3, 25, (4, 5, 6))
                if key == 93:
                    p.season = q.season = SeasonState(COLLABS[0])
                self.assertEqual(p.season, SeasonState(p.season.collab))
                for idx, r in enumerate(MATCH_ROUNDS):
                    if not r.pvp:
                        continue
                    game.index = idx
                    if key == 90:
                        for refresh in range(3):
                            if refresh:
                                p.gold -= 2
                            game._refresh([p])
                            if p.season.offer is not None:
                                p.season, p.gold = p.season.purchase(p.board, p.gold)
                    game._fight(p, q, False)
                    self.assertGreaterEqual(p.gold, 0)
                    if key in p.unlocked or min(p.hp, q.hp) <= 0:
                        break
                self.assertIn(key, p.unlocked)

    def test_no_credit_for_ghost_owner_or_practice(self):
        game, p, q = match()
        p.board = q.board = board(43, 2, 26, 55)
        p.season = q.season = p.season._replace(damage43=59999, band=(1, 2, 3, 4, 5))
        original = q.season
        game._fight(p, q, True)
        self.assertGreater(p.season.damage43, original.damage43)
        self.assertEqual(q.season, original)
        self.assertNotIn(90, q.unlocked)
        game.match.neutrals = tuple(board(9, 4))
        game._practice(q)
        self.assertEqual(q.season, original)

    def test_scout_sees_own_context_only_and_cannot_change_outcome(self):
        game, p, q = match()
        p.board = board(10, 17, 18, 43)
        q.board = board(4, 27, 38, 43)
        seed = game._battles.getstate()
        expected = scout_odds(game.observe(0), 3, opponent=1)
        q.season = q.season._replace(band=(1, 2, 3, 4, 5), bling=120)
        game.match.perks[1] = ["ascension"]
        self.assertEqual(expected, scout_odds(game.observe(0), 3, opponent=1))
        self.assertEqual(expected["profile"], SEASON)
        self.assertEqual(expected["rival_band"], "unknown")
        self.assertEqual(seed, game._battles.getstate())

    def test_profile_trace_replays_with_real_augment_choices(self):
        buf = io.StringIO()
        counts = Counter()
        outcome = play(
            19,
            [baseline] * 8,
            trace=buf,
            profile=SEASON,
            compact=True,
            check=True,
            unlock_counts=counts,
        )
        self.assertTrue(counts and max(counts.values()) <= 8)
        buf.seek(0)
        self.assertEqual(replay(buf), outcome)
        lines = buf.getvalue().splitlines()
        examples = [s for line in lines[1:-1] for s in json.loads(line)["samples"]]
        self.assertTrue(any(x["action"] == COLLECT for x in examples))
        self.assertTrue(
            any(set(x["observation"]["phase"]["perks"]) & set(COMBAT) for x in examples)
        )
        with TemporaryDirectory() as d:
            path = Path(d) / "game.jsonl"
            path.write_text(buf.getvalue(), encoding="utf-8")
            report = build_report(path, odds_seeds=1)
            self.assertEqual(report["actions"], SEASON_ACTIONS)
            self.assertTrue(any(r.get("odds") for r in report["rounds"]))
        altered = json.loads(lines[1])
        altered["samples"][0]["observation"]["season"]["bling"] = 900
        lines[1] = json.dumps(altered, sort_keys=True, separators=(",", ":"))
        with self.assertRaises(ValueError):
            replay(io.StringIO("\n".join(lines) + "\n"))
