"""Scan extended recordings without reading any forecast or settlement."""

import csv
import gzip
import json
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from .lobbies import missing_clock
from .sources import digest, eligible, read, require, sha, utc, verify_files


def _locate(job):
    import cv2 as cv

    from .capture import locate, suggest

    cv.setNumThreads(1)
    src, templates, reader, seconds, digits, compact = job
    path = Path(src["path"])
    scan = locate(path, templates, seconds or src["seconds"] + 1, compact=compact)
    if digits:
        from .clockcheck import qualify

        qualify(src, scan["candidates"], templates, digits, compact=compact)
    suggest(path, reader, [c for c in scan["candidates"] if eligible(c)])
    return src["game"], scan


def _batch(fn, jobs, workers):
    if workers == 1:
        return list(map(fn, jobs))
    with ProcessPoolExecutor(max_workers=workers) as pool:
        return list(pool.map(fn, jobs))


def scan(registry, seconds=0, workers=1, *, compact_clock=False):
    from .capture import reference

    require(workers > 0 and seconds >= 0, "Invalid scan limits")
    ref = registry["reference"]
    if compact_clock:
        require("30" in ref.get("clock_frames", {}), "Compact clock needs a 30-second reference")
    verify_files(registry)
    templates, reader = reference(Path(ref["path"]), ref)
    # A donor may end at 6-3. Both digits can still be read from earlier rounds.
    for label in ("6-5", "6-6"):
        alt = "5" + label[1:]
        if label not in templates and "6-1" in templates and alt in templates:
            patch = templates["6-1"].copy()
            patch[:, 21:] = templates[alt][:, 21:]
            templates[label] = patch
    digits = None
    if ref.get("clock_frames"):
        from .clockcheck import clocks

        digits = clocks(Path(ref["path"]), ref["clock_frames"], compact=compact_clock)
    jobs = [
        (src, templates, reader, seconds, digits, compact_clock) for src in registry["recordings"]
    ]
    result = {"registry_sha256": digest(registry), "games": dict(_batch(_locate, jobs, workers))}
    if compact_clock:
        result["clock_profile"] = "compact"
    return result


def inventory(registry, scans, dest, workers=1):
    from .measurement import _atomic_write, _job
    from .sources import encoded

    require(
        workers >= 1 and digest(registry) == scans["registry_sha256"], "Invalid scan or workers"
    )
    verify_files(registry)
    root = Path(__file__).resolve().parents[1]
    readers = ["validation/measurement.py", "validation/capture.py", "tracking.py", "vision.py"]
    key = {
        "registry_sha256": digest(registry),
        "scans_sha256": digest(scans),
        "reader": {p: sha(root / p) for p in readers},
    }
    marker = dest / "run.json"
    if dest.exists():
        require(
            marker.is_file() and read(marker) == key, "Use a fresh directory for different inputs"
        )
    else:
        dest.mkdir(parents=True)
        _atomic_write(marker, encoded(key))
    finished = dest / "index.json"
    if finished.exists():
        index = read(finished)
        require(all(index[k] == v for k, v in key.items()), "Inventory fingerprint changed")
        _validate_windows(registry, scans, dest, index)
        return sha(finished)
    jobs = []
    for src in registry["recordings"]:
        rows = [c for c in scans["games"][src["game"]]["candidates"] if eligible(c)]
        jobs.append((src, registry["reference"], rows, {}, dest))
    results = _batch(_job, jobs, workers)
    windows = [w for group, _ in results for w in group]
    index = {
        "created": utc(),
        **key,
        "status": "unreviewed",
        "windows": windows,
    }
    _validate_windows(registry, scans, dest, index)
    _atomic_write(finished, encoded(index))
    return sha(finished)


def draft(registry, scans, rounds):
    """Require human review of cell collisions, identities, items and unsupported effects."""
    require(scans["registry_sha256"] == digest(registry), "Unrelated opening scan")
    result = {"rounds": rounds, "openings": [], "excluded": []}
    for src in registry["recordings"]:
        game = src["game"]
        for label in rounds:
            choices = [
                r for r in scans["games"][game]["candidates"] if eligible(r) and r["round"] == label
            ]
            if len(choices) != 1:
                result["excluded"].append(
                    {
                        "game": game,
                        "round": label,
                        "reason": missing_clock(scans["games"][game], label)
                        if not choices
                        else "Ambiguous clock resets",
                    }
                )
                continue
            c = choices[0]
            record = {
                "game": game,
                "round": label,
                "frame": c["frame"],
                "left": [],
                "right": [],
                "gear": [],
                "limitations": [],
            }
            for a in c["opening"]:
                cell = a["cells"][0] if len(a["cells"]) == 1 else None
                record[a["side"]].append([None, a["stars"], cell])
            result["openings"].append(record)
    return result


