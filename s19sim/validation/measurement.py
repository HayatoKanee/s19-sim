"""Measure the recording after the forecast seal. Never infer a death from one lost bar."""

import gzip
import json
import os
import zlib
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from functools import partial
from pathlib import Path
from statistics import median
from tempfile import NamedTemporaryFile

from ..probe import _board
from ..tracking import OBSCURED_HP, OVERLAY, Bar, track
from .freeze import verify
from .sources import digest, eligible, encoded, require, save, sha, utc, verify_files


def signal(counts):
    """Propose a review window only. These rows cannot directly label a result."""
    if len(counts) < 30:
        return None
    both = [idx for idx, (_, a, b) in enumerate(counts) if min(a, b) > 0]
    if len(both) < 12:
        return None
    for idx in range(max(30, both[11] + 1), len(counts) - 9):
        if idx - 1 not in both:
            continue
        horizon = counts[idx : idx + 30]
        for j in (1, 2):
            # The support test alone can backdate the transition by two samples.
            if not horizon[0][j] or horizon[0][3 - j]:
                continue
            if sum(r[j] > 0 and r[3 - j] == 0 for r in horizon[:10]) < 8:
                continue
            if sum(r[3 - j] > 0 for r in horizon) > 2:
                continue
            return {
                "ms": counts[idx][0],
                "side": "left" if j == 1 else "right",
                "support": sum(r[j] > 0 for r in horizon),
            }
    return None


def _endpoint(bars):
    if len({b.stars for b in bars}) != 1 or any(
        max(v) - min(v) > 16 for v in ([b.x for b in bars], [b.y for b in bars])
    ):
        return None
    good = [b.hp for b in bars if not b.flags & (OBSCURED_HP | OVERLAY)]
    pct = None
    if len(good) >= 4 and max(good) - min(good) <= 3:
        pct = min(100, round(median(good) * 100 / 63))
    return {
        "x": round(median(b.x for b in bars)),
        "y": round(median(b.y for b in bars)),
        "stars": abs(bars[0].stars),
        "hp_percent": pct,
        "support": len(good),
    }


def _reappearing_bar(rows, stable):
    """Flag one intermittent bar only when the original set is still present."""

    def near(bar, point):
        return abs(bar.x - point["x"]) <= 16 and abs(bar.y - point["y"]) <= 16

    sightings = {}
    for i, row in enumerate(rows):
        if len(row) > len(stable) + 1:
            return None
        if len(row) != len(stable) + 1:
            continue
        extra = [bar for bar in row if not any(near(bar, p) for p in stable)]
        if len(extra) != 1:
            return None
        others = [b for b in row if b != extra[0]]
        if not all(
            near(b, p) and abs(b.stars) == p["stars"] for b, p in zip(others, stable, strict=True)
        ):
            return None
        sightings[i] = extra[0]
    # Require repeated evidence on both sides of an actual gap in the 10 Hz stream.
    if (
        len(sightings) < 5
        or sum(i < 5 for i in sightings) < 2
        or sum(i >= 10 for i in sightings) < 2
        or max(sightings) - min(sightings) + 1 == len(sightings)
    ):
        return None
    result = _endpoint(list(sightings.values()))
    if result and result["hp_percent"]:
        return {**result, "reappeared": True}
    return None


def endpoints(frames, candidate):
    """Return stable terminal bars in screen order, without guessing unit identity."""
    if not candidate:
        return []
    left = candidate["side"] == "left"
    start = candidate["ms"] // 100
    window = frames[start : start + 16]
    visible = [
        sorted((b for b in obs if (b.stars > 0) == left and b.quality >= 55), key=lambda b: b.x)
        for obs in window
    ]
    core = visible[3:11]
    if not core:
        return []
    size, n = Counter(map(len, core)).most_common(1)[0]
    if not size or n < 5:
        return []
    result = []
    for ordinal in range(size):
        point = _endpoint([row[ordinal] for row in core if len(row) == size])
        if not point:
            return []
        result.append(point)
    if not any((b.stars > 0) != left and b.quality >= 55 for row in window for b in row):
        extra = _reappearing_bar(visible, result)
        if extra:
            result.append(extra)
            result.sort(key=lambda point: point["x"])
    return result


def _atomic_write(path, data):
    # Interrupted writes must never masquerade as a complete gzip stream.
    with NamedTemporaryFile(dir=path.parent, delete=False) as f:
        temp = Path(f.name)
        try:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
        except BaseException:
            f.close()
            temp.unlink(missing_ok=True)
            raise
    try:
        temp.replace(path)
    finally:
        temp.unlink(missing_ok=True)


