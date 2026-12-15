"""Numeric research profile. See docs/fidelity.md for provenance and approximations."""

from typing import NamedTuple

from .baseline import CLIENT, CLIENT_V3, CURRENT_PROFILES, DEFAULT_MODEL, SEASON

PROFILE = "s19.1-economy-v1"
TACTICAL = "s19.1-tactical-v1"
TACTICAL_V2 = "s19.1-tactical-v2"
FULL_MATCH_V1 = "s19.1-full-match-v1"
CHEAP_LEVELS_V1 = "s19.1b-cheaper-levels-v1"
FULL_MATCH = "s19.1-full-match-v2"
CHEAP_LEVELS = "s19.1b-cheaper-levels-v2"
ROLES = "s19.1-roles-v1"
ROLES_CHEAP = "s19.1b-roles-cheaper-v1"
ROLES_V2 = "s19.1-roles-v2"
ROLES_CHEAP_V2 = "s19.1b-roles-cheaper-v2"
ROLES_V3 = "s19.1-roles-v3"
ROLES_CHEAP_V3 = "s19.1b-roles-cheaper-v3"
ORDERED_PROFILES = (ROLES_V3, ROLES_CHEAP_V3, CLIENT_V3, *CURRENT_PROFILES)
REFINED_PROFILES = (ROLES_V2, ROLES_CHEAP_V2, *ORDERED_PROFILES)
ROLE_PROFILES = (ROLES, ROLES_CHEAP, *REFINED_PROFILES)
MATCH_PROFILES = (FULL_MATCH, CHEAP_LEVELS, FULL_MATCH_V1, CHEAP_LEVELS_V1, *ROLE_PROFILES)
PROFILES = {
    DEFAULT_MODEL: CLIENT,
    "season": SEASON,
    "client-v3": CLIENT_V3,
    "economy": PROFILE,
    "tactical": TACTICAL,
    "tactical-v2": TACTICAL_V2,
    "full-match": FULL_MATCH,
    "cheaper-levels": CHEAP_LEVELS,
    "full-match-v1": FULL_MATCH_V1,
    "cheaper-levels-v1": CHEAP_LEVELS_V1,
    "roles": ROLES,
    "roles-cheaper": ROLES_CHEAP,
    "roles-v2": ROLES_V2,
    "roles-cheaper-v2": ROLES_CHEAP_V2,
    "roles-v3": ROLES_V3,
    "roles-cheaper-v3": ROLES_CHEAP_V3,
}
BOARD_PROFILES = (TACTICAL, TACTICAL_V2, *MATCH_PROFILES)
SEATS = 8
BENCH = 9
SHOP = 5
MAX_ACTIONS = 32
STAGE_DAMAGE = (0, 0, 2, 4, 6, 9, 12, 18, 30)
# The updated schedule applies only to player fights in the new full-match profiles.
PVP_DAMAGE = (0, 0, 2, 6, 7, 10, 12, 17, 150)


def damage_schedule(profile: str) -> tuple[int, ...]:
    return PVP_DAMAGE if profile in (FULL_MATCH, CHEAP_LEVELS, *ROLE_PROFILES) else STAGE_DAMAGE


def player_loss(base: int, enemy_survivors: int, *, draw: bool = False) -> int:
    """A draw costs base damage. Otherwise zero enemy survivors means a win."""
    if draw:
        return base
    return base + enemy_survivors if enemy_survivors else 0


COST = (1,) * 15 + (2,) * 18 + (3,) * 16 + (4,) * 22 + (5,) * 19 + (7,) * 4
TIER = tuple(min(cost, 5) for cost in COST)
SUPPLY = tuple((30, 25, 18, 10, 9)[tier - 1] for tier in TIER)
GATED = frozenset(
    {
        5,
        16,
        24,
        30,
        31,
        32,
        39,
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
# Only archived profiles use the original 36-key filter.
LEGACY_GATED = GATED | {26, 28, 40, 46}


def gated_for(profile: str) -> frozenset[int]:
    return GATED if profile in CURRENT_PROFILES else LEGACY_GATED


BY_TIER = tuple(tuple(i for i, t in enumerate(TIER) if t == n) for n in range(1, 6))
XP = {3: 6, 4: 10, 5: 20, 6: 36, 7: 60, 8: 68, 9: 68}
OPENING_XP = {1: 2, 2: 2, **XP}
# Alternate XP thresholds observed in one Cheaper Levels recording, levels 2–9.
DISCOUNT_XP = {level: max(2, amount - 2) for level, amount in OPENING_XP.items()}


def thresholds(profile: str) -> dict[int, int]:
    if profile in (CHEAP_LEVELS, CHEAP_LEVELS_V1, ROLES_CHEAP, ROLES_CHEAP_V2, ROLES_CHEAP_V3):
        return DISCOUNT_XP
    return OPENING_XP if profile in MATCH_PROFILES else XP


ODDS = {
    2: (100, 0, 0, 0, 0),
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
        return self.stage > 1 and self.number in (1, 2, 3, 5, 6)

    @property
    def draft(self) -> bool:
        return self.number == (1 if self.stage == 1 else 4)

    @property
    def label(self) -> str:
        return f"{self.stage}-{self.number}"


# Carousel is a gap between decision rounds. The horizon ends on the last PvP.
ROUNDS = tuple(Round(s, n) for s in range(2, 9) for n in (1, 2, 3, 5, 6, 7) if (s, n) != (8, 7))
MATCH_ROUNDS = tuple(Round(1, n) for n in range(1, 5)) + tuple(
    Round(s, n) for s in range(2, 9) for n in range(1, 8) if (s, n) != (8, 7)
)


def sale_price(key: int, copies: int) -> int:
    cost = COST[key]
    return copies * cost - int(cost > 1 and copies > 1)


def income(gold: int, streak: int) -> tuple[int, int]:
    """Total passive income and its interest component."""
    interest = min(5, gold // 10)
    bonus = sum(abs(streak) >= threshold for threshold in (3, 5, 6))
    return 5 + interest + bonus, interest
