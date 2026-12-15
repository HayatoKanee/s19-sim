import unittest
from importlib.util import find_spec

from s19sim.formation import Piece
from s19sim.tracking import OBSCURED_MANA, OVERLAY, Bar, track


class TrackTest(unittest.TestCase):
    def setUp(self):
        self.left = (Piece(9, 1, 2),)
        self.right = (Piece(0, 2, 1),)
        self.a = Bar(90, 756, 350, 1, 63, 21)
        self.b = Bar(92, 1165, 284, -2, 63, 32)

    def observe(self, frames):
        return track(self.left, self.right, [[self.a, self.b] for _ in range(20)] + frames, 20)

    def test_motion_and_occlusion_preserve_side_cell_identity(self):
        x = self.a._replace(x=779, hp=41, mana=10)
        rows = self.observe(
            [
                [self.b, self.a],
                [x, self.b._replace(flags=OVERLAY)],
                [x._replace(x=800, flags=OBSCURED_MANA)],
            ]
        )
        self.assertEqual(rows["matched"], 2)
        self.assertFalse(rows["unmeasured"])
        by = {(p["side"], p["ms"]): p for p in rows["timeline"]}
        self.assertEqual(by["left", 100]["cell"], 2)
        self.assertEqual(by["left", 100]["hp"], 65)
        self.assertEqual(by["right", 0]["cell"], 1)
        self.assertNotIn("hp", by["right", 100])
        self.assertNotIn("mana", by["left", 200])
        self.assertNotIn(("right", 200), by)

    def test_ambiguous_tracks_zoom_and_disappearance(self):
        duplicate = self.a._replace(x=self.a.x + 2)
        rows = self.observe(
            [[self.a, duplicate, self.b._replace(scale=22)]] + [[]] * 6 + [[self.a, self.b]]
        )
        self.assertEqual(rows["timeline"], [])
        self.assertEqual(len(rows["unmeasured"]), 2)

    def test_support_and_source_clock(self):
        rows = track(self.left, self.right, [[]] * 18 + [[self.a]] * 5, 20)
        self.assertEqual(rows["matched"], 0)
        with self.assertRaises(ValueError):
            track(self.left, self.right, [], 0)

    def test_one_unmatched_bar_only_suggests_a_cell(self):
        left = (Piece(10, 1, 7),)
        bar = Bar(79, 484, 514, 1, 63, 20)
        frames = [[bar, self.b] for _ in range(21)]
        report = track(left, self.right, frames, 20)
        (suggestion,) = report["cell_suggestions"]
        self.assertEqual((suggestion["cell"], suggestion["candidate_cell"]), (7, 14))
        self.assertEqual(suggestion["frames"], 14)
        self.assertEqual(report["matched"], 1)
        self.assertEqual(report["unmeasured"], [{"side": "left", "cell": 7}])
        self.assertTrue(all(p["side"] == "right" for p in report["timeline"]))
        self.assertEqual(
            track(left, self.right, frames[:20] + [[]], 20)["cell_suggestions"],
            report["cell_suggestions"],
        )

    def test_cell_suggestions_abstain_on_ambiguous_openings(self):
        away = self.b._replace(x=1198, y=116)

        def suggestions(bars, right=self.right):
            return track(self.left, right, [[self.a, *bars] for _ in range(21)], 20)[
                "cell_suggestions"
            ]

        self.assertEqual(suggestions([away])[0]["candidate_cell"], 21)
        self.assertFalse(suggestions([away, away._replace(x=1090)]))
        self.assertFalse(suggestions([away._replace(stars=-1)]))
        self.assertFalse(suggestions([away._replace(quality=50)]))
        self.assertFalse(suggestions([away._replace(x=1228, y=143)]))
        self.assertFalse(suggestions([away], (*self.right, Piece(1, 1, 21))))
        self.assertFalse(suggestions([away], (*self.right, Piece(1, 1, 27))))

    def test_late_banner_reveal_is_flagged_without_inventing_an_identity(self):
        extra = self.b._replace(x=1070, y=139, stars=-1)
        frames = [[self.a, self.b] for _ in range(19)]
        frames.extend([[self.a, self.b, extra]] * 2)
        result = track(self.left, self.right, frames, 20)
        count = result["counts"]["right"]
        self.assertEqual((count["status"], count["declared"], count["peak"]), ("excess", 1, 2))
        self.assertEqual(count["peak_frame"], 19)
        self.assertEqual(result["matched"], 2)
        self.assertEqual({p["cell"] for p in result["timeline"]}, {1, 2})
        frames[19] = [self.a, self.b]
        one = track(self.left, self.right, frames, 20)["counts"]["right"]
        self.assertEqual(one["status"], "uncertain")
        frames[20] = [self.a, self.b]
        ok = track(self.left, self.right, frames, 20)["counts"]["right"]
        self.assertEqual(ok["status"], "consistent")


