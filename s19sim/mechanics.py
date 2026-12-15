"""Opt-in comparison engines for offline, patch-checked opening measurements.

These never read the observations being scored. Replays use the frozen engine.
"""

from dataclasses import replace
from fractions import Fraction
from random import Random
from types import MappingProxyType

from .approach import ApproachStudy
from .arena import DIST
from .baseline import DEFAULT_MODEL
from .duel import HEALTH_GROUP, HZ, SWING, Event, Packet, Unit
from .gear import BELT, Equip
from .groups import GROUPS
from .impact_study import BEAM, ImpactStudy
from .ordered import ClientEncounter
from .parameters import Role
from .timing import CLOCKS
from .timing_study import apply_duo_regen


class RecoveryStudy(ClientEncounter):
    """Test the two-member team point and the order of passive mana gains."""

    late_regen_roles = frozenset({Role.CASTER})
    additive_first_guard = True

    def __init__(
        self,
        left: list[Unit],
        right: list[Unit],
        rng: Random,
        equipment: tuple[Equip, ...] = (),
        events: list[Event] | None = None,
    ):
        super().__init__(left, right, rng, equipment, events)
        for team in (left, right):
            apply_duo_regen(team)
            front = {u.key for u in team if u.emblem_ready or u.key in GROUPS[HEALTH_GROUP]}
            for u in team:
                u.round_total_health = True
                u.update_health(len(front))

    def emergency_charges(self, target: Unit, lost: int) -> int:
        # A second observed gain followed recovery and another crossing.
        # A hit absorbed by the first shield cannot spend a second copy.
        return int((target.hp + lost) * 5 > target.maximum * 2)


