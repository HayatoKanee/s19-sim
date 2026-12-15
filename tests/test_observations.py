import unittest
from importlib.util import find_spec

from s19sim.tracking import OBSCURED_HP, OBSCURED_MANA, OVERLAY, Bar
from s19sim.validation.icons import consensus
from s19sim.validation.observations import changes, continuity, positions, traces
from s19sim.validation.timing_check import _medians, curves, leave_out


class ObservationsTest(unittest.TestCase):
    def test_mass_movement_and_sustained_absence_are_review_flags_only(self):
        row = [Bar(90, x, 100, 1, 63, 10) for x in range(200, 600, 100)]
        shifted = [b._replace(y=400) for b in row]
        self.assertEqual(
            continuity([row] * 17 + [shifted] * 3, 16, 3),
            [{"reason": "abrupt_relocation", "ms": 100}],
        )
        self.assertEqual(
            continuity([row] * 17 + [[]] * 4, 16, 4), [{"reason": "visibility_gap", "ms": 100}]
        )
        self.assertFalse(continuity([row] * 17 + [[]] * 3 + [row], 16, 4))
        self.assertFalse(continuity([row] * 17 + [row[:3] + shifted[3:]], 16, 1))

    def test_last_frame_item_change_and_obscured_icon_are_distinct_from_empty(self):
        self.assertEqual(consensus([0, 0, 0, 1, 1]), 1)
        self.assertEqual(consensus([0, 0, 0, 0, None]), 0)
        self.assertIsNone(consensus([0, 0, 0, 0, 1]))
        self.assertIsNone(consensus([0, 0, None, None, None]))
        self.assertIsNone(consensus([None, None, None, None, 1]))
        self.assertIsNone(consensus([2, None, None, None, 2]))

    def test_nearby_same_rank_match_must_be_unambiguous_and_keep_side(self):
        anchors = [{"x": 610, "y": 300, "stars": 1, "side": "left"}]

        def bar(x, stars=1):
            return Bar(90, x, 300, stars, 63, 30)

        frames = [[] for _ in range(12)] + [
            [bar(610, -1)],
            [bar(609), bar(611)],
            [bar(610, 2), bar(612)],
            [bar(645)],
            [bar(645)],
        ]
        self.assertEqual(
            positions(anchors, frames, 16)[0], [None, None, [612, 300], None, [645, 300]]
        )

    def test_screened_measurements_and_temporary_gap_do_not_emit_events(self):
        frames = [[Bar(96, 820, 350, 1, 63, 42)] for _ in range(22)]
        frames[16] = [frames[16][0]._replace(flags=OVERLAY)]
        frames[17] = [frames[17][0]._replace(flags=OBSCURED_HP)]
        frames[18] = [frames[18][0]._replace(flags=OBSCURED_MANA)]
        frames[19] = []
        frames[20] = [frames[20][0]._replace(hp=40, mana=8)]
        starts, [seq] = traces(frames, 16, 5)
        self.assertEqual(len(starts), 1)
        self.assertEqual(seq[0], {})
        self.assertNotIn("hp", seq[1])
        self.assertNotIn("mana", seq[2])
        self.assertEqual(seq[3], {})
        self.assertEqual(list(changes(seq)), [])

    def test_confirmed_drop_is_reported_at_first_post_transition_sample_only(self):
        samples = [
            {"x": 1, "y": 2, "hp": h, "mana": m}
            for h, m in [(62, 60), (63, 59), (59, 9), (59, 11), (59, 9)]
        ]
        rows = list(changes(samples))
        self.assertEqual(
            [(r["ms"], r["meter"], r["direction"]) for r in rows],
            [(200, "hp", "down"), (200, "mana", "down")],
        )
        samples[3]["hp"] = 63
        self.assertEqual([r["meter"] for r in changes(samples)], ["mana"])

    @unittest.skipUnless(find_spec("cv2") and find_spec("numpy"), "vision extra")
    def test_three_border_slots_and_edge_of_frame(self):
        import numpy as np

        from s19sim.validation.icons import visible_count

        rng = np.random.default_rng(571)
        image = np.full((110, 200, 3), 175, dtype=np.uint8)
        x, y = 65, 32
        self.assertEqual(visible_count(image, x, y), 0)
        self.assertIsNone(visible_count(image, 2, 100))
        for k in range(3):
            start = x - 11 + k * 26
            image[y + 11 : y + 37, start : start + 26] = 0
            image[y + 13 : y + 35, start + 2 : start + 24] = rng.integers(
                0, 256, (22, 22, 3), dtype=np.uint8
            )
            self.assertEqual(visible_count(image, x, y), k + 1)

    @unittest.skipUnless(find_spec("numpy"), "vision extra")
    def test_groups_do_not_expand_via_chains(self):
        import numpy as np

        from s19sim.validation.icon_groups import _groups

        score = np.eye(4)
        for i in range(3):
            score[i, i + 1] = score[i + 1, i] = 0.95
        self.assertEqual(_groups(score), [[1, 0, 2], [3]])


class TimingTest(unittest.TestCase):
    def test_dead_unit_lacks_mana_and_missing_ticks_are_never_extended(self):
        alive = [100, 30, 60, "", 0, 200]
        dead = [0, 0, 60, "", 0, 200]
        p = _medians([[[alive], [dead]]] * 3 + [[[alive]]] * 2)
        self.assertEqual(p, {(0, "hp", 0): 50, (0, "mana", 0): 50})
        p = _medians([[[dead]]])
        self.assertEqual(p, {(0, "hp", 0): 0})

    def test_missing_any_shift_removes_sample_from_all_comparisons(self):
        pred = {k: {(0, "hp", i): i * 10 for i in range(3)} for k in ("nearby", "cadence")}
        row = {"side": "left", "cell": 3, "confidence": 94, "hp": 5, "ms": 250}

        def measure():
            return curves(pred, [row, {**row, "ms": 0}], {("left", 3): 0}, [-250, 0, 250])

        self.assertEqual(measure()["mae"]["nearby"]["hp"], [5, 5, 15])
        del pred["cadence"][0, "hp", 2]
        self.assertEqual(measure()["count"]["hp"], 0)

    def test_tuning_never_uses_other_rounds_of_test_game(self):
        def case(g, values):
            return {"game": g, "mae": {"test": {"hp": values, "mana": values}}}

        rows = [case("a", [0, 100])] * 8 + [case("b", [2, 1]), case("c", [4, 1])]
        result = leave_out(rows, "test", [-100, 0])
        self.assertEqual(result["games"], 3)
        self.assertEqual([x["offset_ms"] for x in result["folds"]], [0, -100, -100])
        self.assertEqual(result["average"]["shifted"]["joint"], 106 / 3)
        self.assertFalse(leave_out(rows[:8], "test", [-100, 0])["folds"])
