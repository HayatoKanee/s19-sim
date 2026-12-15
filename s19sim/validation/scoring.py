"""Score sealed numeric traces and never rerun the engine with the answers."""

import gzip
import json
from collections import Counter, defaultdict
from statistics import mean
from typing import NamedTuple

from ..calibration import _mode, _readings, _summarize
from ..outcomes import Sample, assess, distribution
from ..probe import _board
from .freeze import COMPARISONS, STUDIES, verify
from .sources import read, require, save, sha, utc


class _Meter(NamedTuple):
    hp: int
    mana: int
    cap: int
    action: str
    target: int


class _Fight(NamedTuple):
    ticks: int
    frames: list


def _index(rows, expected):
    index = {r["id"]: r for r in rows}
    require(len(index) == len(rows) and set(index) == expected, "Missing, extra or duplicate case")
    return index


def _winner(value):
    return "left" if value > 0 else "right" if value < 0 else "draw"


def _metrics(raw, opening, observed):
    counts = {int(k): v for k, v in raw["summary"]["signed_counts"].items()}
    n = len(raw["samples"])
    require(sum(counts.values()) == n, "Incomplete seed distribution")
    signs = Counter()
    for z, count in counts.items():
        signs[_winner(z)] += count
    majority = next((k for k, v in signs.items() if 2 * v > n), None)
    mode = _mode(counts)
    winner = observed.get("winner")
    require(winner is None or winner in {"left", "right", "draw"}, "Invalid winner")
    result = {
        "majority": majority,
        "mode": mode,
        "signed_counts": counts,
        "winner_counts": dict(signs),
    }
    if "signed" in observed:
        target = observed["signed"]
        require(
            type(target) is int and winner in (None, _winner(target)), "Conflicting signed damage"
        )
        winner = _winner(target)
        result.update(
            signed_hit=mode == target,
            signed_seeds=counts.get(target, 0),
            **distribution(counts, target),
        )
    if winner is not None:
        # Winner-only reviews still carry probability information when the
        # exact player damage or surviving roster is obscured.
        result["direction_brier"] = round(
            sum((signs[k] / n - (k == winner)) ** 2 for k in ("left", "right", "draw")), 6
        )
        result["majority_issued"] = majority is not None
        result["winner_hit"] = majority == winner
        result["winner_probability"] = signs[winner] / n
    if "survivors" in observed:
        a, b = (observed["survivors"][t] for t in ("left", "right"))
        sign = "left" if a and not b else "right" if b and not a else "draw"
        require(winner in (None, sign), "Survivors conflict with winner")
    a, b = _board(opening["left"]), _board(opening["right"])
    samples = [Sample(*s) for s in raw["samples"]]
    result["outcomes"] = assess(samples, a, b, observed, raw["base"], report_shields=True)
    return result


def meters(opening, trace, timeline):
    units = [
        {"side": side, "cell": cell, "key": key}
        for side in ("left", "right")
        for key, _, cell in opening[side]
    ]
    points, ignored = _readings(timeline, units)
    for frames in trace:
        fight = _Fight(len(frames) - 1, [[_Meter(*u[:5]) for u in tick] for tick in frames])
        caps = tuple(tuple(u[5] for u in tick) for tick in frames)
        for point in points:
            point.compare(fight, caps)
    result = _summarize(points, units, len(trace), True)
    result["ignored"] = ignored
    return result


def paired(studies, trace_count):
    """Use exactly the same surviving timestamp set for both mean absolute errors."""
    errors = {}
    submitted = {}
    names = next((pair for pair in COMPARISONS.values() if set(pair) == set(studies)), None)
    require(names is not None, "Unknown study pair")
    for name in names:
        errors[name] = {}
        submitted[name] = Counter()
        for p in studies[name]["series"]:
            submitted[name][p["meter"]] += 1
            if 5 * p["available_seeds"] < 4 * trace_count:
                continue
            k = (p["meter"], p["side"], p["cell"], p["ms"])
            errors[name][k] = abs(p["observed"] - p["predicted_median"])
    common = set.intersection(*(set(v) for v in errors.values()))

    def summarize(meter, limit):
        keys = [k for k in common if k[0] == meter and (limit is None or k[-1] < limit)]
        return {
            "count": len(keys),
            **{
                study: round(mean(v[k] for k in keys), 4) if keys else None
                for study, v in errors.items()
            },
        }

    return {
        meter: {
            "all": summarize(meter, None),
            "first_10s": summarize(meter, 10000),
            "eligible": submitted[names[0]][meter],
        }
        for meter in ("hp", "mana")
    }


