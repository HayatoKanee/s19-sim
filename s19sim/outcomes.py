"""Scoring of real observations after a batch of headless fights has finished."""

from collections import Counter
from math import isfinite
from statistics import mean, median
from typing import NamedTuple

from .duel import Opening
from .formation import Piece
from .panel import ShieldPanel
from .skirmish import Skirmish


def check_opening(
    rows: list, left: tuple[Piece, ...], right: tuple[Piece, ...], initial: list[Opening]
) -> dict:
    """Report input conflicts. Never select units or reject simulation results."""
    if not isinstance(rows, list) or not rows:
        raise ValueError("expected a nonempty list of opening measurements")
    ids = [(side, p.cell) for side, team in (("left", left), ("right", right)) for p in team]
    units = dict(zip(ids, initial, strict=True))
    checked = []
    seen = set()
    for row in rows:
        if not isinstance(row, dict):
            raise TypeError("expected an opening measurement")
        side, cell = row.get("side"), row.get("cell")
        loc = (side, cell)
        if (
            side not in ("left", "right")
            or type(cell) is not int
            or loc not in units
            or loc in seen
        ):
            raise ValueError("expected distinct deployed cells for opening measurements")
        seen.add(loc)
        u = units[loc]
        values = {
            "mana_percent": 100 * u.mana / u.cap if u.cap else None,
            "reach": u.reach,
            "max_hp": u.maximum,
        }
        fields = row.keys() - {"side", "cell"}
        if not fields or not fields <= values.keys():
            raise ValueError("expected mana_percent, reach or max_hp for an opening measurement")
        for field in sorted(fields):
            bounds = row[field]
            if (
                not isinstance(bounds, list)
                or len(bounds) != 2
                or any(type(x) not in (int, float) or not isfinite(x) for x in bounds)
                or not 0 <= bounds[0] <= bounds[1]
                or (field == "mana_percent" and bounds[1] > 100)
                or (field != "mana_percent" and bounds[0] < 1)
            ):
                raise ValueError("invalid opening measurement interval")
            value = values[field]
            checked.append(
                {
                    "side": side,
                    "cell": cell,
                    "field": field,
                    "expected": bounds,
                    "actual": value,
                    "matches": value is not None and bounds[0] <= value <= bounds[1],
                }
            )
    return {"checks": checked, "conflicts": sum(not item["matches"] for item in checked)}


class Sample(NamedTuple):
    seconds: float
    hp: tuple[int, ...]
    maximum: tuple[int, ...]
    shields: tuple[int, ...] | None = None


def sample(
    result: Skirmish, hz: int, maximum: list[int], shields: list[int] | None = None
) -> Sample:
    hp = tuple(n for _, n, _ in result.left + result.right)
    if len(hp) != len(maximum) or any(
        not 0 <= x <= y or y <= 0 for x, y in zip(hp, maximum, strict=True)
    ):
        raise ValueError("invalid simulated final health")
    if shields is not None and (len(shields) != len(hp) or any(x < 0 for x in shields)):
        raise ValueError("invalid simulated shields")
    return Sample(
        result.ticks / hz, hp, tuple(maximum), None if shields is None else tuple(shields)
    )


def distribution(counts: dict[int, int], target: int) -> dict:
    """Proper scores of a three-way result and its ordered signed HP distribution."""
    if not counts or any(type(k) is not int or k <= 0 for k in counts.values()):
        raise ValueError("expected a nonempty histogram with positive counts")
    n = sum(counts.values())

    def direction(value):
        return (value > 0) - (value < 0)

    outcomes = Counter()
    for margin, k in counts.items():
        outcomes[direction(margin)] += k
    brier = sum((outcomes[d] / n - (d == direction(target))) ** 2 for d in (-1, 0, 1))
    # CRPS = E|X - y| - E|X - X'| / 2, including tied sample pairs.
    before = total = distance = spread = 0
    for x, k in sorted(counts.items()):
        distance += abs(x - target) * k
        spread += k * (before * x - total)
        total += x * k
        before += k
    return {
        "direction_brier": round(brier, 6),
        "signed_crps": round((distance * n - spread) / (n * n), 6),
        "signed_in_support": target in counts,
    }


