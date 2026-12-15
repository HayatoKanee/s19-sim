"""Read post-match observations. These are never inputs to the simulator or policy."""

import json
import re
from pathlib import Path

from .baseline import CLIENT_PROFILES, check_sources, target_fields
from .rules import MATCH_ROUNDS, SEATS, damage_schedule, player_loss


def _integer(record: dict, key: str, low: int, high: int) -> int:
    value = record.get(key)
    if type(value) is not int or not low <= value <= high:
        raise ValueError(f"invalid reference field {key}")
    return value


def read_reference(path: Path) -> dict:
    data = json.loads(path.read_text(encoding="utf-8-sig"))
    if not isinstance(data, dict) or type(data.get("version")) is not int or data["version"] != 1:
        raise ValueError("unknown reference format")
    if not isinstance(data.get("video_id"), str) or not re.fullmatch(
        r"[A-Za-z0-9_-]{11}", data["video_id"]
    ):
        raise ValueError("invalid reference video ID")
    for key in ("patch", "context"):
        if not isinstance(data.get(key), str) or len(data[key]) > 80:
            raise ValueError("invalid recording description")
    _integer(data, "placement", 1, SEATS)
    _integer(data, "terminal_hp", -1000, 1000)
    begin = _integer(data, "start", 0, 864000)
    finish = _integer(data, "finish", begin, 864000)
    end = _integer(data, "terminal_second", begin, finish)
    rows = data.get("rounds")
    if not isinstance(rows, list) or not 0 < len(rows) <= len(MATCH_ROUNDS):
        raise ValueError("invalid reference length")
    previous = begin - 1
    if type(data.get("terminal_inferred", False)) is not bool:
        raise ValueError("invalid terminal evidence flag")
    for row, rnd in zip(rows, MATCH_ROUNDS, strict=False):
        if not isinstance(row, dict) or row.get("round") != rnd.label:
            raise ValueError(f"expected reference round {rnd.label}")
        previous = _integer(row, "second", previous + 1, end)
        _integer(row, "hp", 1, 1000)
        if "fight" in row and (not rnd.pvp or not isinstance(row["fight"], dict)):
            raise ValueError("fight evidence requires a PvP checkpoint")
        if "level" in row:
            _integer(row, "level", 1, 10)
        if "gold" in row:
            _integer(row, "gold", 0, 10000)
        if "xp" in row or "need" in row:
            _integer(row, "level", 1, 9)
            need = _integer(row, "need", 1, 1000)
            _integer(row, "xp", 0, need - 1)
    for i, row in enumerate(rows):
        if "fight" in row:
            limit = rows[i + 1]["second"] if i + 1 < len(rows) else end + 1
            _validate_fight(row["fight"], row["second"], limit)
    return data


def _validate_fight(fight: dict, start: int, stop: int) -> None:
    count = _integer(fight, "survivors", 0, 56)
    if "possible_summons" in fight:
        _integer(fight, "possible_summons", 1, count - 1)
    times = ["time"]
    if "first_count" in fight or "first_time" in fight:
        _integer(fight, "first_count", 0, 56)
        times.append("first_time")
    for key in times:
        t = fight.get(key)
        if type(t) not in (int, float) or not start <= t < stop:
            raise ValueError("fight timestamp outside its observation interval")
    if type(fight.get("draw", False)) is not bool or (
        fight.get("draw") and (count or fight.get("first_count"))
    ):
        raise ValueError("a draw cannot charge survivor damage")


def score_settlements(reference: dict, profile: str) -> dict:
    """Use the combat result as input. Never reset projected HP to later observations."""
    if profile in CLIENT_PROFILES:
        check_sources(reference)
    rows = reference["rounds"]
    schedule = damage_schedule(profile)
    hp = rows[0]["hp"]
    audit = []
    for i, row in enumerate(rows):
        rnd = MATCH_ROUNDS[i]
        if not rnd.pvp:
            continue
        fight = row.get("fight")
        if fight is None:
            hp = None
            continue
        count = fight["survivors"]
        base = schedule[rnd.stage]
        draw = fight.get("draw", False)
        loss = player_loss(base, count, draw=draw)
        first = player_loss(base, fight.get("first_count", count), draw=draw)
        alternative = player_loss(base, count - fight.get("possible_summons", 0), draw=draw)
        if hp is not None:
            hp -= loss
        after = rows[i + 1]["hp"] if i + 1 < len(rows) else reference["terminal_hp"]
        inferred = i + 1 == len(rows) and reference.get("terminal_inferred", False)
        observed = None if inferred else row["hp"] - after
        audit.append(
            {
                "round": rnd.label,
                "base": base,
                "survivors": count,
                "loss": loss,
                "initial_loss": first,
                "alternative_loss": alternative,
                "observed_loss": observed,
                "projected_hp": hp,
                "next_hp": None if inferred else after,
            }
        )
    checked = [r for r in audit if r["observed_loss"] is not None]
    return {
        "pvp_rounds": sum(rnd.pvp for rnd in MATCH_ROUNDS[: len(rows)]),
        "annotated": len(audit),
        "checked": len(checked),
        "initial_exact": sum(r["initial_loss"] == r["observed_loss"] for r in checked),
        "exact": sum(r["loss"] == r["observed_loss"] for r in checked),
        "alternative_exact": sum(r["alternative_loss"] == r["observed_loss"] for r in checked),
        "projected_final_hp": hp,
        "rounds": audit,
    }


