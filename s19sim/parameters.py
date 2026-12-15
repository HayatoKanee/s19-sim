"""Numerical hypotheses for the headless role experiment. See docs/combat.md."""

from dataclasses import dataclass
from enum import Enum, auto

from .stats import TABLE


class Role(Enum):
    TANK = auto()
    FIGHTER = auto()
    ASSASSIN = auto()
    CASTER = auto()
    MARKSMAN = auto()
    SPECIALIST = auto()


# Catalog keys are stable across the English and Chinese label files.
_ROSTER = {
    Role.TANK: (
        0,
        4,
        5,
        6,
        8,
        9,
        10,
        15,
        19,
        20,
        26,
        29,
        33,
        35,
        38,
        40,
        41,
        45,
        47,
        50,
        53,
        58,
        61,
        62,
        64,
        68,
        70,
        74,
        83,
    ),
    Role.FIGHTER: (2, 3, 17, 21, 27, 39, 48, 54, 66, 67, 72, 75, 77, 79, 80, 82, 87, 88, 90),
    Role.ASSASSIN: (36, 59, 71, 91),
    Role.CASTER: (
        7,
        11,
        14,
        18,
        22,
        23,
        24,
        25,
        28,
        30,
        31,
        32,
        37,
        43,
        44,
        46,
        49,
        51,
        52,
        60,
        65,
        69,
        76,
        78,
        84,
        85,
        89,
    ),
    Role.MARKSMAN: (12, 13, 16, 34, 42, 56, 57, 63, 73, 86),
    Role.SPECIALIST: (1, 55, 81, 92, 93),
}
if sorted(k for row in _ROSTER.values() for k in row) != list(range(len(TABLE))):
    raise ValueError("expected exactly one role per catalog key")
ROLE_BY_KEY = {k: role for role, row in _ROSTER.items() for k in row}


@dataclass(frozen=True, slots=True)
class Effect:
    """A reduced numerical envelope. Durations are in seconds."""

    power: tuple[int, int, int] = (0, 0, 0)
    physical: bool = False
    shield: tuple[int, int, int] = (0, 0, 0)
    heal: tuple[int, int, int] = (0, 0, 0)
    share: bool = False
    area: int = 0  # percent of primary damage to nearby secondary targets
    duration: int = 0  # periodic damage spread over this many seconds
    delay: float = 0.5
    stun: float = 0
    repeat: int = 0  # percent for one follow-up when lethal
    shield_pct: int = 0
    heal_pct: int = 0
    health_power: int = 0
    lifesteal: int = 0
    nearest: int = 0
    self_centered: bool = False
    gain_health: tuple[int, int, int] = (0, 0, 0)


# A multi-hit action is aggregated into one packet unless it has a duration.
# Shapes, delays and follow-ups are deliberately coarse for calibration.
EFFECTS = {
    0: Effect((90, 135, 200), heal=(230, 300, 350), gain_health=(280, 330, 400), stun=1.5),
    2: Effect((360, 540, 895), area=33, self_centered=True),
    3: Effect((120, 185, 285), physical=True, area=50),
    6: Effect((120, 180, 270), heal=(305, 375, 575), area=100),
    7: Effect((210, 315, 465)),
    9: Effect(physical=True, heal=(200, 210, 220), heal_pct=4, health_power=14),
    10: Effect(shield=(275, 350, 500), share=True, delay=0),
    11: Effect((275, 415, 660), physical=True, area=50),
    13: Effect((155, 235, 355), area=45),
    14: Effect((470, 705, 1200)),
    15: Effect((80, 120, 180), shield=(325, 375, 525), area=100),
    17: Effect((240, 360, 585), physical=True, area=50),
    20: Effect((120, 180, 270), heal=(300, 350, 550), area=50),
    21: Effect((200, 300, 480), lifesteal=20),
    22: Effect((440, 660, 1000), repeat=70, delay=1),
    26: Effect((150, 225, 350), heal=(500, 650, 1125), duration=5, area=100),
    27: Effect((240, 360, 545), physical=True, area=50),
    28: Effect((320, 480, 1160), area=50, duration=15),
    29: Effect(
        (100, 145, 240),
        physical=True,
        gain_health=(180, 230, 325),
        health_power=8,
        area=100,
        self_centered=True,
    ),
    30: Effect((350, 530, 790), physical=True),
    33: Effect((100, 150, 240), heal=(450, 575, 725), area=100, stun=1.25, nearest=4),
    35: Effect(
        (120, 180, 300),
        shield=(275, 325, 375),
        shield_pct=10,
        area=100,
        stun=1.5,
        self_centered=True,
    ),
    38: Effect((230, 345, 675), heal=(125, 150, 200)),
    43: Effect((419, 631, 1004), area=35, duration=2),
    45: Effect(heal=(275, 350, 475)),
}

# These use custom effects or attack counters, never the generic cast.
CUSTOM_KEYS = {1, 4, 8, 12, 16, 19}

# Fallback priors for keys with no measured spell. Kept separate so a report
# can distinguish a calibrated row from the role-only approximation.
_DEFAULTS = {
    Role.TANK: Effect((100, 150, 225), shield=(180, 270, 405)),
    Role.FIGHTER: Effect((180, 270, 405), physical=True, area=35),
    Role.ASSASSIN: Effect((220, 330, 495), physical=True),
    Role.CASTER: Effect((240, 360, 540), area=25),
    Role.MARKSMAN: Effect((180, 270, 405), physical=True),
    Role.SPECIALIST: Effect((150, 225, 340)),
}


def effect(key: int) -> Effect:
    return EFFECTS.get(key, _DEFAULTS[ROLE_BY_KEY[key]])