def _survivors(value, index, signed, base):
    if not isinstance(value, dict) or set(value) != {"left", "right"}:
        raise ValueError("list all surviving starting cells for both sides")
    alive = set()
    for side, cells in value.items():
        if not isinstance(cells, list):
            raise TypeError("expected a list of surviving cells")
        for c in cells:
            if type(c) is not int or (side, c) not in index or index[side, c] in alive:
                raise ValueError("unknown or repeated survivor")
            alive.add(index[side, c])
    a, b = len(value["left"]), len(value["right"])
    expected = (base + a if a else -base - b) if bool(a) != bool(b) else 0
    if signed is not None and expected != signed:
        raise ValueError("signed damage conflicts with surviving units")
    return alive


def _vitals(rows, index, survivors):
    if not isinstance(rows, list):
        raise TypeError("expected measured final health as a list")
    intervals = {}
    panels = {}
    for row in rows:
        if not isinstance(row, dict):
            raise TypeError("expected a final health record")
        side, cell = row.get("side"), row.get("cell")
        if side not in ("left", "right") or type(cell) is not int or (side, cell) not in index:
            raise ValueError("health requires a deployed cell")
        i = index[side, cell]
        if i in intervals or (survivors is not None and i not in survivors):
            raise ValueError("health requires distinct living units")
        if len(row.keys() & {"panel", "percent", "hp"}) != 1:
            raise ValueError("provide exactly one of HP, percentage interval or shield panel")
        if "panel" in row:
            try:
                panel = ShieldPanel(**row["panel"])
            except TypeError as error:
                raise ValueError("invalid shield panel fields") from error
            panels[i] = panel
            intervals[i] = (*panel.bounds(), False)
        elif "hp" in row:
            if type(row["hp"]) is not int or row["hp"] <= 0:
                raise ValueError("provide positive HP or a percentage interval")
            intervals[i] = (row["hp"], row["hp"], False)
        else:
            bounds = row.get("percent")
            if (
                not isinstance(bounds, list)
                or len(bounds) != 2
                or any(type(x) not in (int, float) for x in bounds)
                or not 0 <= bounds[0] <= bounds[1] <= 100
            ):
                raise ValueError("expected health percent between 0 and 100")
            intervals[i] = (*bounds, True)
    return intervals, panels


def _survivor_sets(samples: list[Sample], index: dict[tuple[str, int], int]) -> list[dict]:
    """Forecast identities before looking at labels. Retain tied modes and draws."""
    left = sorted((cell, i) for (side, cell), i in index.items() if side == "left")
    right = sorted((cell, i) for (side, cell), i in index.items() if side == "right")
    counts = Counter(
        (
            tuple(cell for cell, i in left if s.hp[i] > 0),
            tuple(cell for cell, i in right if s.hp[i] > 0),
        )
        for s in samples
    )
    return [
        {"left": list(a), "right": list(b), "seeds": count}
        for (a, b), count in sorted(counts.items(), key=lambda pair: (-pair[1], pair[0]))
    ]


