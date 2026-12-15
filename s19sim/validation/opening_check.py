"""Compare a pinned forecast to an independent review and export visible starting inputs."""

from collections import Counter
from copy import deepcopy
from pathlib import Path

from ..catalog import VERSION, audit
from ..probe import _board
from .freeze import prepare
from .sources import digest, eligible, read, require, save, sha
from .symbols import ITEM_CATALOG

SIDES = ("left", "right")
GEAR = {
    "DA_SpearOfShojin": "shojin",
    "DA_SpearOfShojinRadiant": "radiant_shojin",
    "DA_TitansResolve": "titan",
    "DA_GuinsoosRageblade": "rageblade",
    "DA_Swiftstriker19_Emblem": "swiftstriker",
    "DA_Component_BFSword": "sword",
    "DA_Bloodthirster": "bloodthirster",
    "DA_BrambleVest": "bramble",
    "DA_Deathblade": "deathblade",
    "DA_RabadonsDeathcap": "deathcap",
    "DA_EdgeOfNight": "edge_of_night",
    "DA_Evenshroud": "evenshroud",
    "DA_IonicSpark": "ionic_spark",
    "DA_SteraksGage": "sterak",
    "DA_SteraksGageRadiant": "radiant_sterak",
    "DA_HandOfJusticeRadiant": "radiant_hand",
    "DA_GargoyleStoneplate_Radiant": "radiant_stoneplate",
    "DA_EdgeOfNightRadiant": "radiant_edge_of_night",
    "DA_SunfireCape": "sunfire",
    "DA_IonicSpark19_Emblem": "ionic_emblem",
    "DA_Crownguard": "crownguard",
    "DA_DragonsClaw": "dragon_claw",
    "DA_HextechGunblade": "gunblade",
    "DA_HandOfJustice": "hand",
    "DA_ThiefsGloves": "thief",
    "DA_AdaptiveHelm": "adaptive",
    "DA_ArchangelsStaff": "archangel",
    "DA_GiantSlayer": "giant_slayer",
    "DA_InfinityEdge": "infinity",
    "DA_LastWhisper": "last_whisper",
    "DA_NashorsTooth": "nashor",
    "DA_Quicksilver": "quicksilver",
    "DA_SteadfastHeart": "steadfast",
    "DA_VoidStaff": "void_staff",
    "DA_WarmogsArmor": "warmog",
    "DA_SpiritVisage": "visage",
    "DA_Artifact_NavoriFlickerblade": "flickerblades",
    "DA_Bodyguard19_Emblem": "bodyguard",
    "DA_Frontman19_Emblem": "frontman",
    "DA_Heartsteel19_Emblem": "heartsteel",
    "DA_BlueBuff": "blue",
    "DA_JeweledGauntlet": "gauntlet",
    "DA_ProtectorsVow": "vow",
    "DA_KrakensFury": "kraken",
    "DA_Morellonomicon": "morello",
    "DA_RedBuff": "red_buff",
    "DA_StrikersFlail": "flail",
    "DA_Component_ChainVest": "vest",
    "DA_Component_GiantsBelt": "belt",
    "DA_Component_NeedlesslyLargeRod": "rod",
    "DA_Component_NegatronCloak": "cloak",
    "DA_Component_RecurveBow": "bow",
    "DA_Component_SparringGloves": "gloves",
    "DA_Component_TearOfTheGoddess": "tear",
    "DA_GargoyleStoneplate": "stoneplate",
}
FIELDS = {"game", "round", "frame", *SIDES, "items", "evidence"}


def _cells(board, items):
    require(set(board) == FIELDS, "Unknown or missing opening fields")
    proof = board["evidence"]
    require(
        isinstance(proof, dict)
        and set(proof) == {*SIDES, "items"}
        and all(isinstance(v, str) and v.strip() for v in proof.values()),
        "Document both lineups and equipment",
    )
    cells = {(side, p.cell): (p, {}) for side in SIDES for p in _board(board[side])}
    require(isinstance(board["items"], list), "List all reviewed items")
    for entry in board["items"]:
        require(set(entry) == {"side", "cell", "slot", "id"}, "Unknown item fields")
        k = entry["side"], entry["cell"]
        slot = entry["slot"]
        require(type(k[1]) is int and k in cells, "No unit at equipped cell")
        require(type(slot) is int and slot in range(3), "Invalid equipment slot")
        require(entry["id"] in items, "Unknown item ID")
        equipped = cells[k][1]
        require(slot not in equipped, "Duplicate equipment slot")
        equipped[slot] = entry["id"]
    for _, eq in cells.values():
        require(set(eq) == set(range(len(eq))), "Unreviewed gap between items")
    return cells


