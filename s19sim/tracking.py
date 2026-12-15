"""Associate visible bars with opening cells. No model, damage or winner inputs."""

import itertools
from collections import Counter
from dataclasses import dataclass
from math import hypot
from statistics import median
from typing import NamedTuple

from .formation import COLUMNS, Piece

# Approximate pixel positions in a stationary 1080p recording. A character's
# height affects the vertical position, and a cast can move it again.
GRID = {
    1: ((520, 118, 353), (562, 124, 430), (483, 130, 505), (536, 133, 589)),
    -1: ((1280, -115, 283), (1212, -112, 222), (1262, -109, 166), (1195, -105, 113)),
}
OVERLAY = 1
OBSCURED_HP = 2
OBSCURED_MANA = 4
WEAK_BADGE = 8


class Bar(NamedTuple):
    """Local observations. A negative star count denotes the opposing side."""

    quality: int
    x: int
    y: int
    stars: int
    hp: int
    mana: int
    flags: int = 0
    scale: int = 18


class Anchor(NamedTuple):
    x: int
    y: int
    stars: int
    mana: int
    support: int
    quality: int
    last: int


@dataclass(slots=True)
class _Track:
    x: int
    y: int
    stars: int
    hp: int
    mana: int
    last: int
    vx: float = 0.0
    vy: float = 0.0

    def cost(self, now: int, b: Bar) -> float | None:
        dt = now - self.last
        if dt > 5 or self.stars != b.stars or b.quality < 52 or b.scale != 18:
            return None
        dx, dy = b.x - self.x, b.y - self.y
        dist = hypot(dx, dy)
        if abs(dx) > min(74, dt * 42) or abs(dy) > min(83, dt * 45) or dist > min(83, dt * 53):
            return None
        delta = hypot(dx - self.vx * min(dt, 2), dy - self.vy * min(dt, 2))
        motion = min(0.6 * delta + 0.4 * dist, dist + 6)
        cost = motion + abs(b.hp - self.hp) * 0.65 + min(8, abs(self.mana - b.mana) * 0.24)
        cost += (100 - b.quality) * 0.08 + 4 * (dt - 1)
        return cost if cost < 70 else None

    def update(self, now: int, b: Bar) -> int:
        dt = now - self.last
        self.vx = (b.x - self.x) / dt
        self.vy = (b.y - self.y) / dt
        self.x, self.y, self.hp, self.mana, self.last = b.x, b.y, b.hp, b.mana, now
        return dt


def anchors(frames: list[list[Bar]], zero: int) -> list[Anchor]:
    """Require stable, full-health anchors prior to the first movement."""
    clusters: list[list[tuple[int, Bar]]] = []
    for n in range(max(0, zero - 16), zero - 2):
        for b in frames[n]:
            if b.scale != 18 or b.quality < 48 or b.hp < 55 or b.flags & (OVERLAY | OBSCURED_HP):
                continue
            for group in clusters:
                a = group[0][1]
                if abs(b.x - a.x) <= 6 and abs(b.y - a.y) <= 8 and b.stars * a.stars > 0:
                    if group[-1][0] != n:
                        group.append((n, b))
                    break
            else:
                clusters.append([(n, b)])
    results = []
    for group in clusters:
        if len(group) < 3:
            continue
        bars = [b for _, b in group]
        results.append(
            Anchor(
                int(median(b.x for b in bars)),
                int(median(b.y for b in bars)),
                Counter(b.stars for b in bars).most_common(1)[0][0],
                int(median(b.mana for b in bars)),
                len(group),
                max(b.quality for b in bars),
                group[-1][0],
            )
        )
    return results


def _assign(options: list[tuple[float, int, int]], margin: float) -> dict[int, int]:
    """Mutually unambiguous matches only. Never borrow a bar from a neighbour."""
    result = {}
    for cost, i, j in sorted(options):
        if any(
            c <= cost + margin and (a == i or b == j) and (a, b) != (i, j) for c, a, b in options
        ):
            continue
        result[i] = j
    return result


