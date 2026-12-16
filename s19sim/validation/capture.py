"""Read a fixed 1080p HUD. Only the clock and stage are used to find openings."""

from contextlib import contextmanager
from itertools import pairwise
from math import isclose
from pathlib import Path
from statistics import median

import cv2 as cv
import numpy as np

from ..probe import _board
from ..tracking import GRID, anchors, track
from ..vision import Reader

HZ = 10
PRE = 16


@contextmanager
def video(path: Path):
    if not path.is_file():
        raise ValueError(f"Local recording missing: {path.name}")
    cap = cv.VideoCapture(str(path), cv.CAP_FFMPEG, [cv.CAP_PROP_N_THREADS, 4])
    try:
        if not cap.isOpened():
            raise ValueError(f"Cannot read {path.name}")
        for prop, n in ((cv.CAP_PROP_FRAME_WIDTH, 1920), (cv.CAP_PROP_FRAME_HEIGHT, 1080)):
            if cap.get(prop) != n:
                raise ValueError("Use a 1920 x 1080 recording")
        rate = cap.get(cv.CAP_PROP_FPS)
        size = int(cap.get(cv.CAP_PROP_FRAME_COUNT))
        if not 10 <= rate <= 120 or size <= 0:
            raise ValueError("Invalid video rate or length")
        yield cap, rate, size
    finally:
        cap.release()


def sample(cap, start, stop, step=1, *, offset=0):
    """Read rounded frame indices at a fixed time interval, without cumulative drift."""
    if not 0 <= start < stop or step < 1:
        raise ValueError("Invalid sample range")
    if not cap.set(cv.CAP_PROP_POS_FRAMES, start):
        raise ValueError("Seek failed")
    n = start
    for i in range(stop - start):
        wanted = start + round((i - offset) * step) + round(offset * step)
        if wanted >= stop:
            break
        while n <= wanted:
            if not cap.grab():
                raise ValueError(f"Truncated video at frame {n}")
            n += 1
        ok, frame = cap.retrieve()
        if not ok:
            raise ValueError(f"Cannot decode frame {wanted}")
        yield wanted, frame


def _at(cap, frame):
    return next(sample(cap, frame, frame + 1))[1]


def progress(im):
    """Filled width of the top clock bar. A missing clock and an empty bar both give 0."""
    b, g, r = im[45:52, 740:1176].astype(np.int16).transpose(2, 0, 1)
    return int(((b > 90) & (b - r > 55) & (g - r > 45)).sum(axis=1).max())


def _stage(im):
    return cv.cvtColor(im[6:30, 764:805], cv.COLOR_BGR2GRAY)


def reference(path, config):
    """Transient digit and star templates from a separate development recording."""
    with video(path) as (cap, _, size):
        stages = {label: _stage(_at(cap, frame)) for label, frame in config["stages"].items()}
        badges = []
        for frame, x, y in config["badges"]:
            if not 0 <= frame < size or not 18 <= x < 1920 or not 3 <= y <= 1065:
                raise ValueError("Invalid badge reference")
            badge = _at(cap, frame)[y - 3 : y + 15, x - 18 : x]
            badges.append(cv.cvtColor(badge, cv.COLOR_BGR2GRAY))
    return stages, Reader(badges)


def classify(patch, templates, *, compact=False):
    scales = (0.83, 0.86, 0.875, 0.9, 0.94, 1.0) if compact else (0.83, 0.875, 0.9, 0.94, 1.0)

    def score(t):
        # Different UI languages and font settings slightly resize the digits.
        return max(
            float(
                cv.matchTemplate(patch, cv.resize(t, (0, 0), fx=s, fy=s), cv.TM_CCOEFF_NORMED).max()
            )
            for s in scales
        )

    scores = sorted(((score(t), label) for label, t in templates.items()), reverse=True)
    best, label = scores[0]
    return label, round(best, 3), round(best - scores[1][0], 3) if len(scores) > 1 else 1.0


