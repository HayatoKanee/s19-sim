"""Compare fixed opening forecasts with independent, partially visible meter observations."""

from collections import Counter, defaultdict
from dataclasses import dataclass, field
from statistics import mean, median

from . import firstcasts
from .augments import recorded_augments
from .baseline import DEFAULT_MODEL, KDA_REDUCTION, PATCH, check_sources, target_fields
from .duel import HZ, LIMIT, Encounter, Impact
from .flight import FlightStudy
from .mechanics import select_study
from .probe import MODELS, _board, _loadout, _predict, _score, _speed_cells
from .rules import MATCH_ROUNDS, damage_schedule
from .season_rules import recorded_season
from .skirmish import Skirmish, Trial
from .timing_study import TimingStudy

STEP_MS = 1000 // HZ
MIN_CONFIDENCE = 80
SAMPLE_MS = 100
RUN = 3
TOLERANCE = {"hp": 5, "mana": 8}
WINDOW_MS = 200
SPLITS = ("development", "holdout")
ROUNDS = {r.label: r.stage for r in MATCH_ROUNDS if r.pvp}


class _ClientTimingStudy(TimingStudy):
    kda_reduction = KDA_REDUCTION


class _ClientFlightStudy(FlightStudy):
    kda_reduction = KDA_REDUCTION


STUDIES = {"fixed": TimingStudy, "distance": FlightStudy}
CLIENT_STUDIES = {"fixed": _ClientTimingStudy, "distance": _ClientFlightStudy}


