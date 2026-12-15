"""Repeat a recorded opening formation without shops, decisions or outcome hints."""

from collections import Counter, defaultdict
from collections.abc import Callable
from random import Random
from statistics import mean, median

from . import outcomes as metrics
from .augments import Selections, recorded_augments
from .baseline import CLIENT, CURRENT_PROFILES, DEFAULT_MODEL, SEASON, check_sources, target_fields
from .bonuses import HEART
from .duel import HZ, MIX_GROUP, Encounter, Event, Impact, Opening, duel
from .estimates import EXTRA_KEYS
from .formation import CELLS, Piece
from .gear import HEALTH_BIAS_KEY, ITEMS, UPGRADES, VOW_ITEMS, Equip, check_horn
from .groups import group_counts
from .mechanics import select_study
from .odds import matchup_odds
from .ordered import duel_client, duel_v3
from .parameters import CUSTOM_KEYS, EFFECTS
from .reference import score_settlements
from .refined import duel_v2
from .robustness import neighbors, summarize
from .rules import COST, FULL_MATCH, MATCH_ROUNDS, ROLES, ROLES_V2, ROLES_V3, damage_schedule
from .season import duel_season, instrument_effects
from .season_rules import RecordedSeason, recorded_season
from .skirmish import TICKS_PER_SECOND, Skirmish, Trial, skirmish

MODELS = {
    DEFAULT_MODEL: (duel_client, HZ, CLIENT),
    "season": (duel_season, HZ, SEASON),
    "control": (skirmish, TICKS_PER_SECOND, FULL_MATCH),
    "roles": (duel, HZ, ROLES),
    "roles-v2": (duel_v2, HZ, ROLES_V2),
    "roles-v3": (duel_v3, HZ, ROLES_V3),
}


def _board(rows: list) -> tuple[Piece, ...]:
    if not isinstance(rows, list) or not 1 <= len(rows) <= CELLS:
        raise ValueError("provide a nonempty deployment on each side")
    pieces = []
    occupied = set()
    for row in rows:
        if not isinstance(row, list) or len(row) != 3 or any(type(v) is not int for v in row):
            raise ValueError("expected [unit key, stars, cell]")
        key, stars, cell = row
        if key not in range(len(COST)) or not 1 <= stars <= (4 if COST[key] == 1 else 3):
            raise ValueError("unsupported unit or star count")
        if cell not in range(CELLS) or cell in occupied:
            raise ValueError("invalid or overlapping starting hex")
        occupied.add(cell)
        pieces.append(Piece(key, stars, cell))
    return tuple(pieces)


def _speed_cells(lineup: dict, side: str, pieces: tuple[Piece, ...]) -> frozenset[int]:
    cells = lineup.get(side + "_speed", [])
    positions = {p.cell for p in pieces}
    if (
        not isinstance(cells, list)
        or any(type(c) is not int or c not in positions for c in cells)
        or len(cells) != len(set(cells))
    ):
        raise ValueError("speed effect requires a unique deployed cell")
    return frozenset(cells)


def _instruments(lineup: dict, side: str, pieces: tuple[Piece, ...], offset: int) -> list[Equip]:
    cells = lineup.get(side + "_instruments", [])
    if not isinstance(cells, list):
        raise TypeError("expected instrument cells")
    if not cells:
        return []
    return list(instrument_effects(pieces, cells, offset))