def aggregate(rows, names=STUDIES):
    """First average within each game, then weight games equally."""
    summary = {"games": len({r["game"] for r in rows}), "cases": len(rows)}
    for metric in (
        "winner_hit",
        "majority_issued",
        "winner_probability",
        "signed_hit",
        "direction_brier",
        "signed_crps",
        "hp",
        "mana",
        "hp_10s",
        "mana_10s",
    ):
        values = {}
        for study in names:
            games = defaultdict(list)
            for case in rows:
                if metric.startswith(("hp", "mana")):
                    meter = metric.split("_")[0]
                    interval = "first_10s" if metric.endswith("10s") else "all"
                    x = case["paired"][meter][interval][study]
                else:
                    x = case["models"][study].get(metric)
                if x is not None:
                    games[case["game"]].append(x)
            values[study] = round(mean(mean(x) for x in games.values()), 5) if games else None
            values["n_games"] = len(games)
            values["n_cases"] = sum(map(len, games.values()))
        summary[metric] = values
    return summary


def by_stage(rows, excluded, names=STUDIES):
    """Keep unscorable and unlabelled rounds visible, including wholly missing stages."""
    stages = sorted({r["round"].split("-")[0] for r in (*rows, *excluded)})
    result = {}
    for stage in stages:
        cases = [r for r in rows if r["round"].startswith(stage + "-")]
        omitted = [r for r in excluded if r["round"].startswith(stage + "-")]
        result[stage] = {
            **aggregate(cases, names),
            "registered": len(cases) + len(omitted),
            "excluded": len(omitted),
            "without_known_limitations": sum(not r["limitations"] for r in cases),
        }
    return result


def score(folder, seal, measured, review, dest):
    spec = verify(folder, seal)
    names = spec["studies"]
    annotations = read(review)
    require(
        annotations["seal"] == seal and annotations["measurements"] == sha(measured),
        "Review belongs to different measurements",
    )
    data = read(measured)
    require(data["seal"] == seal, "Measurements from another batch")
    expected = {o["id"] for o in spec["openings"]}
    labels = _index(annotations["cases"], expected)
    measurements = _index(data["cases"], expected)
    sources = {g["game"]: g for g in spec["registry"]["recordings"]}
    dest.mkdir(parents=True, exist_ok=False)
    rows = []
    for o in spec["openings"]:
        i = o["id"]
        m, ann = measurements[i], labels[i]
        require(m["frame"] == o["frame"], "Changed source frame")
        require(
            set(ann) == {"id", "observed", "through_ms", "evidence"} and ann["evidence"],
            "Document each reviewed result",
        )
        cutoff = ann["through_ms"]
        require(type(cutoff) is int and 0 <= cutoff <= 45000, "Invalid clock cutoff")
        observed = ann["observed"]
        require(
            set(observed) <= {"winner", "signed", "seconds", "survivors", "vitals"},
            "Unexpected label field",
        )
        timeline = [v for v in m["timeline"] if v["ms"] <= cutoff]
        models = {}
        for study in names:
            path = folder / f"{i}-{study}.json.gz"
            with gzip.open(path, mode="rt", encoding="utf-8") as f:
                raw = json.load(f)
            require(
                raw["id"] == i
                and raw["study"] == study
                and len(raw["samples"]) == spec["seeds"]
                and len(raw["trace"]) == spec["trace_seeds"],
                "Incomplete frozen sample",
            )
            models[study] = _metrics(raw, o, observed)
            models[study].update(meters(o, raw["trace"], timeline))
        pair = paired(models, spec["trace_seeds"])
        save(dest / f"{i}-series.json", {k: v.pop("series") for k, v in models.items()})
        rows.append(
            {
                "id": i,
                "game": o["game"],
                "round": o["round"],
                "limitations": o["limitations"],
                "source": sources[o["game"]]["url"],
                "channel": sources[o["game"]]["channel"],
                "pbe_hashtag": sources[o["game"]]["pbe_hashtag"],
                "evidence": ann["evidence"],
                "observed": observed,
                "matched": m["tracking"]["matched"],
                "units": len(o["left"]) + len(o["right"]),
                "models": models,
                "paired": pair,
            }
        )
    result = {
        "seal": seal,
        "measured": sha(measured),
        "review": sha(review),
        "scored": utc(),
        "scores": aggregate(rows, names),
        "studies": names,
        "by_stage": by_stage(rows, spec["plan"]["excluded"], names),
        "without_pbe_hashtag": aggregate([r for r in rows if not r["pbe_hashtag"]], names),
        "no_known_limitations": aggregate([r for r in rows if not r["limitations"]], names),
        "seeds": spec["seeds"],
        "trace_seeds": spec["trace_seeds"],
        "excluded": spec["plan"]["excluded"],
        "cases": rows,
    }
    save(dest / "results.json", result)
    return result
