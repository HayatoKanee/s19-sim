"""Flag partial health bars and check the last three samples without using combat frames."""

from ..tracking import anchors
from .identity import select_cell


def late_anchors(bars, starts):
    # anchors normally ignores the last three samples in case motion has started.
    # Require all three in the same place, with full health and the same rank.
    if len(bars) < 3:
        return []
    last = bars[-3:]
    end = anchors([*last, [], [], []], 5)
    result = []
    for a in end:
        if (
            a.support != 3
            or not 410 <= a.x <= 1432
            or (a.stars > 0 and a.y < 240)
            or (a.stars < 0 and a.y > 395)
        ):
            continue
        if any(
            p.stars * a.stars > 0 and abs(p.x - a.x) < 54 and abs(p.y - a.y) < 55 for p in starts
        ):
            continue
        if all(
            any(
                b.stars == a.stars
                and abs(b.x - a.x) <= 4
                and abs(b.y - a.y) <= 5
                and b.quality >= 65
                and b.hp >= 60
                and b.scale == 18
                and not b.flags
                for b in frame
            )
            for frame in last
        ):
            result.append(a._replace(last=len(bars) - 1))
    return result


def partial_bars(images, starts):
    """Localize persistent fragments for review. Never invent a rank or equipment."""
    import cv2 as cv

    clusters = []
    for tick, im in enumerate(images[-5:]):
        for side, sign, y0, y1, low, high in (
            ("left", 1, 275, 660, (0, 155, 0), (85, 255, 85)),
            ("right", -1, 62, 388, (0, 0, 130), (70, 70, 255)),
        ):
            mask = cv.inRange(im[y0:y1, 410:1475], low, high)
            stats = cv.connectedComponentsWithStats(mask)[2][1:].tolist()
            for x, y, w, h, size in stats:
                if not (24 <= w <= 70 and 2 <= h <= 7 and size >= w * 1.9):
                    continue
                # A tooltip can hide the left edge and the rank, leaving a visible right edge.
                x = x + 410 + w - 63
                y = y + y0 - 2
                if any(
                    a.stars * sign > 0 and abs(a.x - x) <= 46 and abs(a.y - y) <= 14 for a in starts
                ):
                    continue
                for g in clusters:
                    if g["side"] == side and abs(g["x"] - x) <= 5 and abs(g["y"] - y) <= 5:
                        g["ticks"].add(tick)
                        break
                else:
                    clusters.append({"side": side, "x": x, "y": y, "ticks": {tick}})
    out = []
    for g in clusters:
        ticks = g.pop("ticks")
        if len(ticks) < 3:
            continue
        cell = select_cell({**g, "cells": list(range(28))})
        if cell is not None:
            out.append(
                {**g, "reason": "unmatched_bar", "possible_cell": cell, "samples": len(ticks)}
            )
    return out


def distinct_flags(flags, units):
    """An equipment change can lift an existing bar within its occupied cell."""
    occupied = {(u["side"], u["cell"]) for u in units if u["cell"] is not None}
    return [
        f
        for f in flags
        if f.get("reason") != "unmatched_bar" or (f["side"], f["possible_cell"]) not in occupied
    ]
