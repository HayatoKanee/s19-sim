import json
import unittest
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory

from s19sim import CHEAP_LEVELS, END, FULL_MATCH, LOCK, MATCH_ACTIONS, Game, Piece
from s19sim.episodes import play, replay
from s19sim.match import NEUTRAL
from s19sim.player import DRAFT, UPGRADE
from s19sim.policies import baseline
from s19sim.reference import compare, read_reference
from s19sim.report import build_report
from s19sim.rules import MATCH_ROUNDS, SUPPLY
from s19sim.skirmish import _team


def hold(game):
    choices = {}
    for i in game.ready:
        legal = game.observe(i).legal
        choices[i] = END if END in legal else legal[0]
    result = game.step(choices)
    game.check()
    return result


class MatchTests(unittest.TestCase):
    def test_shared_opening_and_private_choices(self):
        g = Game(19, profile=FULL_MATCH)
        g.check()
        self.assertEqual(g.round.label, "1-1")
        selected = set()
        for n in range(8, 0, -1):
            (seat,) = g.ready
            obs = g.observe(seat)
            self.assertEqual(len(obs.phase.offers), n)
            self.assertEqual(obs.legal, tuple(range(DRAFT, DRAFT + n)))
            self.assertFalse(any(u.key in selected for u in obs.phase.offers))
            with self.assertRaises(ValueError):
                g.step({seat: END})
            self.assertEqual(obs, g.observe(seat))
            selected.add(obs.phase.offers[0].key)
            hold(g)
        self.assertEqual(len(selected), 8)
        self.assertEqual(g.round.label, "1-2")
        self.assertTrue(all(len(p.board) == len(p.bag) == 1 for p in g.live))
        self.assertTrue(all(not any(k is not None for k in p.shop) for p in g.live))

    def test_neutrals_and_level_thresholds(self):
        for profile, threshold in ((FULL_MATCH, 6), (CHEAP_LEVELS, 4)):
            g = Game(3, profile=profile)
            while g.round.draft:
                hold(g)
            for n in range(2, 5):
                self.assertEqual(g.players[0].level, n - 1)
                self.assertEqual(g.players[0].xp, 0)
                fights = hold(g)
                self.assertEqual(len(fights), 8)
                for f in fights:
                    self.assertEqual(f.right, NEUTRAL)
                    self.assertEqual(len(f.detail.right), n)
                    self.assertEqual(len(f.detail.frames), f.detail.ticks + 1)
                self.assertTrue(all(p.streak == 0 and p.hp == 100 for p in g.live))
            self.assertEqual(g.round.label, "2-1")
            self.assertEqual(g.players[0].costs[3], threshold)
            self.assertEqual(g.players[0].xp, 2)
            self.assertEqual(g.observe(0).legal, (UPGRADE, UPGRADE + 1, UPGRADE + 2))
            self.assertEqual(len(set(g.observe(0).phase.upgrades)), 3)
            self.assertTrue(all(not hasattr(q, "upgrades") for q in g.observe(0).opponents))
            hold(g)
            self.assertEqual(len(g.observe(0).phase.perks), 1)
            self.assertIn(END, g.observe(0).legal)

    def test_draft_preserves_locked_shop_and_orders_by_health(self):
        g = Game(9, profile=FULL_MATCH)
        while g.round.label != "2-3":
            hold(g)
        shop = g.players[0].shop.copy()
        g.step({i: LOCK for i in g.ready})
        hold(g)
        self.assertEqual(g.round.label, "2-4")
        hp = [g.players[i].hp for i in g.match.queue]
        self.assertEqual(hp, sorted(hp))
        while g.round.draft:
            hold(g)
        self.assertEqual(g.round.label, "2-5")
        self.assertEqual(g.players[0].shop, shop)
        self.assertFalse(g.players[0].locked)

    def test_perks_apply_once_without_mutating_piece(self):
        side = (Piece(73, cell=3),)
        basic = _team(side, False)[0]
        buff = _team(side, False, ("vigor", "armor", "focus", "haste"))[0]
        self.assertEqual(
            (
                buff.hp - basic.hp,
                buff.guard - basic.guard,
                buff.resist - basic.resist,
                buff.mana - basic.mana,
                buff.tempo - basic.tempo,
            ),
            (120, 10, 10, 15, 10),
        )
        self.assertEqual(_team(side, False)[0], basic)

    def test_all_rounds_reconcile(self):
        g = Game(7, profile=FULL_MATCH)
        settled = 0
        while not g.done:
            rnd = g.round
            seats = {p.seat: p.hp for p in g.live}
            fights = hold(g)
            if g.settlement is None:
                self.assertFalse(fights)
                continue
            settled += 1
            self.assertEqual(set(seats), {r["seat"] for r in g.settlement})
            self.assertEqual(rnd.draft, not fights)
            participants = [
                i
                for f in fights
                for i in ([f.left] if f.ghost or f.right == NEUTRAL else [f.left, f.right])
            ]
            if fights:
                self.assertEqual(sorted(participants), sorted(seats))
            for row in g.settlement:
                self.assertEqual(row["hp"] + row["lost"], seats[row["seat"]])
                self.assertEqual(row["rank"], g.placements[row["seat"]])
        self.assertEqual(settled, g.index + 1)
        self.assertLessEqual(settled, len(MATCH_ROUNDS))
        self.assertEqual(sorted(g.placements), list(range(1, 9)))
        self.assertEqual(tuple(g.market.stock), SUPPLY)
        self.assertEqual(len(MATCH_ACTIONS), 508)


class ReplayTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        folder = TemporaryDirectory()
        cls.addClassCleanup(folder.cleanup)
        cls.path = Path(folder.name) / "trace.jsonl"
        with cls.path.open("w", encoding="utf-8") as stream:
            cls.result = play(19, [baseline] * 8, profile=CHEAP_LEVELS, trace=stream, check=True)
        cls.report = build_report(cls.path)

    def test_reference_is_separate_and_optional_values_stay_missing(self):
        sample = {
            "version": 1,
            "video_id": "01234567890",
            "start": 5,
            "finish": 55,
            "placement": 8,
            "patch": "demo",
            "context": "test",
            "terminal_second": 54,
            "terminal_hp": -2,
            "rounds": [
                {"round": "1-1", "hp": 100, "second": 5},
                {"round": "1-2", "hp": 98, "level": 1, "second": 20},
            ],
        }
        p = self.path.with_suffix(".json")
        p.write_text(json.dumps(sample), encoding="utf-8")
        result = compare(self.report, read_reference(p))
        self.assertEqual((result["overlap"], result["level_samples"], result["hp_mae"]), (2, 1, 1))
        self.assertEqual(result["first_hp_difference"], "1-2")
        self.assertIsNone(result["pvp_hp_drop_mae"])
        self.assertEqual(result["points"][-1]["next_hp"], -2)
        self.assertNotIn("reference", self.report)
        for key, value in (("second", 4), ("round", "1-4"), ("hp", False)):
            bad = json.loads(json.dumps(sample))
            bad["rounds"][1][key] = value
            p.write_text(json.dumps(bad), encoding="utf-8")
            with self.assertRaises(ValueError):
                read_reference(p)

    def test_settlement_tampering_is_rejected(self):
        data = self.path.read_text(encoding="utf-8").splitlines()
        self.assertEqual(json.loads(data[0])["schema"], "s19sim/4")
        self.assertEqual(len(self.report["rounds"]), self.result.rounds)
        for i, line in enumerate(data):
            row = json.loads(line)
            if "settlement" in row:
                row["settlement"][0]["hp"] += 1
                data[i] = json.dumps(row)
                break
        with self.assertRaisesRegex(ValueError, "replay mismatch"):
            replay(StringIO("\n".join(data)))
