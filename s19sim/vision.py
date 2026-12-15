"""Optional local 1080p meter reader. No game images or hard-coded identities."""

from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from statistics import median

import cv2 as cv
import numpy as np

from .gear import ITEMS
from .probe import _board
from .tracking import OBSCURED_HP, OBSCURED_MANA, OVERLAY, WEAK_BADGE, Bar, track


@contextmanager
def _video(path: Path) -> Iterator[cv.VideoCapture]:
    if not path.is_file():
        raise ValueError(f"local clip missing {path.name}")
    stream = cv.VideoCapture(str(path))
    try:
        if not stream.isOpened():
            raise ValueError(f"cannot open clip {path.name}")
        if (stream.get(cv.CAP_PROP_FRAME_WIDTH), stream.get(cv.CAP_PROP_FRAME_HEIGHT)) != (
            1920,
            1080,
        ):
            raise ValueError("expected a 1920 x 1080 local capture")
        if abs(stream.get(cv.CAP_PROP_FPS) - 10) > 0.001:
            raise ValueError("sample the clip at 10 Hz first")
        yield stream
    finally:
        stream.release()


def _reference(folder: Path, row: dict) -> np.ndarray:
    x, y, frame = row["x"], row["y"], row["frame"]
    if not all(type(v) is int for v in (x, y, frame)) or not (
        18 <= x <= 1920 and 3 <= y <= 1065 and frame >= 0
    ):
        raise ValueError("invalid badge anchor")
    with _video(folder / row["clip"]) as stream:
        stream.set(cv.CAP_PROP_POS_FRAMES, frame)
        ok, image = stream.read()
        if not ok:
            raise ValueError("missing reference frame")
        badge = cv.cvtColor(image[y - 3 : y + 15, x - 18 : x], cv.COLOR_BGR2GRAY)
        if np.std(badge) < 10:
            raise ValueError("reference badge has insufficient contrast")
        return badge


def _width(v: np.ndarray) -> int:
    # Require a left-aligned run. Ticks may interrupt a filled strip.
    if not v[:4].any():
        return 0
    pairs = np.flatnonzero(v[1:] & v[:-1])
    return int(pairs[-1]) + 2 if len(pairs) else 0


def _health_columns(
    b: np.ndarray, g: np.ndarray, r: np.ndarray, stars: int
) -> tuple[np.ndarray, np.ndarray]:
    """Separate red or green HP from the transient yellow damage trail."""
    col, other = (g, r) if stars > 0 else (r, g)
    # Compressed amber can have R-G > 39 at the leading edge of the trail.
    # Both channels are bright there, unlike the saturated meter interior.
    lower = np.minimum(r, g)
    trail = (lower > 98) & (lower - b > 55)
    return (col - np.maximum(b, other) > 39) & (col > 74) & ~trail, trail


def measure(
    patch: np.ndarray, quality: int, x: int, y: int, stars: int, scale: int = 18
) -> Bar | None:
    """Read 64 columns of health and mana. Keep occluded fields out of scoring."""
    b, g, r = patch[:4].mean(axis=0).T
    filled, trail = _health_columns(b, g, r, stars)
    hp = _width(filled)
    if hp < 2 or filled.sum() < hp * 0.63:
        return None
    mb, mg, mr = patch[7:10].mean(axis=0).T
    blue = (mb > 105) & (mg > 54) & (mb - mr > 46)
    mana = _width(blue)
    flags = 0
    if (np.minimum.reduce([r, g, b]) > 110).sum() >= 3:
        flags |= OVERLAY
    bright = np.maximum.reduce([r, g, b]) > 106
    # Ignore only a continuous trail at the end of the strip. A detached
    # bright area could be an overlapping effect or another unit.
    end = hp
    while end < len(trail) and trail[end]:
        end += 1
    if bright[end + 2 :].sum() >= 4 or filled.sum() < hp * 0.82:
        flags |= OBSCURED_HP
    if blue.sum() < mana * 0.83 or (np.maximum.reduce([mb, mg, mr])[mana + 2 :] > 105).sum() >= 4:
        flags |= OBSCURED_MANA
    if quality < 55:
        flags |= WEAK_BADGE
    return Bar(quality, x, y, stars, hp, mana, flags, scale)


