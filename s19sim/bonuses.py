"""Public roster-level numerical priors for the v2 experiments.

Snapshot membership at deployment. A character counts at most once toward
each threshold. Choices, unlocks and any unobserved upgrade are excluded.
"""

from .duel import HEALTH_GROUP, Unit
from .groups import GROUPS, group_counts

SLAYER = 5
HEART = 6
BODYGUARD = 8
HYPER = 9
KDA = 10
PRODIGY = 12
SWIFT = 16


def apply_kda(team: list[Unit], reduction: int) -> None:
    """First breakpoint only. Count the highest star level of each natural member."""
    levels = {}
    for unit in team:
        if unit.key in GROUPS[KDA]:
            levels[unit.key] = max(levels.get(unit.key, 0), unit.stars)
    if sum(levels.values()) in (3, 4):
        for unit in team:
            if unit.key in levels:
                unit.cap = round(unit.cap * (100 - reduction) / 100)
                unit.mana = min(unit.mana, unit.cap)


def apply_team(team: list[Unit], *, additive_first_guard: bool = False) -> None:
    counts = group_counts(team)
    keys = {u.key for u in team}
    front = len({u.key for u in team if u.key in GROUPS[HEALTH_GROUP] or u.emblem_ready})
    members = keys & GROUPS[HEART]
    guards = counts[BODYGUARD]
    tier = min(3, counts[SLAYER] // 2)
    hyper = min(5, counts[HYPER])
    swift = len({u.key for u in team if u.swift_emblem or u.key in GROUPS[SWIFT]})
    for u in team:
        speed = health = 0
        if members:
            weight = 220 if len(members) == 7 and u.key in members else 100
            if u.solo_bias:
                # Single explicit bias only. Apply +150% to each active
                # member contribution, before flat and percentage scaling.
                if not u.health_bias or not 3 <= len(members) < 5:
                    raise ValueError("solo bias requires the single-choice breakpoint")
                weight = 250
            health += 75 * weight // 100 if 9 in members else 0
            if 3 in members:
                u.damage_bonus += 7 * weight // 100
            if 18 in members:
                u.crit += 10 * weight // 100
            if 41 in members:
                u.guard += 8 * weight // 100
                u.resist += 8 * weight // 100
            if 51 in members:
                u.potency += 7 * weight // 100
            if 67 in members:
                u.omnivamp += 5 * weight // 100
            if 73 in members:
                speed += 6 * weight // 100
        if tier and u.key in GROUPS[SLAYER]:
            speed += (0, 20, 35, 55)[tier]
            u.missing_vamp = (0, 8, 10, 12)[tier]
        if guards >= 2:
            u.guard_aura = (
                (22 if guards < 4 else 55 if guards < 6 else 105)
                if u.key in GROUPS[BODYGUARD]
                else 15
            )
            if additive_first_guard and guards < 4 and u.key in GROUPS[BODYGUARD]:
                # At the first breakpoint, test the member bonus in addition
                # to the team aura. Keep both in the same expiring modifier.
                u.guard_aura += 15
            u.guard += u.guard_aura
            u.resist += u.guard_aura
        if hyper >= 2 and u.key in GROUPS[HYPER]:
            health += (0, 0, 100, 150, 200, 350)[hyper]
            speed += (0, 0, 10, 15, 20, 33)[hyper]
        if swift >= 2:
            if counts[SWIFT] < 2:
                # Natural breakpoints already applied the team bonus in _side.
                u.tempo += round(u.stats.speed * 0.1)
            if u.swift_emblem or u.key in GROUPS[SWIFT]:
                u.swift = (5, 8, 15, 22)[min(5, swift) - 2]
        if counts[PRODIGY] in (4, 5) and u.key in GROUPS[PRODIGY]:
            u.regen += 1
        if health:
            u.base_health += health
            u.maximum += health
            u.hp += health
            u.update_health(front)
        if speed:
            u.tempo += round(u.stats.speed * speed / 100)


def expire_aura(team: list[Unit]) -> None:
    if any(u.hp and u.key in GROUPS[BODYGUARD] for u in team):
        return
    for u in team:
        u.guard -= u.guard_aura
        u.resist -= u.guard_aura
        u.guard_aura = 0
