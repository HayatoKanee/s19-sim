"""Numerical event model for opt-in season trials. See docs/season.md."""

from collections.abc import Sequence
from random import Random
from typing import NamedTuple

from .arena import DIST
from .bonuses import BODYGUARD, KDA
from .duel import HEALTH_GROUP, HZ, Event, Packet, Unit, duel
from .formation import CELLS, Piece
from .gear import Equip
from .groups import GROUPS
from .ordered import ClientEncounter
from .parameters import Effect
from .season_rules import (
    BEACH,
    CLASSICAL,
    IONIC,
    TRUE_DAMAGE,
    CombatTotals,
    RecordedSeason,
    SeasonState,
    choose_instruments,
    empowered_cells,
    strongest_43,
)


class SideRules(NamedTuple):
    classical: int
    ionic: int
    kda: int
    collab: frozenset[int]
    inspiration: int


def _deployment(team: list[Unit], members: tuple[int, ...]) -> SideRules:
    keys = {u.key for u in team}
    guards = len(keys & GROUPS[BODYGUARD])
    frontline = len({u.key for u in team if u.key in GROUPS[HEALTH_GROUP] or u.emblem_ready})
    music = sum(max(u.stars for u in team if u.key == key) for key in keys & GROUPS[KDA])
    guests = frozenset(keys.intersection((*members, 93))) if members else frozenset()
    classical = len(keys & CLASSICAL)
    fans = len({u.key for u in team if u.key in IONIC or u.ionic_emblem})
    life = 400 if fans >= 7 else 225 if fans >= 5 else 100 if fans >= 3 else 0
    beach = len(keys & BEACH)
    true_damage = len(keys & TRUE_DAMAGE)
    for u in team:
        if guards >= 4 and u.key in GROUPS[BODYGUARD]:
            # Extend the v4 deployment-panel interpretation to higher tiers.
            u.guard_aura += 15
            u.guard += 15
            u.resist += 15
        if classical >= 4 and u.key in CLASSICAL:
            u.amp += (35 if classical >= 6 else 20) - 8
        if life and (u.key in IONIC or u.ionic_emblem):
            u.base_health += life
            u.maximum += life
            u.hp += life
            u.update_health(frontline)
        if u.key in TRUE_DAMAGE and true_damage >= 3:
            u.bonus_true_pct = 30 if true_damage >= 5 else 18
        if beach >= 5 and u.instrument and u.key in BEACH:
            u.tempo += round(u.stats.speed * 0.45) - round(u.stats.speed * 0.25)
            u.instrument_mana = 9
        if u.key in GROUPS[KDA] and music >= 5:
            # The parent handles only the three- and four-star totals.
            u.cap = round(u.cap * (90 if music >= 10 else 92) / 100)
            u.mana = min(u.mana, u.cap)
            u.deployment_shield(15 if music >= 10 else 12, 8 * HZ)
        if u.key == 19:
            u.boost_percent += 12 * sum(
                a is not u and a.key in GROUPS[KDA] and a.stars >= 3 for a in team
            )
        if u.key == 4 and u.four_star:
            u.pulse = 50
        if u.key == 88:
            u.omnivamp += (30, 30, 100)[u.tier]
    inspiration = 22 if len(guests) >= 5 else 12 if len(guests) >= 3 else 0
    return SideRules(classical, fans, music, guests, inspiration)


