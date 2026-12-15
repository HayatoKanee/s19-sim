"""Freeze the two predictions before measurement. The scoring process never calls a model."""

import gzip
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from ..augments import recorded_augments
from ..baseline import DEFAULT_MODEL, PATCH
from ..calibration import ROUNDS
from ..mechanics import select_study
from ..probe import MODELS, _board, _loadout, _predict, _speed_cells
from ..rules import damage_schedule
from ..season_rules import recorded_season
from ..skirmish import Trial
from .sources import digest, eligible, encoded, read, require, save, sha, utc, verify_files

STUDIES = ("nearby", "cadence")
COMPARISONS = {"timing": STUDIES, "season": (DEFAULT_MODEL, "season")}
SEASON_FIELDS = {"collab", "left_band", "right_band"}
OPTIONAL = {
    f"{side}_{suffix}"
    for side in ("left", "right")
    for suffix in ("speed", "instruments", "heart_bias", "big_solo", "health_db", "augments")
}
FIELDS = {"game", "round", "frame", "left", "right", "gear", "limitations"}


def model_hashes():
    # A later version can still score the archived numbers. It cannot join a running freeze.
    package = Path(__file__).resolve().parents[1]
    parts = [*package.glob("*.py"), Path(__file__), Path(__file__).with_name("capture.py")]
    return {p.name: sha(p) for p in sorted(parts)}


def prepare(registry, scans, plan, *, comparison="timing"):
    require(comparison in COMPARISONS, "Unknown comparison")
    allowed = FIELDS | OPTIONAL | (SEASON_FIELDS if comparison == "season" else set())
    require(scans["registry_sha256"] == digest(registry), "Mismatched capture manifest")
    require(set(plan) == {"rounds", "openings", "excluded"}, "Unknown plan fields")
    rounds = plan["rounds"]
    require(
        isinstance(rounds, list)
        and rounds
        and len(rounds) == len(set(rounds))
        and all(r in ROUNDS for r in rounds),
        "Expected distinct PvP rounds",
    )
    games = {g["game"]: g for g in registry["recordings"]}
    require(
        len(games) == len(registry["recordings"])
        and not set(games).intersection(registry["development"]),
        "Holdout overlaps development or repeats a game",
    )
    require(
        len({g["sha256"] for g in games.values()}) == len(games)
        and registry["reference"]["sha256"] not in {g["sha256"] for g in games.values()},
        "Repeated video content",
    )
    pending = {(i, r) for i in games for r in rounds}
    result = []
    for row in plan["openings"]:
        require(FIELDS <= row.keys() <= allowed, "Opening must contain only pre-combat fields")
        game, r, frame = row["game"], row["round"], row["frame"]
        require((game, r) in pending, "Duplicate or undeclared game and round")
        pending.remove((game, r))
        src = games[game]
        require(src["patch"] == PATCH and src["split"] == "holdout", "Holdout patch mismatch")
        require(type(frame) is int and 0 < frame < src["frames"], "Invalid source frame")
        require(
            any(
                c["round"] == r and c["frame"] == frame and eligible(c)
                for c in scans["games"][game]["candidates"]
            ),
            "Unconfirmed start frame",
        )
        require(
            isinstance(row["limitations"], list)
            and all(isinstance(x, str) and x.strip() for x in row["limitations"]),
            "List unmodelled inputs explicitly",
        )
        require(
            isinstance(row["gear"], list)
            and all(
                isinstance(e, dict) and set(e) == {"side", "cell", "item"} for e in row["gear"]
            ),
            "No timed or hidden equipment",
        )
        left, right = _board(row["left"]), _board(row["right"])
        _loadout(row, left, right)
        recorded_augments(row)
        if comparison == "season":
            recorded_season(row, "season")
        _speed_cells(row, "left", left)
        _speed_cells(row, "right", right)
        result.append(
            {**row, "patch": PATCH, "split": "holdout", "fps": src["fps"], "id": f"{game}-{r}"}
        )
    for row in plan["excluded"]:
        require(
            set(row) == {"game", "round", "reason"}
            and isinstance(row["reason"], str)
            and row["reason"].strip(),
            "Explain unscorable openings",
        )
        key = (row["game"], row["round"])
        require(key in pending, "Unknown or repeated exclusion")
        pending.remove(key)
    require(not pending and result, "Account for every game and round before freezing")
    return result