def _board_effects(lineup: dict, side: str, pieces: tuple[Piece, ...], offset: int) -> list[Equip]:
    effects = _instruments(lineup, side, pieces, offset)
    # Explicitly recorded active preset only. An open mixer or a pending edit is
    # insufficient evidence, even with both members on the board.
    db = lineup.get(side + "_health_db", 0)
    if type(db) is not int or db not in (0, 10):
        raise ValueError("expected 0 or 10 dB for the measured health preset")
    if db:
        if group_counts(pieces)[MIX_GROUP] != 2:
            raise ValueError("the measured health preset requires two distinct mix members")
        effects.extend(Equip(0, i, "health_mix") for i in range(offset, offset + len(pieces)))
    solo = lineup.get(side + "_big_solo", False)
    if type(solo) is not bool:
        raise TypeError("big_solo must be a boolean")
    if solo and (side + "_heart_bias" not in lineup or group_counts(pieces)[HEART] >= 5):
        raise ValueError("big_solo requires a single explicit bias and three or four members")
    if side + "_heart_bias" in lineup:
        key = lineup[side + "_heart_bias"]
        if type(key) is not int or key != HEALTH_BIAS_KEY:
            raise ValueError("only the measured health bias (key 9) is supported")
        indices = [i for i, p in enumerate(pieces, offset) if p.key == key]
        if len(indices) != 1 or group_counts(pieces)[HEART] < 3:
            raise ValueError("health bias requires one holder and three distinct members")
        effects.append(Equip(0, indices[0], "solo_health_bias" if solo else "health_bias"))
    return effects


def _loadout(lineup: dict, left: tuple[Piece, ...], right: tuple[Piece, ...]) -> tuple[Equip, ...]:
    rows = lineup.get("gear", [])
    if not isinstance(rows, list):
        raise TypeError("gear must be a list")
    indices = {("left", p.cell): i for i, p in enumerate(left)}
    indices.update({("right", p.cell): i for i, p in enumerate(right, len(left))})
    loadout = []
    installed: list[list[str]] = [[] for _ in indices]
    for row in rows:
        if not isinstance(row, dict):
            raise TypeError("invalid gear entry")
        cell = row.get("cell")
        side = row.get("side")
        if type(cell) is not int or side not in ("left", "right") or (side, cell) not in indices:
            raise ValueError("equipment cell must contain a deployed unit")
        pos = indices[side, cell]
        t = row.get("second", 0)
        if type(t) not in (int, float) or not 0 <= t < 60 or t * HZ != int(t * HZ):
            raise ValueError("use nonnegative quarter-second gear times below 60 seconds")
        item = row.get("item")
        if not isinstance(item, str) or item not in ITEMS:
            raise ValueError("invalid measured equipment tag")
        if item in ("thief", "crownguard") and t:
            raise ValueError("opening item requires deployment-time evidence")
        if item in ("rageblade", "swiftstriker", "ionic_emblem") and t:
            raise ValueError("stacking item and emblem require deployment-time gear")
        if item == "rageblade" and cell in lineup.get(side + "_speed", ()):
            raise ValueError("do not count a speed proxy and rageblade on the same unit")
        if item == "horn":
            piece = (left + right)[pos]
            check_horn(piece.key, piece.stars - 1, int(t * HZ))
        gold = row.get("gold")
        if item == "gambler":
            if type(gold) is not int or gold < 0:
                raise ValueError("gambler requires a nonnegative gold balance")
        elif "gold" in row:
            raise ValueError("only gambler accepts gold")
        loadout.append(Equip(int(t * HZ), pos, item, gold or 0))
    loadout.sort(key=lambda e: e.tick)
    for e in loadout:
        gear = installed[e.index]
        item = e.item
        if item in UPGRADES:
            part, item = UPGRADES[item]
            if part not in gear:
                raise ValueError(f"upgrade requires {part}")
            gear.remove(part)
        if len(gear) >= 3 or (item in gear and item not in VOW_ITEMS and item != "stoneplate"):
            raise ValueError("unsupported duplicate or excess equipment")
        base = item.removeprefix("radiant_")
        if base in ("hand", "sterak", "edge_of_night") and any(
            k.removeprefix("radiant_") == base for k in gear
        ):
            raise ValueError("unsupported combination of ordinary and radiant variants")
        if item in VOW_ITEMS and any(k in VOW_ITEMS and k != item for k in gear):
            raise ValueError("use a consistent Vow variant on a holder")
        gear.append(item)
    for index, gear in enumerate(installed):
        if "thief" in gear and (len(gear) != 3 or any(e.tick for e in loadout if e.index == index)):
            raise ValueError("supply both observed thief rolls at deployment")
    return (
        *_board_effects(lineup, "left", left, 0),
        *_board_effects(lineup, "right", right, len(left)),
        *loadout,
    )


