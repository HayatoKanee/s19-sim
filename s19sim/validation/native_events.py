"""Audit rapid HUD changes in source frames without consulting predictions or unit names."""

from itertools import pairwise
from math import hypot, isfinite
from pathlib import Path

from ..tracking import OBSCURED_HP, OBSCURED_MANA, OVERLAY, WEAK_BADGE, Bar, _assign
from .freeze import verify
from .sources import require, sha, verify_files


def _links(before, after, fps):
    # Match locally, even if a long track has already been lost in a crowd.
    limit = min(60, max(18, 1800 / fps))
    choices = []
    for i, a in enumerate(before):
        for j, b in enumerate(after):
            if a.stars == b.stars and a.scale == b.scale:
                distance = hypot(a.x - b.x, a.y - b.y)
                if distance <= limit:
                    choices.append((distance, i, j))
    return _assign(choices, 9)


def _changes(bars):
    """Two clear readings on each side of a jump. Widths are in HUD pixels."""
    if any(b.quality < 55 or b.flags & (WEAK_BADGE | OVERLAY) for b in bars):
        return
    if all(not b.flags & OBSCURED_MANA for b in bars):
        a, b, c, d = (v.mana for v in bars)
        if min(a, b) >= 49 and max(c, d) <= 12:
            yield "mana_reset", [a, b, c, d]
        elif min(c, d) - max(a, b) >= 6:
            yield "mana_gain", [a, b, c, d]
    if all(not b.flags & OBSCURED_HP for b in bars):
        a, b, c, d = (v.hp for v in bars)
        if min(a, b) - max(c, d) >= 3:
            yield "hp_drop", [a, b, c, d]


def transitions(frames: list[list[Bar]], fps: float, *, start: int = 0) -> list[dict]:
    """Report intervals between consecutive frames, never across a missing observation."""
    require(isfinite(fps) and 10 <= fps <= 120, "Invalid frame rate")
    require(type(start) is int and start >= 0, "Invalid start frame")
    links = [_links(a, b, fps) for a, b in pairwise(frames)]
    found = []
    for i in range(2, len(frames) - 1):
        for p, q in links[i - 2].items():
            r = links[i - 1].get(q)
            s = links[i].get(r)
            if s is None:
                continue
            bars = [frames[i - 2][p], frames[i - 1][q], frames[i][r], frames[i + 1][s]]
            b = bars[2]
            for kind, widths in _changes(bars):
                found.append(
                    {
                        "kind": kind,
                        "frame": start + i,
                        "interval_ms": [round(1000 * n / fps, 3) for n in (i - 1, i)],
                        "side": "left" if b.stars > 0 else "right",
                        "stars": abs(b.stars),
                        "xy": [b.x, b.y],
                        "widths": widths,
                        "min_quality": min(v.quality for v in bars),
                    }
                )
    return found


def _measure(src, opening, reader, seconds):
    from .capture import progress, sample, video

    zero = opening["frame"]
    with video(Path(src["path"])) as (cap, fps, size):
        require(abs(fps - src["fps"]) < 1e-4, "Frame rate changed after registration")
        stop = min(size, zero + round(seconds * fps) + 2)
        require(0 < zero < stop - 3, "Insufficient frames near clock reset")
        frames, clock = [], []
        for n, im in sample(cap, zero - 1, stop):
            if n <= zero:
                clock.append(progress(im))
            if n >= zero:
                frames.append(reader.scan(im))
    require(clock[0] < 399 <= clock[1], "Opening is not the registered clock edge")
    return {
        "id": opening["id"],
        "source_sha256": src["sha256"],
        "fps": fps,
        "frame": zero,
        "clock_widths": clock,
        "frames_read": len(frames),
        "events": transitions(frames, fps, start=zero),
    }


def measure_native(folder, seal, seconds=10):
    """Recheck raw recordings for a frozen study. Do not read model traces or labels."""
    require(type(seconds) is int and 1 <= seconds <= 45, "Expected 1 to 45 seconds")
    spec = verify(folder, seal)
    registry = spec["registry"]
    verify_files(registry)
    from .capture import reference

    ref = registry["reference"]
    _, reader = reference(Path(ref["path"]), ref)
    sources = {s["game"]: s for s in registry["recordings"]}
    return {
        "seal": seal,
        "seconds": seconds,
        "scope": "Visible bar changes only. Mana resets are not confirmed cast times or unit IDs.",
        "code": {
            p.name: sha(p)
            for p in (
                Path(__file__),
                Path(__file__).with_name("capture.py"),
                Path(__file__).parents[1] / "vision.py",
                Path(__file__).parents[1] / "tracking.py",
            )
        },
        "cases": [_measure(sources[o["game"]], o, reader, seconds) for o in spec["openings"]],
    }
