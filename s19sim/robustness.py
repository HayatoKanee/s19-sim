"""One-hex sensitivity of signed combat results, ignoring all observed labels."""

from collections.abc import Iterator
from copy import deepcopy

from .arena import NEIGHBORS
from .formation import CELLS


def neighbors(row: dict) -> Iterator[tuple[dict, dict]]:
    """Move one piece at a time. Its equipment follows, fixed instruments stay put."""
    original = {k: v for k, v in row.items() if k != "observed"}
    for side in ("left", "right"):
        forbidden = {piece[2] for piece in row[side]}
        forbidden.update(row.get(side + "_instruments", ()))
        for i, (key, _, start) in enumerate(row[side]):
            for absolute in NEIGHBORS[CELLS + start]:
                dest = absolute - CELLS
                if dest < 0 or dest in forbidden:
                    continue
                sample = deepcopy(original)
                sample[side][i][2] = dest
                if side + "_speed" in sample:
                    speed = sample[side + "_speed"]
                    if start in speed:
                        speed[speed.index(start)] = dest
                for g in sample.get("gear", ()):
                    if g["side"] == side and g["cell"] == start:
                        g["cell"] = dest
                sample.pop("id", None)
                yield {"side": side, "key": key, "from": start, "to": dest}, sample


def summarize(case: dict, seeds: int) -> dict:
    counts = case["signed_counts"]
    return {
        "signed_counts": counts,
        "signed_mean": round(sum(x * n for x, n in counts.items()) / seeds, 4),
        "left_win_rate": round(sum(n for x, n in counts.items() if x > 0) / seeds, 5),
    }
