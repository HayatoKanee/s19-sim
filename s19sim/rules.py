"""Numeric research profile. See docs/fidelity.md for provenance and approximations."""

from typing import NamedTuple

PROFILE = "s19.1-economy-v1"
TACTICAL = "s19.1-tactical-v1"
PROFILES = {"economy": PROFILE, "tactical": TACTICAL}
SEATS = 8
BENCH = 9
SHOP = 5
MAX_ACTIONS = 32
STAGE_DAMAGE = (0, 0, 2, 4, 6, 9, 12, 18, 30)
COST = (1,) * 15 + (2,) * 18 + (3,) * 16 + (4,) * 22 + (5,) * 19 + (7,) * 4
TIER = tuple(min(cost, 5) for cost in COST)
SUPPLY = tuple((30, 25, 18, 10, 9)[tier - 1] for tier in TIER)
GATED = frozenset(
    {
        5,
        16,
        24,
        26,
        28,
        30,
        31,
        32,
        39,
        40,
        46,
        47,
        50,
        51,
        56,
        57,
        62,
        63,
        64,
        66,
        70,
        71,
        72,
        73,
        75,
        76,
        77,
        79,
        82,
        84,
        85,
        88,
        90,
        91,
        92,
        93,
    }
)
OPEN = frozenset(range(len(COST))) - GATED
BY_TIER = tuple(tuple(i for i, t in enumerate(TIER) if t == n) for n in range(1, 6))
XP = {3: 6, 4: 10, 5: 20, 6: 36, 7: 60, 8: 68, 9: 68}
ODDS = {
    3: (75, 25, 0, 0, 0),
    4: (55, 30, 15, 0, 0),
    5: (45, 33, 20, 2, 0),
    6: (30, 40, 25, 5, 0),
    7: (16, 30, 43, 10, 1),
    8: (15, 20, 32, 30, 3),
    9: (10, 17, 25, 33, 15),
    10: (5, 10, 20, 40, 25),
}
AUGMENTS = {(2, 1), (3, 2), (4, 2)}


class Round(NamedTuple):
    stage: int
    number: int

    @property
    def pvp(self) -> bool:
        return self.number in (1, 2, 3, 5, 6)

    @property
    def label(self) -> str:
        return f"{self.stage}-{self.number}"


# Carousel is a gap between decision rounds. The horizon ends on the last PvP.
ROUNDS = tuple(Round(s, n) for s in range(2, 9) for n in (1, 2, 3, 5, 6, 7) if (s, n) != (8, 7))


def sale_price(key: int, copies: int) -> int:
    cost = COST[key]
    return copies * cost - int(cost > 1 and copies > 1)


def income(gold: int, streak: int) -> tuple[int, int]:
    """Total passive income and its interest component."""
    interest = min(5, gold // 10)
    bonus = sum(abs(streak) >= threshold for threshold in (3, 5, 6))
    return 5 + interest + bonus, interest
