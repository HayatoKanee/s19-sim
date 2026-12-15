"""Analyze first visible resource resets and independently reviewed direct hits.

The meter is a proxy for a cast. Its fall cannot identify a recipient or a
damage amount. Those comparisons require additional frame-level evidence.
"""

from collections import Counter, defaultdict
from dataclasses import dataclass, field
from itertools import pairwise
from statistics import mean, median

from .duel import HZ, LIMIT, Event, Impact

TICK_MS = 1000 // HZ


def first_reset(samples: list[tuple[int, int]]) -> dict:
    """Conservative first high-to-low transition in ordered (ms, percent) data."""
    if not samples:
        return {"status": "untracked"}
    gap = samples[0][0]
    earlier_drop = False
    for i, ((a, before), (b, after)) in enumerate(pairwise(samples), 1):
        gap = max(gap, b - a)
        if before >= 80 and after <= 10:
            # A brief fall by a few columns can accompany the reset animation.
            full = any(v >= 90 and a - t <= 100 for t, v in samples[:i])
            stable = (
                i + 1 < len(samples) and samples[i + 1][0] - b <= 125 and samples[i + 1][1] <= 15
            )
            if not full or not stable or b - a > 200:
                status = "unconfirmed"
            elif samples[0][0] > 100 or earlier_drop or gap > 300:
                status = "incomplete_prefix"
            else:
                status = "observed_reset"
            return {"status": status, "from_ms": a, "to_ms": b, "largest_gap_ms": gap}
        earlier_drop |= before - after > 15
    return {"status": "no_visible_reset"}


def _reviewed(rows: list, units: list[dict], resets: list[dict]) -> dict:
    if not isinstance(rows, list):
        raise TypeError("first_hits must be an array")
    idx = {(u["side"], u["cell"]): i for i, u in enumerate(units)}
    result = {}
    for row in rows:
        if not isinstance(row, dict):
            raise TypeError("expected a reviewed hit")
        side, cell, target = (row.get(k) for k in ("side", "cell", "target_cell"))
        if side not in ("left", "right") or type(cell) is not int or type(target) is not int:
            raise ValueError("first hit requires side, cell and opposing target_cell")
        source = idx.get((side, cell))
        target_id = idx.get(("right" if side == "left" else "left", target))
        if source is None or target_id is None or source in result:
            raise ValueError("first hit requires distinct deployed sources and deployed targets")
        reset = resets[source]
        ms = row.get("ms")
        if (
            "from_ms" not in reset
            or type(ms) is not int
            or not reset["from_ms"] <= ms <= LIMIT * TICK_MS
        ):
            raise ValueError("first hit requires a visible reset and a valid impact time")
        if "display_damage" in row:
            d = row["display_damage"]
            if type(d) is not int or d < 0:
                raise ValueError("display_damage must be a nonnegative integer")
        if "hp_loss_pp" in row:
            value = row["hp_loss_pp"]
            if type(value) not in (float, int) or not 0 <= value <= 100:
                raise ValueError("expected an isolated health change in percentage points")
        result[source] = (target_id, row)
    return result


@dataclass(slots=True)
class _Forecast:
    casts: list[int] = field(default_factory=list)
    arrivals: list[int] = field(default_factory=list)
    delays: list[int] = field(default_factory=list)
    # Each entry is a single seed's first wave on a given recipient.
    waves: dict[int, list[list[Impact]]] = field(default_factory=lambda: defaultdict(list))


def _clock(values: list[int], seeds: int, observed: float | None = None) -> dict:
    adequate = 5 * len(values) >= 4 * seeds
    prediction = median(values) if adequate else None
    result = {"available": len(values), "median_ms": prediction}
    if observed is not None:
        result.update(
            observed_ms=observed,
            error_ms=prediction - observed if adequate else None,
            seeds_within_tick=sum(abs(t - observed) <= TICK_MS for t in values),
        )
    return result