def _bind(units: list[tuple[int, Piece]], candidates: list[Anchor], zero: int) -> dict[int, int]:
    options = []
    for i, (sign, u) in enumerate(units):
        x, step, y = GRID[sign][u.cell // COLUMNS]
        x += step * (u.cell % COLUMNS)
        for j, a in enumerate(candidates):
            dx, dy = abs(x - a.x), abs(y - a.y)
            if (
                a.stars != u.stars * sign
                or dx > 37
                or dy > 50
                or a.quality < 55
                or a.last < zero - 11
            ):
                continue
            options.append(((dx / 20) ** 2 + (dy / 28) ** 2 + 0.15 * (16 - a.support), i, j))
    return _assign(options, 0.3)


def _cell_suggestions(
    units: list[tuple[int, Piece]], candidates: list[Anchor], binding: dict[int, int], zero: int
) -> list[dict]:
    """Flag an isolated opening mismatch for review without changing the deployment."""
    result = []
    for side, sign in (("left", 1), ("right", -1)):
        missing = [u for i, (s, u) in enumerate(units) if s == sign and i not in binding]
        extras = [
            a for j, a in enumerate(candidates) if sign * a.stars > 0 and j not in binding.values()
        ]
        if len(missing) != 1 or len(extras) != 1:
            continue
        u, a = missing[0], extras[0]
        if a.stars != sign * u.stars or a.support < 6 or a.quality < 55 or a.last < zero - 4:
            continue
        # A meter can sit higher on a taller unit. Require one plausible
        # cell overall, even before ruling out occupied cells.
        possible = [
            row * COLUMNS + col
            for row, (x, step, y) in enumerate(GRID[sign])
            for col in range(COLUMNS)
            if abs(x + step * col - a.x) <= 37 and abs(y - a.y) <= 50
        ]
        if len(possible) != 1 or any(s == sign and p.cell == possible[0] for s, p in units):
            continue
        result.append(
            {
                "side": side,
                "key": u.key,
                "cell": u.cell,
                "candidate_cell": possible[0],
                "x": a.x,
                "y": a.y,
                "frames": a.support,
            }
        )
    return result


def _sample(bar: Bar, ms: int, side: str, cell: int, uncertain: bool) -> dict:
    confidence = 94 if bar.quality >= 64 else 86 if bar.quality >= 56 else 72
    if uncertain:
        confidence -= 20
    row = {"side": side, "cell": cell, "ms": ms, "confidence": confidence, "x": bar.x, "y": bar.y}
    if not bar.flags & (OVERLAY | OBSCURED_HP):
        row["hp"] = min(100, round(bar.hp * 100 / 63))
    if not bar.flags & OBSCURED_MANA:
        row["mana"] = min(100, round(bar.mana * 100 / 63))
    return row


def _count_check(frames: list[list[Bar]], zero: int, sign: int, declared: int) -> dict:
    """Flag roster omissions visible after an opening overlay fades.

    These are bar counts, including any visible auxiliary units. They must
    never create a new fighter or discard an unfavorable prediction.
    """
    last = frames[zero - 6 : zero + 1]
    groups = [
        [
            b
            for b in frame
            if b.stars * sign > 0
            and b.quality >= 55
            and b.hp >= 57
            and b.scale == 18
            and 410 <= b.x <= 1425
            and (b.y >= 240 if sign == 1 else b.y <= 395)
        ]
        for frame in last
    ]
    peak = max(groups, key=len)
    counts = [len(group) for group in groups]
    repeated = any(min(a, b) > declared for a, b in itertools.pairwise(counts))
    status = (
        "excess"
        if repeated
        else "incomplete"
        if len(peak) < declared
        else ("uncertain" if len(peak) > declared else "consistent")
    )
    return {
        "declared": declared,
        "peak": len(peak),
        "status": status,
        "peak_frame": zero - 6 + groups.index(peak),
        "visible": [{"x": b.x, "y": b.y, "stars": abs(b.stars)} for b in peak],
    }


def track(
    left: tuple[Piece, ...], right: tuple[Piece, ...], frames: list[list[Bar]], zero: int
) -> dict:
    """Link 10 Hz frames to a supplied opening. Never infer death on disappearance."""
    if type(zero) is not int or not 7 <= zero < len(frames):
        raise ValueError("start frame needs pre-roll and must lie within the clip")
    units = [(sign, u) for sign, board in ((1, left), (-1, right)) for u in board]
    candidates = anchors(frames, zero)
    binding = _bind(units, candidates, zero)
    state = {}
    for i, j in binding.items():
        a = candidates[j]
        state[i] = _Track(a.x, a.y, a.stars, 63, a.mana, zero - 4)
    result = []
    measured = set()
    for n in range(zero - 3, min(len(frames), zero + 601)):
        opts = []
        for i, tr in state.items():
            for j, b in enumerate(frames[n]):
                if (cost := tr.cost(n, b)) is not None:
                    opts.append((cost, i, j))
        matches = _assign(opts, 9)
        for cost, i, j in opts:
            if matches.get(i) != j:
                continue
            b = frames[n][j]
            dt = state[i].update(n, b)
            if n < zero:
                continue
            sign, u = units[i]
            row = _sample(
                b, (n - zero) * 100, "left" if sign == 1 else "right", u.cell, cost > 49 or dt > 2
            )
            if "hp" in row or "mana" in row:
                result.append(row)
                if row["confidence"] >= 80:
                    measured.add(i)
    return {
        "timeline": result,
        "counts": {
            "left": _count_check(frames, zero, 1, len(left)),
            "right": _count_check(frames, zero, -1, len(right)),
        },
        "anchors": len(candidates),
        "matched": len(binding),
        "cell_suggestions": _cell_suggestions(units, candidates, binding, zero),
        "opening": [
            {
                "side": "left" if units[i][0] == 1 else "right",
                "cell": units[i][1].cell,
                "key": units[i][1].key,
                "x": candidates[j].x,
                "y": candidates[j].y,
                "frames": candidates[j].support,
            }
            for i, j in sorted(binding.items())
        ],
        "unmeasured": [
            {"side": "left" if sign == 1 else "right", "cell": u.cell}
            for i, (sign, u) in enumerate(units)
            if i not in measured
        ],
    }
