"""Numerical priors for previously unrepresented catalog keys.

These describe *aggregate* effects at each star level. They deliberately collapse
channels, multi-hit attacks, forms and secondary mechanics to a single budget.
See docs/combat.md for the distinction between coverage and validation.
"""

from .parameters import CUSTOM_KEYS, EFFECTS, Effect
from .stats import TABLE

# General projections of a damage budget or a defensive cast. Nearest counts
# include the primary. Area is a percentage, never a number of extra attacks.
PROJECTIONS = {
    18: Effect((230, 345, 530), physical=True, area=33),
    23: Effect((196, 294, 446), physical=True),
    25: Effect((300, 450, 675), area=53, nearest=2),
    31: Effect((550, 825, 1160), duration=3),
    32: Effect((300, 450, 680), physical=True, area=50, nearest=3),
    34: Effect((265, 400, 690), area=70, nearest=2),
    36: Effect((95, 145, 230), physical=True, area=100, heal=(80, 120, 160)),
    37: Effect((575, 880, 1375), physical=True, duration=3, area=24),
    39: Effect((230, 345, 550), area=39),
    40: Effect((120, 180, 300), shield=(300, 350, 550), shield_pct=10, stun=1),
    41: Effect((150, 225, 360), shield=(550, 650, 800), physical=True, stun=1.25),
    44: Effect((200, 300, 510), physical=True),
    46: Effect((350, 525, 850), area=31, nearest=2),
    47: Effect(shield=(550, 650, 800)),
    48: Effect((290, 450, 700), physical=True, delay=1),
    49: Effect((162, 240, 2400)),
    50: Effect((100, 150, 2500), heal=(285, 320, 2000), area=100, nearest=4, stun=1.5),
    51: Effect((315, 475, 2250)),
    52: Effect((320, 480, 2000), area=100, nearest=2),
    53: Effect((70, 105, 2800), physical=True, heal=(375, 435, 2400), heal_pct=12, area=100),
    56: Effect((784, 1184, 6080), physical=True, nearest=3, area=100, duration=2),
    57: Effect((180, 270, 2000), area=100, delay=4),
    58: Effect((350, 525, 37500), shield=(625, 775, 2000), nearest=3, area=100),
    59: Effect((125, 185, 2500), area=36),
    60: Effect((570, 870, 12000), nearest=3, area=100, duration=2),
    61: Effect(shield=(350, 400, 1000), shield_pct=10),
    62: Effect(
        (50, 75, 1000), heal=(320, 440, 2000), nearest=3, area=100, duration=3, lifesteal=100
    ),
    64: Effect((180, 270, 15000), heal=(400, 500, 2000), heal_pct=8, area=33, self_centered=True),
    65: Effect((780, 1200, 9960), physical=True, duration=2),
    66: Effect((180, 270, 1400), physical=True, area=100),
    67: Effect((420, 630, 10500), physical=True, nearest=3, area=100),
    68: Effect(
        (200, 310, 7400),
        heal=(475, 565, 2000),
        heal_pct=8,
        area=100,
        duration=4,
        self_centered=True,
    ),
    69: Effect((195, 295, 1500)),
    70: Effect((250, 375, 3500), heal=(475, 525, 2500), heal_pct=12, area=100, stun=0.5, delay=2),
    71: Effect((80, 120, 5999), physical=True, area=100, nearest=3),
    72: Effect((550, 835, 9999)),
    73: Effect((375, 565, 3300), physical=True, nearest=3, area=100),
    74: Effect(heal=(425, 475, 3000), heal_pct=10),
    75: Effect((870, 1375, 8000), area=10, delay=1),
    76: Effect((155, 250, 9999), nearest=3, area=100),
    77: Effect((505, 799, 24816), physical=True, stun=1),
    78: Effect((165, 250, 2245), physical=True, area=70, nearest=4),
    79: Effect((125, 188, 1000), nearest=4, area=100),
    80: Effect((600, 900, 8000), nearest=3, area=100),
    82: Effect((300, 470, 4000), physical=True),
    83: Effect((416, 624, 7800), shield=(650, 800, 2000), area=100, duration=4),
    84: Effect((600, 900, 6000)),
    85: Effect((460, 725, 13337)),
    87: Effect((650, 1000, 60000), physical=True, shield=(300, 400, 2500), area=27),
    88: Effect((110, 165, 999), nearest=3, area=100),
    89: Effect((930, 1410, 9000), physical=True, area=33, duration=2),
    90: Effect((550, 825, 2475), physical=True, nearest=28, area=100, stun=1),
    91: Effect((1000, 1680, 76800), nearest=3, area=100),
    92: Effect(
        (225, 350, 4000), physical=True, shield=(200, 300, 40000), area=100, self_centered=True
    ),
    93: Effect((1750, 2750, 9999999), nearest=28, area=100, stun=2),
}

# Periodic support, attack replacements, timers and attack counters in refined.py.
SPECIAL = {5, 24, 42, 54, 55, 63, 81, 86}
SPLIT_BUDGET = {56, 58, 60, 67, 80, 91, 93}
EXTRA_KEYS = PROJECTIONS.keys() | SPECIAL
if EXTRA_KEYS & (EFFECTS.keys() | CUSTOM_KEYS) or EXTRA_KEYS | EFFECTS.keys() | CUSTOM_KEYS != set(
    range(len(TABLE))
):
    raise ValueError("incomplete or overlapping numerical catalog")


def estimate(key: int) -> Effect:
    if key in CUSTOM_KEYS or key in SPECIAL:
        return Effect()
    return PROJECTIONS[key] if key in PROJECTIONS else EFFECTS[key]