@dataclass(slots=True)
class _Reading:
    ms: int
    index: int
    meter: str
    observed: int
    predictions: list[int] = field(default_factory=list)
    actions: Counter = field(default_factory=Counter)
    below: int = 0
    above: int = 0

    def compare(self, fight: Skirmish, caps: tuple[tuple[int, ...], ...]) -> None:
        # Never extend the last frame into unobserved simulated time.
        lo = max(0, (self.ms - WINDOW_MS + STEP_MS - 1) // STEP_MS)
        hi = min(fight.ticks, (self.ms + WINDOW_MS) // STEP_MS)
        if lo > hi:
            return
        i = self.index
        nearest = min(hi, (self.ms + STEP_MS // 2) // STEP_MS)
        frame = fight.frames[nearest][i]
        values = []
        for tick in range(lo, hi + 1):
            f = fight.frames[tick][i]
            if self.meter == "hp":
                value = round(100 * f.hp / caps[tick][i])
            elif f.hp and f.cap:
                value = round(100 * f.mana / f.cap)
            else:
                # An absent mana bar is not evidence of zero mana.
                if tick == nearest:
                    return
                continue
            values.append(value)
            if tick == nearest:
                self.predictions.append(value)
        self.actions[(frame.action if frame.hp else "out", frame.target)] += 1
        # A timing boundary may straddle a cast. Only flag a direction
        # when every eligible tick is outside the meter tolerance.
        self.below += max(values) < self.observed - TOLERANCE[self.meter]
        self.above += min(values) > self.observed + TOLERANCE[self.meter]

    def divergence(self, seeds: int) -> int:
        if 5 * self.above >= 4 * seeds:
            return 1
        if 5 * self.below >= 4 * seeds:
            return -1
        return 0


def _check_int(value, low: int, high: int, name: str) -> int:
    if type(value) is not int or not low <= value <= high:
        raise ValueError(f"expected {name} in {low}..{high}")
    return value


def _readings(rows: list, units: list[dict]) -> tuple[list[_Reading], int]:
    if not isinstance(rows, list):
        raise TypeError("timeline must be an array")
    index = {(u["side"], u["cell"]): i for i, u in enumerate(units)}
    seen = set()
    points = []
    ignored = 0
    for row in rows:
        if not isinstance(row, dict):
            raise TypeError("expected an observation")
        side, cell = row.get("side"), row.get("cell")
        if side not in ("left", "right") or type(cell) is not int or (side, cell) not in index:
            raise ValueError("observation requires a deployed starting cell")
        ms = _check_int(row.get("ms"), 0, LIMIT * STEP_MS, "milliseconds")
        confidence = _check_int(row.get("confidence"), 0, 100, "confidence")
        if not TOLERANCE.keys() & row.keys():
            raise ValueError("provide an hp or mana percentage")
        for name in TOLERANCE:
            if name not in row:
                continue
            observed = _check_int(row[name], 0, 100, name)
            key = (ms, index[side, cell], name)
            if key in seen:
                raise ValueError("duplicate observation for the same unit, meter and time")
            seen.add(key)
            if confidence >= MIN_CONFIDENCE:
                points.append(_Reading(*key, observed))
            else:
                ignored += 1
    return sorted(points, key=lambda p: (p.ms, p.index, p.meter)), ignored


def _summarize(points: list[_Reading], units: list[dict], seeds: int, details: bool) -> dict:
    runs = defaultdict(list)
    first = {}
    meters = {}
    for name in TOLERANCE:
        values = [p for p in points if p.meter == name]
        errors = [
            abs(median(p.predictions) - p.observed)
            for p in values
            if len(p.predictions) * 5 >= 4 * seeds
        ]
        meters[name] = {
            "submitted": len(values),
            "compared": len(errors),
            "median_prediction_mae_pp": round(mean(errors), 3) if errors else None,
        }
    series = []
    for p in points:
        direction = p.divergence(seeds)
        record = {
            **units[p.index],
            "ms": p.ms,
            "meter": p.meter,
            "observed": p.observed,
            "predicted_median": median(p.predictions) if p.predictions else None,
            "available_seeds": len(p.predictions),
            "above": p.above,
            "below": p.below,
        }
        if p.actions:
            (action, target), votes = p.actions.most_common(1)[0]
            record.update(
                simulated_action=action,
                action_votes=votes,
                simulated_target=units[target] if target >= 0 else None,
            )
        if details:
            series.append(record)
        key = (p.index, p.meter)
        if key in first:
            continue
        run = runs[key]
        if run and (p.ms - run[-1]["ms"] != SAMPLE_MS or direction != run[0]["direction"]):
            run.clear()
        if direction:
            run.append({**record, "direction": direction})
        if len(run) == RUN:
            first[key] = {**run[0], "confirmed_ms": p.ms}
            run.clear()
    divergences = sorted(first.values(), key=lambda d: d["ms"])
    return {
        "meters": meters,
        "first_divergence": next(iter(divergences), None),
        "by_unit": divergences,
        **({"series": series} if details else {}),
    }


def _mode(counts: dict) -> int | None:
    peak = max(counts.values())
    modes = [n for n, k in counts.items() if k == peak]
    return modes[0] if len(modes) == 1 else None


def _direction(value: int) -> int:
    return (value > 0) - (value < 0)


def _results(cases: list[dict]) -> dict:
    known = [c for c in cases if c["observed_winner"] is not None]
    signed = [c for c in cases if "observed_signed" in c]
    losses = [c for c in cases if c["observed_loss"] is not None]
    lost = [c for c in losses if c["observed_loss"] > 0]
    return {
        "boards": len(cases),
        "games": len({c["game"] for c in cases}),
        "winner_checked": len(known),
        "winner_correct": sum(c["majority_winner"] == c["observed_winner"] for c in known),
        "signed_checked": len(signed),
        "signed_correct": sum(c["mode_signed"] == c["observed_signed"] for c in signed),
        "loss_checked": len(losses),
        "loss_correct": sum(c["mode_loss"] == c["observed_loss"] for c in losses),
        "positive_loss_checked": len(lost),
        "positive_loss_correct": sum(c["mode_loss"] == c["observed_loss"] for c in lost),
        "loss_mae": round(mean(c["loss_mae"] for c in losses), 3) if losses else None,
        "boards_with_comparisons": sum(
            any(v["compared"] for v in c["meters"].values()) for c in cases
        ),
        "boards_with_divergence": sum(c["first_divergence"] is not None for c in cases),
    }


def _forecast(
    row: dict, seeds: int, model: str, details: bool, casts: bool, engine: type[Encounter] | None
) -> dict:
    stage = ROUNDS[row["round"]]
    left, right = _board(row.get("left")), _board(row.get("right"))
    trial = Trial(True, _speed_cells(row, "left", left), _speed_cells(row, "right", right))
    gear = _loadout(row, left, right)
    units = [
        {"side": side, "cell": p.cell, "key": p.key}
        for side, board in (("left", left), ("right", right))
        for p in board
    ]
    observed = row.get("observed", {})
    if not isinstance(observed, dict):
        raise TypeError("expected an observed object")
    points, ignored = _readings(observed.get("timeline", []), units)
    audit = firstcasts.FirstCasts(len(units)) if casts else None

    def measure(fight, caps):
        for p in points:
            p.compare(fight, caps)

    case = {k: row[k] for k in ("id", "round", "split", "game")}
    example: list[Impact] = []
    case["excluded_late_gear"] = sum(e.tick != 0 for e in gear)
    case.update(
        _predict(
            stage,
            left,
            right,
            seeds,
            trial,
            model=model,
            gear=tuple(e for e in gear if e.tick == 0),
            perks=recorded_augments(row),
            recorded=recorded_season(row, model),
            timings=False,
            samples=None,
            trace=measure if points else None,
            example=example if details else None,
            event_trace=audit.collect if audit else None,
            engine=engine,
        )
    )
    base = damage_schedule(MODELS[model][2])[stage]
    _score(case, observed, seeds, base)
    # A visible winner need not imply knowledge of the other player's HP loss.
    winner = None
    if "winner" in observed:
        labels = {"left": 1, "draw": 0, "right": -1}
        if observed["winner"] not in labels:
            raise ValueError("winner must be left, right or draw")
        winner = labels[observed["winner"]]
        loss = case["observed_loss"]
        if loss is not None and (
            (winner == 1 and loss != 0)
            or (winner == 0 and loss != base)
            or (winner == -1 and loss == 0)
        ):
            raise ValueError("winner conflicts with player loss")
    if "observed_signed" in case:
        sign = _direction(case["observed_signed"])
        if winner is not None and winner != sign:
            raise ValueError("winner conflicts with signed damage")
        winner = sign
    case["observed_winner"] = winner
    wins = Counter()
    for damage, n in case["signed_counts"].items():
        wins[_direction(damage)] += n
    case["majority_winner"] = next((sign for sign, n in wins.items() if n * 2 > seeds), None)
    case["mode_loss"] = _mode(case["loss_counts"])
    case["mode_signed"] = _mode(case["signed_counts"])
    case["low_confidence_skipped"] = ignored
    case.update(_summarize(points, units, seeds, details))
    if audit:
        readings = points
        if "cast_samples" in observed:
            readings, skipped = _readings(observed["cast_samples"], units)
            case["cast_low_confidence_skipped"] = skipped
        case["first_casts"] = audit.score(units, readings, observed.get("first_hits", []))
    if details:
        case["example_seed"] = 0
        case["impacts"] = [
            {
                **{
                    k: v for k, v in hit._asdict().items() if k != "display_damage" or v is not None
                },
                "source": units[hit.source],
                "target": units[hit.target],
                "ms": hit.tick * STEP_MS,
                "launch_ms": hit.launched * STEP_MS,
            }
            for hit in example
        ]
    return case


def calibrate(
    rows: list,
    seeds: int = 100,
    *,
    model: str = "roles-v3",
    details: bool = False,
    casts: bool = False,
    timing_study: str | None = None,
    combat_study: str | None = None,
) -> dict:
    """No parameter fitting. Evaluate disjoint game groups with deployment information only."""
    if type(seeds) is not int or seeds < 1:
        raise ValueError("seeds must be positive")
    if model not in MODELS or model == "control":
        raise ValueError("a roles model is required for meter traces")
    if combat_study is not None and timing_study is not None:
        raise ValueError("choose one combat or timing study")
    engine = select_study(model, combat_study)
    if timing_study is not None and timing_study not in STUDIES:
        raise ValueError("unknown timing study")
    if timing_study is not None and model not in ("roles-v3", DEFAULT_MODEL):
        raise ValueError("the timing study requires client or roles-v3")
    if not isinstance(rows, list) or not rows:
        raise ValueError("expected an array of recorded fights")
    if model in (DEFAULT_MODEL, "season"):
        check_sources(rows)
    games = {}
    ids, rounds = set(), set()
    for row in rows:
        if not isinstance(row, dict) or not all(
            isinstance(row.get(k), str) and row[k].strip() for k in ("id", "game", "round")
        ):
            raise ValueError("each board requires an id, game and PvP round")
        if row["round"] not in ROUNDS or row.get("split") not in SPLITS:
            raise ValueError("invalid PvP round or split")
        if row["id"] in ids or (row["game"], row["round"]) in rounds:
            raise ValueError("repeated id or game round")
        ids.add(row["id"])
        rounds.add((row["game"], row["round"]))
        if games.setdefault(row["game"], row["split"]) != row["split"]:
            raise ValueError("one game cannot appear in both splits")
    if timing_study is not None:
        engine = (CLIENT_STUDIES if model == DEFAULT_MODEL else STUDIES)[timing_study]
    casts = casts or engine is not None
    cases = [_forecast(r, seeds, model, details, casts, engine) for r in rows]
    groups = {s: [c for c in cases if c["split"] == s] for s in SPLITS}
    profile = MODELS[model][2]
    patch = PATCH.lower() if model == DEFAULT_MODEL else "19.1b"
    return {
        "profile": profile,
        **target_fields(profile),
        **({"combat_study": combat_study} if combat_study else {}),
        **({"study": f"first-casts-{patch}-{timing_study}"} if timing_study else {}),
        "seeds": seeds,
        "opening_only": True,
        "sample_ms": SAMPLE_MS,
        "tick_ms": STEP_MS,
        "window_ms": WINDOW_MS,
        "min_confidence": MIN_CONFIDENCE,
        "consecutive": RUN,
        "tolerance_pp": dict(TOLERANCE),
        "min_seed_fraction": 0.8,
        "splits": {s: _results(group) for s, group in groups.items()},
        **(
            {"first_casts": {s: firstcasts.summarize(group) for s, group in groups.items()}}
            if casts
            else {}
        ),
        "cases": cases,
    }