class SeasonEncounter(ClientEncounter):
    track_impacts = True

    def __init__(
        self,
        left: list[Unit],
        right: list[Unit],
        rng: Random,
        equipment: tuple[Equip, ...] = (),
        events: list[Event] | None = None,
        *,
        collab: tuple[int, ...] = (),
        band_counts: tuple[int, int] = (0, 0),
        totals: tuple[CombatTotals, CombatTotals] | None = None,
        strongest: tuple[int | None, int | None] = (None, None),
        practice: bool = False,
    ):
        for team, count in zip((left, right), band_counts, strict=True):
            if count and any(u.key == 43 for u in team):
                for u in team:
                    u.potency += count * (6 if u.key == 43 else 3)
        super().__init__(left, right, rng, equipment, events)
        self.rules = (_deployment(left, collab), _deployment([] if practice else right, collab))
        self.totals = totals if totals is not None else (CombatTotals(), CombatTotals())
        self.strongest = strongest
        self.inspiration_hits = [0] * len(self.units)
        self.marked_until = [0] * len(self.units)
        self.toxin_until = [0] * len(self.units)
        self.music_speed = [0] * len(self.units)
        self.spell_crits: set[int] = set()
        self.infiltrators = tuple(
            sorted((i for i in self.order if self.units[i].key == 39), key=self.slot.__getitem__)
        )
        self.shrouded: set[int] = set()
        # This is a lower bound from the visible deployment. Sold units cannot
        # be reconstructed in a single-opening probe.
        self.three_stars = tuple(
            len({self.units[i].key for i in side if self.units[i].stars >= 3})
            for side in self.sides
        )
        for i in self.order:
            self._songs(i, 0)

    def _songs(self, i: int, now: int) -> None:
        music = self.rules[self.side(i)].kda
        u = self.units[i]
        if music < 5 or u.key not in GROUPS[KDA] or not u.hp:
            return
        period = 8 * HZ
        if now == period:
            # The first shield can have been consumed in part or in full.
            u.shield -= u.temporary_shield
            u.temporary_shield = 0
            u.deployment_shield(15 if music >= 10 else 12, 2 * period)
        if music >= 7 and now <= 2 * period:
            left = 0 if now == 2 * period else period - now % period
            speed = round(u.stats.speed * (0.5625 if music >= 10 else 0.45) * left / period)
            u.tempo += speed - self.music_speed[i]
            self.music_speed[i] = speed

    def _mark(self, target: int, seconds: int) -> None:
        u = self.units[target]
        if self.rules[1 - self.side(target)].classical < 2 or not u.hp:
            return
        end = self.now + seconds * HZ
        self.marked_until[target] = max(self.marked_until[target], end)
        u.weakened_until = max(u.weakened_until, end)

    def _inspire(self, index: int) -> None:
        side = self.side(index)
        rules = self.rules[side]
        u = self.units[index]
        if not rules.inspiration or u.key not in rules.collab:
            return
        self.inspiration_hits[index] += 1
        if self.inspiration_hits[index] % 8 == 0:
            self.totals[side].inspirations += 1
            u.damage_bonus += rules.inspiration
            u.potency += rules.inspiration

    def cleanse(self, index: int) -> None:
        super().cleanse(index)
        self.marked_until[index] = self.toxin_until[index] = 0
        for tick, hits in self.pending.items():
            self.pending[tick] = [
                h
                for h in hits
                if not (
                    h.target == index and self.units[h.source].key == 28 and h.trigger == "cast"
                )
            ]

    def on_impact(self, hit: Packet, actual: int, blocked: int) -> None:
        if not (actual or blocked):
            return
        i, j = hit.source, hit.target
        side = self.side(i)
        if i == self.strongest[side]:
            self.totals[side].damage43 += actual
        self._inspire(i)
        self._inspire(j)
        key = self.units[i].key
        if key == 2 and hit.trigger == "cast":
            self._mark(j, 8)
        elif key == 30 and hit.critical_hit:
            self._mark(j, 7)
        elif key == 55 and hit.trigger == "attack":
            self._mark(j, 4)
        elif key == 88 and hit.trigger == "cast":
            self._mark(j, 3)
        elif key == 26 and hit.trigger == "field" and self.units[j].maximum < self.units[i].maximum:
            self._mark(j, 1)

    def _clock(self, side: int, now: int) -> None:
        rules = self.rules[side]
        allies = self.sides[side]
        if rules.classical >= 2:
            tally = self.totals[side]
            previous = tally.captivated_ticks // (6 * HZ)
            # Credit the interval ending now, once per living target even when
            # several casters have extended the same mark.
            tally.captivated_ticks += sum(
                self.marked_until[j] >= now and self.units[j].hp > 0 for j in self.sides[1 - side]
            )
            gained = tally.captivated_ticks // (6 * HZ) - previous
            if gained:
                for j in allies:
                    if self.units[j].key in CLASSICAL:
                        self.units[j].amp += gained
        for i in allies:
            u = self.units[i]
            if not u.hp or u.recovery_until > now:
                continue
            if rules.kda >= 5:
                self._songs(i, now)
            if rules.ionic >= 3 and (u.key in IONIC or u.ionic_emblem) and now % (4 * HZ) == 0:
                self.totals[side].cheers += 1
                u.restore(u.maximum * 2 // 100, now)
                u.tempo += round(u.stats.speed * 0.07)
            if u.key == 62 and rules.classical >= 2 and now % (6 * HZ) == 0:
                eligible = [j for j in self.available(1 - side) if self.marked_until[j] <= now]
                if eligible:
                    self._mark(
                        max(
                            eligible,
                            key=lambda j: (DIST[u.cell][self.units[j].cell], self.units[j].tie),
                        ),
                        12,
                    )

    def _ambush(self, now: int) -> None:
        """Resolve opening landings in the seeded orientation, without overlapping."""
        if now == 1:
            occupied = {u.cell for u in self.units if u.hp}
            moves = []
            for i in self.infiltrators:
                side = self.side(i)
                u = self.units[i]
                foes = self.nearest(i, self.available(1 - side))
                if not foes:
                    continue
                u.target = foes[0]
                goal = self.units[u.target].cell
                landing = [c for c in range(2 * CELLS) if c not in occupied and DIST[c][goal] == 1]
                if landing:
                    # Prefer the far side of the target, then break ties in local order.
                    cell = min(
                        landing, key=lambda c: (-DIST[c][u.cell], self._local(c, bool(side)))
                    )
                    occupied.add(cell)
                    moves.append((i, cell))
            for i, cell in moves:
                self.units[i].cell = cell
        for i in self.infiltrators:
            u = self.units[i]
            active = (
                u.hp > 0
                and now < 15 * HZ
                and sum(self.units[j].hp > 0 for j in self.sides[self.side(i)] if j != i) >= 3
            )
            if active and i not in self.shrouded:
                u.extra_reduction += 50
                self.shrouded.add(i)
            if not active and i in self.shrouded:
                u.extra_reduction -= 50
                self.shrouded.remove(i)

    def aim(self, i: int, foes: list[int], occupied: set[int]) -> int | None:
        if self.shrouded:
            foes = [j for j in foes if j not in self.shrouded]
        return super().aim(i, foes, occupied)

    def step(self, now: int) -> None:
        self.now = now
        if self.infiltrators:
            self._ambush(now)
        for side in (0, 1):
            self._clock(side, now)
        super().step(now)

    def _periodic(self, i: int, now: int) -> None:
        u = self.units[i]
        state = self.state[i]
        if u.key == 26 and state.next_heal == now and now <= state.last_heal:
            # Evaluate distance on each pulse. Targets can enter or leave the field.
            damage = (30, 45, 70, 120)[u.stars - 1] * u.potency // 100
            self.trigger = "field"
            for j in self.available(1 - self.side(i)):
                if DIST[u.cell][self.units[j].cell] <= 2:
                    self.queue(Packet(i, j, damage, True))
            self.trigger = "effect"
        super()._periodic(i, now)

    @staticmethod
    def spell_budget(u: Unit, spell: Effect) -> int:
        if u.four_star and u.key in (2, 6, 7):
            return {2: 1525, 6: 460, 7: 825}[u.key] * u.potency // 100
        if u.key in (27, 30):
            ad, ap = (
                ((210, 315, 475), (30, 45, 70)) if u.key == 27 else ((310, 470, 700), (40, 60, 90))
            )
            return (ad[u.tier] * (100 + u.damage_bonus) + ap[u.tier] * u.potency) // 100
        return ClientEncounter.spell_budget(u, spell)

    def critical(self, i: int, *, spell: bool = False) -> bool:
        result = super().critical(i, spell=spell)
        if spell and self.units[i].key == 30:
            if result:
                self.spell_crits.add(i)
            else:
                self.spell_crits.discard(i)
        return result

    def emit_spell(self, i: int, foes: list[int], primary: int, spell: Effect, power: int) -> None:
        u = self.units[i]
        if u.key == 26:
            return  # _periodic resolves the field at its current location.
        if u.key == 2 and u.four_star:
            splash = power * 485 // 1525
            for j in self.targets(i, foes, primary, spell):
                self.queue(Packet(i, j, splash, True))
            self.queue(Packet(i, primary, power - splash, True), 3)
            return
        if u.key == 39:
            # Approximate the forward arc by adjacent cells touching both units.
            self.queue(Packet(i, primary, power, True, penetration=40), 2)
            splash = power * (90, 135, 215)[u.tier] // spell.power[u.tier]
            for j in foes:
                if (
                    j != primary
                    and DIST[u.cell][self.units[j].cell] <= 1
                    and DIST[self.units[primary].cell][self.units[j].cell] <= 1
                ):
                    self.queue(Packet(i, j, splash, True, penetration=40), 2)
            return
        if u.key == 31:
            # Approximate the channel using one packet per quarter second.
            for n in range(10):
                self.queue(Packet(i, primary, power * (n + 1) // 10 - power * n // 10, True), n + 1)
            stars = self.three_stars[self.side(i)]
            if stars:
                targets = self.nearest(i, foes)
                for n in range(6):
                    j = targets[n % len(targets)]
                    self.queue(
                        Packet(i, j, (20, 30, 45)[u.tier] * u.potency // 100, True), 1 + n * 10 // 6
                    )
            if stars >= 4:
                for j in foes:
                    self.queue(Packet(i, j, (45, 68, 100)[u.tier] * u.potency // 100, True))
            return
        if u.key == 28:
            self._toxin(i, foes, primary, power)
            return
        if u.key == 30:
            # Ten packets over one second. Preserve total budget including rounding.
            for n in range(10):
                damage = power * (n + 1) // 10 - power * n // 10
                self.queue(
                    Packet(i, primary, damage, False, critical_hit=i in self.spell_crits),
                    n * HZ // 10,
                )
            self.spell_crits.discard(i)
            return
        super().emit_spell(i, foes, primary, spell, power)

    def _toxin(self, i: int, foes: list[int], primary: int, power: int) -> None:
        target = self.units[primary]

        def priority(j: int) -> tuple:
            enemy = self.units[j]
            return self.toxin_until[j] > self.now, DIST[target.cell][enemy.cell], enemy.tie

        secondary = sorted((j for j in foes if j != primary), key=priority)[:2]
        for j in (primary, *secondary):
            self.toxin_until[j] = self.now + 15 * HZ
            self._mark(j, 6 if self.units[j].stars < self.units[i].stars else 3)
            amount = power if j == primary else power // 2
            for n in range(15):
                raw = amount * (n + 1) // 15 - amount * n // 15
                self.queue(Packet(i, j, raw, True), n * HZ)


def instrument_effects(
    board: Sequence[Piece], cells: Sequence[int], offset: int
) -> tuple[Equip, ...]:
    enabled = empowered_cells(board, cells)
    return tuple(
        Equip(0, i, "instrument") for i, u in enumerate(board, offset) if u.cell in enabled
    )


def duel_season(
    left: tuple[Piece, ...],
    right: tuple[Piece, ...],
    stage: int,
    rng: Random,
    *,
    season: tuple[SeasonState, SeasonState | None] | None = None,
    totals: tuple[CombatTotals, CombatTotals] | None = None,
    equipment: tuple[Equip, ...] = (),
    practice: bool = False,
    recorded: RecordedSeason | None = None,
    **kwargs,
):
    """Use automatic placement only for simulated matches and their own replays.

    An isolated recording supplies its own observed tiles through equipment.
    Unknown Collab and band membership confer no bonus in those probes.
    """
    if season is not None and recorded is not None:
        raise ValueError("cannot mix replay and recorded season settings")
    members, bands = recorded or RecordedSeason()
    if season is not None:
        a, b = season
        members = a.collab
        if b is not None and b.collab != members:
            raise ValueError("different lobby groups in one fight")
        bands = (len(a.band), len(b.band) if b else 0)
        equipment += instrument_effects(left, choose_instruments(left), 0)
        if not practice:
            equipment += instrument_effects(right, choose_instruments(right), len(left))
    other = strongest_43(right)
    options = {
        "collab": members,
        "band_counts": bands,
        "totals": totals,
        "practice": practice,
        "strongest": (strongest_43(left), None if other is None else len(left) + other),
    }
    return duel(
        left,
        right,
        stage,
        rng,
        engine=SeasonEncounter,
        engine_options=options,
        equipment=equipment,
        **kwargs,
    )
