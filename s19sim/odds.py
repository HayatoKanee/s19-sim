"""Offline matchup probabilities. Never advance a game's RNG or read future labels."""

from collections import Counter
from collections.abc import Sequence
from math import sqrt
from random import Random

from .baseline import CLIENT, SEASON, target_fields
from .formation import Piece
from .ordered import duel_client
from .player import Observation
from .rules import MATCH_ROUNDS, damage_schedule
from .season import duel_season
from .season_rules import SeasonState


def _wilson95(hits: int, n: int) -> list[float]:
    """Marginal Monte Carlo sampling uncertainty only, conditional on the opening."""
    p, z = hits / n, 1.959963984540054
    center = p + z * z / (2 * n)
    radius = z * sqrt((p * (1 - p) + z * z / (4 * n)) / n)
    scale = 1 + z * z / n
    low = (center - radius) / scale if hits else 0.0
    high = (center + radius) / scale if hits < n else 1.0
    return [low, high]


def matchup_odds(counts: dict[int, int], draw_loss: int, *, side: str = "left") -> dict:
    """Positive damage means left won. At zero both seats lose the stage base."""
    if side not in ("left", "right"):
        raise ValueError("side must be left or right")
    if type(draw_loss) is not int or draw_loss < 0:
        raise ValueError("invalid draw damage")
    if not counts or any(
        type(d) is not int or type(k) is not int or k < 1 for d, k in counts.items()
    ):
        raise ValueError("expected a nonempty signed damage histogram with positive counts")
    sign = 1 if side == "left" else -1
    n = sum(counts.values())
    wins = sum(k for d, k in counts.items() if d * sign > 0)
    draws = counts.get(0, 0)
    losses = n - wins - draws
    lost = sum(k * max(0, -sign * d) for d, k in counts.items()) + draws * draw_loss
    inflicted = sum(k * max(0, sign * d) for d, k in counts.items()) + draws * draw_loss
    return {
        "side": side,
        "seeds": n,
        "wins": wins,
        "losses": losses,
        "draws": draws,
        "win_rate": wins / n,
        "loss_rate": losses / n,
        "draw_rate": draws / n,
        "win_mc95": _wilson95(wins, n),
        "expected_hp_loss": lost / n,
        "expected_opponent_hp_loss": inflicted / n,
    }


def matchup_counts(
    left: tuple[Piece, ...],
    right: tuple[Piece, ...],
    stage: int,
    seeds: int,
    perks: tuple[Sequence[str], Sequence[str]],
    *,
    season: tuple[SeasonState, SeasonState | None] | None = None,
) -> Counter[int]:
    """Resample a paired deployment with fresh local generators."""
    if type(seeds) is not int or seeds < 1:
        raise ValueError("seeds must be positive")
    counts = Counter()
    run = duel_season if season is not None else duel_client
    options = {"season": season} if season is not None else {}
    for i in range(seeds):
        damage, _ = run(
            left,
            right,
            stage,
            Random(i),
            perks=perks,
            schedule=damage_schedule(SEASON if season is not None else CLIENT),
            **options,
            capture_frames=False,
        )
        counts[damage] += 1
    return counts


def scout_odds(obs: Observation, seeds: int = 100, *, opponent: int | None = None) -> dict:
    """Evaluate current public deployments under client rules, before pairing.

    Use the observed seat's own perks. Rival perks are not in Public. Treat them
    as unknown and apply none. The random opponent mix is uniform over live seats.
    """
    if type(seeds) is not int or seeds < 1:
        raise ValueError("seeds must be positive")
    if opponent is not None and type(opponent) is not int:
        raise ValueError("opponent must be a live rival seat")
    rnd = next((r for r in MATCH_ROUNDS if r.label == obs.round and r.pvp), None)
    if rnd is None or obs.phase is None or obs.phase.kind != "pvp":
        raise ValueError("scouting requires a PvP planning observation")
    rivals = [p for p in obs.opponents if opponent is None or p.seat == opponent]
    if not rivals:
        raise ValueError("opponent must be a live rival seat")
    profile = SEASON if obs.season is not None else CLIENT
    schedule = damage_schedule(profile)
    result = []
    for p in rivals:
        if not all(isinstance(u, Piece) for u in (*obs.board, *p.board)):
            raise ValueError("scouting requires positioned pieces")
        counts = matchup_counts(
            obs.board,
            p.board,
            rnd.stage,
            seeds,
            (obs.phase.perks, ()),
            season=(obs.season, None) if obs.season is not None else None,
        )
        result.append({"opponent": p.seat, **matchup_odds(counts, schedule[rnd.stage])})
    fields = ("win_rate", "loss_rate", "draw_rate", "expected_hp_loss", "expected_opponent_hp_loss")
    # Opponent means use common random numbers. Do not pool them as independent trials.
    return {
        "profile": profile,
        **target_fields(profile),
        **({"rival_band": "unknown"} if obs.season is not None else {}),
        "seat": obs.seat,
        "round": obs.round,
        "seeds_per_opponent": seeds,
        "rival_perks": "unknown",
        "matchups": result,
        "uniform_mean": {k: sum(row[k] for row in result) / len(result) for k in fields},
    }
