import json
import unittest
from io import StringIO
from random import Random

from s19sim import COST, TACTICAL_V2, Game, Piece
from s19sim.episodes import play, replay
from s19sim.policies import baseline
from s19sim.rules import STAGE_DAMAGE
from s19sim.skirmish import LIMIT, OVERTIME, Actor, _choose, _hit, _team, _tick, skirmish
from s19sim.stats import TABLE


class SkirmishTests(unittest.TestCase):
    def test_snapshot(self):
        self.assertEqual(len(TABLE), len(COST))
        self.assertEqual(TABLE[77].hp[0], 1300)
        self.assertEqual(TABLE[79].hp[0], 1250)
        archer = _team((Piece(73, 2, 5),), False)[0]
        self.assertEqual((archer.hp, archer.attack, archer.tempo), (1620, 90, 80))
        self.assertEqual((archer.reach, archer.mana, archer.cap), (5, 50, 180))
        for row in TABLE:
            self.assertTrue(0 <= row.start <= row.cap)
            self.assertGreater(min(*row.hp, row.speed, row.reach), 0)
            self.assertGreaterEqual(min(row.ad), 0)

    def test_zero_ad_is_preserved(self):
        actor = _team((Piece(93, cell=0),), False)[0]
        target = Actor(29, 100, 10, 0, 1, 100)
        self.assertEqual(actor.attack, 0)
        _hit(actor, target, actor.attack, False)
        self.assertEqual((actor.dealt, target.hp), (0, 100))

    def test_locked_target_and_reselection(self):
        units = [Actor(cell, 100, 10, 0, 4, 100) for cell in (28, 29, 31)]
        units[0].target = 2
        self.assertIsNone(_choose(units[0], units, [1, 2], {28, 29, 31}, False))
        self.assertEqual(units[0].target, 2)
        _choose(units[0], units, [1], {28, 29}, False)
        self.assertEqual(units[0].target, 1)

    def test_shields_and_actual_damage(self):
        a = Actor(28, 100, 40, 0, 1, 100, cap=20, mana=18)
        b = Actor(29, 100, 30, 100, 1, 100, charge=100)
        _tick([a, b], 1, Random(1), 1)
        self.assertEqual((a.action, a.mana, a.shield, a.absorbed, a.hp), ("ward", 0, 50, 30, 100))
        self.assertEqual((b.hp, b.dealt), (60, 0))
        _hit(a, b, 30, False)
        self.assertEqual(b.hp, 45)
        _hit(a, b, 1000, True)
        self.assertEqual((a.dealt, b.hp), (100, 0))

    def test_passive_and_simultaneous_knockout(self):
        solo = (Piece(4, cell=3),)
        damage, fight = skirmish(solo, solo, 2, Random(0))
        self.assertEqual((damage, fight.draw_loss), (0, STAGE_DAMAGE[2]))
        self.assertEqual([r.hp for r in fight.frames[-1]], [0, 0])
        self.assertTrue(all(r.mana == 0 and r.action != "ward" for f in fight.frames for r in f))

    def test_draw_charges_real_players_only(self):
        for ghost in (True, False):
            game = Game(7, profile=TACTICAL_V2)
            a, b = game.players[:2]
            a.board.clear()
            b.board.clear()
            gold = a.gold, b.gold
            hp = a.hp, b.hp
            loss = STAGE_DAMAGE[game.round.stage]
            game._fight(a, b, ghost)
            self.assertEqual((a.gold, b.gold), gold)
            self.assertEqual((a.hp, b.hp), (hp[0] - loss, hp[1] if ghost else hp[1] - loss))
            self.assertEqual((a.streak, b.streak), (-1, 0 if ghost else -1))

    def test_overtime(self):
        for tick, damage in ((OVERTIME, 100), (LIMIT, 300)):
            units = [Actor(c, 500, 100, 0, 1, 100, charge=100) for c in (28, 29)]
            _tick(units, 1, Random(1), tick)
            self.assertEqual(units[0].dealt, damage)

    def test_seeded_replay_and_tampering(self):
        trace = StringIO()
        result = play(19, [baseline] * 8, trace=trace, check=True, profile=TACTICAL_V2)
        trace.seek(0)
        self.assertEqual(replay(trace), result)
        data = trace.getvalue().splitlines()
        self.assertEqual(json.loads(data[0])["schema"], "s19sim/3")
        for i, line in enumerate(data[1:], 1):
            turn = json.loads(line)
            if turn["fights"]:
                turn["fights"][0][4][3][0][0][3] += 1
                data[i] = json.dumps(turn)
                break
        with self.assertRaisesRegex(ValueError, "replay mismatch"):
            replay(StringIO("\n".join(data)))
