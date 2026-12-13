"""Non-singleton group membership for the numeric profile. No combat effects."""

from collections.abc import Iterable

from .player import Token

GROUPS = (
    frozenset([0, 12, 15, 25, 36, 47, 52, 56, 61, 75]),  # 0
    frozenset([0, 5, 9, 20, 29, 40, 45, 61, 62, 81]),  # 1
    frozenset([1, 8, 22, 48, 57, 68, 79]),  # 2
    frozenset([1, 30, 37, 42, 63, 86]),  # 3
    frozenset([2, 26, 28, 30, 55, 62, 88]),  # 4
    frozenset([2, 3, 17, 36, 48, 66, 67, 92]),  # 5
    frozenset([3, 9, 18, 41, 51, 67, 73]),  # 6
    frozenset([4, 27, 38, 44, 66, 72]),  # 7
    frozenset([4, 6, 21, 26, 41, 47, 58]),  # 8
    frozenset([5, 13, 24, 32, 85]),  # 9
    frozenset([6, 7, 19, 39, 42, 49, 58, 71]),  # 10
    frozenset([7, 11, 18, 23, 55, 69, 84]),  # 11
    frozenset([7, 25, 38, 43, 51, 76]),  # 12
    frozenset([8, 11, 17, 45, 59, 63, 82]),  # 13
    frozenset([8, 10, 15, 19, 35, 38, 68, 70, 87]),  # 14
    frozenset([10, 14, 16, 29, 46, 54, 70, 84]),  # 15
    frozenset([12, 13, 16, 21, 34, 57, 59, 89]),  # 16
    frozenset([13, 14, 15, 22, 45, 60, 88]),  # 17
    frozenset([20, 35, 37, 69]),  # 18
    frozenset([21, 87]),  # 19
    frozenset([23, 34, 40, 92]),  # 20
    frozenset([23, 32, 44, 56, 65, 78]),  # 21
    frozenset([24, 28, 46, 48, 49, 53, 80, 91]),  # 22
    frozenset([27, 30, 39, 52, 54, 82]),  # 23
    frozenset([51, 58, 74]),  # 24
    frozenset([60, 83]),  # 25
    frozenset([64, 65, 76, 77]),  # 26
)
# Each row is (reward, minimum level, required total, sum stars, group indices).
# A unit belonging to both groups counts once. Upgrades replace weaker copies.
QUESTS = (
    (39, 3, 3, False, (10, 23)),
    (46, 3, 5, True, (15, 22)),
    (51, 7, 4, False, (6, 12)),
    (57, 7, 4, False, (2, 16)),
    (63, 7, 5, True, (13, 3)),
    (66, 7, 6, True, (7, 5)),
    (70, 7, 5, False, (15, 14)),
    (71, 3, 12, True, (10,)),
    (79, 3, 9, True, (2,)),
)


def group_counts(board: Iterable[Token]) -> tuple[int, ...]:
    """Number of distinct IDs in each group, suitable for observation features."""
    keys = {unit.key for unit in board}
    return tuple(len(keys & group) for group in GROUPS)


def board_unlocks(board: Iterable[Token], level: int) -> Iterable[int]:
    stars = {}
    for unit in board:
        stars[unit.key] = max(unit.stars, stars.get(unit.key, 0))
    for reward, minimum, target, weighted, groups in QUESTS:
        if level < minimum:
            continue
        eligible = stars.keys() & frozenset().union(*(GROUPS[i] for i in groups))
        total = sum(stars[k] for k in eligible) if weighted else len(eligible)
        if total >= target:
            yield reward
    if level >= 7 and sum(len(stars.keys() & GROUPS[i]) >= 2 for i in (1, 8, 14)) >= 2:
        yield 40
