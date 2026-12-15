"""Retrospective only. Confirm a friendly roster without changing an opening forecast."""

from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from ..catalog import audit
from .identity import mana_width
from .sources import read, require, sha
from .symbols import _fetch


def reconcile(board, roster):
    """Suggest a single assignment only after an unambiguous friendly roster match."""
    units = [a for a in board["units"] if a["side"] == "left"]
    if not roster or None in roster or len(set(roster)) != len(roster):
        return {"status": "uncertain_panel", "suggestions": []}
    top = [u["candidates"][0]["key"] if u["candidates"] else None for u in units]
    missing = sorted(set(roster) - set(top))
    if (
        len(units) != len(roster)
        or any(a["cell"] is None for a in units)
        or any(v["side"] == "left" for v in board["count_flags"])
    ):
        return {"status": "check_count_or_cells", "unmatched_portraits": missing, "suggestions": []}
    freq = Counter(top)
    candidates = []
    pending = []
    for unit, k in zip(units, top, strict=True):
        if k in roster and freq[k] == 1 and abs(mana_width(k) - unit["mana"]) <= 5:
            candidates.append((unit, k, "portrait and first candidate"))
        else:
            pending.append(unit)
    if (
        len(pending) == 1
        and len(missing) == 1
        and abs(mana_width(missing[0]) - pending[0]["mana"]) <= 5
    ):
        candidates.append(
            (pending.pop(), missing[0], "single remaining portrait with compatible mana")
        )
    suggestions = [
        {"cell": a["cell"], "original": a["key"], "suggested": k, "reason": why}
        for a, k, why in candidates
        if a["key"] != k
    ]
    return {"status": "ambiguous" if pending else "roster_aligned", "suggestions": suggestions}


def _sample_panel(path, frame, count):
    import numpy as np

    from .capture import sample, video

    with video(path) as (capture, rate, size):
        step = round(rate * 0.12)
        require(step <= frame < size - step, "Missing panel interval")
        rows = [im for _, im in sample(capture, frame - step, frame + step + 1, step)]
    panels = []
    for j in range(count):
        x, y = 1771, 349 + j * 49
        crops = [im[y - 12 : y + 11, x - 12 : x + 12] for im in rows]
        panels.append(np.median(crops, axis=0).astype(np.uint8))
    return panels


def _compare(key, panels):
    import cv2 as cv

    _, digest, image = _fetch((key, key + ".png"), champion=True)
    require(image is not None, "Missing portrait reference " + key)
    refs = [
        cv.resize(image, (s, s), interpolation=cv.INTER_AREA)
        for s in (29, 30, 31, 32, 33, 34, 35, 36, 38, 40)
    ]
    return {
        "id": key,
        "sha256": digest,
        "similarity": [
            round(max(float(cv.matchTemplate(r, p, cv.TM_CCOEFF_NORMED).max()) for r in refs), 4)
            for p in panels
        ],
    }


def panel_check(protocol, catalog, workers):
    import cv2 as cv

    require(1 <= workers <= 12, "Expected 1..12 workers")
    cv.setNumThreads(1)
    keys = audit(catalog)
    jobs = read(protocol)
    require(isinstance(jobs, list) and jobs, "Specify one panel per reviewed opening")
    seen = set()
    files = {}
    predictions = {}
    cuts = []
    panels = []
    for job in jobs:
        path = Path(protocol).parent / job["prediction"]
        if path not in predictions:
            predictions[path] = sha(path), read(path)
        seal, forecast = predictions[path]
        require(seal == job["sha256"], "Prediction changed before panel check")
        game = job["game"]
        source = next((s for s in forecast["registry"]["recordings"] if s["game"] == game), None)
        require(source is not None, "Unknown panel recording")
        video = Path(source["path"])
        if video not in files:
            files[video] = sha(video)
        require(files[video] == source["sha256"], "Recording changed")
        board = next((b for b in forecast["boards"] if b["game"] == game), None)
        require(
            board is not None and (game, board["round"]) not in seen, "Invalid or duplicate panel"
        )
        seen.add((game, board["round"]))
        frame = job["frame"]
        count = job["count"]
        require(
            type(frame) is int
            and board["frame"] is not None
            and 0 < frame - board["frame"] <= source["fps"] * 60
            and type(count) is int
            and 1 <= count <= 10,
            "Expected 1..10 post-round portraits within one minute",
        )
        cuts.append((job, board, len(panels)))
        panels.extend(_sample_panel(video, frame, count))
    with ThreadPoolExecutor(max_workers=workers) as pool:
        refs = list(pool.map(lambda k: _compare(k, panels), keys))
    reports = []
    for job, board, start in cuts:
        names = []
        for i in range(start, start + job["count"]):
            pairs = sorted(((r["similarity"][i], k) for k, r in enumerate(refs)), reverse=True)
            (score, k), (next_score, _) = pairs[:2]
            names.append(k if score >= 0.70 and score - next_score >= 0.10 else None)
        reports.append(
            {**job, "round": board["round"], "portraits": names, **reconcile(board, names)}
        )
    return {
        "purpose": "Retrospective own-roster review only. Never input to forecasting.",
        "panels": reports,
        "references": refs,
    }
