"""Compact outcome forecasts for recorded opening boards, independent of labels."""

import json
from importlib.resources import files
from pathlib import Path

from .baseline import DEFAULT_MODEL, check_sources, target_fields
from .odds import matchup_odds
from .probe import MODELS, probe
from .rules import damage_schedule


def _openings(source: list | dict) -> list[dict]:
    if isinstance(source, dict) and "openings" in source:
        if "patch" in source or "client_build" in source:
            check_sources(source)
        rows = source["openings"]
        if isinstance(rows, list) and "patch" in source:
            rows = [{"patch": source["patch"], **r} for r in rows]
    else:
        rows = [source] if isinstance(source, dict) else source
    if not isinstance(rows, list) or not rows:
        raise ValueError("expected at least one opening board")
    check_sources(rows)
    result = []
    for row in rows:
        # No future item or outcome should affect the choice or evaluation of an opening.
        opening = {k: v for k, v in row.items() if k != "observed"}
        if "gear" in opening:
            if not isinstance(opening["gear"], list):
                raise ValueError("gear must be a list")
            visible = []
            for item in opening["gear"]:
                if not isinstance(item, dict):
                    raise TypeError("gear must contain equipment objects")
                second = item.get("second", 0)
                if type(second) not in (int, float) or not 0 <= second < 60:
                    raise ValueError("invalid item timing")
                if second == 0:
                    visible.append(item)
            opening["gear"] = visible
        notes = opening.get("limitations", [])
        if not isinstance(notes, list) or not all(isinstance(s, str) for s in notes):
            raise ValueError("expected a list of limitations")
        result.append(opening)
    return result


def _scenarios(row: dict, default: dict, seeds: int, side: str, model: str) -> dict:
    """Assess explicit alternatives with shared seeds. Never assign them probability mass."""
    alternatives = row["scenarios"]
    allowed = {
        "left",
        "right",
        "gear",
        "left_augments",
        "right_augments",
        "left_instruments",
        "right_instruments",
        "collab",
        "left_band",
        "right_band",
    }
    if not isinstance(alternatives, list) or not alternatives:
        raise ValueError("provide named scenarios with pre-combat changes")
    seen = set()
    results = []
    for option in alternatives:
        if not isinstance(option, dict) or set(option) != {"name", "changes"}:
            raise ValueError("expected scenario name and changes")
        name, changes = option["name"], option["changes"]
        if not isinstance(name, str) or not name.strip() or name.strip() in seen:
            raise ValueError("expected distinct scenario names")
        seen.add(name.strip())
        if not isinstance(changes, dict) or not changes or not changes.keys() <= allowed:
            raise ValueError("only pre-combat fields may change")
        if "gear" in changes and (
            not isinstance(changes["gear"], list)
            or any(not isinstance(g, dict) or g.get("second", 0) != 0 for g in changes["gear"])
        ):
            raise ValueError("scenarios require deployment-time gear")
        board = {k: v for k, v in row.items() if k != "scenarios"}
        board.update(changes)
        other = probe([board], seeds, model=model, opening_only=True, side=side)["cases"][0]
        results.append({"name": name.strip(), **other["odds"]})
    models = [default, *results]

    def span(key):
        values = [m[key] for m in models]
        return [min(values), max(values)]

    def majority(m):
        return next((k for k in ("win_rate", "loss_rate", "draw_rate") if m[k] > 0.5), None)

    return {
        "alternatives": results,
        "majority_changes": len({majority(m) for m in models}) > 1,
        **{
            key + "_range": span(key)
            for key in (
                "win_rate",
                "loss_rate",
                "draw_rate",
                "expected_hp_loss",
                "expected_opponent_hp_loss",
            )
        },
    }


def forecast(
    source: list | dict, seeds: int = 1000, *, side: str = "left", model: str = DEFAULT_MODEL
) -> dict:
    if model not in (DEFAULT_MODEL, "season"):
        raise ValueError("expected client or season")
    profile = MODELS[model][2]
    rows = _openings(source)
    data = probe(rows, seeds, model=model, opening_only=True, side=side)
    cases = []
    for row, case in zip(rows, data["cases"], strict=True):
        stage = int(row["round"].split("-")[0])
        opposite = "right" if side == "left" else "left"
        rival = matchup_odds(case["signed_counts"], damage_schedule(profile)[stage], side=opposite)
        cases.append(
            {
                **{k: case[k] for k in ("id", "round", "seconds_mean") if k in case},
                **case["odds"],
                "opponent_win_mc95": rival["win_mc95"],
                "limitations": row.get("limitations", []),
                "augments": {s: row.get(f"{s}_augments") for s in ("left", "right")},
                "projection_keys": case["projection_keys"],
                "role_fallback_keys": case["role_fallback_keys"],
                "four_star_attack_spell_fallback_keys": case.get(
                    "four_star_attack_spell_fallback_keys", []
                ),
            }
        )
        if "scenarios" in row:
            cases[-1]["scenarios"] = _scenarios(row, case["odds"], seeds, side, model)
    return {
        "profile": profile,
        **target_fields(profile),
        "opening_only": True,
        "scope": "Model frequencies. win_mc95 covers seed variation only.",
        "cases": cases,
    }


def export_forecast(report: dict, output: Path) -> None:
    if output.suffix.lower() != ".html":
        raise ValueError("output must be a new .html file")
    template = files("s19sim").joinpath("odds.html").read_text(encoding="utf-8")
    data = json.dumps(report, ensure_ascii=True, allow_nan=False).replace("<", r"\u003c")
    with output.open("x", encoding="utf-8") as f:
        f.write(template.replace("__FORECAST__", data))
