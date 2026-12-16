"""Predict a visible deployment from the pre-combat part of a single recording."""

from collections import Counter
from pathlib import Path

from ..tracking import anchors
from .icons import consensus, visible_count
from .identity import DIM, Gallery, camera_views, encode
from .lobbies import missing_clock
from .observations import positions
from .sources import digest, eligible, require, sha, utc, verify_files
from .symbols import ItemReader

SETUP_CLOCK = "automatic, corroborated by setup countdown"


def corroborated(c):
    return (
        c.get("prior_guess") == c["round"]
        and c.get("prior_match", 0) >= 0.89
        and c.get("clock") == "30"
        and c.get("reset_match", 0) >= 0.70
        and c.get("setup_steps", 0) >= 3
    )


def first_clock(scans, game, stage, confirmed, *, setup_clock=False):
    choices = [c for c in scans["games"][game]["candidates"] if c["round"] == stage]
    if game in confirmed:
        note = confirmed[game]
        require(
            set(note) == {"frame", "reason"}
            and isinstance(note["reason"], str)
            and note["reason"].strip(),
            "Document HUD-only correction",
        )
        manual = [c for c in choices if c["frame"] == note["frame"]]
        require(len(manual) == 1, "Clock override not found in scan")
        return manual[0]["frame"], note["reason"]
    match = [c["frame"] for c in choices if eligible(c)]
    if match:
        return min(match), "automatic"
    if setup_clock:
        backups = [c["frame"] for c in choices if corroborated(c)]
        if len(backups) == 1:
            return backups[0], SETUP_CLOCK
    if "selection" in scans:
        return None, missing_clock(scans["games"][game], stage)
    return None, "Missing clock"


def observe(path, zero, reader, items=None, *, check_occlusion=False):
    """No video frame after the clock reset is available to the recognizer."""
    from .capture import HZ, PRE, _suggest, sample, video

    with video(path) as (cap, rate, size):
        lo = zero - round(PRE * rate / HZ)
        require(0 <= lo < zero < size, "Incomplete opening pre-roll")
        rows = list(sample(cap, lo, zero + 1, rate / HZ, offset=PRE))
    require(len(rows) == PRE + 1 and rows[-1][0] == zero, "Unexpected opening sampling")
    images = [im for _, im in rows]
    bars = [reader.scan(im) for im in images]
    starts = anchors(bars, PRE)
    checks = []
    original = len(starts)
    if check_occlusion:
        from .occlusion import late_anchors, partial_bars

        starts.extend(late_anchors(bars, starts))
        checks.extend(partial_bars(images, starts))
    metas = [dict(**_suggest(a), mana=a.mana) for a in starts]
    for a in metas[original:]:
        a["late_anchor"] = True
    locations = positions(metas, bars, PRE)
    info = []
    crops = []
    for a, locs in zip(metas, locations, strict=True):
        views = camera_views(images, a, PRE)
        require(len(views) == 2, "Invalid encoded opening area")
        crops.extend(views)
        icons = []
        if items is not None:
            counts = [
                visible_count(im, *xy) if xy else None
                for im, xy in zip(images[-5:], locs, strict=True)
            ]
            count = consensus(counts)
            for slot in range(count or 0):
                values = [
                    items.scores(im, *xy, slot)
                    for im, xy, n in zip(images[-5:], locs, counts, strict=True)
                    if n == count
                ]
                icons.append(items.identify(values))
            a.update(icon_counts=counts, slots=count, items=icons)
        info.append(a)
    for side, sign in (("left", 1), ("right", -1)):
        declared = sum(a["side"] == side for a in info)
        peaks = sorted(
            (
                sum(
                    b.stars * sign > 0
                    and b.quality >= 55
                    and b.scale == 18
                    and 410 <= b.x <= 1432
                    and (b.y >= 240 if sign == 1 else b.y <= 395)
                    for b in row
                )
                for row in bars[-6:]
            ),
            reverse=True,
        )
        if not declared or declared != peaks[1]:
            checks.append({"side": side, "anchored": declared, "repeated": peaks[1]})
    return starts, info, crops, checks


