"""Regressions for the optional first-cast and opening resource experiments."""

import unittest
from copy import deepcopy
from random import Random

from s19sim.calibration import calibrate
from s19sim.duel import HZ, Event, Impact, Packet, duel
from s19sim.firstcasts import FirstCasts, first_reset
from s19sim.flight import FlightStudy, travel_ticks
from s19sim.formation import Piece
from s19sim.gear import Equip
from s19sim.ordered import OrderedEncounter
from s19sim.rulecheck import _scene
from s19sim.stats import TABLE
from s19sim.timing_study import TimingStudy


def fight():
    return {
        "id": "round",
        "game": "one",
        "round": "2-2",
        "split": "development",
        "left": [[7, 2, 21]],
        "right": [[0, 2, 3], [10, 1, 4]],
        "observed": {
            "timeline": [
                {"side": "left", "cell": 21, "ms": t, "mana": mp, "confidence": 90}
                for t, mp in ((0, 8), (100, 94), (200, 0), (300, 0))
            ]
        },
    }


def sample(**change):
    return {
        "side": "left",
        "cell": 21,
        "target_cell": 3,
        "ms": 500,
        "display_damage": 100,
        "hp_loss_pp": 5,
        **change,
    }


class ResetTests(unittest.TestCase):
    def test_opening_and_drop_must_be_observable(self):
        points = [(0, 10), (200, 90), (300, 89), (400, 1), (500, 9)]
        reset = first_reset(points)
        self.assertEqual(reset["status"], "observed_reset")
        self.assertEqual([reset[k] for k in ("from_ms", "to_ms")], [300, 400])
        for seq, status in (
            ([], "untracked"),
            (points[1:], "incomplete_prefix"),
            (points[:-1], "unconfirmed"),
            (points[:-1] + [(500, 95)], "unconfirmed"),
            ([(0, 10), (500, 100), (600, 0), (700, 1)], "incomplete_prefix"),
            ([(0, 80), (100, 40), (200, 90), (300, 0), (400, 1)], "incomplete_prefix"),
            ([(0, 95), (300, 0), (400, 1)], "unconfirmed"),
            ([(0, 95), (100, 93)], "no_visible_reset"),
        ):
            with self.subTest(seq=seq):
                self.assertEqual(first_reset(seq)["status"], status)

    def test_untrusted_read_cannot_supply_a_reset(self):
        row = fight()
        row["observed"]["timeline"][1]["confidence"] = 79
        case = calibrate([row], 1, casts=True)["cases"][0]
        self.assertEqual(case["first_casts"][0]["reset"]["status"], "no_visible_reset")
        self.assertEqual(case["first_casts"][1]["reset"]["status"], "untracked")

    def test_review_validation(self):
        for item in (
            sample(cell=True),
            sample(target_cell=True),
            sample(cell=4),
            sample(ms=-1),
            sample(ms=10),
            sample(display_damage=False),
            sample(hp_loss_pp=float("nan")),
            sample(target_cell=0),
            sample(side="other"),
            sample(hp_loss_pp=101),
            sample(ms=60100),
        ):
            row = fight()
            row["observed"]["first_hits"] = [item]
            with self.subTest(item=item), self.assertRaises(ValueError):
                calibrate([row], 1, casts=True)
        row = fight()
        row["observed"]["first_hits"] = [sample(), sample()]
        with self.assertRaises(ValueError):
            calibrate([row], 1, casts=True)

    def test_labels_cannot_change_predictions_or_example_seed(self):
        board = fight()
        base = calibrate([board], 6, details=True)
        decorated = deepcopy(board)
        observed = decorated["observed"]
        observed["cast_samples"] = observed["timeline"]
        observed["first_hits"] = [sample()]
        full = calibrate([decorated], 6, details=True, casts=True)
        self.assertEqual(full["splits"], base["splits"])
        case = full["cases"][0]
        self.assertEqual(case.pop("cast_low_confidence_skipped"), 0)
        self.assertEqual(len(case.pop("first_casts")), 3)
        self.assertEqual(case, base["cases"][0])
        self.assertEqual(full["first_casts"]["development"]["targets_checked"], 1)
        self.assertEqual(full["first_casts"]["holdout"]["units"], 0)

    def test_reviewed_recipient_never_selects_a_study_target(self):
        for study in ("fixed", "distance"):
            board = fight()
            board["left"] = [[14, 2, 21]]
            observed = board["observed"]
            observed["first_hits"] = [sample()]
            a = calibrate([board], 6, details=True, timing_study=study)["cases"][0]
            observed["first_hits"] = [sample(target_cell=4, ms=9200, display_damage=8)]
            b = calibrate([board], 6, details=True, timing_study=study)["cases"][0]
            with self.subTest(study=study):
                self.assertNotEqual(
                    a["first_casts"][0].pop("review"), b["first_casts"][0].pop("review")
                )
                self.assertEqual(a, b)


