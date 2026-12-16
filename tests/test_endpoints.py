import unittest

from s19sim.tracking import OBSCURED_HP, OVERLAY, Bar
from s19sim.validation.measurement import endpoints


def readings(sign=1):
    a = Bar(90, 600, 125, sign, 52, 9)
    b = Bar(85, 900, 404, sign, 63, 0)
    extra = Bar(78, 758, 182, sign * 2, 3, 32)
    rows = [[b, a] for _ in range(16)]
    for i in (0, 1, 2, 3, 4, 5, 11, 12, 13):
        rows[i].append(extra)
    return rows


class EndpointTests(unittest.TestCase):
    def test_intermittent_bar_is_hinted_in_screen_order_on_either_side(self):
        for sign, side in ((1, "left"), (-1, "right")):
            rows = readings(sign)
            rows[4][-1] = rows[4][-1]._replace(x=760, y=181)
            marks = endpoints([[]] * 40 + rows, {"ms": 4000, "side": side})
            self.assertEqual([m["x"] for m in marks], [600, 758, 900])
            self.assertEqual([m.get("reappeared", False) for m in marks], [False, True, False])
            self.assertEqual(marks[1]["hp_percent"], 5)
            self.assertEqual(marks[1]["support"], 9)
            self.assertEqual(marks[1]["stars"], 2)

    def test_missing_or_late_only_evidence_cannot_add_units(self):
        rows = readings()
        for data in [rows[:11], rows[:12], [r[:2] for r in rows[:5]] + rows[5:]]:
            self.assertEqual(len(endpoints(data, {"ms": 0, "side": "left"})), 2)

    def test_disagreement_in_the_returning_bar_blocks_recovery(self):
        for change in [{"stars": 1}, {"x": 800}, {"y": 225}, {"hp": 46}, {"quality": 20}]:
            rows = readings()
            for i in (11, 12, 13):
                rows[i][-1] = rows[i][-1]._replace(**change)
            with self.subTest(change=change):
                self.assertEqual(len(endpoints(rows, {"ms": 0, "side": "left"})), 2)

    def test_overlay_and_partial_bars_need_clean_evidence(self):
        for flags in (OVERLAY, OBSCURED_HP):
            rows = readings()
            for row in rows:
                if len(row) == 3:
                    row[-1] = row[-1]._replace(flags=flags)
            self.assertEqual(len(endpoints(rows, {"ms": 0, "side": "left"})), 2)

    def test_moving_teammate_opponent_or_multiple_extras_block_recovery(self):
        for event in ("moved", "other side", "another bar", "overlap", "rank"):
            rows = readings()
            if event == "moved":
                rows[12][0] = rows[12][0]._replace(x=801)
            elif event == "rank":
                rows[11][0] = rows[11][0]._replace(stars=3)
            elif event == "overlap":
                rows[1][-1] = rows[1][-1]._replace(x=600, y=125)
            else:
                sign = -1 if event == "other side" else 1
                rows[11].append(Bar(77, 1050, 220, sign, 4, 15))
            with self.subTest(event=event):
                self.assertEqual(len(endpoints(rows, {"ms": 0, "side": "left"})), 2)