def simulate(opening, study, seeds, trace_seeds):
    left, right = _board(opening["left"]), _board(opening["right"])
    stage = ROUNDS[opening["round"]]
    trial = Trial(True, _speed_cells(opening, "left", left), _speed_cells(opening, "right", right))
    gear = _loadout(opening, left, right)
    if study in COMPARISONS["season"]:
        model, engine = study, None
    else:
        model, engine = DEFAULT_MODEL, select_study(DEFAULT_MODEL, study)
    history = []

    def retain(fight, caps):
        # Preserve only the observations needed by calibration._Reading.compare.
        history.append(
            [
                [
                    [u.hp, u.mana, u.cap, u.action, u.target, m]
                    for u, m in zip(frame, cap, strict=True)
                ]
                for frame, cap in zip(fight.frames, caps, strict=True)
            ]
        )

    def run(n, trace=None):
        samples = []
        pred = _predict(
            stage,
            left,
            right,
            n,
            trial,
            model=model,
            recorded=recorded_season(opening, model) if model == "season" else None,
            gear=gear,
            perks=recorded_augments(opening),
            timings=True,
            samples=samples,
            engine=engine,
            trace=trace,
        )
        return pred, samples

    summary, samples = run(seeds)
    _, prefix = run(trace_seeds, retain)
    require(samples[:trace_seeds] == prefix, "Collecting traces changed outcomes")
    return {
        "id": opening["id"],
        "study": study,
        "summary": summary,
        "samples": samples,
        "trace": history,
        "base": damage_schedule(MODELS[model][2])[stage],
    }


def _job(job):
    output, opening, study, seeds, trace_seeds = job
    data = simulate(opening, study, seeds, trace_seeds)
    name = f"{opening['id']}-{study}.json.gz"
    with (output / name).open("xb") as f:
        f.write(gzip.compress(encoded(data), compresslevel=2, mtime=0))
    return {"id": opening["id"], "study": study, "file": name, "sha256": sha(output / name)}


def freeze(
    registry, scans, plan, output, seeds=1000, trace_seeds=100, workers=1, *, comparison="timing"
):
    require(0 < trace_seeds <= seeds and workers > 0, "Invalid seed or worker counts")
    openings = prepare(registry, scans, plan, comparison=comparison)
    studies = COMPARISONS[comparison]
    verify_files(registry)
    output = Path(output)
    output.mkdir(parents=True, exist_ok=False)
    spec = {
        "created": utc(),
        "profile": DEFAULT_MODEL,
        "patch": PATCH,
        "registry": registry,
        "scans_sha256": digest(scans),
        "plan": plan,
        "openings": openings,
        "studies": list(studies),
        "comparison": comparison,
        "seeds": seeds,
        "trace_seeds": trace_seeds,
        "code": model_hashes(),
    }
    save(output / "protocol.json", spec)
    jobs = [(output, row, study, seeds, trace_seeds) for row in openings for study in studies]
    if workers == 1:
        artifacts = list(map(_job, jobs))
    else:
        with ProcessPoolExecutor(max_workers=workers) as pool:
            artifacts = list(pool.map(_job, jobs))
    require(spec["code"] == model_hashes(), "Code changed during freeze")
    seal = {"frozen": utc(), "protocol": sha(output / "protocol.json"), "forecasts": artifacts}
    save(output / "seal.json", seal)
    return sha(output / "seal.json")


def verify(folder, expected):
    require(sha(folder / "seal.json") == expected, "Seal hash mismatch")
    seal = read(folder / "seal.json")
    require(sha(folder / "protocol.json") == seal["protocol"], "Opening protocol changed")
    spec = read(folder / "protocol.json")
    require(
        tuple(spec["studies"]) == COMPARISONS.get(spec.get("comparison", "timing")),
        "Unexpected comparison studies",
    )
    targets = {(o["id"], m) for o in spec["openings"] for m in spec["studies"]}
    for f in seal["forecasts"]:
        k = f["id"], f["study"]
        require(k in targets and f["file"] == f"{k[0]}-{k[1]}.json.gz", "Unexpected forecast")
        targets.remove(k)
        require(sha(folder / f["file"]) == f["sha256"], "Forecast changed")
    require(not targets, "Missing forecasts")
    return spec