def compare(report: dict, reference: dict, seat: int = 0) -> dict:
    """Compare a fixed seat, leaving unmatched and unobserved fields out of denominators."""
    if not report["fullMatch"] or seat not in range(SEATS):
        raise ValueError("reference comparison requires a full match and a valid seat")
    if report.get("profile") in CLIENT_PROFILES:
        check_sources(reference)
    measured = reference["rounds"]
    results = []
    for index, row in enumerate(measured):
        rnd = report["rounds"][index] if index < len(report["rounds"]) else None
        actual = (
            measured[index + 1]["hp"] if index + 1 < len(measured) else reference["terminal_hp"]
        )
        if index + 1 == len(measured) and reference.get("terminal_inferred", False):
            actual = None
        entry = {"round": row["round"], "observed": row, "next_hp": actual, "simulated": None}
        if rnd and rnd["steps"][seat]:
            if rnd["label"] != row["round"]:
                raise ValueError("mismatched reference schedule")
            state = rnd["steps"][seat][-1]
            settlement = next(s for s in rnd["settlement"] if s["seat"] == seat)
            entry["simulated"] = {k: state[k] for k in ("hp", "gold", "level", "xp")}
            entry["simulated"]["next_hp"] = settlement["hp"]
            if MATCH_ROUNDS[index].pvp:
                for a, b, ghost, _, detail in rnd["fights"]:
                    if a == seat or (b == seat and not ghost):
                        enemies = detail[2 if a == seat else 1]
                        entry["simulated"]["survivors"] = sum(hp > 0 for _, hp, _ in enemies)
                        break
        results.append(entry)
    overlap = [r for r in results if r["simulated"]]
    damage = [
        (r["observed"]["hp"] - r["next_hp"], r["simulated"]["hp"] - r["simulated"]["next_hp"])
        for i, r in enumerate(results)
        if r["simulated"] and MATCH_ROUNDS[i].pvp and r["next_hp"] is not None
    ]
    errors = [abs(r["observed"]["hp"] - r["simulated"]["hp"]) for r in overlap]
    levels = [
        r["observed"]["level"] == r["simulated"]["level"]
        for r in overlap
        if "level" in r["observed"]
    ]
    metrics = {
        **target_fields(report.get("profile", "")),
        "seat": seat,
        "observations": len(results),
        "overlap": len(overlap),
        "hp_mae": round(sum(errors) / len(errors), 2) if errors else None,
        "first_hp_difference": next(
            (r["round"] for r, e in zip(overlap, errors, strict=True) if e), None
        ),
        "level_matches": sum(levels),
        "level_samples": len(levels),
        "pvp_overlap": len(damage),
        "pvp_hp_drop_exact": sum(x == y for x, y in damage),
        "pvp_positive_losses": sum(x > 0 for x, _ in damage),
        "pvp_positive_exact": sum(x == y and x > 0 for x, y in damage),
        "pvp_zero_losses": sum(x == 0 for x, _ in damage),
        "pvp_zero_exact": sum(x == y == 0 for x, y in damage),
        "pvp_observed_hp_drop": sum(x for x, _ in damage),
        "pvp_simulated_hp_drop": sum(x for _, x in damage),
        "pvp_hp_drop_mae": round(sum(abs(x - y) for x, y in damage) / len(damage), 2)
        if damage
        else None,
        "observed_rank": reference["placement"],
        "simulated_rank": report["result"]["placements"][seat],
        "points": results,
    }
    if any("fight" in row for row in measured):
        metrics["settlement"] = score_settlements(reference, report["profile"])
    return metrics