def _cached_bars(path, header, expected, read_frames):
    sidecar = path.with_suffix(".sha256")
    if (
        path.is_file()
        and sidecar.is_file()
        and sha(path) == sidecar.read_text(encoding="ascii", errors="replace")
    ):
        try:
            data = json.loads(gzip.decompress(path.read_bytes()))
            frames = data.pop("frames")
            if data == header and len(frames) == expected:
                return [[Bar(*b) for b in row] for row in frames]
        except (KeyError, AttributeError, ValueError, TypeError, EOFError, OSError, zlib.error):
            pass
    frames = read_frames()
    require(len(frames) == expected, "Incomplete meter stream")
    data = gzip.compress(encoded({**header, "frames": frames}), compresslevel=3, mtime=0)
    _atomic_write(path, data)
    _atomic_write(sidecar, sha(path).encode("ascii"))
    return frames


def _job(job):
    import cv2 as cv

    from .capture import HZ, PRE, bars, reference, video

    cv.setNumThreads(1)
    src, reference_row, candidates, openings, folder = job
    _, reader = reference(Path(reference_row["path"]), reference_row)
    readings, windows = [], []
    with video(Path(src["path"])) as (cap, fps, n):
        require(abs(src["fps"] - fps) < 0.001 and src["frames"] == n, "Source timebase changed")
        for c in candidates:
            zero = c["frame"]
            ticks = min(45 * HZ, int((n - 1 - zero) * HZ / fps))
            filename = f"{src['game']}-{zero}.json.gz"
            header = {
                "columns": list(Bar._fields),
                "hz": HZ,
                "zero_index": PRE,
                "frame": zero,
                "fps": fps,
            }
            frames = _cached_bars(
                folder / filename,
                header,
                PRE + ticks + 1,
                partial(bars, cap, fps, reader, zero, ticks),
            )
            counts = [
                [
                    i * 100,
                    sum(b.stars > 0 and b.quality >= 55 for b in row),
                    sum(b.stars < 0 and b.quality >= 55 for b in row),
                ]
                for i, row in enumerate(frames[PRE:])
            ]
            window = {
                "game": src["game"],
                "round": c["round"],
                "frame": zero,
                "file": filename,
                "sha256": sha(folder / filename),
                "review": signal(counts),
                "bar_readings": sum(len(x) for x in frames[PRE:]),
                "samples": len(counts),
            }
            window["endpoints"] = endpoints(frames[PRE:], window["review"])
            windows.append(window)
            if zero in openings:
                o = openings[zero]
                tracked = track(_board(o["left"]), _board(o["right"]), frames, PRE)
                readings.append(
                    {
                        "id": o["id"],
                        "frame": zero,
                        "review": window["review"],
                        "timeline": tracked.pop("timeline"),
                        "tracking": tracked,
                        "counts": counts,
                    }
                )
    return windows, readings


def measure(folder, seal, scans, dest, workers=1, include_extra=False):
    spec = verify(folder, seal)
    require(digest(scans) == spec["scans_sha256"], "Opening scan changed")
    require(workers >= 1, "Require at least one worker")
    reg = spec["registry"]
    verify_files(reg)
    dest.mkdir(parents=True, exist_ok=False)
    jobs = []
    for src in reg["recordings"]:
        game = src["game"]
        cases = {r["frame"]: r for r in spec["openings"] if r["game"] == game}
        candidates = [
            r
            for r in scans["games"][game]["candidates"]
            if eligible(r) and (include_extra or r["frame"] in cases)
        ]
        if candidates:
            jobs.append((src, reg["reference"], candidates, cases, dest))
    if workers == 1:
        result = list(map(_job, jobs))
    else:
        with ProcessPoolExecutor(max_workers=workers) as pool:
            result = list(pool.map(_job, jobs))
    rows = [r for _, m in result for r in m]
    require(
        {r["id"] for r in rows} == {o["id"] for o in spec["openings"]}, "Incomplete measurements"
    )
    index = {
        "seal": seal,
        "date": utc(),
        "reader_sha256": sha(Path(__file__)),
        "windows": [w for windows, _ in result for w in windows],
        "cases": rows,
    }
    save(dest / "measured.json", index)
    return sha(dest / "measured.json")
