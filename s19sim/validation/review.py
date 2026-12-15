"""Turn independent video review into labels. No forecast values are read here."""

from .sources import read, require, sha


def draft(measured):
    data = read(measured)
    windows = {(w["game"], w["frame"]): w for w in data["windows"]}
    cases = []
    for row in data["cases"]:
        game = row["id"].rsplit("-", 2)[0]
        w = windows[game, row["frame"]]
        cases.append(
            {
                "id": row["id"],
                "candidate": w["review"],
                "bars": w["endpoints"],
                "signed": None,
                "cells_by_x": [],
                "accept_endpoint": False,
                "through_ms": None,
                "evidence": "",
            }
        )
    return {"seal": data["seal"], "measurements": sha(measured), "cases": cases}


def approve(measured, review):
    original = draft(measured)
    require(
        (review["seal"], review["measurements"]) == (original["seal"], original["measurements"]),
        "Review is stale",
    )
    final = []
    for row, reference in zip(review["cases"], original["cases"], strict=True):
        require(
            set(row) == set(reference)
            and all(row[k] == reference[k] for k in ("id", "candidate", "bars")),
            "Do not replace source readings",
        )
        require(
            isinstance(row["evidence"], str) and row["evidence"].strip(),
            "Document the video evidence",
        )
        observed = {}
        target = row["signed"]
        if target is not None:
            require(type(target) is int, "Use signed integer player damage")
            observed["signed"] = target
            observed["winner"] = "left" if target > 0 else "right" if target < 0 else "draw"
        end = row["through_ms"]
        require(type(row["accept_endpoint"]) is bool, "Confirm endpoints explicitly")
        if row["accept_endpoint"]:
            hint = row["candidate"]
            require(
                hint and hint["side"] == observed.get("winner", hint["side"]),
                "Endpoint conflicts with review",
            )
            side = hint["side"]
            observed["winner"] = side
            # One 4 Hz engine step around the first confirmed single-side 10 Hz sample.
            observed["seconds"] = [round(hint["ms"] / 1000 + x, 3) for x in (-0.25, 0.25)]
            end = hint["ms"] if end is None else min(end, hint["ms"])
            cells = row["cells_by_x"]
            if cells:
                require(
                    len(cells) == len(row["bars"]) == len(set(cells))
                    and all(type(x) is int and x >= 0 for x in cells),
                    "Match distinct starting cells to every stable bar",
                )
                observed["survivors"] = {"left": [], "right": [], side: cells}
                vitals = []
                for cell, bar in zip(cells, row["bars"], strict=True):
                    v = bar["hp_percent"]
                    if v is not None:
                        vitals.append(
                            {
                                "side": side,
                                "cell": cell,
                                "percent": [max(0, v - 3), min(100, v + 3)],
                            }
                        )
                if vitals:
                    observed["vitals"] = vitals
        else:
            require(not row["cells_by_x"], "Unconfirmed bars cannot label survivors")
        require(
            type(end) is int and 0 <= end <= 45000,
            "Set the last usable meter time or confirm a proposed endpoint",
        )
        final.append(
            {"id": row["id"], "observed": observed, "through_ms": end, "evidence": row["evidence"]}
        )
    return {**original, "cases": final}
