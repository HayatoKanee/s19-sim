import json
import unittest
from collections import Counter
from contextlib import redirect_stdout
from copy import deepcopy
from io import StringIO
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory
from unittest.mock import patch

from s19sim import CLIENT, Game, Piece, matchup_odds, scout_odds
from s19sim.__main__ import main
from s19sim.duel import Packet, _side
from s19sim.forecast import export_forecast, forecast
from s19sim.gear import Equip
from s19sim.odds import matchup_counts
from s19sim.ordered import ClientEncounter, ClientEncounterV3, duel_client
from s19sim.policies import baseline
from s19sim.probe import probe
from s19sim.report import _matchup_rows

BOARD = {
    "patch": "19.1C",
    "round": "2-1",
    "left": [[19, 1, 2], [27, 1, 14], [27, 1, 15], [8, 1, 22]],
    "right": [[44, 1, 0], [4, 1, 1], [41, 1, 2], [10, 1, 3]],
}


def encounter(engine, left, gear=()):
    rng = Random(2)
    a = _side(left, False, 2, (), 100, frozenset(), rng, roster=engine.roster)
    b = _side((Piece(14, 1, 3),), True, 2, (), 100, frozenset(), rng, roster=engine.roster)
    return engine(a, b, rng, gear)


class OddsTests(unittest.TestCase):
    def test_three_way_probabilities_and_expected_health(self):
        hist = {3: 4, 0: 1, -5: 3}
        a = matchup_odds(hist, 2)
        b = matchup_odds(hist, 2, side="right")
        self.assertEqual((a["wins"], a["losses"], a["draws"]), (4, 3, 1))
        self.assertEqual((a["win_rate"], a["loss_rate"], a["draw_rate"]), (0.5, 3 / 8, 1 / 8))
        self.assertEqual(a["expected_hp_loss"], 17 / 8)
        self.assertEqual(b["expected_hp_loss"], 14 / 8)
        self.assertEqual(b["expected_hp_loss"], a["expected_opponent_hp_loss"])
        self.assertEqual(b["win_rate"], a["loss_rate"])
        self.assertEqual(b["draw_rate"], a["draw_rate"])
        self.assertAlmostEqual(sum(a[k] for k in ("win_rate", "loss_rate", "draw_rate")), 1.0)
        self.assertGreater(a["win_mc95"][1], a["win_rate"])
        self.assertLess(a["win_mc95"][0], a["win_rate"])
        self.assertEqual(matchup_odds({-3: 100}, 2)["win_mc95"][0], 0)
        self.assertEqual(matchup_odds({3: 100}, 2)["win_mc95"][1], 1)
        self.assertGreater(matchup_odds({0: 100}, 2)["win_mc95"][1], 0)

    def test_invalid_probability_inputs(self):
        for counts in ({}, {3: 0}, {2: -1}, {1: False}, {"1": 4}):
            with self.assertRaises(ValueError):
                matchup_odds(counts, 2)
        with self.assertRaises(ValueError):
            matchup_odds({1: 1}, 0, side="other")
        with self.assertRaises(ValueError):
            probe([BOARD], 1, model="client", side="other")
        with self.assertRaises(ValueError):
            matchup_counts((), (), 2, 0, ((), ()))

    def test_odds_reuse_signed_samples_without_reading_labels(self):
        row = {**BOARD, "observed": {"signed": -5}}
        a = probe([row], 40, model="client", opening_only=True)["cases"][0]
        b = probe(
            [{**row, "observed": {"signed": 6}}],
            40,
            model="client",
            opening_only=True,
            side="right",
        )["cases"][0]
        self.assertEqual(a["signed_counts"], b["signed_counts"])
        self.assertEqual(a["odds"]["win_rate"], b["odds"]["loss_rate"])
        counts = Counter()
        for seed in range(40):
            dmg, _ = duel_client(
                tuple(Piece(*p) for p in BOARD["left"]),
                tuple(Piece(*p) for p in BOARD["right"]),
                2,
                Random(seed),
            )
            counts[dmg] += 1
        self.assertEqual(a["odds"], matchup_odds(counts, 2))

    def test_odds_cli_only_sees_start_gear(self):
        with TemporaryDirectory() as temp:
            path = Path(temp) / "fights.json"
            later = {"side": "right", "cell": 0, "item": "shojin", "second": 3}
            row = {**BOARD, "gear": [later], "observed": {"winner": "left", "signed": 50}}
            path.write_text(json.dumps({"openings": [row]}), encoding="utf-8")
            out = StringIO()
            args = ["s19sim", "odds", str(path), "--seeds", "7", "--side", "right"]
            with patch("sys.argv", args), redirect_stdout(out):
                main()
            result = json.loads(out.getvalue())
            self.assertTrue(result["opening_only"])
            expected = probe([BOARD], 7, model="client", opening_only=True, side="right")["cases"][
                0
            ]
            self.assertEqual(result["cases"][0]["wins"], expected["odds"]["wins"])
            self.assertEqual(result["cases"][0]["side"], "right")
            self.assertEqual(result["cases"][0]["seeds"], 7)
            self.assertNotIn("winner", result["cases"][0])

    def test_new_output_from_wrapped_openings_excludes_future_labels(self):
        row = {k: v for k, v in BOARD.items() if k != "patch"}
        later = {"second": 3, "item": "unavailable-after-opening"}
        original = forecast(BOARD, 4)
        reviewed = forecast(
            {
                "patch": "19.1C",
                "openings": [{**row, "gear": [later], "observed": {"winner": "left", "signed": 6}}],
            },
            4,
        )
        self.assertEqual(original, reviewed)
        with self.assertRaises(ValueError):
            forecast({"patch": "19.1B", "openings": [BOARD]}, 3)
        with self.assertRaises(ValueError):
            forecast({**BOARD, "gear": [{"second": -1}]}, 3)
        with TemporaryDirectory() as folder:
            path = Path(folder) / "odds.html"
            original["cases"][0]["id"] = "</script>example"
            export_forecast(original, path)
            text = path.read_text("utf-8")
            self.assertNotIn("</script>example", text)
            self.assertNotIn("__FORECAST__", text)
            self.assertEqual(
                json.loads(
                    text.split('id="data" type="application/json">')[1].split("</script>")[0]
                ),
                original,
            )
            with self.assertRaises(FileExistsError):
                export_forecast(original, path)

    def test_scouting_uses_public_opponents_and_a_separate_rng(self):
        game = Game(127, profile=CLIENT, capture_frames=False)
        with self.assertRaises(ValueError):
            scout_odds(game.observe(game.ready[0]), 3)
        while game.round.label != "2-1":
            game.step({i: baseline(game.observe(i)) for i in game.ready})
        game.step({i: baseline(game.observe(i)) for i in game.ready})
        obs = game.observe(0)
        rng = game._battles.getstate()
        first = scout_odds(obs, 5)
        self.assertEqual(len(first["matchups"]), 7)
        self.assertEqual(first["rival_perks"], "unknown")
        self.assertEqual(first["matchups"][0], scout_odds(obs, 5, opponent=1)["matchups"][0])
        self.assertEqual(first, scout_odds(obs, 5))
        self.assertEqual(game._battles.getstate(), rng)
        self.assertEqual(game.observe(0), obs)
        self.assertAlmostEqual(
            first["uniform_mean"]["win_rate"], sum(r["win_rate"] for r in first["matchups"]) / 7
        )
        with self.assertRaises(ValueError):
            scout_odds(obs, 3, opponent=0)
        self.assertEqual(scout_odds(obs._replace(board=()), 1)["uniform_mean"]["win_rate"], 0)
        game.check()

    def test_replay_ignores_finals_and_does_not_overwrite_a_ghost_owner(self):
        def side(key):
            return [[[key, 1, 0, []], 100, 30]]

        row = {
            "steps": [[{"phase": {"perks": []}}] for _ in range(3)],
            "fights": [
                [0, 1, False, 4, [99, side(3), side(7)]],
                [2, 1, True, -5, [3, side(7), side(7)]],
            ],
        }
        initial = _matchup_rows(row, 2, 20)
        self.assertEqual(initial[1]["opponent"], 0)
        self.assertEqual(initial[0]["win_rate"], initial[1]["loss_rate"])
        self.assertTrue(initial[2]["ghost"])
        changed = deepcopy(row)
        changed["fights"][0][3] = -4
        changed["fights"][0][4][1][0][1:] = [0, 999]
        self.assertEqual(initial, _matchup_rows(changed, 2, 20))

    def test_first_guard_numeric_panels(self):
        left = (Piece(21, 1, 0), Piece(6, 1, 1), Piece(7, 2, 21))
        expected = {ClientEncounterV3: [72, 62, 40], ClientEncounter: [87, 77, 40]}
        for cls, resists in expected.items():
            scene = encounter(cls, left)
            self.assertEqual([u.guard for u in scene.units[:3]], resists)
            self.assertEqual([u.resist for u in scene.units[:3]], resists)
        lone = encounter(ClientEncounter, left[:1])
        self.assertEqual(lone.units[0].guard, 50)

    def test_gear_and_four_star_limits(self):
        left = [Piece(7, 2, 21), Piece(6, 1, 3)]
        scene = encounter(ClientEncounter, left, (Equip(0, 0, "radiant_shojin"),))
        self.assertEqual((scene.units[0].regen, scene.units[0].mana_on_hit), (4, 10))
        board = {"patch": "19.1C", "round": "2-1", "left": [[7, 4, 21]], "right": [[14, 1, 3]]}
        case = probe([board], 1, model="client")["cases"][0]
        self.assertEqual(case["four_star_attack_spell_fallback_keys"], [7])
        with self.assertRaisesRegex(ValueError, "four-star"):
            probe([board], 1, model="roles-v3")
        with self.assertRaisesRegex(ValueError, "speed proxy"):
            probe(
                [
                    {
                        **board,
                        "gear": [{"side": "left", "cell": 21, "item": "rageblade"}],
                        "left_speed": [21],
                    }
                ],
                1,
                model="client",
            )

    def test_stacking_items_and_swift_threshold(self):
        team = [Piece(13, 1, 3), Piece(7, 1, 2)]
        scene = encounter(
            ClientEncounter, team, (Equip(0, 0, "rageblade"), Equip(0, 1, "swiftstriker"))
        )
        self.assertEqual([u.swift for u in scene.units[:2]], [5, 5])
        self.assertEqual(scene.units[0].stacking_speed, 70)
        self.assertEqual(scene.units[0].tempo, 84)
        scene = encounter(ClientEncounter, [Piece(21, 1, 2)], (Equip(0, 0, "titan"),))
        u = scene.units[0]
        self.assertEqual(u.guard, 70)
        start = u.maximum
        for _ in range(24):
            scene.resolve(Packet(1, 0, 1, False))
        self.assertEqual((u.titan, u.damage_bonus, u.maximum), (24, 48, start))
        scene.resolve(Packet(1, 0, 1, False, stun=8))
        self.assertEqual(
            (u.titan, u.damage_bonus, u.maximum, u.stun), (25, 50, start + start * 15 // 100, 0)
        )
        self.assertEqual(u.maximum - u.hp, 25)
        scene.resolve(Packet(1, 0, 1, False, stun=4))
        self.assertEqual((u.titan, u.stun), (25, 0))
