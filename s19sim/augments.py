"""Recorded combat modifiers for a single opening. See docs/season.md for scope."""

from __future__ import annotations

from collections.abc import Sequence
from typing import TYPE_CHECKING

from .arena import DIST
from .formation import CELLS, COLUMNS
from .rules import GATED

if TYPE_CHECKING:
    from .duel import Unit


# The original research upgrades remain available when comparing a recorded
# forecast to a replay. Income and XP have no effect inside an isolated fight.
LEGACY = ("grant", "study", "savings", "armor", "vigor", "focus", "haste")
COMBAT = (
    "ascension",
    "partial_ascension",
    "boxing_lessons",
    "focused_fire",
    "group_hug",
    "group_hug_ii",
    "glass_cannon",
    "glass_cannon_ii",
    "tons_of_stats",
    "tons_of_stats_ii",
    "rare_collection",
    "plot_armor",
)
# Component grants happen before the recorded opening. No implicit gear.
OBSERVED = ("espresso", "cry_me_a_river")
KNOWN = frozenset(LEGACY + COMBAT + OBSERVED)
TIMED = frozenset(("ascension", "partial_ascension", "focused_fire", *OBSERVED))
Selections = tuple[Sequence[str], Sequence[str]]


def recorded_augments(row: dict) -> Selections:
    """Distinguish an unknown loadout (missing field) from a verified empty one (all unselected)."""

    def parse(side: str) -> tuple[str, ...]:
        entries = row.get(f"{side}_augments", [])
        if (
            not isinstance(entries, list)
            or len(entries) > 3
            or any(not isinstance(k, str) or k not in KNOWN for k in entries)
            or len(set(entries)) != len(entries)
        ):
            raise ValueError(f"expected up to three distinct supported {side} augments")
        return tuple(entries)

    return parse("left"), parse("right")


def apply_start(team: list[Unit], perks: Sequence[str], front_count: int) -> None:
    """Use each side's local deployment coordinates before any unit can move."""
    if not perks or all(k in LEGACY for k in perks):
        return
    front = sum(min(u.cell, 2 * CELLS - 1 - u.cell) >= CELLS - COLUMNS for u in team)
    rare = len({u.key for u in team if u.key in GATED}) if "rare_collection" in perks else 0
    stats = 4 * ("tons_of_stats" in perks) + 8 * ("tons_of_stats_ii" in perks)
    health = 11 * stats + 40 * rare + 30 * front * ("boxing_lessons" in perks)
    speed = stats + 3 * rare + 10 * ("espresso" in perks)
    adjacent = 7 * ("group_hug" in perks) + 10 * ("group_hug_ii" in perks)
    for u in team:
        if health:
            u.base_health += health
            u.maximum += health
            u.hp += health
            u.update_health(front_count)
        defenses = stats + 10 * ("plot_armor" in perks)
        if adjacent:
            defenses += adjacent * sum(DIST[u.cell][ally.cell] == 1 for ally in team)
        u.plot_armor = "plot_armor" in perks
        u.augment_signature = tuple(sorted(perks))
        u.guard += defenses
        u.resist += defenses
        u.damage_bonus += stats + 10 * ("focused_fire" in perks)
        u.potency += stats
        u.tempo += round(u.stats.speed * speed / 100)
        u.regen += "cry_me_a_river" in perks
        if u.key != 1 and stats:
            u.mana = min(u.cap, u.mana + stats)


def after_deployment(team: list[Unit], perks: Sequence[str]) -> None:
    """Scale current HP only after items and traits have established maximum HP."""
    amp = 16 * ("glass_cannon" in perks) + 25 * ("glass_cannon_ii" in perks)
    if amp:
        for u in team:
            if min(u.cell, 2 * CELLS - 1 - u.cell) < COLUMNS:
                u.hp = u.maximum * 80 // 100
                u.amp += amp


def tick(team: list[Unit], perks: Sequence[str], second: int) -> None:
    """Called once at each new whole second, before that tick's actions."""
    if second <= 0:
        return
    attack = 4 if second % 5 == 0 and "focused_fire" in perks else 0
    if second != 12 and not attack:
        return
    for u in team:
        if not u.hp:
            continue
        u.damage_bonus += attack
        if second == 12:
            u.amp += 35 * ("ascension" in perks) + 20 * ("partial_ascension" in perks)
            if "espresso" in perks:
                u.tempo += round(u.stats.speed * 0.30) - round(u.stats.speed * 0.10)
            if "cry_me_a_river" in perks:
                u.regen += 2