class Reader:
    """Find candidate bars by colour and separator, then verify the rank badge."""

    def __init__(self, samples: list[np.ndarray]):
        if not 1 <= len(samples) <= 3 or any(t.shape != (18, 18) for t in samples):
            raise ValueError("provide one 18x18 badge per star rank in order")
        self.samples = samples

    def _badge(self, gray: np.ndarray, x: int, y: int) -> tuple[int, int, int] | None:
        # Only associate fixed-camera bars. A scaled or unreadable badge can
        # support a separate endpoint check but cannot identify a moving unit.
        if x < 23 or y < 6 or y + 18 > gray.shape[0] or x + 67 > gray.shape[1]:
            return None
        patch = gray[y - 6 : y + 18, x - 22 : x + 3]
        matches = []
        for rank, badge in enumerate(self.samples, 1):
            scores = cv.matchTemplate(patch, badge, cv.TM_CCOEFF_NORMED)
            _, v, _, (dx, dy) = cv.minMaxLoc(scores)
            if v >= 0.5 and abs(dy - 3) <= 2:
                matches.append((v, x + dx - 4, rank))
        if not matches:
            return None
        quality, bx, rank = max(matches)
        if gray[y, bx + 2 : bx + 60].mean() > 68:
            return None
        # At normal zoom both the lower edge and right end are dark.
        if gray[y + 10 : y + 14, bx + 4 : bx + 58].mean(axis=1).min() > 73:
            return None
        if gray[y + 1 : y + 6, bx + 61 : bx + 67].mean(axis=0).min() > 83:
            return None
        return round(100 * quality), bx, rank

    def scan(self, frame: np.ndarray) -> list[Bar]:
        x0, y0 = 350, 44
        crop = frame[y0:753, x0:1575]
        gray = cv.cvtColor(crop, cv.COLOR_BGR2GRAY)
        b, g, r = cv.split(crop)
        line = cv.boxFilter(gray, -1, (43, 1), anchor=(6, 0))
        top = (line[:-4] <= 63) & (gray[:-4] < 85)
        bars = []
        kernel = np.ones((1, 4), "u1")
        for sign, col, rival in ((1, g, r), (-1, r, g)):
            excess = cv.subtract(col, cv.max(b, rival))
            hot = (excess[2:-2] > 42) & (excess[3:-1] > 38) & (col[2:-2] > 75)
            mask = cv.morphologyEx((hot & top).astype("u1"), cv.MORPH_OPEN, kernel)
            mask = cv.morphologyEx(mask, cv.MORPH_CLOSE, np.ones((2, 4), "u1"))
            contours = cv.findContours(mask, cv.RETR_EXTERNAL, cv.CHAIN_APPROX_SIMPLE)[0]
            for xr, yr, w, h in map(cv.boundingRect, contours):
                if not 4 <= w <= 68 or h > 7 or yr < 7 or xr < 25 or xr + 67 >= gray.shape[1]:
                    continue
                x = xr - 2
                y = yr - 3 + int(line[yr - 3 : yr + h, x + 6].argmin())
                badge = self._badge(gray, x, y)
                if badge is None:
                    continue
                quality, bx, rank = badge
                patch = crop[y + 1 : y + 11, bx : bx + 64]
                bar = measure(patch, quality, bx + x0, y + y0, sign * rank)
                if bar is not None:
                    bars.append(bar)
        kept = []
        for bar in sorted(bars, reverse=True):
            if not any(abs(bar.x - a.x) < 12 and abs(bar.y - a.y) < 8 for a in kept):
                kept.append(bar)
        return kept