def _predict(
    stage: int,
    left: tuple[Piece, ...],
    right: tuple[Piece, ...],
    seeds: int,
    trial: Trial,
    *,
    model: str,
    gear: tuple[Equip, ...],
    timings: bool,
    samples: list[metrics.Sample] | None,
    perks: Selections = ((), ()),
    recorded: RecordedSeason | None = None,
    initial: list[Opening] | None = None,
    trace: Callable[[Skirmish, tuple[tuple[int, ...], ...]], None] | None = None,
    example: list[Impact] | None = None,
    event_trace: Callable[[list[Event], list[Impact]], None] | None = None,
    engine: type[Encounter] | None = None,
) -> dict:
    losses = Counter()
    margins = Counter()
    survivors = Counter()
    ticks = []
    dealt = [0] * len(left)
    run, hz, profile = MODELS[model]
    four_star = sorted({p.key for p in (*left, *right) if p.stars == 4})
    if four_star and profile not in CURRENT_PROFILES:
        raise ValueError("four-star openings require the current client model")
    options = {"equipment": gear} if model != "control" else {}
    if recorded is not None:
        options["recorded"] = recorded
    if any(perks):
        if profile not in CURRENT_PROFILES:
            raise ValueError("recorded augments require a client model")
        options["perks"] = perks
    if engine is not None:
        options["engine"] = engine
    clocks = defaultdict(list)
    events: list[Event] = []
    if timings or event_trace is not None:
        options["events"] = events
    maximums: list[int] = []
    shields: list[int] = []
    if samples is not None:
        options["maximums"] = maximums
        if model != "control":
            options["shields"] = shields
    if initial is not None:
        options["initial"] = initial
    impacts: list[Impact] = []
    if event_trace is not None:
        options["damage_log"] = impacts
    elif example is not None:
        options["damage_log"] = example
    caps: list[tuple[int, ...]] = []
    if trace is not None:
        options["health_caps"] = caps
    for seed in range(seeds):
        damage, detail = run(
            left,
            right,
            stage,
            Random(seed),
            schedule=damage_schedule(profile),
            trial=trial,
            capture_frames=trace is not None,
            **options,
        )
        if seed == 0:
            options.pop("initial", None)
            if event_trace is None:
                options.pop("damage_log", None)
            elif example is not None:
                example.extend(impacts)
        if event_trace is not None:
            event_trace(events, impacts)
            impacts.clear()
        margins[damage] += 1
        if trace is not None:
            trace(detail, tuple(caps))
            caps.clear()
        if samples is not None:
            samples.append(metrics.sample(detail, hz, maximums, options.get("shields")))
            maximums.clear()
            shields.clear()
        losses[max(0, -damage) + detail.draw_loss] += 1
        survivors[sum(hp > 0 for _, hp, _ in detail.right)] += 1
        ticks.append(detail.ticks)
        for i, (_, _, d) in enumerate(detail.left):
            dealt[i] += d
        if timings:
            ordinal = Counter()
            for e in events:
                ordinal[e.index, e.kind] += 1
                clocks[e.index, e.kind, ordinal[e.index, e.kind]].append(e.tick / hz)
        if events:
            events.clear()
    report = {
        "loss_counts": dict(sorted(losses.items())),
        "signed_counts": dict(sorted(margins.items())),
        "survivor_counts": dict(sorted(survivors.items())),
        "seconds_mean": round(mean(ticks) / hz, 3),
        "dealt_mean": [round(n / seeds, 2) for n in dealt],
    }
    if four_star:
        report["four_star_attack_spell_fallback_keys"] = four_star
    if model != "control":
        missing = {
            p.key for p in (*left, *right) if p.key not in EFFECTS and p.key not in CUSTOM_KEYS
        }
        if model in ("roles-v2", "roles-v3", DEFAULT_MODEL, "season"):
            report["projection_keys"] = sorted(missing & EXTRA_KEYS)
            missing -= EXTRA_KEYS
        report["role_fallback_keys"] = sorted(missing)
    if timings:
        roster = left + right
        report["timings"] = [
            {
                "side": "left" if i < len(left) else "right",
                "cell": roster[i].cell,
                "key": roster[i].key,
                "event": kind,
                "nth": nth,
                "seen": len(times),
                "seconds_median": median(times),
            }
            for (i, kind, nth), times in sorted(clocks.items())
        ]
    return report


