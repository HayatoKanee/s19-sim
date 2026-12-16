"""Offline capture and blind evaluation commands."""

import argparse
import json
import sys
from pathlib import Path

from .freeze import COMPARISONS, freeze, verify
from .inventory import draft, export_windows, inventory, scan
from .measurement import measure
from .review import approve
from .review import draft as draft_review
from .scoring import score
from .sources import fetch, read, register, save, sha


def parser():
    p = argparse.ArgumentParser(
        prog="python -m s19sim.validation",
        description="Use separate directories for the blind protocol, measurement and scoring.",
    )
    sub = p.add_subparsers(dest="command", required=True)

    def command(name, help_text, *fields, workers=False, pin=False):
        cmd = sub.add_parser(name, help=help_text)
        for field in fields:
            cmd.add_argument(field, type=Path)
        if workers:
            cmd.add_argument("--workers", type=int, default=1)
        if pin:
            cmd.add_argument("--seal", required=True, help="SHA256 printed by freeze")
        return cmd

    dl = command("fetch", "Download explicitly tagged 1080p games via yt-dlp", "directory")
    dl.add_argument("ids", nargs="+", help="Distinct YouTube video IDs")
    dl.add_argument("--yt-dlp", default="yt-dlp")
    dl.add_argument("--ffmpeg")
    command("register", "Verify source metadata and hash local files", "config", "out")
    sc = command(
        "scan", "Find candidate openings from the top clock", "registry", "out", workers=True
    )
    sc.add_argument(
        "--seconds", type=int, default=0, help="Scan a prefix only, default full recording"
    )
    sc.add_argument(
        "--compact-clock",
        action="store_true",
        help="Match compact time digits using the setup slope and two 30-second readings",
    )
    select = command(
        "select-lobby", "Keep one clock-confirmed lobby per upload", "registry", "scans", "out"
    )
    select.add_argument("--number", type=int, required=True, help="Observed lobby number, from 1")
    d = command(
        "draft", "Draft starting cells for manual identity review", "registry", "scans", "out"
    )
    d.add_argument("--rounds", nargs="+", default=["2-1"])
    f = command(
        "freeze",
        "Commit unlabelled forecast samples",
        "registry",
        "scans",
        "plan",
        "out",
        workers=True,
    )
    f.add_argument("--seeds", type=int, default=1000)
    f.add_argument("--trace-seeds", type=int, default=100)
    f.add_argument(
        "--comparison",
        choices=tuple(COMPARISONS),
        default="timing",
        help="pair two timing studies or the client and season profiles",
    )
    command("verify", "Verify protocol and every forecast", "frozen", pin=True)
    m = command(
        "measure", "Measure meters after sealing", "frozen", "scans", "out", workers=True, pin=True
    )
    m.add_argument(
        "--include-extra", action="store_true", help="Archive raw bars from unscored rounds too"
    )
    native = command(
        "frame-events",
        "Audit rapid HUD changes at the original video frame rate",
        "frozen",
        "out",
        pin=True,
    )
    native.add_argument("--seconds", type=int, default=10, help="Opening window in seconds (1–45)")
    command("review", "Create a separate result review sheet", "measured", "out")
    command(
        "settlements", "Check recorded player HP losses against counted survivors", "cases", "out"
    )
    command(
        "score",
        "Score sealed data with a completed review sheet",
        "frozen",
        "measured",
        "review",
        "out",
        pin=True,
    )
    command(
        "inventory",
        "Explore raw tracks outside a blind run",
        "registry",
        "scans",
        "out",
        workers=True,
    )
    command(
        "icons",
        "Count visible pre-combat icon slots",
        "registry",
        "scans",
        "inventory",
        "out",
        workers=True,
    )
    command(
        "events",
        "Extract visible changes in the first ten seconds",
        "registry",
        "scans",
        "inventory",
        "out",
    )
    command(
        "timing-check",
        "Compare meter offsets on held-out recordings",
        "frozen",
        "measured",
        "approved",
        "out",
        pin=True,
    )
    command(
        "group-icons",
        "Group repeated symbols by appearance for review",
        "registry",
        "inventory",
        "icons",
        "out",
        workers=True,
    )
    command(
        "item-bank", "Build item signatures for offline matching", "catalog", "out", workers=True
    )
    command(
        "gallery",
        "Build numeric references using labelled development openings",
        "registry",
        "plan",
        "model",
        "out",
    )
    identity = command(
        "identify",
        "Recognize the first visible opening of a declared round in each recording",
        "registry",
        "scans",
        "model",
        "gallery",
        "items",
        "out",
    )
    identity.add_argument("--round", default="2-1")
    identity.add_argument(
        "--setup-clock",
        action="store_true",
        help="Use a unique corroborated 30-second reset when a strict match is unavailable",
    )
    identity.add_argument("--clock-review", type=Path)
    identity.add_argument(
        "--front-prior",
        action="store_true",
        help="Explore a soft front-row penalty for long range units",
    )
    identity.add_argument(
        "--check-occlusion",
        action="store_true",
        help="Flag persistent partial meters and recover stable late bars",
    )
    command(
        "panel-check",
        "Cross-check friendly portraits after sealing predictions",
        "protocol",
        "catalog",
        "out",
        workers=True,
    )
    assess = command(
        "opening-check",
        "Score a sealed recognition run and export reviewed visible inputs",
        "predictions",
        "review",
        "scans",
        "catalog",
        "out",
    )
    assess.add_argument("--seal", required=True, help="SHA256 of the original predictions file")
    assess.add_argument("--review-seal", required=True, help="SHA256 of the completed review file")
    export = command(
        "export", "Create a timestamped CSV for review", "registry", "scans", "inventory", "out"
    )
    export.add_argument("--bars", type=Path, help="Also write per-bar readings to a gzip CSV")
    return p