def identify(
    registry,
    scans,
    confirmed,
    model,
    gallery,
    items,
    stage="2-1",
    *,
    front_prior=False,
    check_occlusion=False,
    setup_clock=False,
):
    import cv2 as cv

    from .capture import reference

    require(scans["registry_sha256"] == digest(registry), "Unrelated scan")
    require(
        set(confirmed) <= {s["game"] for s in registry["recordings"]}, "Unexpected clock overrides"
    )
    cv.setNumThreads(1)
    bank = Gallery(gallery)
    bank.check_split(registry)
    symbols = ItemReader(items)
    verify_files(registry)
    ref = registry["reference"]
    _, reader = reference(Path(ref["path"]), ref)
    boards = []
    images = []
    for src in registry["recordings"]:
        game = src["game"]
        frame, reason = first_clock(scans, game, stage, confirmed, setup_clock=setup_clock)
        board = {
            "game": game,
            "round": stage,
            "frame": frame,
            "clock": reason,
            "units": [],
            "count_flags": [],
        }
        boards.append(board)
        if frame is None:
            continue
        _, units, crops, checks = observe(
            Path(src["path"]), frame, reader, symbols, check_occlusion=check_occlusion
        )
        board.update(units=units, count_flags=checks)
        images.extend(crops)
    features = iter(encode(model, images).reshape(-1, 2, DIM))
    for board in boards:
        for a in board["units"]:
            a.update(bank.identify(a, next(features), front_prior=front_prior))
        freq = Counter((a["side"], a["cell"]) for a in board["units"])
        for a in board["units"]:
            if freq[a["side"], a["cell"]] > 1:
                a["cell"] = None
        if check_occlusion:
            from .occlusion import distinct_flags

            board["count_flags"] = distinct_flags(board["count_flags"], board["units"])
    return {
        "created": utc(),
        "status": "unreviewed",
        "front_prior": front_prior,
        "check_occlusion": check_occlusion,
        "setup_clock": setup_clock,
        "patch": registry["patch"],
        "registry": registry,
        "scans_sha256": digest(scans),
        "clock_sha256": digest(confirmed),
        "artifacts": {
            key: sha(path)
            for key, path in {"model": model, "gallery": gallery, "items": items}.items()
        },
        "modules": {p.name: sha(p) for p in sorted(Path(__file__).parent.glob("*.py"))},
        "missing_reference_items": symbols.missing,
        "boards": boards,
    }


def build_gallery(registry, openings, model, out):
    """Extract unambiguous labelled examples from *development* video sources only."""
    import cv2 as cv

    from ..baseline import PATCH
    from .capture import PRE, reference
    from .identity import save_gallery, training_examples

    require(
        registry["patch"] == PATCH and openings and not Path(out).exists(),
        "Expected current development examples and a fresh gallery path",
    )
    cv.setNumThreads(1)
    verify_files(registry)
    ref = registry["reference"]
    sources = {s["game"]: s for s in registry["recordings"]}
    require(
        len(sources) == len(registry["recordings"]) and ref["id"] not in sources,
        "Repeated source in development registry",
    )
    sources[ref["id"]] = ref
    _, reader = reference(Path(ref["path"]), ref)
    seen = set()
    examples = []
    for board in openings:
        game = board["game"]
        zero = board["frame"]
        require(
            game in sources and type(zero) is int and (game, zero) not in seen,
            "Duplicate or unknown development opening",
        )
        seen.add((game, zero))
        starts, _, crops, _ = observe(Path(sources[game]["path"]), zero, reader)
        meta = [[s.x, s.y, s.stars, s.mana, 18, s.quality, s.support, 0, s.last] for s in starts]
        vectors = encode(model, crops).reshape(-1, 2, DIM)
        examples.extend(training_examples(game, board, meta, vectors, PRE))
    save_gallery(Path(out), examples, {k: s["sha256"] for k, s in sources.items()})
