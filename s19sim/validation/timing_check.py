"""Post-score sensitivity of observed meter errors to a shared clock offset."""

import gzip
import json
from collections import defaultdict
from statistics import mean, median

from ..calibration import MIN_CONFIDENCE, STEP_MS
from .freeze import COMPARISONS, verify
from .sources import read, require, sha

METERS = ("hp", "mana")


def _medians(traces):
    """Summarize frozen predictions once per tick, independently of the review times."""
    require(bool(traces) and all(traces), "Missing trace prefix")
    result = {}
    for tick in range(min(10000 // STEP_MS + 1, max(map(len, traces)))):
        active = [frames[tick] for frames in traces if tick < len(frames)]
        for index, states in enumerate(zip(*active, strict=True)):
            hp = [round(100 * u[0] / u[5]) for u in states]
            mana = [round(100 * u[1] / u[2]) for u in states if u[0] and u[2]]
            for meter, values in (("hp", hp), ("mana", mana)):
                if 5 * len(values) >= 4 * len(traces):
                    result[index, meter, tick] = median(values)
    return result


def curves(predicted, timeline, cells, offsets):
    """Compare identical samples for every shift and both studies, never filling gaps."""
    require(
        0 in offsets and any(set(predicted) == set(pair) for pair in COMPARISONS.values()),
        "Expected both studies and unshifted baseline",
    )
    errors = defaultdict(list)
    counts = dict.fromkeys(METERS, 0)
    for sample in timeline:
        ms = sample["ms"]
        if (
            sample["confidence"] < MIN_CONFIDENCE
            or ms + min(offsets) < 0
            or ms + max(offsets) >= 10000
        ):
            continue
        index = cells[sample["side"], sample["cell"]]
        ticks = [(ms + offset + STEP_MS // 2) // STEP_MS for offset in offsets]
        for meter in METERS:
            if meter not in sample:
                continue
            if any((index, meter, t) not in pred for pred in predicted.values() for t in ticks):
                continue
            counts[meter] += 1
            for study, pred in predicted.items():
                for j, tick in enumerate(ticks):
                    errors[study, meter, j].append(abs(pred[index, meter, tick] - sample[meter]))
    values = {}
    for study in predicted:
        values[study] = {
            m: [mean(errors[study, m, j]) for j in range(len(offsets))] if counts[m] else None
            for m in METERS
        }
    return {"count": counts, "mae": values}


def leave_out(cases, study, offsets):
    """Select a single offset using the other games. Never split a game's rounds."""
    records = defaultdict(list)
    for case in cases:
        row = case["mae"][study]
        if all(row[m] is not None for m in METERS):
            records[case["game"]].append(row)
    by_game = {}
    for game, rows in records.items():
        avg = {m: [mean(v) for v in zip(*(r[m] for r in rows), strict=True)] for m in METERS}
        avg["joint"] = [(a + b) / 2 for a, b in zip(avg["hp"], avg["mana"], strict=True)]
        by_game[game] = avg
    if len(by_game) < 2:
        return {"games": len(by_game), "folds": []}
    zero = offsets.index(0)
    folds = []
    for game, data in by_game.items():
        train = [a for k, a in by_game.items() if k != game]
        best = min(
            range(len(offsets)),
            key=lambda j: (mean(a["joint"][j] for a in train), abs(offsets[j]), offsets[j]),
        )
        folds.append(
            {
                "game": game,
                "offset_ms": offsets[best],
                "baseline": {m: v[zero] for m, v in data.items()},
                "shifted": {m: v[best] for m, v in data.items()},
            }
        )
    return {
        "games": len(folds),
        "folds": folds,
        "average": {
            key: {m: mean(r[key][m] for r in folds) for m in (*METERS, "joint")}
            for key in ("baseline", "shifted")
        },
        "pooled": {
            m: [mean(a[m][j] for a in by_game.values()) for j in range(len(offsets))]
            for m in (*METERS, "joint")
        },
    }


def timing_check(folder, seal, measured, approved):
    spec = verify(folder, seal)
    labels = read(approved)
    data = read(measured)
    require(
        data["seal"] == labels["seal"] == seal and sha(measured) == labels["measurements"],
        "Inputs do not refer to the sealed measurements",
    )
    expected = {o["id"] for o in spec["openings"]}

    def indexed(rows):
        result = {a["id"]: a for a in rows}
        require(len(rows) == len(result) and set(result) == expected, "Unexpected timing cases")
        return result

    cutoffs = indexed(labels["cases"])
    readings = indexed(data["cases"])
    experiments = []
    for radius in (500, 1000):
        experiments.append({"offsets_ms": list(range(-radius, radius + 1, 100)), "cases": []})
    for opening in spec["openings"]:
        case_id = opening["id"]
        row = readings[case_id]
        require(row["frame"] == opening["frame"], "Changed measurement frame")
        limit = cutoffs[case_id]["through_ms"]
        timeline = [p for p in row["timeline"] if p["ms"] <= limit]
        keys = [(side, cell) for side in ("left", "right") for _, _, cell in opening[side]]
        cells = {k: j for j, k in enumerate(keys)}
        predicted = {}
        for study in spec["studies"]:
            with gzip.open(folder / f"{case_id}-{study}.json.gz", "rt", encoding="utf8") as f:
                archived = json.load(f)
            require(
                archived["id"] == case_id
                and archived["study"] == study
                and len(archived["trace"]) == spec["trace_seeds"],
                "Invalid forecast prefix",
            )
            predicted[study] = _medians(archived["trace"])
        for ex in experiments:
            ex["cases"].append(
                {
                    "id": case_id,
                    "game": opening["game"],
                    **curves(predicted, timeline, cells, ex["offsets_ms"]),
                }
            )
    for ex in experiments:
        ex["tests"] = {
            study: leave_out(ex["cases"], study, ex["offsets_ms"]) for study in spec["studies"]
        }
    return {
        "status": "post-hoc",
        "seal": seal,
        "measured": sha(measured),
        "approved": sha(approved),
        "trace_seeds": spec["trace_seeds"],
        "experiments": experiments,
    }
