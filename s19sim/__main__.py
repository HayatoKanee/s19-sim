"""Command line for offline experiments."""

import argparse
import json
from collections import Counter
from contextlib import nullcontext
from pathlib import Path

from .baseline import CLIENT, DEFAULT_MODEL, PATCH, audit_client, check_sources, target_fields
from .calibration import STUDIES, calibrate
from .catalog import VERSION, audit
from .episodes import play, replay
from .forecast import export_forecast, forecast
from .mechanics import STUDIES as COMBAT_STUDIES
from .policies import make_policy
from .probe import MODELS, probe
from .reference import compare, read_reference
from .report import build_report, export_view
from .rulecheck import ENGINES, audit_rules
from .rules import GATED, PROFILES, SEATS, gated_for


def main() -> None:
    cli = argparse.ArgumentParser(
        prog="s19sim",
        description=f"Offline simulations default to the {PATCH} client profile.",
    )
    commands = cli.add_subparsers(dest="command", required=True)
    client = commands.add_parser("audit-client", help="verify the installed TFT build")
    client.add_argument(
        "root", type=Path, help="installation folder containing TFT/Engine/Build/Build.version"
    )
    rules = commands.add_parser(
        "audit-rules", help="check historical rules and numerical assumptions"
    )
    rules.add_argument("--model", choices=tuple(ENGINES), default=DEFAULT_MODEL)
    rules.add_argument("--check", action="store_true", help="exit unsuccessfully on a mismatch")
    run = commands.add_parser("run", help="simulate consecutive seeds")
    run.add_argument("--games", type=int, default=1)
    run.add_argument(
        "--unlock-stats",
        action="store_true",
        help="count distinct seats unlocking each gated key across completed games",
    )
    run.add_argument("--seed", type=int, default=19)
    run.add_argument(
        "--profile", choices=tuple(PROFILES), default=DEFAULT_MODEL, help="defaults to %(default)s"
    )
    policies = ["baseline", "random", "hold"]
    run.add_argument("--policy", choices=policies, default="baseline")
    run.add_argument("--opponents", choices=policies, help="override seats 1 to 7")
    run.add_argument("--check", action="store_true", help="check invariants on every step")
    run.add_argument("--trace", type=Path, help="write a new, single-episode JSONL file")
    run.add_argument("--compact", action="store_true", help="omit combat frames from the trace")
    commands.add_parser("replay", help="verify an episode").add_argument("path", type=Path)
    commands.add_parser("audit", help="check a local static metadata folder").add_argument(
        "path", type=Path
    )
    view = commands.add_parser("view", help="verify and export an interactive offline replay")
    view.add_argument("path", type=Path, help="one complete JSONL episode")
    view.add_argument("--out", type=Path, required=True, help="new HTML file")
    view.add_argument("--data", type=Path, help="local metadata folder with en_US and/or zh_CN")
    view.add_argument(
        "--portraits", type=Path, help="embed a local PNG, JPEG or WebP portrait directory"
    )
    view.add_argument("--round", dest="start", help="open on a specific round, e.g. 4-2")
    view.add_argument("--reference", type=Path, help="optional measured reference JSON")
    view.add_argument(
        "--odds-seeds",
        type=int,
        default=0,
        help="resample every current-client PvP matchup this many times",
    )
    diff = commands.add_parser("compare", help="compare a verified trace with a recorded match")
    diff.add_argument("path", type=Path)
    diff.add_argument("reference", type=Path)
    diff.add_argument("--seat", type=int, default=0)
    diff.add_argument("--details", action="store_true")
    extract = commands.add_parser("measure", help="track visible bars in local 10 Hz clips")
    extract.add_argument("manifest", type=Path, help=f"recording manifest tagged {PATCH}")
    extract.add_argument("--out", type=Path, required=True)
    meters = commands.add_parser(
        "calibrate", help="compare opening forecasts to timestamped, visible meter readings"
    )
    meters.add_argument("reference", type=Path, help=f"tag each client board with patch {PATCH}")
    meters.add_argument("--seeds", type=int, default=100)
    meters.add_argument(
        "--model", choices=[m for m in MODELS if m != "control"], default=DEFAULT_MODEL
    )
    meters.add_argument("--details", action="store_true", help="include every compared reading")
    meters.add_argument(
        "--casts", action="store_true", help="check first resets and reviewed hits across seeds"
    )
    meters.add_argument(
        "--timing-study",
        choices=tuple(STUDIES),
        help="run the selected model's timing experiment with cast scoring",
    )
    match = commands.add_parser(
        "probe", help="repeat observed opening lineups without shop decisions"
    )
    match.add_argument("reference", type=Path, help=f"client recordings require patch {PATCH}")
    match.add_argument("--seeds", type=int, default=100)
    match.add_argument("--model", choices=tuple(MODELS), default=DEFAULT_MODEL)
    odds = commands.add_parser(
        "odds", help="estimate win, loss, draw and expected HP from openings"
    )
    odds.add_argument("reference", type=Path, help="JSON lineup array or an openings document")
    odds.add_argument("--model", choices=(DEFAULT_MODEL, "season"), default=DEFAULT_MODEL)
    odds.add_argument("--seeds", type=int, default=1000)
    odds.add_argument("--out", type=Path, help="export a new standalone HTML odds report")
    for command in (match, odds):
        command.add_argument(
            "--side",
            choices=("left", "right"),
            default="left",
            help="your side for odds only (default: %(default)s)",
        )
    for command in (match, meters):
        command.add_argument(
            "--combat-study",
            choices=tuple(COMBAT_STUDIES),
            help="opt in to a client opening experiment, separate from frozen replays",
        )
    match.add_argument(
        "--outcomes",
        action="store_true",
        help="score survivor identities, final health, duration and probabilities",
    )
    match.add_argument(
        "--opening-only", action="store_true", help="use only deployment-time gear with roles"
    )
    match.add_argument(
        "--sensitivity", action="store_true", help="test all legal one-hex placement changes"
    )
    match.add_argument(
        "--timings", action="store_true", help="include cast and elimination clocks with roles"
    )
    match.add_argument("--lineups", action="store_true", help="read an array of standalone boards")
    match.add_argument(
        "--equipment", action="store_true", help="model labeled gear and speed stacks with roles"
    )
    match.add_argument(
        "--attack-counters", action="store_true", help="test attack-driven charges on unit 1"
    )
    match.add_argument(
        "--speed-stacks", action="store_true", help="apply timed speed stacks on labeled units"
    )
    args = cli.parse_args()
    try:
        if args.command == "audit-client":
            print(json.dumps({**audit_client(args.root), "catalog": VERSION}))
        elif args.command == "audit-rules":
            result = audit_rules(args.model)
            print(json.dumps(result, indent=2))
            if args.check and result["passed"] != result["total"]:
                raise SystemExit(1)
        elif args.command == "view":
            export_view(
                args.path,
                args.out,
                args.data,
                args.start,
                args.reference,
                odds_seeds=args.odds_seeds,
                portrait_dir=args.portraits,
            )
            print(args.out.resolve())
        elif args.command == "measure":
            if args.out.exists():
                raise ValueError("choose a new output file")
            doc = json.loads(args.manifest.read_text(encoding="utf-8-sig"))
            check_sources(doc)
            try:
                from .vision import extract as read_meters
            except ImportError as error:
                raise ValueError("install the optional vision dependencies for measure") from error
            rows = read_meters(doc, args.manifest.parent)
            for row in rows:
                row["patch"] = PATCH
            with args.out.open("x", encoding="utf-8") as output:
                json.dump(rows, output, separators=(",", ":"))
            print(args.out.resolve())
        elif args.command == "calibrate":
            rows = json.loads(args.reference.read_text(encoding="utf-8-sig"))
            print(
                json.dumps(
                    calibrate(
                        rows,
                        args.seeds,
                        model=args.model,
                        details=args.details,
                        casts=args.casts,
                        timing_study=args.timing_study,
                        combat_study=args.combat_study,
                    )
                )
            )
        elif args.command == "odds":
            source = json.loads(args.reference.read_text(encoding="utf-8-sig"))
            result = forecast(source, args.seeds, side=args.side, model=args.model)
            if args.out:
                export_forecast(result, args.out)
                print(args.out.resolve())
            else:
                print(json.dumps(result, indent=2))
        elif args.command == "probe":
            if args.lineups:
                observed = json.loads(args.reference.read_text(encoding="utf-8-sig"))
                if not isinstance(observed, list):
                    raise ValueError("standalone lineups require an array")
            else:
                observed = read_reference(args.reference)
            result = probe(
                observed,
                args.seeds,
                model=args.model,
                equipment=args.equipment,
                side=args.side,
                combat_study=args.combat_study,
                opening_only=args.opening_only,
                outcomes=args.outcomes,
                timings=args.timings,
                sensitivity=args.sensitivity,
                attack_counters=args.attack_counters,
                speed_stacks=args.speed_stacks,
            )
            print(json.dumps(result))
        elif args.command == "compare":
            result = compare(build_report(args.path), read_reference(args.reference), args.seat)
            if not args.details:
                del result["points"]
                if "settlement" in result:
                    del result["settlement"]["rounds"]
            print(json.dumps(result))
        elif args.command == "audit":
            ids = audit(args.path)
            print(json.dumps({"profile": CLIENT, "units": len(ids), "gated": len(GATED)}))
        elif args.command == "replay":
            with args.path.open(encoding="utf-8") as f:
                result = replay(f)
                f.seek(0)
                profile = json.loads(f.readline())["profile"]
                print(json.dumps({**target_fields(profile), **result._asdict()}))
        else:
            if args.games <= 0 or (args.trace and args.games != 1):
                cli.error("games must be positive and --trace requires one game")
            rivals = args.opponents or args.policy
            names = [args.policy] + [rivals] * (SEATS - 1)
            decisions = capped = 0
            ranks = []
            unlocked = Counter() if args.unlock_stats else None
            with args.trace.open("x", encoding="utf-8") if args.trace else nullcontext() as f:
                for seed in range(args.seed, args.seed + args.games):
                    agents = [make_policy(name, seed, seat) for seat, name in enumerate(names)]
                    result = play(
                        seed,
                        agents,
                        check=args.check,
                        trace=f,
                        profile=PROFILES[args.profile],
                        compact=args.compact,
                        unlock_counts=unlocked,
                    )
                    decisions += result.decisions
                    capped += result.capped
                    ranks.append(result.placements[0])
            details = {}
            if unlocked is not None:
                keys = sorted(gated_for(PROFILES[args.profile]))
                details["unlocks"] = {
                    "seats": args.games * SEATS,
                    "seen": len(unlocked),
                    "gated": len(keys),
                    "seats_per_key": {k: unlocked[k] for k in keys},
                    "unseen": [k for k in keys if k not in unlocked],
                }
            print(
                json.dumps(
                    {
                        "profile": PROFILES[args.profile],
                        **target_fields(PROFILES[args.profile]),
                        "seed": args.seed,
                        "games": args.games,
                        **details,
                        "policy": args.policy,
                        "opponents": rivals,
                        "decisions": decisions,
                        "capped": capped,
                        "seat0_mean": sum(ranks) / len(ranks),
                        "seat0_top4": sum(r <= 4 for r in ranks) / len(ranks),
                        "placements": result.placements if len(ranks) == 1 else None,
                    }
                )
            )
    except (ValueError, OSError, KeyError, TypeError, AttributeError) as error:
        cli.error(str(error))


if __name__ == "__main__":
    main()