def main(argv=None):
    p = parser()
    args = p.parse_args(argv)
    op = args.command
    try:
        if op == "fetch":
            result = fetch(args.ids, args.directory, args.yt_dlp, args.ffmpeg)
            print(json.dumps(result, indent=2))
            return int(any("error" in row for row in result))
        if op == "register":
            save(args.out, register(read(args.config), args.config.resolve().parent))
        elif op == "scan":
            save(
                args.out,
                scan(
                    read(args.registry),
                    args.seconds,
                    args.workers,
                    compact_clock=args.compact_clock,
                ),
            )
        elif op == "select-lobby":
            from .lobbies import select_lobby

            save(args.out, select_lobby(read(args.registry), read(args.scans), args.number))
        elif op == "draft":
            save(args.out, draft(read(args.registry), read(args.scans), args.rounds))
        elif op == "freeze":
            print(
                freeze(
                    read(args.registry),
                    read(args.scans),
                    read(args.plan),
                    args.out,
                    args.seeds,
                    args.trace_seeds,
                    args.workers,
                    comparison=args.comparison,
                )
            )
            return 0
        elif op == "verify":
            spec = verify(args.frozen, args.seal)
            print(f"Verified {len(spec['openings'])} openings, {spec['seeds']} seeds per study.")
            return 0
        elif op == "measure":
            print(
                measure(
                    args.frozen,
                    args.seal,
                    read(args.scans),
                    args.out,
                    args.workers,
                    args.include_extra,
                )
            )
            return 0
        elif op == "frame-events":
            from .native_events import measure_native

            save(args.out, measure_native(args.frozen, args.seal, args.seconds))
        elif op == "inventory":
            print(inventory(read(args.registry), read(args.scans), args.out, args.workers))
            return 0
        elif op == "item-bank":
            from .symbols import item_bank

            print(json.dumps(item_bank(args.catalog, args.out, args.workers), indent=2))
            return 0
        elif op == "gallery":
            from .recognition import build_gallery

            build_gallery(read(args.registry), read(args.plan)["openings"], args.model, args.out)
        elif op == "identify":
            from .recognition import identify

            verified = read(args.clock_review) if args.clock_review else {}
            save(
                args.out,
                identify(
                    read(args.registry),
                    read(args.scans),
                    verified,
                    args.model,
                    args.gallery,
                    args.items,
                    args.round,
                    front_prior=args.front_prior,
                    check_occlusion=args.check_occlusion,
                    setup_clock=args.setup_clock,
                ),
            )
        elif op == "panel-check":
            from .portraits import panel_check

            save(args.out, panel_check(args.protocol, args.catalog, args.workers))
        elif op == "opening-check":
            from .opening_check import check

            totals = check(
                args.predictions,
                args.review,
                args.scans,
                args.catalog,
                args.out,
                args.seal,
                args.review_seal,
            )
            print(json.dumps(totals, indent=2))
            return 0
        elif op == "group-icons":
            from .icon_groups import group_icons

            save(
                args.out,
                group_icons(read(args.registry), args.inventory, read(args.icons), args.workers),
            )
        elif op == "timing-check":
            from .timing_check import timing_check

            save(args.out, timing_check(args.frozen, args.seal, args.measured, args.approved))
        elif op == "events":
            from .observations import extract_events

            save(args.out, extract_events(read(args.registry), read(args.scans), args.inventory))
        elif op == "icons":
            from .icons import count_icons

            save(
                args.out,
                count_icons(read(args.registry), read(args.scans), args.inventory, args.workers),
            )
        elif op == "export":
            export_windows(
                read(args.registry), read(args.scans), args.inventory, args.out, args.bars
            )
        elif op == "review":
            save(args.out, draft_review(args.measured))
        elif op == "settlements":
            from .settlements import audit_settlements

            result = audit_settlements(read(args.cases))
            save(args.out, result)
            print(json.dumps(result["by_stage"], indent=2))
            return 0
        elif op == "score":
            labels = approve(args.measured, read(args.review))
            approved = args.out.with_name(args.out.name + ".approved.json")
            if approved.exists():
                if read(approved) != labels:
                    raise ValueError("Use a fresh output path for a revised review")
            else:
                save(approved, labels)
            result = score(args.frozen, args.seal, args.measured, approved, args.out)
            print(json.dumps(result["scores"], indent=2))
            return 0
        print(sha(args.out))
        return 0
    except (ValueError, TypeError, KeyError, OSError, ImportError) as exc:
        p.error(str(exc))


if __name__ == "__main__":
    sys.exit(main())
