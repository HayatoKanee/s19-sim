"""Prepare a portable, read-only report from a verified replay."""

import json
from importlib.resources import files
from pathlib import Path

from . import duel, refined
from .artwork import portraits
from .baseline import CLIENT, CURRENT_PROFILES, SEASON, target_fields
from .catalog import _load, audit, digest
from .episodes import replay
from .formation import RECIPES, Piece
from .groups import GROUPS
from .odds import matchup_counts, matchup_odds
from .player import ACTIONS, COLLECT, MATCH_ACTIONS, SEASON_ACTIONS, TACTICAL_ACTIONS
from .reference import compare, read_reference
from .rules import (
    BOARD_PROFILES,
    COST,
    MATCH_PROFILES,
    REFINED_PROFILES,
    ROLE_PROFILES,
    SEATS,
    TACTICAL_V2,
    damage_schedule,
    thresholds,
)
from .season_rules import SeasonState, choose_instruments
from .skirmish import OVERTIME, TICKS_PER_SECOND
from .stats import CLIENT_TABLE, TABLE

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


def _simulated_season(step: dict) -> SeasonState:
    state = step["season"]
    band = tuple(state["band"])
    if step["action"] == COLLECT:
        band = (*band, state["offer"])
    return SeasonState(tuple(state["collab"]), band)


def _matchup_rows(row: dict, stage: int, seeds: int) -> dict:
    """Only use pairings, initial pieces and chosen perks. Do not use combat results."""
    result = {}
    for a, b, ghost, _, detail in row["fights"]:
        teams = [
            tuple(Piece(key, stars, cell, tuple(items)) for (key, stars, cell, items), _, _ in team)
            for team in detail[1:3]
        ]
        perks = tuple(row["steps"][seat][-1]["phase"]["perks"] for seat in (a, b))
        season = None
        if "season" in row["steps"][a][-1]:
            season = tuple(_simulated_season(row["steps"][seat][-1]) for seat in (a, b))
        counts = matchup_counts(*teams, stage, seeds, perks, season=season)
        base = damage_schedule(SEASON if season else CLIENT)[stage]
        result[a] = {"opponent": b, "ghost": ghost, **matchup_odds(counts, base)}
        if not ghost:
            result[b] = {"opponent": a, "ghost": False, **matchup_odds(counts, base, side="right")}
    return result


def build_report(
    source: Path, data: Path | None = None, start: str | None = None, *, odds_seeds: int = 0
) -> dict:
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
            if "season" in obs:
                step["season"] = obs["season"]
                step["instruments"] = choose_instruments([Piece(*u) for u in obs["board"]])
            if "bag" in obs:
                step["bag"] = obs["bag"]
            if "phase" in obs:
                step["phase"] = obs["phase"]
                current["kind"] = obs["phase"]["kind"]
                if current["kind"] == "draft":
                    current.setdefault("order", []).append(obs["seat"])
            step["action"] = sample["action"]
            step["choices"] = len(obs["legal"])
            current["steps"][obs["seat"]].append(step)
        if turn["fights"]:
            current["fights"] = turn["fights"]
        if "settlement" in turn:
            current["settlement"] = turn["settlement"]

    with source.open(encoding="utf-8") as f:
        header = json.loads(f.readline())
        seed = header["seed"]
        profile = header["profile"]
        f.seek(0)
        result = replay(f, on_turn=collect)
    if start is not None and start not in rounds:
        raise ValueError(f"round {start} is not in this match")
    if type(odds_seeds) is not int or odds_seeds < 0:
        raise ValueError("odds seeds must be nonnegative")
    if odds_seeds:
        if profile not in CURRENT_PROFILES:
            raise ValueError("replay odds require the current client profile")
        for label, row in rounds.items():
            if row.get("kind") == "pvp":
                row["odds"] = _matchup_rows(row, int(label.split("-")[0]), odds_seeds)
    return {
        "profile": profile,
        **target_fields(profile),
        "compact": header.get("frames") is False,
        "tactical": profile in BOARD_PROFILES,
        "baseStats": CLIENT_TABLE
        if profile in CURRENT_PROFILES
        else TABLE
        if profile in (TACTICAL_V2, *MATCH_PROFILES)
        else None,
        "fullMatch": profile in MATCH_PROFILES,
        "ticksPerSecond": duel.HZ if profile in ROLE_PROFILES else TICKS_PER_SECOND,
        "overtime": refined.OVERTIME
        if profile in REFINED_PROFILES
        else duel.OVERTIME
        if profile in ROLE_PROFILES
        else OVERTIME,
        "recipes": RECIPES,
        "seed": seed,
        "result": result._asdict(),
        "start": list(rounds).index(start) if start else 0,
        "rounds": [{"label": label, **row} for label, row in rounds.items()],
        "languages": languages(data),
        "cost": COST,
        "xp": thresholds(profile),
        "actions": SEASON_ACTIONS
        if profile == SEASON
        else MATCH_ACTIONS
        if profile in MATCH_PROFILES
        else TACTICAL_ACTIONS
        if profile in BOARD_PROFILES
        else ACTIONS,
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
    source: Path,
    destination: Path,
    data: Path | None = None,
    start: str | None = None,
    reference: Path | None = None,
    *,
    odds_seeds: int = 0,
    portrait_dir: Path | None = None,
) -> None:
    if destination.suffix.lower() != ".html":
        raise ValueError("output must be a new .html file")
    payload = build_report(source, data, start, odds_seeds=odds_seeds)
    if payload["compact"] and payload["tactical"]:
        raise ValueError("compact traces omit combat frames, use replay or compare")
    if reference is not None:
        observed = read_reference(reference)
        if not payload["fullMatch"]:
            raise ValueError("video reference requires a full match")
        payload["reference"] = observed
        payload["comparison"] = compare(payload, observed)
    if portrait_dir is not None:
        payload["portraits"] = portraits(portrait_dir, data)
    html = render(payload)
    with destination.open("x", encoding="utf-8") as f:
        f.write(html)