def _project(board, cells):
    """Preserve every ID in the original input, mark each loss in the older plan format."""
    row = {k: board[k] for k in ("game", "round", "frame", *SIDES)}
    row.update(
        gear=[],
        limitations=[
            "Reviewed visible deployment only. Opponent identities are inferred. Augments, modifiers and hidden state are unverified.",
            "Review used later portraits. Do not treat this as an outcome-blind forecast.",
        ],
    )
    for (side, cell), (_, eq) in cells.items():
        for slot, key in sorted(eq.items()):
            tag = f"{side} cell {cell} slot {slot} ({key})"
            if key in GEAR:
                row["gear"].append({"side": side, "cell": cell, "item": GEAR[key]})
            else:
                row["limitations"].append(f"{tag} omitted from the model plan. See openings.json.")
    return row


def compare(board, guessed, keys, champions, items):
    """Score on reviewed coordinates. Abstentions and missed detections remain in the denominator."""
    cells = _cells(board, items)
    counts = {s: Counter() for s in SIDES}
    by_cell = {}
    for u in guessed["units"]:
        side, cell = u["side"], u["cell"]
        require(side in SIDES, "Unknown prediction side")
        require(cell is None or type(cell) is int and 0 <= cell < 28, "Invalid predicted cell")
        require(
            u["slots"] is None
            and not u["items"]
            or type(u["slots"]) is int
            and u["slots"] == len(u["items"]) <= 3,
            "Unaligned item forecast",
        )
        cnt = counts[side]
        cnt["detections"] += 1
        cnt["accepted"] += u["key"] is not None
        cnt["detected_items"] += len(u["items"])
        cnt["accepted_items"] += sum(x["id"] is not None for x in u["items"])
        if cell is not None:
            require((side, cell) not in by_cell, "Duplicate predicted cell")
            by_cell[side, cell] = u
    rows = []
    differences = []
    for (side, cell), (piece, eq) in cells.items():
        c = counts[side]
        a = by_cell.get((side, cell), {})
        key = piece.key
        candidates = [v["key"] for v in a.get("candidates", [])]
        c["units"] += 1
        c["placed"] += bool(a)
        c["stars"] += a.get("stars") == piece.stars
        c["identified"] += a.get("key") == key
        c["top1"] += key in candidates[:1]
        c["top3"] += key in candidates[:3]
        c["slot_counts"] += a.get("slots") == len(eq)
        c["items"] += len(eq)
        slots = []
        ids = []
        for slot, identifier in sorted(eq.items()):
            predicted = a["items"][slot] if slot < len(a.get("items", [])) else {}
            ranked = [v[0] for v in predicted.get("candidates", [])]
            c["named_items"] += predicted.get("id") == identifier
            c["item_top1"] += identifier in ranked[:1]
            slots.append({"slot": slot, "id": identifier, "name": items[identifier]["name"]})
            ids.append(identifier)
        before = {
            "key": a.get("key"),
            "stars": a.get("stars"),
            "items": [v["id"] for v in a.get("items", [])] if a.get("slots") is not None else None,
        }
        after = {"key": key, "stars": piece.stars, "items": ids}
        if before != after:
            differences.append({"side": side, "cell": cell, "automatic": before, "reviewed": after})
        rows.append(
            {
                "side": side,
                "cell": cell,
                "row": cell // 7,
                "column": cell % 7,
                "key": key,
                "id": keys[key],
                "name": champions[keys[key]]["name"],
                "stars": piece.stars,
                "items": slots,
            }
        )
    for c in counts.values():
        c["unplaced_or_extra"] = c["detections"] - c["placed"]
        c["missed"] = c["units"] - c["placed"]
    exact = (
        not differences
        and not guessed["count_flags"]
        and not any(c["unplaced_or_extra"] for c in counts.values())
    )
    return rows, counts, differences, exact