def _from_reference(ref: dict, profile: str):
    audit = score_settlements(ref, profile)
    results = {r["round"]: r["observed_loss"] for r in audit["rounds"]}
    previous = ref["start"]
    for row in ref["rounds"]:
        if "lineup" in row:
            lineup = row["lineup"]
            if not isinstance(lineup, dict) or row["round"] not in results:
                raise ValueError("lineup requires PvP evidence")
            t = lineup.get("time")
            if type(t) not in (float, int) or not previous <= t < row["fight"]["time"]:
                raise ValueError("lineup timestamp must precede fight resolution")
            observed = {"loss": results[row["round"]]}
            if "dealt" in row["fight"]:
                observed["dealt"] = row["fight"]["dealt"]
            yield {**lineup, "patch": ref.get("patch"), "round": row["round"], "observed": observed}
        previous = row.get("fight", {}).get("time", row["second"])


def _error(counts: dict[int, int], target: int, seeds: int) -> float:
    return round(sum(abs(n - target) * k for n, k in counts.items()) / seeds, 3)


def _score(case: dict, observed: dict, seeds: int, draw_loss: int) -> None:
    if not isinstance(observed, dict):
        raise TypeError("expected an observed object")
    loss = observed.get("loss")
    if loss is not None and (type(loss) is not int or loss < 0):
        raise ValueError("expected nonnegative loss")
    counts = case["loss_counts"]
    case.update(
        observed_loss=loss,
        exact=counts.get(loss, 0) if loss is not None else None,
        loss_mae=_error(counts, loss, seeds) if loss is not None else None,
    )
    if "signed" in observed:
        value = observed["signed"]
        if type(value) is not int or (
            loss is not None and loss != (max(0, -value) if value else draw_loss)
        ):
            raise ValueError("signed damage conflicts with observed loss")
        scores = case["signed_counts"]
        case.update(
            observed_signed=value,
            signed_exact=scores.get(value, 0),
            signed_mae=_error(scores, value, seeds),
            direction_exact=sum(k for n, k in scores.items() if n * value > 0 or n == value == 0),
        )
    if "dealt" in observed:
        actual = observed["dealt"]
        if (
            not isinstance(actual, list)
            or len(actual) != len(case["dealt_mean"])
            or any(type(x) is not int or x < 0 for x in actual)
        ):
            raise ValueError("expected damage per deployed unit, in left board order")
        case["observed_dealt"] = actual
        case["dealt_mae"] = round(
            mean(abs(a - b) for a, b in zip(actual, case["dealt_mean"], strict=True)), 2
        )