def resets(trace, fps):
    """Clock resets have a fast 5 s setup countdown and a slower 30 s combat clock."""
    for i, (frame, width, stage, sim, gap) in enumerate(trace):
        if i < 3 or i + 5 >= len(trace) or width < 399 or trace[i - 1][1] > 140:
            continue
        if sim < 0.89 or gap < 0.018:
            continue
        after = [v for _, v, *_ in trace[i + 1 : i + 6]]
        if sum(387 <= v <= 435 for v in after) < 3:
            continue
        before = [v for _, v, *_ in trace[max(0, i - 10) : i]]
        low = [v for v in before[-7:] if 0 < v <= 188]
        slope = [a - b for a, b in pairwise(low)]
        fast = sum(9 <= d <= 27 for d in slope)
        yield {
            "round": stage,
            "frame": frame,
            "confidence": sim,
            "margin": gap,
            "setup_steps": fast,
            "clock_after": int(median(after)),
            "window_start": trace[i - 1][0],
            "seconds": round(frame / fps, 3),
        }


def locate(path, templates, seconds=540, *, compact=False):
    """Locate candidates using only the top 52 rows, then refine to a source frame."""
    with video(path) as (cap, fps, n):
        limit = min(n, round(seconds * fps))
        trace = []
        for f, im in sample(cap, 0, limit, fps / 5):
            width = progress(im)
            stage = ("", 0.0, 0.0)
            if width >= 399 and trace and trace[-1][1] <= 140:
                stage = classify(
                    cv.cvtColor(im[2:34, 748:827], cv.COLOR_BGR2GRAY), templates, compact=compact
                )
            trace.append((f, width, *stage))
        results = []
        for rec in resets(trace, fps):
            start = rec.pop("window_start")
            first = next(f for f, im in sample(cap, start, rec["frame"] + 1) if progress(im) >= 399)
            rec.update(frame=first, seconds=round(first / fps, 3))
            results.append(rec)
        return {"fps": fps, "frames": n, "scanned_until": limit, "candidates": results}


def _suggest(a):
    sign = 1 if a.stars > 0 else -1
    offsets = []
    for row, (x0, step, y) in enumerate(GRID[sign]):
        for col in range(7):
            dx, dy = abs(a.x - x0 - col * step), abs(a.y - y)
            if dx <= 50 and dy <= 55:
                offsets.append(((dx / 20) ** 2 + (dy / 30) ** 2, row * 7 + col))
    return {
        "side": "left" if sign > 0 else "right",
        "stars": abs(a.stars),
        "x": a.x,
        "y": a.y,
        "cells": [cell for _, cell in sorted(offsets)],
        "support": a.support,
        "quality": a.quality,
    }


def bars(cap, fps, reader, zero, ticks):
    start = zero - round(PRE * fps / HZ)
    if start < 0:
        raise ValueError("Need 1.6 seconds of pre-roll")
    stop = zero + round(ticks * fps / HZ) + 1
    # Anchor all reads to zero, including the pre-roll at fractional frame rates.
    frames = [reader.scan(im) for _, im in sample(cap, start, stop, fps / HZ, offset=PRE)]
    if len(frames) != PRE + ticks + 1:
        raise ValueError("Meter sample count mismatch")
    return frames


def suggest(path, reader, candidates):
    with video(path) as (cap, fps, _):
        for row in candidates:
            if row["frame"] < round(PRE * fps / HZ):
                row["opening"] = []
                continue
            readings = bars(cap, fps, reader, row["frame"], 0)
            row["opening"] = [_suggest(a) for a in anchors(readings, PRE)]


def extract(path, reader, opening, max_seconds=45):
    """Return observed tracks and independent bar counts, with no prediction inputs."""
    with video(path) as (cap, fps, n):
        zero = opening["frame"]
        if not isclose(fps, opening["fps"], abs_tol=0.001) or not 0 <= zero < n:
            raise ValueError("Recording timebase changed")
        ticks = min(int(max_seconds * HZ), int((n - 1 - zero) * HZ / fps))
        frames = bars(cap, fps, reader, zero, ticks)
    evidence = track(_board(opening["left"]), _board(opening["right"]), frames, PRE)
    counts = []
    for tick, observations in enumerate(frames[PRE:]):
        counts.append(
            [
                tick * 100,
                sum(b.quality >= 55 and b.stars > 0 for b in observations),
                sum(b.quality >= 55 and b.stars < 0 for b in observations),
            ]
        )
    return {
        "id": opening["id"],
        "timeline": evidence.pop("timeline"),
        "tracking": evidence,
        "counts": counts,
    }