def _clock(scans, guessed):
    candidates = scans["games"][guessed["game"]]["candidates"]
    hits = [
        c for c in candidates if c["frame"] == guessed["frame"] and c["round"] == guessed["round"]
    ]
    require(len(hits) == 1, "Frame missing or ambiguous in clock scan")
    hit = hits[0]
    if not eligible(hit):
        from .recognition import SETUP_CLOCK, first_clock

        note = guessed["clock"]
        if note == SETUP_CLOCK:
            require(
                first_clock(scans, guessed["game"], guessed["round"], {}, setup_clock=True)
                == (hit["frame"], note),
                "Ambiguous automatic clock",
            )
        require(
            isinstance(note, str) and note.strip() and note != "automatic", "No sealed clock review"
        )
        hit.update(raw_combat_clock=hit.get("combat_clock"), clock_review=note, combat_clock=True)


def assemble(forecast, review, scans, keys, champions, items):
    registry = forecast["registry"]
    require(forecast["scans_sha256"] == digest(scans), "Scan changed since prediction")
    require(
        forecast["status"] == "unreviewed" and forecast["patch"] == registry["patch"],
        "Expected unreviewed forecast",
    )
    reviewed = {b["game"]: b for b in review["boards"]}
    sources = {s["game"]: s for s in registry["recordings"]}
    predicted = {b["game"]: b for b in forecast["boards"]}
    require(
        sources
        and sources.keys() == reviewed.keys() == predicted.keys()
        and len(sources) == len(review["boards"]) == len(forecast["boards"]),
        "Missing or duplicate review or prediction",
    )
    rounds = {b["round"] for b in forecast["boards"]}
    require(len(rounds) == 1, "Expected one declared round per recording")
    checked = deepcopy(scans)
    plan = {"rounds": sorted(rounds), "openings": [], "excluded": []}
    totals = {k: Counter() for k in (*SIDES, "both")}
    inputs = []
    scores = []
    for game, src in sources.items():
        g, b = predicted[game], reviewed[game]
        require(
            b["round"] == g["round"] and type(b["frame"]) is int and b["frame"] == g["frame"],
            "Opening mismatch or missing clock",
        )
        _clock(checked, g)
        rows, counts, differences, exact = compare(b, g, keys, champions, items)
        for side, values in counts.items():
            totals[side].update(values)
            totals["both"].update(values)
        scores.append(
            {
                "game": game,
                "exact": exact,
                "counts": counts,
                "differences": differences,
                "count_flags": g["count_flags"],
            }
        )
        inputs.append(
            {
                "game": game,
                "round": b["round"],
                "frame": b["frame"],
                "fps": src["fps"],
                "source_sha256": src["sha256"],
                "clock": g["clock"],
                "evidence": b["evidence"],
                "units": rows,
            }
        )
        plan["openings"].append(_project(b, _cells(b, items)))
    prepare(registry, checked, plan)
    return {
        "openings": {
            "schema": 1,
            "patch": registry["patch"],
            "catalog": VERSION,
            "scope": "reviewed visible deployment",
            "boards": inputs,
        },
        "assessment": {
            "totals": totals,
            "exact": sum(s["exact"] for s in scores),
            "boards": scores,
        },
        "plan": plan,
        "reviewed-scans": checked,
    }


def check(predictions, review, scans, catalog, out, seal, review_seal):
    require(
        sha(predictions) == seal and sha(review) == review_seal,
        "Prediction or review seal mismatch",
    )
    labels = read(review)
    require(labels["prediction_sha256"] == seal, "Review references another prediction")
    cat = Path(catalog)
    keys = audit(cat)
    require(sha(cat / "tft-item.json") == ITEM_CATALOG, "Unexpected equipment catalog")
    result = assemble(
        read(predictions),
        labels,
        read(scans),
        keys,
        read(cat / "tft-champion.json")["data"],
        read(cat / "tft-item.json")["data"],
    )
    out = Path(out)
    out.mkdir(parents=True, exist_ok=False)
    for name, data in result.items():
        save(out / (name + ".json"), data)
    save(
        out / "manifest.json",
        {
            "predictions": seal,
            "review": review_seal,
            "scans": sha(scans),
            "files": {name + ".json": sha(out / (name + ".json")) for name in result},
        },
    )
    return result["assessment"]["totals"]