class ReleaseStudy(RecoveryStudy):
    """Separate restored mana, first attack windup and actual damage frames."""

    # A modeling prior, not a value extracted from the executable.
    initial_charge = SWING * 70 // 100
    reset_caster_attack = True
    clocks = MappingProxyType(
        {
            **CLOCKS,
            7: CLOCKS[7]._replace(effect=2),
            25: CLOCKS[25]._replace(effect=4),
        }
    )

    def __init__(
        self,
        left: list[Unit],
        right: list[Unit],
        rng: Random,
        equipment: tuple[Equip, ...] = (),
        events: list[Event] | None = None,
    ):
        super().__init__(left, right, rng, equipment, events)
        for unit in self.units:
            unit.charge = self.opening_charge(unit)

    def opening_charge(self, unit: Unit) -> int:
        return self.initial_charge

    def begin_cast(self, i: int, primary: int) -> bool:
        first = super().begin_cast(i, primary)
        u = self.units[i]
        # Two visible resets of key 13 incremented the item counter even
        # without a basic launch. Do not grant another hit or attack mana.
        if u.key == 13 and not u.horn and u.flicker_attacks >= 0:
            self.stack_flicker(u)
        if self.reset_caster_attack and u.role == Role.CASTER:
            u.charge = self.initial_charge
        return first

    def can_charge(self, u: Unit) -> bool:
        return (
            not self.reset_caster_attack
            or u.role != Role.CASTER
            or u.action_lock is None
            or self.now >= u.action_lock
        )

    @staticmethod
    def flight_ticks(distance: int) -> int:
        return max(1, (distance + 2) // 3)


class CombinedStudy(ApproachStudy, ImpactStudy, ReleaseStudy):
    """Test all changes without injecting a route or future item."""


class CarryStudy(CombinedStudy):
    """Keep the original attack clock through a cast, changing only this choice."""

    reset_caster_attack = False


class NearbyStudy(CarryStudy):
    """Bound the second branch around its primary. The radius is a hypothesis."""

    secondary_radius = 3


class CompoundStudy(NearbyStudy):
    """Test multiplicative overtime for attack speed and damage only."""

    def overtime_scale(self, value: int) -> int:
        # Keep the same 10-point steps and healing, shield and CC penalties.
        # Apply one floor after all elapsed steps, never once per second.
        steps = self.speed_bonus // 10
        return value * 11**steps // 10**steps


class TimelineStudy(CompoundStudy):
    """Test per-grant overflow and contact order independently of replay data."""

    secondary_radius = None
    allocate_at_contact = True
    clocks = MappingProxyType(
        {
            **CompoundStudy.clocks,
            21: CLOCKS[21]._replace(effect=1),
            BEAM: CLOCKS[BEAM]._replace(effect=3),
        }
    )

    def __init__(
        self,
        left: list[Unit],
        right: list[Unit],
        rng: Random,
        equipment: tuple[Equip, ...] = (),
        events: list[Event] | None = None,
    ):
        for u in left + right:
            u.crossing_only = True
        super().__init__(left, right, rng, equipment, events)
        self.pending_mana: list[tuple[Unit, int]] = []
        self.residual = [Fraction() for _ in self.units]

    def damage_points(self, target: int, numerator: int, denominator: int) -> int:
        # Keep sub-HP loss with the recipient across changes in resistance.
        # A minimum-damage hit contributes one whole point and no debt.
        if numerator <= denominator:
            return 1
        amount = self.residual[target] + Fraction(numerator, denominator)
        points = int(amount)
        self.residual[target] = amount - points
        return points

    def attack_mana(self, i: int, hundredths: int) -> None:
        u = self.units[i]
        if u.role == Role.TANK:
            # Test incoming damage first when both sources cap the bar this tick.
            self.pending_mana.append((u, hundredths))
        else:
            super().attack_mana(i, hundredths)

    def step(self, now: int) -> None:
        super().step(now)
        for u, amount in self.pending_mana:
            if u.hp:
                u.gain(amount, now)
        self.pending_mana.clear()
        for i, u in enumerate(self.units):
            if u.first_cast and not self.state[i].attacks and (u.target < 0 or u.action == "move"):
                u.charge = self.opening_charge(u)


class CadenceStudy(TimelineStudy):
    """Timing and component replacement hypotheses from independent meter changes."""

    pulse_mana = False
    group_emergency_mana = True
    clocks = MappingProxyType(
        {
            **TimelineStudy.clocks,
            3: CLOCKS[3]._replace(effect=1),
            9: CLOCKS[9]._replace(mana=10, action=10, effect=2),
            18: CLOCKS[18]._replace(mana=4, action=4, effect=4),
            # First visible HP changes followed two resets by 0.60 and 0.57 s.
            20: CLOCKS[20]._replace(effect=2),
            32: CLOCKS[32]._replace(mana=9, action=9),
        }
    )

    def __init__(
        self,
        left: list[Unit],
        right: list[Unit],
        rng: Random,
        equipment: tuple[Equip, ...] = (),
        events: list[Event] | None = None,
    ):
        super().__init__(left, right, rng, equipment, events)
        self.locked_mana: dict[int, int] = {}

    def opening_charge(self, unit: Unit) -> int:
        if unit.key == 3:
            return SWING - unit.tempo // 2
        # The first incoming hit can complete a near-full bar during windup.
        return SWING * 65 // 100 if unit.key == 20 else super().opening_charge(unit)

    def equip(self, e: Equip) -> None:
        u = self.units[e.index]
        if not e.tick or not u.hp or e.item != "upgrade_belt":
            super().equip(e)
            return
        # Test removal preserving current HP (capped by the intermediate
        # maximum), followed by the full item's grant. Compute the temporary
        # maximum through the same trait rules without mutating the live team.
        team = (self.units[j] for j in self.sides[self.side(e.index)])
        count = len({a.key for a in team if a.emblem_ready or a.key in GROUPS[HEALTH_GROUP]})
        bare = replace(u, base_health=u.base_health - BELT.hp, maximum=u.maximum - BELT.hp)
        bare.update_health(count)
        missing = max(0, bare.maximum - u.hp)
        super().equip(e)
        u.hp = u.maximum - missing

    def begin_cast(self, i: int, primary: int) -> bool:
        first = super().begin_cast(i, primary)
        u = self.units[i]
        # Relative to an uninterrupted attack cycle, the dash saves about
        # half a tick and the two-stage projectile costs about one tick.
        if u.key == 3:
            u.charge += round(u.tempo / 2)
        elif u.key == 18:
            u.charge = max(0, u.charge - u.tempo)
        elif u.key == 20 and first and not self.state[i].attacks:
            u.charge = 0
        if u.key == 13 and not u.horn:
            # Four observed reset-to-attack gaps were close to 600 ms.
            # Round cumulative ticks up so rounding drift stays below one tick.
            n = max(1, self.state[i].casts)
            ticks = (n * 3 * HZ + 4) // 5 - ((n - 1) * 3 * HZ + 4) // 5
            u.action_lock = u.lock = self.now + ticks
        if u.mana and u.lock > self.now:
            self.locked_mana[i], u.mana = u.mana, 0
        return first

    def step(self, now: int) -> None:
        # The meter stays empty through the lock. Carry has already been
        # amplified at its source and must not go through gain() a second time.
        for i in tuple(self.locked_mana):
            u = self.units[i]
            if not u.hp or now >= u.lock:
                carry = self.locked_mana.pop(i)
                if u.hp:
                    u.mana = min(u.cap, u.mana + carry)
        super().step(now)

    def burst(self, hit: Packet, delay: int, count: int) -> None:
        if self.units[hit.source].key == 9 and count == 2:
            first = hit.raw // 2
            self.queue(hit._replace(raw=first), delay)
            self.queue(hit._replace(raw=hit.raw - first), delay + HZ // 2)
            return
        super().burst(hit, delay, count)

    def queue_spell(self, hit: Packet, delay: int) -> None:
        u = self.units[hit.source]
        if u.key == 13 and u.target >= 0:
            # All parts detonate together after traveling to the central target.
            delay = self.flight_ticks(DIST[u.cell][self.units[u.target].cell])
        super().queue_spell(hit, delay)

    def pulse_due(self, i: int) -> bool:
        if self.units[i].key == 45:
            return self.now % (HZ // 2) == 0
        return super().pulse_due(i)


class ProjectedStudy(CadenceStudy):
    """Compare a pre-mitigation threshold check, keeping actual shield use unchanged."""

    def emergency_ready(self, target: Unit, lost: int, raw: int) -> bool:
        projected = target.hp + lost - raw
        return target.hp > 0 and lost > 0 and projected * 5 <= target.maximum * 2


STUDIES = MappingProxyType(
    {
        "approach": ApproachStudy,
        "recovery": RecoveryStudy,
        "release": ReleaseStudy,
        "impact": ImpactStudy,
        "combined": CombinedStudy,
        "carry": CarryStudy,
        "nearby": NearbyStudy,
        "compound": CompoundStudy,
        "timeline": TimelineStudy,
        "cadence": CadenceStudy,
        "projected": ProjectedStudy,
    }
)


def select_study(model: str, study: str | None) -> type[ClientEncounter] | None:
    if study is None:
        return None
    if model != DEFAULT_MODEL:
        raise ValueError("combat studies require the client model")
    if study not in STUDIES:
        raise ValueError("unknown combat study")
    return STUDIES[study]