class FirstCasts:
    """Accumulate independent per-seed predictions, then join to observations."""

    def __init__(self, n: int):
        self.forecasts = [_Forecast() for _ in range(n)]
        self.seeds = 0

    def collect(self, events: list[Event], impacts: list[Impact]) -> None:
        self.seeds += 1
        casts = {}
        for e in events:
            if e.kind == "cast" and e.index not in casts:
                casts[e.index] = e.tick
                self.forecasts[e.index].casts.append(e.tick * TICK_MS)
        # A primary aim can differ from a recipient. Ignore attacks, burns,
        # later casts and later waves even when they hit the same target.
        first = {}
        waves = defaultdict(list)
        for hit in impacts:
            i = hit.source
            if hit.trigger != "cast" or hit.launched != casts.get(i):
                continue
            if hit.tick == first.setdefault(i, hit.tick):
                waves[i, hit.target].append(hit)
        for i, tick in first.items():
            self.forecasts[i].arrivals.append(tick * TICK_MS)
            self.forecasts[i].delays.append((tick - casts[i]) * TICK_MS)
        for (i, j), wave in waves.items():
            self.forecasts[i].waves[j].append(wave)

    def score(self, units: list[dict], readings: list, observations: list) -> list[dict]:
        mana = defaultdict(list)
        for p in readings:
            if p.meter == "mana":
                mana[p.index].append((p.ms, p.observed))
        resets = [first_reset(mana[i]) for i in range(len(units))]
        reviewed = _reviewed(observations, units, resets)
        report = []
        for i, f in enumerate(self.forecasts):
            reset = resets[i]
            at = None
            if reset["status"] == "observed_reset":
                at = (reset["from_ms"] + reset["to_ms"]) / 2
            result = {
                **units[i],
                "reset": reset,
                "cast": _clock(f.casts, self.seeds, at),
                "recipients": [{**units[j], "seeds": len(w)} for j, w in sorted(f.waves.items())],
            }
            report.append(result)
            if i not in reviewed:
                continue
            j, row = reviewed[i]
            waves = f.waves.get(j, [])
            # Count seeds that get both clocks and the recipient right in one run.
            # Independent marginal medians can otherwise hide a joint failure.
            joint = None
            if at is not None:
                joint = sum(
                    abs(w[0].launched * TICK_MS - at) <= TICK_MS
                    and abs(w[0].tick * TICK_MS - row["ms"]) <= TICK_MS
                    for w in waves
                )
            result["review"] = {
                "target": units[j],
                "ms": row["ms"],
                "target_seeds": len(waves),
                "target_majority": 2 * len(waves) > self.seeds,
                "joint_seeds": joint,
                "joint_majority": joint * 2 > self.seeds if joint is not None else None,
                "impact": _clock(f.arrivals, self.seeds, row["ms"] if at is not None else None),
                "delay": _clock(f.delays, self.seeds, row["ms"] - at if at is not None else None),
            }
            # Compare the printed number with this packet alone, before any carry.
            # The HP strip excludes absorption and overkill. Never use one as
            # the label for the other, or treat a different recipient as zero.
            for name in ("display_damage", "hp_loss_pp"):
                if name not in row:
                    continue
                values = [
                    h.displayed if name == "display_damage" else 100 * h.hp_lost / h.target_maximum
                    for w in waves
                    if len(w) == 1
                    for h in w
                ]
                pred = median(values) if len(values) * 2 > self.seeds and at is not None else None
                result["review"][name] = {
                    "observed": row[name],
                    "available": len(values),
                    "median": round(pred, 3) if pred is not None else None,
                    "error": round(pred - row[name], 3) if pred is not None else None,
                }
        return report


def _errors(values: list) -> dict:
    valid = [abs(x) for x in values if x is not None]
    return {
        "labels": len(values),
        "compared": len(valid),
        "mae": round(mean(valid), 3) if valid else None,
    }


def summarize(cases: list[dict]) -> dict:
    units = [u for c in cases for u in c["first_casts"]]
    valid = [u for u in units if u["reset"]["status"] == "observed_reset"]
    reviews = [u["review"] for u in valid if "review" in u]
    clocks = [u["cast"]["error_ms"] for u in valid]
    return {
        "units": len(units),
        "statuses": dict(Counter(u["reset"]["status"] for u in units)),
        "reset_ms": _errors(clocks),
        "within_tick": sum(e is not None and abs(e) <= TICK_MS for e in clocks),
        "targets_checked": len(reviews),
        "targets_in_majority": sum(r["target_majority"] for r in reviews),
        "both_clocks_and_target": sum(r["joint_majority"] for r in reviews),
        "impact_ms": _errors([r["impact"]["error_ms"] for r in reviews]),
        "delay_ms": _errors([r["delay"]["error_ms"] for r in reviews]),
        **{
            k: _errors([r[k]["error"] for r in reviews if k in r])
            for k in ("display_damage", "hp_loss_pp")
        },
    }
