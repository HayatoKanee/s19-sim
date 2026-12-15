"""Audit the player damage schedule separately from any lineup or outcome forecast."""

from collections import Counter
from statistics import mean

from ..baseline import CLIENT, PATCH, check_sources
from ..rules import MATCH_ROUNDS, damage_schedule, player_loss
from .sources import require

STAGES = {r.label: r.stage for r in MATCH_ROUNDS if r.pvp}


def _summary(rows):
    observed = [r for r in rows if r["error"] is not None]
    per_game = {}
    for r in observed:
        per_game.setdefault(r["game"], []).append(abs(r["error"]))
    return {
        "registered": len(rows),
        "games": len({r["game"] for r in rows}),
        "scored_games": len(per_game),
        "scored": len(observed),
        "excluded": len(rows) - len(observed),
        "exact": sum(r["error"] == 0 for r in observed),
        "game_mean_absolute_error": (
            round(mean(mean(x) for x in per_game.values()), 4) if per_game else None
        ),
        "implied_base_counts": dict(sorted(Counter(r["implied_base"] for r in observed).items())),
    }


def audit_settlements(cases):
    """Compare two separate manual readings. Never derive survivors from the HUD delta."""
    require(isinstance(cases, list) and cases, "Supply the registered round list")
    check_sources(cases)
    rows = []
    seen = set()
    for case in cases:
        game, label = case.get("game"), case.get("round")
        require(isinstance(game, str) and game.strip(), "Expected an anonymized game ID")
        require(isinstance(label, str) and label in STAGES, "Expected a PvP round")
        require((game, label) not in seen, "Repeated game and round")
        seen.add((game, label))
        audit = {"game": game, "round": label, "stage": STAGES[label], "error": None}
        common = {"game", "round", "patch"}
        if "excluded" in case:
            reason = case["excluded"]
            require(
                set(case) == common | {"excluded"} and isinstance(reason, str) and reason.strip(),
                "Explain an excluded fight without guessing readings",
            )
            rows.append({**audit, "excluded": reason})
            continue
        require(
            set(case)
            == common
            | {
                "winner",
                "loser_before",
                "loser_after",
                "survivors",
                "board_evidence",
                "hp_evidence",
            },
            "Supply winner, loser HP, remaining unit count and separate evidence",
        )
        for key in ("board_evidence", "hp_evidence"):
            require(isinstance(case[key], str) and case[key].strip(), "Document both readings")
        require(case["board_evidence"] != case["hp_evidence"], "Use independent observations")
        before, after, alive = case["loser_before"], case["loser_after"], case["survivors"]
        require(
            type(alive) is int and 1 <= alive <= 28, "Count surviving units on the winning board"
        )
        require(case["winner"] in ("left", "right"), "Exclude draws and unknown winners")
        require(
            type(before) is int and type(after) is int and 0 < after < before,
            "Exclude lethal, clipped, healing or ambiguous HUD deltas",
        )
        loss = before - after
        estimate = player_loss(damage_schedule(CLIENT)[audit["stage"]], alive)
        rows.append(
            {
                **audit,
                "winner": case["winner"],
                "observed_loss": loss,
                "predicted_loss": estimate,
                "survivors": alive,
                "implied_base": loss - alive,
                "error": estimate - loss,
            }
        )
    return {
        "patch": PATCH,
        "scope": "Conditional player damage given observed survivors. No winner prediction.",
        "summary": _summary(rows),
        "by_stage": {
            str(stage): _summary([r for r in rows if r["stage"] == stage])
            for stage in sorted({r["stage"] for r in rows})
        },
        "cases": rows,
    }