def probe(
    reference: dict | list,
    seeds: int = 100,
    *,
    attack_counters: bool = False,
    speed_stacks: bool = False,
    model: str = "control",
    equipment: bool = False,
    timings: bool = False,
    sensitivity: bool = False,
    opening_only: bool = False,
    outcomes: bool = False,
    combat_study: str | None = None,
    side: str = "left",
) -> dict:
    """Evaluate a full reference or independent opening boards, with optional labels."""
    if type(seeds) is not int or seeds < 1:
        raise ValueError("seeds must be positive")
    if side not in ("left", "right"):
        raise ValueError("side must be left or right")
    equipment = equipment or opening_only
    if model not in MODELS:
        raise ValueError("unknown combat model")
    engine = select_study(model, combat_study)
    profile = MODELS[model][2]
    if profile in CURRENT_PROFILES and isinstance(reference, list):
        check_sources(reference)
    if (equipment or timings) and model == "control":
        raise ValueError("equipment and event timings require a roles model")
    rounds = {r.label: r for r in MATCH_ROUNDS if r.pvp}
    counters = attack_counters or model != "control"
    stacks = speed_stacks or equipment
    rows = reference if isinstance(reference, list) else _from_reference(reference, profile)
    cases = []
    ids = set()
    for row in rows:
        if (
            not isinstance(row, dict)
            or not isinstance(row.get("round"), str)
            or row["round"] not in rounds
        ):
            raise ValueError("expected a PvP round")
        rnd = rounds[row["round"]]
        left, right = _board(row.get("left")), _board(row.get("right"))
        a, b = _speed_cells(row, "left", left), _speed_cells(row, "right", right)
        trial = Trial(counters, a, b) if stacks else Trial(counters)
        gear = _loadout(row, left, right)
        if opening_only:
            gear = tuple(e for e in gear if e.tick == 0)
        case = {"round": rnd.label, "time": row.get("time")}
        if "id" in row:
            name = row["id"]
            if not isinstance(name, str) or not name or name in ids:
                raise ValueError("expected distinct nonempty case IDs")
            ids.add(name)
            case["id"] = name
        samples = [] if outcomes else None
        observed = row.get("observed", {})
        if not isinstance(observed, dict):
            raise TypeError("expected an observed object")
        initial = [] if "opening" in observed else None
        if initial is not None and model == "control":
            raise ValueError("opening measurements require a roles model")
        case.update(
            _predict(
                rnd.stage,
                left,
                right,
                seeds,
                trial,
                model=model,
                gear=gear if equipment else (),
                perks=recorded_augments(row),
                recorded=recorded_season(row, model),
                timings=timings,
                samples=samples,
                initial=initial,
                engine=engine,
            )
        )
        if sensitivity:
            moves, boards = [], []
            for change, board in neighbors(row):
                moves.append(change)
                boards.append(board)
            checks = []
            if boards:
                checks = probe(
                    boards,
                    seeds,
                    model=model,
                    equipment=equipment,
                    opening_only=opening_only,
                    attack_counters=counters,
                    speed_stacks=stacks,
                    combat_study=combat_study,
                )["cases"]
            case["sensitivity"] = {
                "original": summarize(case, seeds),
                "neighbors": [
                    {**move, **summarize(result, seeds)}
                    for move, result in zip(moves, checks, strict=True)
                ],
            }
        if initial is not None:
            case["opening_check"] = metrics.check_opening(observed["opening"], left, right, initial)
        base = damage_schedule(profile)[rnd.stage]
        case["odds"] = matchup_odds(case["signed_counts"], base, side=side)
        _score(case, observed, seeds, base)
        if samples is not None:
            stats = metrics.assess(
                samples, left, right, observed, base, report_shields=engine is not None
            )
            if "signed" in observed:
                stats.update(metrics.distribution(case["signed_counts"], observed["signed"]))
            case["outcomes"] = stats
        cases.append(case)
    if not cases:
        raise ValueError("no recorded lineups")
    checked = [c for c in cases if c["observed_loss"] is not None]
    signed = [c for c in cases if "observed_signed" in c]
    return {
        "profile": profile,
        **target_fields(profile),
        **({"combat_study": combat_study} if combat_study else {}),
        "attack_counters": counters,
        "speed_stacks": stacks,
        "equipment": equipment,
        "opening_only": opening_only,
        "seeds": seeds,
        "checked": len(checked),
        "all_seeds_exact": sum(c["exact"] == seeds for c in checked),
        "loss_mae": round(mean(c["loss_mae"] for c in checked), 3) if checked else None,
        "signed_checked": len(signed),
        "direction_rate": round(
            sum(c["direction_exact"] for c in signed) / (seeds * len(signed)), 5
        )
        if signed
        else None,
        "signed_exact_rate": round(
            sum(c["signed_exact"] for c in signed) / (seeds * len(signed)), 5
        )
        if signed
        else None,
        "signed_mae": round(mean(c["signed_mae"] for c in signed), 3) if signed else None,
        "cases": cases,
        **({"outcomes": metrics.aggregate(cases, seeds)} if outcomes else {}),
    }
