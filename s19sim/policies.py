"""Reproducible sanity checks. None of these heuristics are game rules."""

from collections.abc import Callable
from random import Random

from .combat import rating
from .player import END, INDEX, ROLL, XP_BUY, Action, Observation, Unit
from .rules import COST

Policy = Callable[[Observation], int]


def baseline(obs: Observation) -> int:
    """Fill slots, improve a unit, then invest excess gold."""
    reserve = 30 if obs.hp > 35 else 0
    if obs.bench:
        best = max(range(len(obs.bench)), key=lambda i: rating(obs.bench[i]))
        if len(obs.board) < obs.level:
            return INDEX[Action("field", best)]
        worst = min(range(len(obs.board)), key=lambda i: rating(obs.board[i]))
        if rating(obs.bench[best]) > rating(obs.board[worst]):
            return INDEX[Action("swap", best, worst)]
    owned = obs.board + obs.bench
    offers = []
    for i, key in enumerate(obs.shop):
        if key is None:
            continue
        action = INDEX[Action("buy", i)]
        if action not in obs.legal:
            continue
        unit = Unit(key)
        pairs = owned.count(unit)
        if pairs == 2:
            return action
        if len(obs.board) < obs.level or (
            len(obs.bench) < 7
            and (pairs or rating(unit) > min(map(rating, obs.board)))
            and obs.gold - COST[key] >= reserve
        ):
            offers.append((pairs, rating(unit), action))
    if offers:
        return max(offers)[2]
    if XP_BUY in obs.legal and obs.gold >= reserve + 4:
        return XP_BUY
    if ROLL in obs.legal and obs.gold >= reserve + 2 and len(obs.bench) < 8:
        return ROLL
    return END


def make_policy(name: str, seed: int, seat: int) -> Policy:
    if name == "baseline":
        return baseline
    if name == "hold":
        return lambda obs: END
    if name == "random":
        rng = Random(f"{seed}/policy/{seat}")
        return lambda obs: END if rng.random() < 0.25 else rng.choice(obs.legal)
    raise ValueError(f"unknown policy {name}")