def assess(
    samples: list[Sample],
    left: tuple[Piece, ...],
    right: tuple[Piece, ...],
    observed: dict,
    base: int,
    *,
    report_shields: bool = False,
) -> dict:
    """Compare by starting side and cell. Duplicate champion IDs are allowed."""
    n = len(samples)
    if not n or any(
        len(s.hp) != len(left) + len(right) or len(s.maximum) != len(s.hp) for s in samples
    ):
        raise ValueError("each observed board needs a complete simulated roster")
    index = {("left" if i < len(left) else "right", p.cell): i for i, p in enumerate(left + right)}
    survivors = None
    if "survivors" in observed:
        survivors = _survivors(observed["survivors"], index, observed.get("signed"), base)
    vitals, panels = _vitals(observed.get("vitals", []), index, survivors)
    if (report_shields or panels) and any(
        s.shields is None or len(s.shields) != len(s.hp) for s in samples
    ):
        raise ValueError("shield panel comparisons require simulated shields")
    if not isfinite(base) or base < 0:
        raise ValueError("invalid base damage")
    seconds = [s.seconds for s in samples]
    result = {
        "units": [],
        "seconds_median": median(seconds),
        "survivor_sets": _survivor_sets(samples, index),
    }
    if "signed" in observed:
        # Overall probability scores are computed from the exact signed histogram elsewhere.
        result["observed_direction"] = (observed["signed"] > 0) - (observed["signed"] < 0)
    if "seconds" in observed:
        bounds = observed["seconds"]
        if (
            not isinstance(bounds, list)
            or len(bounds) != 2
            or any(type(x) not in (float, int) for x in bounds)
            or not 0 <= bounds[0] <= bounds[1]
            or not isfinite(bounds[1])
        ):
            raise ValueError("expected a nonnegative combat duration interval")
        lo, hi = bounds
        result["duration_window"] = bounds
        result["duration_hits"] = sum(lo <= x <= hi for x in seconds)
        result["duration_miss_seconds"] = round(mean(max(lo - x, x - hi, 0) for x in seconds), 4)
    matched_masks = [True] * n
    matched_hp = [True] * n
    for (side, cell), i in index.items():
        hp = [s.hp[i] for s in samples]
        alive = [x > 0 for x in hp]
        pct = [x * 100 / s.maximum[i] for s, x in zip(samples, hp, strict=True)]
        stats = {
            "side": side,
            "cell": cell,
            "key": (left + right)[i].key,
            "alive": sum(alive),
            "hp_mean": round(mean(hp), 2),
            "hp_percent_mean": round(mean(pct), 2),
        }
        if report_shields or i in panels:
            shield = [s.shields[i] for s in samples]
            stats["shield_present"] = sum(x > 0 for x in shield)
            stats["shield_mean"] = round(mean(shield), 2)
            stats["hp_plus_shield_mean"] = round(mean(hp) + mean(shield), 2)
        if survivors is not None:
            stats["observed_alive"] = i in survivors
            for j, value in enumerate(alive):
                matched_masks[j] &= value == (i in survivors)
        if i in vitals:
            lo, hi, is_pct = vitals[i]
            values = pct if is_pct else hp
            hits = [alive[j] and lo <= value <= hi for j, value in enumerate(values)]
            if i in panels:
                panel = panels[i]
                stats["inferred_hp_interval"] = [lo, hi]
                stats["observed_panel_total"] = panel.current
                stats["observed_panel_maximum"] = panel.maximum
                stats["inferred_hp_hits"] = sum(hits)
                hits = [
                    ok
                    and s.maximum[i] == panel.maximum
                    and shield[j] > 0
                    and hp[j] + shield[j] == panel.current
                    for j, (s, ok) in enumerate(zip(samples, hits, strict=True))
                ]
            else:
                stats["observed_percent" if is_pct else "observed_hp"] = [lo, hi]
            stats["vital_hits"] = sum(hits)
            stats["vital_miss"] = round(mean(max(lo - x, x - hi, 0) for x in values), 3)
            for j, passed in enumerate(hits):
                matched_hp[j] &= passed
        result["units"].append(stats)
    if survivors is not None:
        result["survivor_set_exact"] = sum(matched_masks)
    if vitals:
        result["vitals_checked"] = len(vitals)
        result["vitals_all_hit"] = sum(matched_hp)
        result["exact_readings"] = sum(not val[2] and i not in panels for i, val in vitals.items())
        if panels:
            result["panel_readings"] = len(panels)
        if survivors is not None:
            full = survivors == vitals.keys()
            result["all_survivors_measured"] = full
            joint = [a and b for a, b in zip(matched_masks, matched_hp, strict=True)]
            result["joint_hits"] = sum(joint)
            if full and result["exact_readings"] == len(survivors):
                result["all_hp_exact"] = sum(joint)
            if full and "duration_window" in result:
                lo, hi = result["duration_window"]
                result["joint_with_duration_hits"] = sum(
                    hit and lo <= t <= hi for hit, t in zip(joint, seconds, strict=True)
                )
    return result


def aggregate(cases: list[dict], seeds: int) -> dict:
    rows = [c["outcomes"] for c in cases]

    def avg(key, divisor=1):
        values = [r[key] for r in rows if key in r]
        return round(mean(values) / divisor, 6) if values else None

    return {
        "survivor_boards": sum("survivor_set_exact" in r for r in rows),
        "survivor_set_rate": avg("survivor_set_exact", seeds),
        "vital_boards": sum("vitals_checked" in r for r in rows),
        "vitals_checked": sum(r.get("vitals_checked", 0) for r in rows),
        "joint_boards": sum("joint_hits" in r for r in rows),
        "joint_rate": avg("joint_hits", seeds),
        "exact_readings": sum(r.get("exact_readings", 0) for r in rows),
        "all_hp_boards": sum("all_hp_exact" in r for r in rows),
        "all_hp_rate": avg("all_hp_exact", seeds),
        "joint_timed_boards": sum("joint_with_duration_hits" in r for r in rows),
        "joint_timed_rate": avg("joint_with_duration_hits", seeds),
        "duration_boards": sum("duration_hits" in r for r in rows),
        "duration_miss_seconds": avg("duration_miss_seconds"),
        "direction_brier": avg("direction_brier"),
        "signed_crps": avg("signed_crps"),
        "signed_supported": sum(r.get("signed_in_support", False) for r in rows),
    }
