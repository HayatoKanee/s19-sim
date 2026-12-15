"""An intentionally small synthetic contest for economy experiments."""

from collections.abc import Callable
from random import Random

from .groups import group_counts
from .player import Token
from .rules import COST, STAGE_DAMAGE

Board = tuple[Token, ...]
Contest = Callable[[Board, Board, int, Random], int]


def rating(unit: Token) -> int:
    return (4 + COST[unit.key]) * (1, 2, 4, 8)[unit.stars - 1]


def contest(left: Board, right: Board, stage: int, rng: Random) -> int:
    """Return signed damage, positive for a left win. This is a research proxy."""

    def score(board: Board) -> int:
        # Small, symmetric synthetic bonus for pairs and four distinct members.
        bonus = sum(min(2, count // 2) for count in group_counts(board))
        return (sum(map(rating, board)) + bonus) * rng.randint(85, 115)

    diff = score(left) - score(right)
    damage = STAGE_DAMAGE[stage] + 1 + min(9, abs(diff) // 800)
    if diff == 0:
        return rng.choice((-damage, damage))
    return damage if diff > 0 else -damage
