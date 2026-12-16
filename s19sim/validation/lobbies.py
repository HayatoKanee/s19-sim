"""Select a single observed lobby per upload using the HUD clock alone."""

from collections import Counter
from itertools import pairwise

from ..calibration import ROUNDS
from .sources import digest, require

_ORDER = {label: i for i, label in enumerate(ROUNDS)}


def _select(scan, number):
    # Never substitute planning resets, unconfirmed frames or a later, clearer game.
    rows = [c for c in scan["candidates"] if c.get("combat_clock") is True]
    frames = [c["frame"] for c in rows]
    require(
        all(type(f) is int and 0 < f < scan["frames"] for f in frames)
        and all(a < b for a, b in pairwise(frames))
        and all(c["round"] in ROUNDS for c in rows),
        "Expected chronological, clock-qualified PvP frames",
    )
    starts = []
    current = []
    early = set()
    repeated = []

    def result(reason, keep=()):
        return {
            **scan,
            "candidates": list(keep),
            "lobby": {
                "observed_starts": starts,
                "excluded": reason,
                "ambiguous_rounds": repeated,
            },
        }

    previous = None
    for row in rows:
        label = row["round"]
        if previous is None or (ROUNDS[previous] >= 4 and ROUNDS[label] == 2):
            if len(starts) == number:
                break
            starts.append(row["frame"])
            current = []
            early = set()
        elif _ORDER[label] < _ORDER[previous]:
            return result("Ambiguous lobby boundary or out-of-order clock")
        if ROUNDS[label] == 2:
            early.add(label)
        elif len(early) < 2:
            return result("Fewer than two distinct stage 2 clocks")
        current.append(row)
        previous = label
    if len(starts) < number:
        return result("Requested lobby not observed")
    if len(early) < 2:
        return result("Fewer than two distinct stage 2 clocks")
    counts = Counter(c["round"] for c in current)
    repeated.extend(label for label, n in counts.items() if n > 1)
    return result(None, (c for c in current if counts[c["round"]] == 1))


def select_lobby(registry, scans, number):
    """A deterministic scan projection. Keep the registry, source IDs and frame axis."""
    require(type(number) is int and number > 0, "Lobby numbers start at 1")
    require("selection" not in scans, "Select from the original full scan")
    require(scans["registry_sha256"] == digest(registry), "Unrelated lobby scan")
    sources = {s["game"]: s for s in registry["recordings"]}
    require(
        len(sources) == len(registry["recordings"]) and sources.keys() == scans["games"].keys(),
        "Unmatched or repeated recording",
    )
    selected = {}
    for game, src in sources.items():
        scan = scans["games"][game]
        require(
            scan["scanned_until"] == scan["frames"] == src["frames"] and scan["fps"] == src["fps"],
            "Select from a full scan on the original timebase",
        )
        selected[game] = _select(scan, number)
    return {
        "registry_sha256": scans["registry_sha256"],
        **({"clock_profile": scans["clock_profile"]} if "clock_profile" in scans else {}),
        "selection": {"number": number, "source_scans_sha256": digest(scans)},
        "games": selected,
    }


def missing_clock(scan, label):
    lobby = scan.get("lobby", {})
    if lobby.get("excluded"):
        return lobby["excluded"]
    if label in lobby.get("ambiguous_rounds", ()):
        return "Ambiguous clock resets"
    return "Missing clock reset"
