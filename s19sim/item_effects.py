"""Conditional numerical effects for explicitly observed finished items.

Ranges use cells at impact time. Clocks are relative to equipping the item.
A short untargetable interval and the shield decay curve are assumptions.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import TYPE_CHECKING

from .arena import DIST

if TYPE_CHECKING:
    from .duel import Encounter, Packet, Unit


REACTIVE = frozenset(
    {
        "bloodthirster",
        "bramble",
        "deathblade",
        "deathcap",
        "edge_of_night",
        "evenshroud",
        "ionic_spark",
        "sterak",
        "radiant_sterak",
        "radiant_edge_of_night",
        "sunfire",
    }
)


@dataclass(slots=True)
class Reactions:
    items: set[str] = field(default_factory=set)
    bonus_ap: int = 0
    bonus_ad: int = 0
    defenses_until: int = 0
    retaliation: int = 0
    next_burn: int = 0
    decay_start: int = 0
    decay_initial: int = 0
    decay_ticks: int = 0
    decay_remaining: int = 0

    def install(self, u: Unit, name: str, now: int, hz: int) -> None:
        self.items.add(name)
        if name == "bramble":
            u.bonus_health_pct += 6
        elif name == "sunfire":
            u.bonus_health_pct += 8
            self.next_burn = now + 2 * hz
        elif name == "bloodthirster":
            u.omnivamp += 20
        elif name == "evenshroud":
            u.guard += 15
            u.resist += 15
            self.defenses_until = now + 15 * hz
        self.scale(u)

    def scale(self, u: Unit) -> None:
        # Multiply bonus points once. Remove this item's previous contribution
        # before recalculating after a team effect, Hand or Titan changes.
        if "deathcap" in self.items:
            u.potency -= self.bonus_ap
            self.bonus_ap = max(0, u.potency - 100) * 15 // 100
            u.potency += self.bonus_ap
        if "deathblade" in self.items:
            u.damage_bonus -= self.bonus_ad
            self.bonus_ad = max(0, u.damage_bonus) * 15 // 100
            u.damage_bonus += self.bonus_ad

    def tick(self, fight: Encounter, i: int, hz: int) -> None:
        u = fight.units[i]
        now = fight.now
        if self.defenses_until and now >= self.defenses_until:
            self.defenses_until = 0
            u.guard -= 15
            u.resist -= 15
        if self.decay_remaining:
            # A hit can remove part of the shield early. Never regenerate it.
            elapsed = now - self.decay_start
            lost = (
                self.decay_initial * elapsed // self.decay_ticks
                - self.decay_initial * (elapsed - 1) // self.decay_ticks
            )
            lost = min(self.decay_remaining, max(0, lost))
            u.shield -= lost
            self.decay_remaining -= lost
        if self.next_burn and now == self.next_burn:
            self.next_burn += 2 * hz
            foes = [
                fight.units[j]
                for j in fight.available(1 - fight.side(i))
                if DIST[u.cell][fight.units[j].cell] <= 2
            ]
            if foes:
                enemy = min(
                    foes,
                    key=lambda v: (
                        v.burn_source != -1 and v.burn_end >= now,
                        DIST[u.cell][v.cell],
                        v.tie,
                    ),
                )
                if enemy.burn_source == -1 or enemy.burn_end < now:
                    enemy.burn_next = now + hz
                enemy.burn_source = i
                enemy.burn_end = now + 10 * hz

    def react(self, fight: Encounter, hit: Packet, actual: int, hz: int) -> None:
        from .duel import Packet

        u = fight.units[hit.target]
        now = fight.now
        if "bramble" in self.items and hit.basic and now >= self.retaliation:
            self.retaliation = now + 2 * hz
            for j in fight.available(1 - fight.side(hit.target)):
                if DIST[u.cell][fight.units[j].cell] == 1:
                    # The current impact batch is closed. Queue for the next tick.
                    fight.queue(Packet(hit.target, j, 100, True, trigger="item"), 1)
        if not u.hp or not actual:
            return
        if ("sterak" in self.items or "radiant_sterak" in self.items) and 5 * u.hp <= 3 * u.maximum:
            radiant = "radiant_sterak" in self.items
            self.items.remove("radiant_sterak" if radiant else "sterak")
            self.decay_ticks = (6 if radiant else 4) * hz
            self.decay_initial = self.decay_remaining = u.received(
                (80 if radiant else 40) * u.maximum // 100
            )
            self.decay_start = now
            u.shield += self.decay_remaining
        if "bloodthirster" in self.items and 2 * u.hp <= u.maximum:
            self.items.remove("bloodthirster")
            u.omnivamp += 15
            shield = u.received(u.maximum // 4)
            u.reserved_shield += shield
            u.shield += shield
        if (
            "edge_of_night" in self.items or "radiant_edge_of_night" in self.items
        ) and 5 * u.hp <= 2 * u.maximum:
            radiant = "radiant_edge_of_night" in self.items
            self.items.remove("radiant_edge_of_night" if radiant else "edge_of_night")
            fight.cleanse(hit.target)
            u.restore((u.maximum - u.hp) * (100 if radiant else 15) // 100, now)
            u.recovery_until = now + hz
            for j in fight.sides[1 - fight.side(hit.target)]:
                if fight.units[j].target == hit.target:
                    fight.units[j].target = -1


def in_aura(fight: Encounter, target: int, item: str) -> list[int]:
    """Only the live, in-range bearers can project this effect."""
    cell = fight.units[target].cell
    return [
        j
        for j in fight.sides[1 - fight.side(target)]
        if (u := fight.units[j]).reactions
        and item in u.reactions.items
        and u.hp
        and u.recovery_until <= fight.now
        and DIST[cell][u.cell] <= 2
    ]