def _validate_windows(registry, scans, dest, index):
    expected = {}
    for src in registry["recordings"]:
        for c in scans["games"][src["game"]]["candidates"]:
            if eligible(c):
                k = src["game"], c["frame"]
                require(k not in expected, "Repeated source frame")
                expected[k] = c["round"]
    for w in index["windows"]:
        k = w["game"], w["frame"]
        require(
            k in expected
            and w["file"] == f"{k[0]}-{k[1]}.json.gz"
            and w["round"] == expected[k]
            and sha(dest / w["file"]) == w["sha256"],
            "Inventory file changed",
        )
        expected.pop(k)
    require(not expected, "Inventory incomplete")


def _export_bars(folder, windows, path):
    from ..tracking import Bar

    with gzip.open(path, "xt", encoding="utf-8", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(
            ["video_id", "round", "start_frame", "sample_frame", "elapsed_ms", *Bar._fields]
        )
        for w in windows:
            with gzip.open(folder / w["file"], "rt", encoding="utf-8") as raw:
                data = json.load(raw)
            frames = data["frames"][data["zero_index"] :]
            require(
                data["columns"] == list(Bar._fields)
                and data["frame"] == w["frame"]
                and len(frames) == w["samples"]
                and sum(map(len, frames)) == w["bar_readings"],
                "Inconsistent bar stream",
            )
            for i, row in enumerate(frames):
                frame = w["frame"] + round(i * (data["fps"] / data["hz"]))
                ms = round(1000 * i / data["hz"])
                for bar in row:
                    writer.writerow([w["game"], w["round"], w["frame"], frame, ms, *bar])


def export_windows(registry, scans, folder, out, bars=None):
    """A review queue. Never promote tentative endpoints to labels."""
    index = read(folder / "index.json")
    require(
        index["registry_sha256"] == scans["registry_sha256"] == digest(registry)
        and index["scans_sha256"] == digest(scans),
        "Inputs do not match the inventory",
    )
    _validate_windows(registry, scans, folder, index)
    if bars is not None:
        require(bars != out and not out.exists(), "Use separate fresh export paths")
        _export_bars(folder, index["windows"], bars)
    sources = {s["game"]: s for s in registry["recordings"]}
    starts = {(game, c["frame"]): c for game, v in scans["games"].items() for c in v["candidates"]}
    with out.open("x", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(
            [
                "video_id",
                "channel",
                "round",
                "frame",
                "start_seconds",
                "start_url",
                "left_anchors",
                "right_anchors",
                "unresolved_cells",
                "samples",
                "bar_readings",
                "end_hint_ms",
                "side_hint",
                "end_url",
                "stable_end_bars",
                "status",
                "archive",
                "sha256",
            ]
        )
        for w in index["windows"]:
            game, frame = w["game"], w["frame"]
            src = sources[game]
            anchors = starts[game, frame]["opening"]
            start = frame / src["fps"]
            hint = w["review"]
            end = start + hint["ms"] / 1000 if hint else None

            def link(seconds, url=src["url"]):
                return f"{url}&t={max(0, int(seconds) - 1)}s"

            channel = src["channel"]
            if channel.lstrip().startswith(("@", "+", "-", "=")):
                channel = "'" + channel
            writer.writerow(
                [
                    game,
                    channel,
                    w["round"],
                    frame,
                    round(start, 3),
                    link(start),
                    sum(a["side"] == "left" for a in anchors),
                    sum(a["side"] == "right" for a in anchors),
                    sum(len(a["cells"]) != 1 for a in anchors),
                    w["samples"],
                    w["bar_readings"],
                    hint["ms"] if hint else "",
                    hint["side"] if hint else "",
                    link(end) if hint else "",
                    len(w["endpoints"]),
                    "unreviewed",
                    w["file"],
                    w["sha256"],
                ]
            )
