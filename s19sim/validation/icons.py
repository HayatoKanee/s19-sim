"""Count visible icon slots under a bar. No item names or persistent image crops."""

from pathlib import Path

from .inventory import _batch, _validate_windows
from .sources import digest, read, require, verify_files


def visible_count(image, x, y):
    """A 26 px icon has a dark square border and a high-contrast interior at 1080p."""
    import cv2 as cv
    import numpy as np

    if x < 14 or y < 0 or x + 70 > image.shape[1] or y + 41 > image.shape[0]:
        return None
    strip = cv.cvtColor(image[y + 9 : y + 41, x - 14 : x + 70], cv.COLOR_BGR2GRAY)
    found = 0
    for k in range(3):
        patch = strip[:, 26 * k : 26 * k + 32]
        cols = patch[5:25].mean(axis=0)
        bottom = patch[25:30, 5:27].mean(axis=1).min()
        left, right = cols[1:6].min(), cols[26:31].min()
        body = patch[5:25, 5:27].astype(np.int16)
        texture = np.abs(np.diff(body, axis=1)).mean()
        # Bright borders and partial overlays can lift one edge. Only accept
        # the wider range when the interior has strong local texture.
        edges = left + right + bottom
        peak = max(left, right, bottom)
        dark = peak <= 66 and edges <= 132 and texture >= 10
        bright = peak <= 90 and edges <= 190 and texture >= 20
        if body.std() < 32 or not (dark or bright):
            break
        found += 1
    return found


def consensus(history):
    """A changed last sample must be reviewed, even when earlier frames agree."""
    observed = [(i, n) for i, n in enumerate(history) if n is not None]
    if len(observed) < 2:
        return None
    (a, m), (b, n) = observed[-2:]
    if b < len(history) - 2 or b - a > 2 or m != n:
        return None
    return n


def _worker(job):
    import cv2 as cv

    from .capture import sample, video

    cv.setNumThreads(1)
    src, windows = job
    out = []
    with video(Path(src["path"])) as (cap, rate, size):
        require(abs(src["fps"] - rate) < 0.001 and src["frames"] == size, "Video timebase changed")
        for w in windows:
            frame = w["frame"]
            anchors = w["opening"]
            traces = [[None] * 5 for _ in anchors]
            images = sample(cap, frame - round(4 * rate / 10), frame + 1, rate / 10, offset=4)
            for tick, (source_frame, image) in enumerate(images):
                require(source_frame == frame + round((tick - 4) * (rate / 10)), "Frame drift")
                for j, a in enumerate(anchors):
                    point = a["positions"][tick]
                    if point is not None:
                        traces[j][tick] = visible_count(image, *point)
            rows = []
            for j, (a, values) in enumerate(zip(anchors, traces, strict=True)):
                rows.append(
                    {**a, "anchor": j, "counts": values, "visible_icons": consensus(values)}
                )
            out.append({"game": src["game"], "round": w["round"], "frame": frame, "opening": rows})
    return out


def count_icons(registry, scans, folder, workers=1):
    from .observations import open_window, positions

    index = read(folder / "index.json")
    require(
        workers >= 1
        and index["registry_sha256"] == scans["registry_sha256"] == digest(registry)
        and index["scans_sha256"] == digest(scans),
        "Mismatched inventory or worker count",
    )
    _validate_windows(registry, scans, folder, index)
    verify_files(registry)
    jobs = []
    for src in registry["recordings"]:
        game = src["game"]
        starts = {
            c["frame"]: c["opening"] for c in scans["games"][game]["candidates"] if "opening" in c
        }
        windows = []
        for w in index["windows"]:
            if w["game"] != game:
                continue
            pre, frames = open_window(folder, w, src)
            anchors = starts[w["frame"]]
            locations = positions(anchors, frames, pre)
            rows = [{**a, "positions": loc} for a, loc in zip(anchors, locations, strict=True)]
            windows.append({"frame": w["frame"], "round": w["round"], "opening": rows})
        jobs.append((src, windows))
    parts = _batch(_worker, jobs, workers)
    return {
        "detector": 2,
        "inventory_sha256": digest(index),
        "status": "unreviewed",
        "offset_ms": [-400, -300, -200, -100, 0],
        "windows": [w for rows in parts for w in rows],
    }