@unittest.skipUnless(find_spec("cv2") and find_spec("numpy"), "optional vision dependencies")
class VisionTest(unittest.TestCase):
    def test_gear_suggestions_need_multiple_frames_and_an_unambiguous_match(self):
        import numpy as np

        from s19sim.vision import _icon, suggest_items

        frame = np.random.default_rng(34).integers(0, 255, (140, 150, 3), dtype=np.uint8)
        refs = [("horn", _icon(frame, 40, 30, 1))]
        unit = [{"x": 40, "y": 30, "side": "right", "cell": 21}]
        self.assertEqual(suggest_items(refs, [frame] * 2, unit), [])
        (candidate,) = suggest_items(refs, [frame] * 5, unit)
        self.assertEqual((candidate["slot"], candidate["item"]), (1, "horn"))
        refs.append(("other", refs[0][1]))
        self.assertEqual(suggest_items(refs, [frame] * 5, unit), [])

    def test_opaque_synthetic_bars(self):
        import numpy as np

        from s19sim.vision import measure

        p = np.zeros((10, 64, 3), dtype=np.uint8)
        self.assertIsNone(measure(p, 95, 500, 300, 1))
        p[:4, :44, 1] = 185
        p[7:, 0:16, :] = [200, 120, 20]
        self.assertEqual(measure(p, 95, 500, 300, 1), Bar(95, 500, 300, 1, 44, 16))
        p[:4, 44:60] = 220
        self.assertTrue(measure(p, 95, 500, 300, 1).flags & OVERLAY)
        self.assertIsNone(measure(p, 95, 500, 300, -1))

    def test_damage_trail_cannot_extend_the_health_bar(self):
        import numpy as np

        from s19sim.tracking import OBSCURED_HP
        from s19sim.vision import measure

        p = np.zeros((10, 64, 3), dtype=np.uint8)
        p[:4, :20, 2] = 150
        p[:4, 20:22] = [90, 202, 248]
        p[:4, 22:27] = [56, 210, 240]
        p[7:, :32] = [200, 120, 20]
        bar = measure(p, 92, 850, 310, -2)
        self.assertEqual((bar.hp, bar.mana, bar.flags), (20, 32, 0))
        p[:4, 35:41] = [240, 20, 40]
        self.assertTrue(measure(p, 92, 850, 310, -2).flags & OBSCURED_HP)
        p[:4, 35:41] = [56, 210, 240]
        self.assertTrue(measure(p, 92, 850, 310, -2).flags & OBSCURED_HP)
        p[:4] = [90, 202, 248]
        self.assertIsNone(measure(p, 92, 850, 310, -2))

    def test_locator_accepts_only_valid_colours_and_badges(self):
        import numpy as np

        from s19sim.vision import Reader

        badge = np.random.default_rng(71).integers(30, 210, (18, 18), dtype=np.uint8)
        image = np.full((1080, 1920, 3), 120, dtype=np.uint8)
        x, y = 730, 290
        image[y - 3 : y + 15, x - 18 : x] = badge[:, :, None]
        image[y : y + 12, x : x + 66] = 10
        image[y + 1 : y + 6, x : x + 64, 2] = 180
        reader = Reader([badge])
        hits = reader.scan(image)
        self.assertEqual(len(hits), 1)
        self.assertEqual(hits[0].stars, -1)
        self.assertLessEqual(abs(hits[0].x - x), 1)
        image[y - 3 : y + 15, x - 18 : x] = 80
        self.assertFalse(reader.scan(image))
