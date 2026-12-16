import unittest
from contextlib import nullcontext
from importlib.util import find_spec
from unittest.mock import patch

from s19sim.validation.__main__ import parser
from s19sim.validation.inventory import scan
from s19sim.validation.lobbies import select_lobby
from s19sim.validation.sources import digest


class ClockSelectionTests(unittest.TestCase):
    def test_cli_is_opt_in(self):
        args = ["scan", "registry.json", "raw.json"]
        self.assertFalse(parser().parse_args(args).compact_clock)
        self.assertTrue(parser().parse_args([*args, "--compact-clock"]).compact_clock)

    def test_keep_profile_when_selecting_a_lobby(self):
        reg = {"recordings": [{"game": "A", "frames": 981, "fps": 60}]}
        raw = {
            "registry_sha256": digest(reg),
            "clock_profile": "compact",
            "games": {"A": {"frames": 981, "fps": 60, "scanned_until": 981, "candidates": []}},
        }
        selected = select_lobby(reg, raw, 1)
        self.assertEqual(selected["clock_profile"], "compact")
        self.assertEqual(selected["selection"]["source_scans_sha256"], digest(raw))
        self.assertEqual(selected["games"]["A"]["candidates"], [])


@unittest.skipUnless(find_spec("cv2") and find_spec("numpy"), "optional HUD reader")
class CompactClockTests(unittest.TestCase):
    def test_require_30_second_reference_before_opening_recordings(self):
        for reference in ({}, {"clock_frames": {"29": 1}}):
            with self.assertRaisesRegex(ValueError, "30-second reference"):
                scan({"reference": reference}, compact_clock=True)

    def test_compact_template_ignores_the_icon(self):
        import numpy as np

        from s19sim.validation.clockcheck import _digits

        ref = np.zeros((35, 1200, 3), dtype="uint8")
        moved = ref.copy()
        moved[10:21, 1120:1130] = 255
        self.assertEqual(_digits(ref, True).shape, (21, 27))
        self.assertEqual(_digits(ref, False).shape, (21, 48))
        self.assertTrue(np.array_equal(_digits(ref, True), _digits(moved, True)))
        self.assertFalse(np.array_equal(_digits(ref, False), _digits(moved, False)))

    def test_stage_match_with_compact_font(self):
        import cv2 as cv
        import numpy as np

        from s19sim.validation.capture import classify

        rng = np.random.default_rng(14)
        pattern = rng.integers(0, 256, (24, 41), dtype="uint8")
        target = cv.resize(pattern, (0, 0), fx=0.86, fy=0.86)
        patch2 = np.pad(target, ((4, 5), (8, 8)))
        result = classify(patch2, {"3-1": pattern}, compact=True)
        self.assertEqual(result[:2], ("3-1", 1.0))
        self.assertLess(classify(patch2, {"3-1": pattern})[1], 0.99)

    def qualify(self, *, before=("3-1", 0.93), after=None, steps=3, compact=True):
        import numpy as np

        from s19sim.validation import clockcheck as reader

        row = {"frame": 500, "round": "3-1", "setup_steps": steps}
        if after is None:
            after = [("30", 0.92), ("30", 0.84), ("30", 0.94)]
        frames = [(i, np.zeros((36, 1200, 3), dtype="uint8")) for i in (462, 475, 510, 520, 530)]
        guesses = [(label, score, 0.1) for label, score in [before, before, *after]]
        with (
            patch.object(reader, "video", return_value=nullcontext((None, 60, 900))),
            patch.object(reader, "sample", return_value=frames),
            patch.object(reader, "classify", side_effect=guesses),
        ):
            reader.qualify({"path": "placeholder"}, [row], {}, {}, compact=compact)
        return row

    def test_reject_single_flashes_planning_resets_and_weak_stage(self):
        for args in (
            {"steps": 1},
            {"before": ("3-1", 0.88)},
            {"before": ("2-6", 0.97)},
            {"after": [("30", 0.93), ("30", 0.77), ("29", 0.91)]},
            {"after": [("29", 0.97)] * 3},
        ):
            with self.subTest(args=args):
                self.assertFalse(self.qualify(**args)["combat_clock"])

    def test_confirm_repeated_reads_at_the_original_floors(self):
        row = self.qualify(
            before=("3-1", 0.89), after=[("30", 0.80), ("29", 0.79), ("30", 0.84)], steps=2
        )
        self.assertTrue(row["combat_clock"])
        self.assertEqual(row["countdown_reads"], 2)
        prior = self.qualify(compact=False, steps=0, after=[("29", 0.83)] * 3)
        self.assertTrue(prior["combat_clock"])
        self.assertNotIn("countdown_reads", prior)
