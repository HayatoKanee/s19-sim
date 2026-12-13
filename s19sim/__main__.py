"""Command line for offline experiments."""

import argparse
import json
from contextlib import nullcontext
from pathlib import Path

from .catalog import audit
from .episodes import play, replay
from .policies import make_policy
from .report import export_view
from .rules import GATED, PROFILE, PROFILES, SEATS


def main() -> None:
    cli = argparse.ArgumentParser(prog="s19sim")
    commands = cli.add_subparsers(dest="command", required=True)
    run = commands.add_parser("run", help="simulate consecutive seeds")
    run.add_argument("--games", type=int, default=1)
    run.add_argument("--seed", type=int, default=19)
    run.add_argument("--profile", choices=tuple(PROFILES), default="economy")
    policies = ["baseline", "random", "hold"]
    run.add_argument("--policy", choices=policies, default="baseline")
    run.add_argument("--opponents", choices=policies, help="override seats 1 to 7")
    run.add_argument("--check", action="store_true", help="check invariants on every step")
    run.add_argument("--trace", type=Path, help="write a new, single-episode JSONL file")
    commands.add_parser("replay", help="verify an episode").add_argument("path", type=Path)
    commands.add_parser("audit", help="check a local static metadata folder").add_argument(
        "path", type=Path
    )
    view = commands.add_parser("view", help="verify and export an interactive offline replay")
    view.add_argument("path", type=Path, help="one complete JSONL episode")
    view.add_argument("--out", type=Path, required=True, help="new HTML file")
    view.add_argument("--data", type=Path, help="local metadata folder with en_US and/or zh_CN")
    view.add_argument("--round", dest="start", help="open on a specific round, e.g. 4-2")
    args = cli.parse_args()
    try:
        if args.command == "view":
            export_view(args.path, args.out, args.data, args.start)
            print(args.out.resolve())
        elif args.command == "audit":
            ids = audit(args.path)
            print(json.dumps({"profile": PROFILE, "units": len(ids), "gated": len(GATED)}))
        elif args.command == "replay":
            with args.path.open(encoding="utf-8") as f:
                print(json.dumps(replay(f)._asdict()))
        else:
            if args.games <= 0 or (args.trace and args.games != 1):
                cli.error("games must be positive and --trace requires one game")
            rivals = args.opponents or args.policy
            names = [args.policy] + [rivals] * (SEATS - 1)
            decisions = capped = 0
            ranks = []
            with args.trace.open("x", encoding="utf-8") if args.trace else nullcontext() as f:
                for seed in range(args.seed, args.seed + args.games):
                    agents = [make_policy(name, seed, seat) for seat, name in enumerate(names)]
                    result = play(
                        seed, agents, check=args.check, trace=f, profile=PROFILES[args.profile]
                    )
                    decisions += result.decisions
                    capped += result.capped
                    ranks.append(result.placements[0])
            print(
                json.dumps(
                    {
                        "profile": PROFILES[args.profile],
                        "seed": args.seed,
                        "games": args.games,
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
