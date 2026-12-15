"""Second-generation numerical resolver. The first profile stays replayable."""

from collections.abc import Sequence
from dataclasses import dataclass, replace
from functools import lru_cache, partial
from random import Random

from .arena import DIST, NEIGHBORS
from .bonuses import BODYGUARD, apply_team, expire_aura
from .duel import HZ, PRIORITY, Encounter, Event, Packet, Unit, _center, duel
from .estimates import SPECIAL, SPLIT_BUDGET, estimate
from .formation import COLUMNS
from .gear import Equip
from .groups import GROUPS
from .parameters import Effect, Role
from .skirmish import _step
from .timing import CLOCKS, DEFAULT_CLOCK


@lru_cache(maxsize=8192)
def _rank(pos: int, goal: int, reverse: bool) -> tuple[int, ...]:
    """Approach the front row first. Use lateral steps once there, on either side."""
    row = pos // COLUMNS
    rear = row < 3 if reverse else row > 4
    return tuple(
        sorted(
            NEIGHBORS[pos],
            key=lambda n: (
                DIST[n][goal],
                (n // COLUMNS == row) == rear,
                -n if reverse else n,
            ),
        )
    )


OVERTIME = 30 * HZ
LIMIT = OVERTIME + 15 * HZ


@dataclass(slots=True)
class State:
    attacks: int = 0
    casts: int = 0
    marked: int = -1
    until: int = 0
    charges: int = 0
    next_heal: int = 0
    last_heal: int = 0
    on_hit: int = 0
    tempo: int = 0


# A replacement consumes one charge per basic attack. Values are raw damage.
REPLACE = {
    36: (3, 200, (80, 120, 190)),
    54: (2, 125, (235, 350, 1800)),
    63: (3, 0, (175, 265, 2400)),
    86: (5, 100, (110, 165, 2000)),
}
# Exclude the max-HP component from the coefficient on AD-only attacks.
ATTACK_SCALING = frozenset((29, 36, 41, 53, 66, 67, 82, 87, 90, 92))
MAGIC_ON_HIT = {57: (45, 67, 500), 59: (50, 75, 500), 75: (60, 90, 1000)}


class RefinedEncounter(Encounter):
    clocks = CLOCKS
    additive_first_guard = False
    route = staticmethod(partial(_step, rank=_rank))
    limit = LIMIT
    overtime = OVERTIME

    def __init__(
        self,
        left: list[Unit],
        right: list[Unit],
        rng: Random,
        equipment: tuple[Equip, ...] = (),
        events: list[Event] | None = None,
    ):
        for u in left + right:
            u.overflow = 0
        self.heart_emblem = [False, False]
        super().__init__(left, right, rng, equipment, events)
        apply_team(left, additive_first_guard=self.additive_first_guard)
        apply_team(right, additive_first_guard=self.additive_first_guard)
        # Assign all random draws and simultaneous actions by initial local cell.
        # Keep deployment indices intact for callers, equipment, events and HP.
        self.sides = (
            sorted(self.sides[0], key=lambda i: self.units[i].cell),
            sorted(self.sides[1], key=lambda i: -self.units[i].cell),
        )
        self.order = (*self.sides[0], *self.sides[1])
        ties = [u.tie for u in self.units]
        for i, tie in zip(self.order, ties, strict=True):
            self.units[i].tie = tie
        self.state = [State() for _ in self.units]
        self.periodic = (
            self.order
            if any(u.key == 24 for u in self.units)
            else tuple(i for i in self.order if self.units[i].key in (5, 26, 81, 93))
        )
        for u in self.units:
            if u.key in (55, 92):
                u.no_mana_gain = True
                u.mana = u.fraction = 0
            if u.key == 81:
                u.regen += (10, 10, 40)[u.tier]

    def equip(self, e: Equip) -> None:
        if not self.units[e.index].hp:
            return
        super().equip(e)
        if e.item == "heartsteel" and not self.heart_emblem[self.side(e.index)]:
            self.heart_emblem[self.side(e.index)] = True
            for j in self.sides[self.side(e.index)]:
                self.units[j].extra_reduction += 3

    def eliminated(self, index: int) -> None:
        super().eliminated(index)
        target = self.units[index]
        if target.guard_aura and target.key in GROUPS[BODYGUARD]:
            self.refresh_aura(self.side(index))

    def refresh_aura(self, side: int) -> None:
        expire_aura([self.units[j] for j in self.sides[side]])

    @staticmethod
    def ability(key: int) -> Effect:
        # Moving heals into the periodic clock prevents front-loading an entire field.
        if key == 26:
            return replace(estimate(key), heal=(0, 0, 0))
        return estimate(key)

    def begin_cast(self, i: int, primary: int) -> bool:
        u = self.units[i]
        fraction = u.fraction
        first = super().begin_cast(i, primary)
        u.mana, u.fraction, u.overflow = u.overflow or 0, fraction, 0
        duration = self.clocks.get(u.key, DEFAULT_CLOCK)
        u.lock = self.now + duration.mana
        u.action_lock = self.now + duration.action
        return first

    def nearest(self, i: int, foes: Sequence[int]) -> list[int]:
        u = self.units[i]
        if u.reach != 1:
            return super().nearest(i, foes)
        x, y = _center(u.cell)

        def order(j: int):
            v = self.units[j]
            a, b = _center(v.cell)
            # A hex ring has corners. Among equally reachable melee targets
            # of equal priority, prefer the shorter center-to-center approach.
            radius = (x - a) ** 2 + 3 * (y - b) ** 2
            return DIST[u.cell][v.cell], PRIORITY.get(v.role, 1), radius, v.tie

        return sorted(foes, key=order)

    def ready(self, i: int) -> bool:
        u = self.units[i]
        if u.key == 55:
            return False
        if u.key == 92:
            return self.now >= (self.state[i].casts + 1) * 4 * HZ
        return not (u.flurry or self.state[i].charges) and self.now >= u.lock and super().ready(i)

    def counter_gain(self, i: int) -> int:
        return self.rng.randint(1, 4)

    def attack_packet(self, i: int, raw: int) -> Packet:
        u = self.units[i]
        state = self.state[i]
        state.attacks += 1
        if u.key == 55:
            count = (state.attacks - 1) % 4 + 1
            u.mana = 4 - count
            raw += (25, 38, 124)[u.tier] * min(3, count)
            if count == 4:
                u.action = "empowered"
                raw += (94, 141, 848)[u.tier]
        elif u.key == 92:
            u.mana = min(u.cap, u.mana + self.counter_gain(i))
        elif u.key == 42 and state.attacks % 3 == 0:
            self.queue(Packet(i, u.target, (123, 186, 300)[u.tier] * u.potency // 100, False))
        elif u.key == 73:
            raw += min(15, state.attacks // 4) * (9, 14, 200)[u.tier]
        elif u.key in MAGIC_ON_HIT:
            self.queue(Packet(i, u.target, MAGIC_ON_HIT[u.key][u.tier] * u.potency // 100, True))
        elif u.key == 85:
            total = (85, 130, 1337)[u.tier] * u.potency // 100
            for second in range(1, 16):
                self.queue(
                    Packet(i, u.target, total * second // 15 - total * (second - 1) // 15, True),
                    HZ * second,
                )
        if state.on_hit:
            self.queue(Packet(i, u.target, state.on_hit, True))
        if state.charges:
            u.action = "empowered"
            raw = REPLACE[u.key][2][u.tier]
            raw = raw * (u.potency if u.key == 86 else 100 + u.damage_bonus) // 100
            state.charges -= 1
            if not state.charges:
                u.timed_tempo -= state.tempo
                state.tempo = 0
        return Packet(i, u.target, raw, u.key == 86 and u.action == "empowered")

    @staticmethod
    def flight_ticks(distance: int) -> int:
        return (distance + 1) // 2

    def basic(self, i: int) -> None:
        u = self.units[i]
        if u.key == 93:
            return
        # Timed packets only. Follow-ups share the basic hit's travel time.
        self.flight = (
            self.flight_ticks(DIST[u.cell][self.units[u.target].cell]) if u.reach > 1 else 0
        )
        self.flurry = bool(u.flurry)
        # The measured six-shot window suppresses attack mana. The other
        # pulses become visible when the last empowered attack is launched.
        if self.flurry:
            u.no_mana_gain = True
        super().basic(i)
        self.flight = 0
        if self.flurry:
            u.no_mana_gain = False
            if not u.flurry:
                u.gain(u.deferred_mana, self.now)
                u.deferred_mana = 0

    flight = 0
    flurry = False

    def queue(self, hit: Packet, delay: int = 0) -> None:
        super().queue(hit, delay + self.flight)

    def strike(self, hit: Packet) -> None:
        if self.flurry:
            self.burst(hit, 0, 3)
        else:
            super().strike(hit)

    def burst(self, hit: Packet, delay: int, count: int) -> None:
        for index in range(count):
            raw = hit.raw * (index + 1) // count - hit.raw * index // count
            if raw:
                self.queue(hit._replace(raw=raw), delay + index)

    def spell_target(self, i: int, foes: list[int]) -> int:
        u = self.units[i]
        if u.key == 40:
            return max(foes, key=lambda j: (self.units[j].dealt, self.units[j].tie))
        if u.key == 59:
            return max(foes, key=lambda j: (DIST[u.cell][self.units[j].cell], self.units[j].tie))
        return super().spell_target(i, foes)

    @staticmethod
    def spell_budget(u: Unit, spell: Effect) -> int:
        if not spell.physical:
            return Encounter.spell_budget(u, spell)
        if u.key in ATTACK_SCALING:
            scale = u.attack * (100 + u.damage_bonus) // max(1, u.stats.ad[u.tier])
        else:
            # Mixed coefficients are estimates. Apply incremental AD once.
            scale = u.potency + u.damage_bonus
        return spell.power[u.tier] * scale // 100 + u.maximum * spell.health_power // 100

    def distribute(self, i: int, foes: list[int], primary: int, spell: Effect, power: int):
        u = self.units[i]
        state = self.state[i]
        if u.key in SPLIT_BUDGET:
            targets = self.targets(i, foes, primary, spell)
            portion, remainder = divmod(power, len(targets))
            for idx, j in enumerate(targets):
                yield j, portion + int(idx < remainder)
            return
        if u.key == 44:
            if state.marked == primary:
                power = power * 3 // 2
                state.marked = -1
            else:
                state.marked = primary
        elif u.key == 49:
            power = power * min(14, 6 + (state.casts - 1) * (4 if u.tier == 2 else 2)) // 6
        elif u.key == 66 and state.casts % 3 == 0:
            power = self.spell_budget(u, replace(spell, power=(610, 915, 4700)))
        elif u.key == 72 and self.units[primary].role == Role.TANK:
            power = power * 3 // 2
        elif u.key == 88 and (u.tier == 2 or state.casts % 5 == 0):
            power = (400, 640, 9999)[u.tier] * u.potency // 100
        yield from super().distribute(i, foes, primary, spell, power)

    def queue_spell(self, hit: Packet, delay: int) -> None:
        if not hit.raw:
            return
        u = self.units[hit.source]
        clock = self.clocks.get(u.key)
        if clock and clock.effect is not None:
            delay += clock.effect - round(self.ability(u.key).delay * HZ)
        if u.key == 7:
            self.burst(hit, delay, 3)
            return
        if u.key == 9:
            self.burst(hit, delay, 2)
            return
        if u.key == 6:
            hit = hit._replace(weaken=5 * HZ)
        elif u.key in (11, 68):
            hit = hit._replace(slow=4 * HZ)
        elif u.key == 15:
            hit = hit._replace(burn_seconds=4)
        self.queue(hit, delay)

    def _support(self, i: int) -> None:
        u = self.units[i]
        friends = self.available(self.side(i))
        target = min(
            friends, key=lambda j: (self.units[j].hp / self.units[j].maximum, self.units[j].tie)
        )
        ally = self.units[target]
        if self.state[i].casts % 2:
            buff = self.state[target]
            buff.until = self.now + 5 * HZ
            buff.on_hit = (20, 30, 45)[u.tier] * u.potency // 100
        else:
            ally.protect((175, 260, 395)[u.tier] * u.potency // 100, self.now)

    def cast(self, i: int, foes: list[int]) -> None:
        u = self.units[i]
        state = self.state[i]
        state.casts += 1
        if u.key in SPECIAL:
            self.begin_cast(i, u.target)
            u.action = "pulse"
        else:
            super().cast(i, foes)
        if u.key in REPLACE:
            count, percent, _ = REPLACE[u.key]
            u.timed_tempo -= state.tempo
            state.charges = count
            state.tempo = round(u.stats.speed * percent / 100)
            u.timed_tempo += state.tempo
        elif u.key in (5, 26):
            state.next_heal = self.now + HZ
            state.last_heal = self.now + (8 if u.key == 5 else 5) * HZ
        elif u.key == 24:
            self._support(i)
        elif u.key == 42:
            u.tempo += round(u.stats.speed * 0.15)
        elif u.key == 81:
            u.tempo += round(u.stats.speed * 0.3)
        elif u.key in (51, 90):
            power = ((340, 510, 2750) if u.key == 51 else (650, 1000, 3000))[u.tier]
            for j in foes:
                self.queue(Packet(i, j, power * u.potency // (100 * len(foes)), True), 2)
        elif u.key == 93:
            friends = self.available(self.side(i))
            for j in friends:
                self.units[j].protect(
                    (300, 650, 99999)[u.tier] * u.potency // (100 * len(friends)), self.now
                )

    def _periodic(self, i: int, now: int) -> None:
        u = self.units[i]
        state = self.state[i]
        if state.until and now >= state.until:
            state.on_hit = state.until = 0
        if state.next_heal == now and now <= state.last_heal:
            state.next_heal += HZ
            if u.key == 5:
                u.restore((35, 45, 60)[u.tier] * u.potency // 100 + u.maximum // 100, now)
            elif u.key == 26:
                u.restore((100, 130, 225)[u.tier] * u.potency // 100, now)
                for j in self.available(self.side(i)):
                    if j != i and DIST[u.cell][self.units[j].cell] <= 2:
                        self.units[j].restore((20, 30, 50)[u.tier] * u.potency // 100, now)
        if u.key == 81 and now % HZ == 0:
            for j in self.available(1 - self.side(i)):
                if DIST[u.cell][self.units[j].cell] <= 1:
                    self.queue(Packet(i, j, (120, 180, 1500)[u.tier] * u.potency // 100, True))
        elif u.key == 93 and now % (3 * HZ) == 0:
            u.gain((30, 30, 100)[u.tier] * 100, now)
            for j in self.nearest(i, self.available(1 - self.side(i)))[: (3, 3, 10)[u.tier]]:
                self.queue(Packet(i, j, (120, 180, 1000)[u.tier] * u.potency // 100, True))
            allies = sorted(
                self.available(self.side(i)), key=lambda j: self.units[j].hp / self.units[j].maximum
            )
            for j in allies[: (2, 2, 5)[u.tier]]:
                self.units[j].protect((40, 65, 9999)[u.tier] * u.potency // 100, now)

    def overtime_damage(self, raw: int) -> int:
        return self.overtime_scale(raw)

    def step(self, now: int) -> None:
        self.now = now
        if now > OVERTIME and (now - OVERTIME - 1) % HZ == 0:
            self.speed_bonus = 10 * (1 + (now - OVERTIME - 1) // HZ)
            for u in self.units:
                u.sustain = max(30, 100 - self.speed_bonus)
        for i in self.periodic:
            u = self.units[i]
            if u.hp and u.recovery_until <= now:
                self._periodic(i, now)
        super().step(now)


duel_v2 = partial(duel, engine=RefinedEncounter)
