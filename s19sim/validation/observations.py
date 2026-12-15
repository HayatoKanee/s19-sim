"""Measurements indexed by anonymous opening bar, independent of model or hero ID."""

import gzip
import json
from math import hypot

from ..tracking import OBSCURED_HP, OBSCURED_MANA, OVERLAY, Bar, _assign, _Track, anchors
from .inventory import _validate_windows
from .sources import digest, read, require


def open_window(folder, w, source):
    with gzip.open(folder / w["file"], "rt", encoding="utf-8") as stream:
        data = json.load(stream)
    pre = data["zero_index"]
    require(
        data["columns"] == list(Bar._fields)
        and data["frame"] == w["frame"]
        and data["hz"] == 10
        and data["fps"] == source["fps"]
        and pre == 16
        and len(data["frames"]) == pre + w["samples"],
        "Unexpected window timebase or format",
    )
    return pre, [[Bar(*b) for b in row] for row in data["frames"]]


def positions(anchors, frames, pre):
    """Use a local one-to-one match even if the bar moves as the clock starts."""
    results = [[None] * 5 for _ in anchors]
    for tick, bars in enumerate(frames[pre - 4 : pre + 1]):
        options = []
        for j, a in enumerate(anchors):
            sign = 1 if a["side"] == "left" else -1
            for k, b in enumerate(bars):
                if b.quality < 52 or b.scale != 18 or sign * a["stars"] != b.stars:
                    continue
                distance = hypot(a["x"] - b.x, a["y"] - b.y)
                if distance <= (45 if tick == 4 else 31):
                    options.append((distance, j, k))
        for j, k in _assign(options, 9).items():
            results[j][tick] = [bars[k].x, bars[k].y]
    return results


MIN_PIXELS = {"hp": 3, "mana": 6}


def changes(samples):
    """Require two readable observations on each side of a transition."""
    for i in range(2, len(samples) - 1):
        window = samples[i - 2 : i + 2]
        for meter, threshold in MIN_PIXELS.items():
            a, b, c, d = (r.get(meter) for r in window)
            if None in (a, b, c, d):
                continue
            if min(a, b) - max(c, d) >= threshold:
                direction = "down"
            elif min(c, d) - max(a, b) >= threshold:
                direction = "up"
            else:
                continue
            yield {
                "ms": i * 100,
                "meter": meter,
                "direction": direction,
                "before_px": b,
                "after_px": c,
                "x": window[2]["x"],
                "y": window[2]["y"],
            }


def traces(frames, pre, ticks):
    """Keep bar identities local to one opening. A missing bar yields no value."""
    starts = anchors(frames, pre)
    state = [_Track(a.x, a.y, a.stars, 63, a.mana, pre - 4) for a in starts]
    obs = [[{} for _ in range(ticks + 1)] for a in starts]
    for n in range(pre - 3, pre + ticks + 1):
        options = []
        for i, t in enumerate(state):
            for j, bar in enumerate(frames[n]):
                cost = t.cost(n, bar)
                if cost is not None:
                    options.append((cost, i, j))
        matched = _assign(options, 9)
        for cost, i, j in options:
            if matched.get(i) != j:
                continue
            bar = frames[n][j]
            gap = state[i].update(n, bar)
            if n < pre or gap > 2 or cost > 49 or bar.quality < 56 or bar.flags & OVERLAY:
                continue
            row = {"x": bar.x, "y": bar.y}
            if not bar.flags & OBSCURED_HP:
                row["hp"] = bar.hp
            if not bar.flags & OBSCURED_MANA:
                row["mana"] = bar.mana
            obs[i][n - pre] = row
    return starts, obs


def continuity(frames, pre, ticks):
    """Flag abrupt HUD discontinuities for review. They do not identify a cause."""
    rows = [
        [b for b in bars if b.scale == 18 and b.quality >= 55]
        for bars in frames[pre - 5 : pre + ticks + 1]
    ]

    def nearby(a, b):
        return sum(
            any(u.stars == v.stars and abs(u.x - v.x) <= 48 and abs(u.y - v.y) <= 51 for v in b)
            for u in a
        )

    flags = []
    for i in range(1, len(rows)):
        a, b = rows[i - 1], rows[i]
        ms = (i - 5) * 100
        if (
            min(len(a), len(b)) >= 4
            and 10 * nearby(a, b) <= 3 * len(a)
            and 10 * nearby(b, a) <= 3 * len(b)
        ):
            flags.append({"reason": "abrupt_relocation", "ms": ms})
        if len(a) >= 4 and i + 4 <= len(rows) and all(len(v) <= 1 for v in rows[i : i + 4]):
            flags.append({"reason": "visibility_gap", "ms": ms})
    return flags


def extract_events(registry, scans, folder):
    """Describe meter transitions up to 10 seconds per window with no access to predictions."""
    index = read(folder / "index.json")
    require(
        index["registry_sha256"] == scans["registry_sha256"] == digest(registry)
        and index["scans_sha256"] == digest(scans),
        "Mismatched inventory",
    )
    _validate_windows(registry, scans, folder, index)
    sources = {r["game"]: r for r in registry["recordings"]}
    setup = {
        (g, c["frame"]): c["opening"]
        for g, s in scans["games"].items()
        for c in s["candidates"]
        if "opening" in c
    }
    result = []
    for w in index["windows"]:
        game = w["game"]
        src = sources[game]
        pre, frames = open_window(folder, w, src)
        limit = w["review"]["ms"] // 100 if w["review"] else 100
        ticks = min(100, limit, w["samples"] - 1)
        starts, obs = traces(frames, pre, ticks)
        flags = continuity(frames, pre, ticks)
        if len({a.stars > 0 for a in starts}) < 2:
            flags.append({"reason": "one_sided_opening" if starts else "missing_opening", "ms": 0})
        rows = []
        for j, (start, seq, a) in enumerate(zip(starts, obs, setup[game, w["frame"]], strict=True)):
            require(
                (start.x, start.y, start.stars)
                == (a["x"], a["y"], a["stars"] * (1 if a["side"] == "left" else -1)),
                "Anchor mismatch",
            )
            events = list(changes(seq))
            for event in events:
                event["frame"] = w["frame"] + round((event["ms"] // 100) * (src["fps"] / 10))
            coverage = {meter: sum(meter in p for p in seq) for meter in MIN_PIXELS}
            rows.append({"anchor": j, **a, "readable": coverage, "events": events})
        result.append(
            {
                "game": game,
                "round": w["round"],
                "frame": w["frame"],
                "through_ms": ticks * 100,
                "review_flags": flags,
                "opening": rows,
            }
        )
    return {
        "inventory_sha256": digest(index),
        "status": "exploratory",
        "threshold_px": MIN_PIXELS,
        "windows": result,
    }
