"""Headless v3 experiment. Randomness and simultaneous effects have explicit owners."""

from functools import partial
from random import Random

from .baseline import KDA_REDUCTION
from .bonuses import apply_kda
from .duel import HZ, Event, Packet, Unit, duel
from .formation import CELLS
from .gear import Equip
from .parameters import Effect
from .refined import RefinedEncounter
from .stats import CLIENT_TABLE


class OrderedEncounter(RefinedEncounter):
    """A seeded model of unresolved ties. No knowledge of later observations."""

    kda_reduction = 0

    @staticmethod
    def fighter_percent(stage: int) -> int:
        # Published for stages 2..6 in 15.4. Clamp outside that observed range.
        return (5, 10, 20, 30, 30)[min(6, max(2, stage)) - 2]

    @staticmethod
    def flight_ticks(distance: int) -> int:
        # Coarse impact window for ranged basics. D2's first visible impact
        # follows the mana change by about 0.34 s at five starting hexes.
        return (distance + 4) // 5

    def __init__(
        self,
        left: list[Unit],
        right: list[Unit],
        rng: Random,
        equipment: tuple[Equip, ...] = (),
        events: list[Event] | None = None,
    ):
        super().__init__(left, right, rng, equipment, events)
        # The locally smaller opening gets the first stream. Never use equipment
        # scheduled for later in the fight to choose this orientation.
        self.flip = self._opening(1, equipment) < self._opening(0, equipment)
        self.slot = tuple(self._local(u.cell, self.flip) for u in self.units)
        self.seed = rng.getrandbits(128) << 16
        self.movement = self._stream(2)
        self.impacts = self._stream(3)
        ties = self._stream(4)
        for i in sorted(self.order, key=self.slot.__getitem__):
            self.units[i].tie = ties.random()
        self.rolls: dict[tuple[int, int], Random] = {}
        self.batch = False
        self.heals: list[tuple[Packet, int]] = []
        self.aura_changes: set[int] = set()
        self.focus: dict[int, int] = {}
        if self.kda_reduction:
            for team in (left, right):
                apply_kda(team, self.kda_reduction)

    @staticmethod
    def _local(cell: int, flip: bool) -> int:
        return 2 * CELLS - 1 - cell if flip else cell

    def _opening(self, side: int, equipment: tuple[Equip, ...]) -> tuple:
        initial = {e.index: [] for e in equipment if e.tick == 0}
        for e in equipment:
            if not e.tick:
                initial[e.index].append((e.item, e.gold))
        return tuple(
            (
                self._local(u.cell, bool(side)),
                u.key,
                u.tier,
                u.maximum,
                u.attack,
                u.guard,
                u.resist,
                u.tempo,
                u.potency,
                u.crit,
                u.mana,
                u.stacking_speed,
                u.instrument,
                u.damage_bonus,
                u.amp,
                u.regen,
                u.mana_on_hit,
                tuple(initial.get(i, ())),
                u.augment_signature,
            )
            for i in self.sides[side]
            for u in (self.units[i],)
        )

    def _stream(self, channel: int, slot: int = 0) -> Random:
        return Random(self.seed | (channel << 8) | slot)

    def _actor_stream(self, i: int, channel: int) -> Random:
        stream = self.rolls.get((i, channel))
        if stream is None:
            stream = self.rolls[i, channel] = self._stream(channel, self.slot[i])
        return stream

    def counter_gain(self, i: int) -> int:
        return self._actor_stream(i, 1).randint(1, 4)

    def critical(self, i: int, *, spell: bool = False) -> bool:
        return self._actor_stream(i, 6 if spell else 5).randrange(100) < self.units[i].crit

    def begin_cast(self, i: int, primary: int) -> bool:
        first = super().begin_cast(i, primary)
        u = self.units[i]
        if u.key == 2:
            # B1: the next normal attack starts a fresh cycle. Preserve the
            # mana carry, but do not earn another attack during the two hits.
            u.charge = 0
            u.action_lock = u.lock = self.now + HZ
        return first

    def emit_spell(self, i: int, foes: list[int], primary: int, spell: Effect, power: int) -> None:
        u = self.units[i]
        if u.key != 2:
            super().emit_spell(i, foes, primary, spell, power)
            return
        # The area portion is not a fixed 33% at all star levels. Split the
        # already scaled total so that a crit and integer rounding apply once.
        splash = power * (120, 180, 285)[u.tier] // spell.power[u.tier]
        if splash:
            for j in self.targets(i, foes, primary, spell):
                self.queue(Packet(i, j, splash, True))
        finisher = power - splash
        if finisher:
            self.queue(Packet(i, primary, finisher, True), 3)

    def settle_moves(self, moves: dict[int, list[int]]) -> None:
        for dest in sorted(moves, reverse=self.flip):
            choices = moves[dest]
            if len(choices) == 1:
                winner = choices[0]
            else:
                winner = self.movement.choice(sorted(choices, key=self.slot.__getitem__))
            u = self.units[winner]
            u.cell = dest
            u.action = "move"

    def heal_from_hit(self, hit: Packet, actual: int) -> None:
        if not self.batch:
            super().heal_from_hit(hit, actual)
        else:
            u = self.units[hit.source]
            if actual and (hit.lifesteal or u.omnivamp or u.missing_vamp):
                self.heals.append((hit, actual))

    def refresh_aura(self, side: int) -> None:
        if self.batch:
            self.aura_changes.add(side)
        else:
            super().refresh_aura(side)

    def attackers(self, target: int) -> int:
        return self.focus[target] if self.batch else super().attackers(target)

    def settle_hits(self, hits: list[Packet]) -> None:
        if len(hits) < 2:
            return super().settle_hits(hits)
        # Keep a source's own packets in launch order. Order different sources
        # independently of which player was iterated first. Preserve defenses
        # through this batch, then restore HP only to surviving attackers.
        sources = sorted({h.source for h in hits}, key=self.slot.__getitem__)
        if len(sources) > 1:
            self.impacts.shuffle(sources)
            priority = {source: n for n, source in enumerate(sources)}
            hits = sorted(hits, key=lambda h: priority[h.source])
        for i, u in enumerate(self.units):
            if u.scaling_armor:
                self.focus[i] = super().attackers(i)
        self.batch = True
        super().settle_hits(hits)
        self.batch = False
        for side in self.aura_changes:
            super().refresh_aura(side)
        for hit, actual in self.heals:
            super().heal_from_hit(hit, actual)
        self.heals.clear()
        self.aura_changes.clear()
        self.focus.clear()


class ClientEncounterV3(OrderedEncounter):
    """Pinned balance assumptions shared by full matches and opening probes."""

    kda_reduction = KDA_REDUCTION


class ClientEncounter(ClientEncounterV3):
    """First guard breakpoint measured on the 19.1C deployment panels."""

    roster = CLIENT_TABLE
    additive_first_guard = True


duel_v3 = partial(duel, engine=OrderedEncounter)
duel_client_v3 = partial(duel, engine=ClientEncounterV3)
duel_client = partial(duel, engine=ClientEncounter)
