"""Prepare a portable, read-only report from a verified replay."""

import json
from importlib.resources import files
from pathlib import Path

from .catalog import _load, audit, digest
from .episodes import replay
from .formation import RECIPES
from .groups import GROUPS
from .player import ACTIONS, TACTICAL_ACTIONS
from .rules import COST, SEATS, TACTICAL, XP

# Indices into the audited, sorted external trait ID list. Ordered as groups.GROUPS.
TRAIT_IDS = (
    20,
    12,
    33,
    45,
    48,
    28,
    16,
    46,
    5,
    14,
    24,
    11,
    34,
    8,
    23,
    32,
    43,
    3,
    19,
    10,
    22,
    18,
    6,
    37,
    26,
    38,
    17,
)
TRAIT_HASH = "167407d2caebc71056dd4e180457a45d6661d7832e38d3ecf9a9adaec76dff22"


def labels(folder: Path) -> dict:
    ids = audit(folder)
    roster = _load(folder, "tft-champion")
    traits = _load(folder, "tft-trait")
    keys = sorted(traits)
    if digest(keys) != TRAIT_HASH or any(key != traits[key]["id"] for key in keys):
        raise ValueError("trait ID mismatch, refusing to map names")
    groups = [traits[keys[i]]["name"] for i in TRAIT_IDS]
    names = [roster[key]["name"] for key in ids]
    if not all(isinstance(s, str) and s.strip() for s in names + groups):
        raise ValueError("empty name in local catalog")
    # Two different units share a display name in both supported languages.
    for unit, group in ((71, 10), (72, 7)):
        names[unit] += " · " + groups[group]
    return {"units": names, "groups": groups}


def languages(data: Path | None) -> dict:
    if data is None:
        return {}
    packs = {}
    for locale in ("zh_CN", "en_US"):
        folder = data if data.name == locale else data / locale
        if folder.is_dir():
            packs[locale[:2]] = labels(folder)
    if not packs:
        raise ValueError("expected en_US or zh_CN folders with static metadata")
    return packs


def build_report(source: Path, data: Path | None = None, start: str | None = None) -> dict:
    rounds = {}

    def collect(turn: dict) -> None:
        label = turn["samples"][0]["observation"]["round"]
        if label not in rounds:
            rounds[label] = {"steps": [[] for _ in range(SEATS)]}
        current = rounds[label]
        for sample in turn["samples"]:
            obs = sample["observation"]
            # Retain every decision, grouping seats by round instead of padding shorter turns.
            step = {
                k: obs[k]
                for k in (
                    "gold",
                    "level",
                    "xp",
                    "streak",
                    "hp",
                    "shop",
                    "board",
                    "bench",
                    "locked",
                    "unlocked",
                    "pending",
                )
            }
            if "bag" in obs:
                step["bag"] = obs["bag"]
            step["action"] = sample["action"]
            step["choices"] = len(obs["legal"])
            current["steps"][obs["seat"]].append(step)
        if turn["fights"]:
            current["fights"] = turn["fights"]

    with source.open(encoding="utf-8") as f:
        header = json.loads(f.readline())
        seed = header["seed"]
        profile = header["profile"]
        f.seek(0)
        result = replay(f, on_turn=collect)
    if start is not None and start not in rounds:
        raise ValueError(f"round {start} is not in this match")
    return {
        "profile": profile,
        "tactical": profile == TACTICAL,
        "recipes": RECIPES,
        "seed": seed,
        "result": result._asdict(),
        "start": list(rounds).index(start) if start else 0,
        "rounds": [{"label": label, **row} for label, row in rounds.items()],
        "languages": languages(data),
        "cost": COST,
        "xp": XP,
        "actions": TACTICAL_ACTIONS if profile == TACTICAL else ACTIONS,
        "groups": [sorted(group) for group in GROUPS],
    }


def render(payload: dict) -> str:
    root = files("s19sim")
    template = root.joinpath("viewer.html").read_text(encoding="utf-8")
    for marker, filename in (("/*__STYLE__*/", "viewer.css"), ("/*__VIEW__*/", "viewer.js")):
        template = template.replace(marker, root.joinpath(filename).read_text(encoding="utf-8"))
    # No external input may terminate the JSON script element. Labels use textContent in JS.
    value = json.dumps(payload, ensure_ascii=True, separators=(",", ":")).replace("<", r"\u003c")
    return template.replace("__REPORT_DATA__", value)


def export_view(
    source: Path, destination: Path, data: Path | None = None, start: str | None = None
) -> None:
    if destination.suffix.lower() != ".html":
        raise ValueError("output must be a new .html file")
    html = render(build_report(source, data, start))
    with destination.open("x", encoding="utf-8") as f:
        f.write(html)
