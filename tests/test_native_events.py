import unittest
from pathlib import Path

from s19sim.tracking import OBSCURED_HP, OBSCURED_MANA, OVERLAY, WEAK_BADGE, Bar
from s19sim.validation.__main__ import parser
from s19sim.validation.native_events import measure_native, transitions


def sample(mana, **kwargs):
    return Bar(91, 400, 170, -2, 63, mana)._replace(**kwargs)


class FrameChangesTest(unittest.TestCase):
    def test_consecutive_source_frames_bound_an_event_even_at_fractional_rates(self):
        frames = [[sample(v)] for v in [62, 62, 0, 0, 0]]
        (event,) = transitions(frames, 30000 / 1001, start=2166)
        self.assertEqual(event["frame"], 2168)
        self.assertEqual(event["interval_ms"], [33.367, 66.733])
        self.assertEqual(event["widths"], [62, 62, 0, 0])
        self.assertEqual((event["side"], event["stars"]), ("right", 2))
        self.assertEqual(event["kind"], "mana_reset")
        self.assertNotIn("cell", event)

    def test_no_reset_from_flashes_disappearance_or_partial_drop(self):
        for readings in ([62, 62, 0, 62], [62, 62, None, 0, 0], [62, 62, 13, 13], [48, 48, 0, 0]):
            frames = [[] if v is None else [sample(v)] for v in readings]
            self.assertEqual(transitions(frames, 60), [])

    def test_reject_identity_switches_and_crowding_on_either_side(self):
        for wrong in ({"stars": 2}, {"stars": -1}, {"scale": 16}, {"x": 476}):
            frames = [[sample(62)]] * 2 + [[sample(0, **wrong)]] * 2
            self.assertFalse(transitions(frames, 60))
        for i in range(4):
            frames = [[sample(v)] for v in (62, 62, 0, 0)]
            frames[i].append(sample(0, x=406))
            self.assertFalse(transitions(frames, 60))

    def test_flags_are_meter_specific(self):
        for flag, expected in [
            (0, ["mana_gain", "hp_drop"]),
            (OVERLAY, []),
            (OBSCURED_MANA, ["hp_drop"]),
            (OBSCURED_HP, ["mana_gain"]),
            (WEAK_BADGE, []),
        ]:
            frames = [
                [sample(4)],
                [sample(4, flags=flag)],
                [sample(34, hp=55)],
                [sample(34, hp=55)],
            ]
            self.assertEqual([e["kind"] for e in transitions(frames, 60)], expected)

    def test_two_moving_bars_and_unsorted_input(self):
        frames = []
        for i in range(4):
            row = [sample(62 if i < 2 else 0, x=400 + 10 * i), sample(21, x=560 + 15 * i)]
            frames.append(row if i % 2 else row[::-1])
        (event,) = transitions(frames, 60)
        self.assertEqual(event["xy"], [420, 170])
        self.assertEqual(event["min_quality"], 91)

    def test_timebase_and_options(self):
        for fps in (0, 9, 121, float("nan")):
            with self.assertRaises(ValueError):
                transitions([], fps)
        with self.assertRaises(ValueError):
            transitions([], 60, start=-1)
        for seconds in (0, 46, 1.5, True):
            with self.assertRaises(ValueError):
                measure_native(Path(), "test", seconds)
        args = parser().parse_args(["frame-events", "frozen", "out", "--seal", "s"])
        self.assertEqual(args.seconds, 10)