def _icon(frame: np.ndarray, x: int, y: int, slot: int) -> np.ndarray:
    # Ignore the animated rim. Reference and query use the same native scale.
    x += 26 * slot - 7
    y += 15
    patch = frame[y : y + 19, x : x + 19].astype(np.float32)
    if patch.shape != (19, 19, 3):
        raise ValueError("icon outside frame")
    patch -= patch.mean()
    return patch.ravel() / max(float(np.linalg.norm(patch)), 1e-6)


def _items(folder: Path, rows: list) -> list[tuple[str, np.ndarray]]:
    if not isinstance(rows, list):
        raise TypeError("icons must be a list of local samples")
    refs = []
    for row in rows:
        name = row["item"]
        x, y, n, slot = (row[k] for k in ("x", "y", "frame", "slot"))
        if (
            name not in ITEMS
            or any(type(i) is not int for i in (x, y, n, slot))
            or (slot not in range(3) or not 7 <= x <= 1850 or not 0 <= y <= 1046 or n < 0)
        ):
            raise ValueError("invalid item reference")
        with _video(folder / row["clip"]) as stream:
            stream.set(cv.CAP_PROP_POS_FRAMES, n)
            ok, frame = stream.read()
            if not ok:
                raise ValueError("missing item reference frame")
            refs.append((name, _icon(frame, x, y, slot)))
    return refs


def suggest_items(refs: list, frames: list, opening: list) -> list[dict]:
    """Suggestions only. Keep them separate from gear used to predict a fight."""
    suggestions = []
    for u in opening:
        for slot in range(3):
            # Sub-pixel placement and video scaling move the icon centre by
            # a pixel or two. Keep the search inside its own slot.
            patches = [
                np.stack(
                    [
                        _icon(frame, u["x"] + dx, u["y"] + dy, slot)
                        for dx in range(-2, 3)
                        for dy in range(-2, 3)
                    ]
                )
                for frame in frames
            ]
            scores = {}
            for name, ref in refs:
                values = [float((batch @ ref).max()) for batch in patches]
                if len(values) >= 3:
                    scores[name] = max(scores.get(name, -1), median(values))
            if not scores:
                continue
            best = max(scores, key=scores.get)
            rest = max((v for key, v in scores.items() if key != best), default=-1)
            if scores[best] >= 0.85 and scores[best] - rest >= 0.08:
                suggestions.append(
                    {
                        "side": u["side"],
                        "cell": u["cell"],
                        "slot": slot,
                        "item": best,
                        "similarity": round(scores[best], 3),
                    }
                )
    return suggestions


def extract(manifest: dict, folder: Path) -> list[dict]:
    """Use the supplied roster for association only. Preserve all other annotations."""
    samples = manifest["badges"]
    if not isinstance(samples, list) or not 1 <= len(samples) <= 3:
        raise ValueError("provide badge samples in star order")
    reader = Reader([_reference(folder, s) for s in samples])
    icons = _items(folder, manifest.get("icons", []))
    rows = manifest["fights"]
    if not isinstance(rows, list) or not rows:
        raise ValueError("expected a nonempty list of fights")
    result = []
    for row in rows:
        left, right = _board(row["left"]), _board(row["right"])
        observed = row.get("observed", {})
        if not isinstance(observed, dict) or "timeline" in observed:
            raise ValueError("provide observations without a previous timeline")
        zero = row["frame_zero"]
        if type(zero) is not int or not 7 <= zero <= 600:
            raise ValueError("expected an opening in the first minute with enough pre-roll")
        frames = []
        before = []
        with _video(folder / row["clip"]) as stream:
            for n in range(zero + 601):
                ok, image = stream.read()
                if not ok:
                    break
                if icons and zero - 6 <= n <= zero - 2:
                    before.append(image)
                frames.append(reader.scan(image) if n >= zero - 16 else [])
        evidence = track(left, right, frames, zero)
        if icons:
            evidence["item_suggestions"] = suggest_items(icons, before, evidence["opening"])
        timeline = evidence.pop("timeline")
        result.append({**row, "tracking": evidence, "observed": {**observed, "timeline": timeline}})
    return result