class AttributionTests(unittest.TestCase):
    def scored(self, waves):
        from s19sim.calibration import _readings

        units = [
            {"side": s, "cell": cell, "key": k}
            for s in ("left", "right")
            for k, _, cell in fight()[s]
        ]
        readings, _ = _readings(fight()["observed"]["timeline"], units)
        audit = FirstCasts(len(units))
        for hits in waves:
            audit.collect([Event(1, 0, "cast", 2), Event(7, 0, "cast", 1)], hits)
        return audit.score(units, readings, [sample()])[0]

    def setUp(self):
        self.hit = Impact(1, 2, 0, 1, "cast", "magic", 150, 150, 50, 100, 40, 50, 10, None, 1000)

    def test_direct_wave_excludes_basic_burn_later_cast_and_later_hit(self):
        h = self.hit
        result = self.scored(
            [
                [
                    h._replace(trigger="burn", tick=1),
                    h._replace(trigger="attack", tick=1),
                    h,
                    h._replace(tick=3, target=2),
                    h._replace(launched=7, tick=8, target=2),
                ]
            ]
        )
        rev = result["review"]
        self.assertEqual(rev["display_damage"]["median"], 100)
        self.assertEqual(rev["hp_loss_pp"]["median"], 5)
        self.assertEqual(rev["joint_seeds"], 1)
        self.assertEqual([i["cell"] for i in result["recipients"]], [3])

    def test_display_excludes_carry_but_hp_comparison_includes_it(self):
        rev = self.scored([[self.hit._replace(display_damage=99)]])["review"]
        self.assertEqual(rev["display_damage"]["median"], 99)
        self.assertEqual(rev["hp_loss_pp"]["median"], 5)

    def test_non_damaging_first_cast_does_not_steal_a_later_hit(self):
        r = self.scored([[self.hit._replace(launched=7, tick=9)]])
        self.assertEqual(r["cast"]["median_ms"], 250)
        self.assertEqual(r["recipients"], [])
        self.assertIsNone(r["review"]["impact"]["median_ms"])
        self.assertIsNone(r["review"]["display_damage"]["error"])

    def test_no_joint_pass_or_amount_from_marginal_predictions(self):
        h = self.hit
        rev = self.scored(
            [[h._replace(target=2)], [h._replace(tick=5)], [], [h._replace(target=2)]]
        )["review"]
        self.assertFalse(rev["joint_majority"])
        self.assertEqual(rev["joint_seeds"], 0)
        self.assertFalse(rev["target_majority"])
        self.assertIsNone(rev["impact"]["median_ms"])
        self.assertIsNone(rev["display_damage"]["median"])

    def test_parallel_targets_and_multiple_packets_have_separate_meanings(self):
        h = self.hit
        res = self.scored([[h, h, h._replace(target=2)]])
        self.assertEqual(len(res["recipients"]), 2)
        self.assertEqual(res["review"]["target_seeds"], 1)
        self.assertIsNone(res["review"]["display_damage"]["median"])
        self.assertIsNone(res["review"]["hp_loss_pp"]["median"])


class StudyTests(unittest.TestCase):
    def test_timing_is_opt_in(self):
        baseline = calibrate([fight()], 2, casts=True)
        trial = calibrate([fight()], 2, timing_study="fixed")
        self.assertNotIn("study", baseline)
        self.assertIn("study", trial)
        self.assertEqual(baseline, calibrate([fight()], 2, casts=True))
        with self.assertRaises(ValueError):
            calibrate([fight()], 1, model="roles-v2", timing_study="fixed")
        with self.assertRaises(ValueError):
            calibrate([fight()], 1, timing_study="invalid")

    def test_flight_uses_only_simulated_positions_at_launch(self):
        self.assertEqual(travel_ticks(0, 1), 5)
        self.assertEqual(travel_ticks(0, 6), 7)
        for a in range(56):
            self.assertEqual(travel_ticks(2, a), travel_ticks(53, 55 - a))
        encounter = _scene(FlightStudy, ((14, 3),))
        u, v = encounter.units[:2]
        u.cell, v.cell = 0, 1
        encounter.queue_spell(Packet(0, 1, 170, True), 2)
        v.cell = 6
        encounter.queue_spell(Packet(0, 1, 170, True), 2)
        self.assertEqual(sorted(encounter.pending), [encounter.now + 5, encounter.now + 7])

    def test_resource_tiers_count_distinct_highest_stars(self):
        def opening(left, engine=TimingStudy):
            out = []
            duel(
                tuple(Piece(*p) for p in left),
                (Piece(9, 1, 0),),
                2,
                Random(1),
                engine=engine,
                initial=out,
            )
            return [u.cap for u in out]

        unchanged = opening([(7, 1, 21), (7, 1, 22), (19, 1, 1)])
        self.assertEqual(unchanged[:3], [40, 40, 80])
        lineup = [(7, 2, 21), (7, 1, 22), (19, 1, 1)]
        self.assertEqual(opening(lineup)[:3], [36, 36, 72])
        self.assertEqual(opening(lineup, OrderedEncounter)[:3], [40, 40, 80])

    def test_channel_keeps_pre_mitigation_power_and_lock(self):
        f = _scene(TimingStudy, ((31, 3),))
        u = f.units[0]
        u.target = 1
        f.cast(0, [1])
        self.assertEqual(u.action_lock, u.lock)
        self.assertEqual(u.lock - f.now, 10)
        self.assertEqual(sorted(f.pending), list(range(f.now + 2, f.now + 12)))
        self.assertEqual(
            sum(p.raw for wave in f.pending.values() for p in wave), 550 * u.potency // 100
        )

    def test_explicit_item_uses_one_non_stacking_burn(self):
        f = _scene(OrderedEncounter, ((22, 3),))
        a, b = f.units[:2]
        a.stun = b.stun = 1000
        tempo, amp = a.tempo, a.amp
        f.equip(Equip(0, 0, "red_buff"))
        self.assertEqual(a.tempo - tempo, round(TABLE[22].speed * 0.45))
        self.assertEqual(a.amp - amp, 3)
        f.resolve(Packet(0, 1, 50, True))
        f.resolve(Packet(0, 1, 50, False))
        self.assertEqual(b.burn_end, 5 * HZ)
        f.damage_log = []
        for i in range(1, 6 * HZ + 1):
            f.step(i)
        self.assertEqual([h.tick for h in f.damage_log if h.trigger == "burn"], [4, 8, 12, 16, 20])
