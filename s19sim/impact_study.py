"""Experimental packet allocation. Resolve moving recipients at impact time."""

from .approach import RADII
from .arena import DIST
from .duel import CENTERS, HZ, Packet
from .ordered import ClientEncounter
from .parameters import Effect

LINE = (3, 20)
STREAM = 7
BEAM = 25
FIELD = 37
FIELD_DIRECT = (155, 235, 370)
PULSES = 6


class _Pulse(Packet):
    """One shared budget, before the per-recipient defense calculations."""

    __slots__ = ()


class _Beam(Packet):
    """The primary budget in flight, before choosing either recipient."""

    __slots__ = ()


class ImpactStudy(ClientEncounter):
    """Compare geometric packet allocation with the historical aggregate effects."""

    secondary_radius: int | None = None
    allocate_at_contact = False

    def distribute(self, i: int, foes: list[int], primary: int, spell: Effect, power: int):
        u = self.units[i]
        origin = u.cell
        anchor = self.units[primary].cell
        if u.key in LINE and DIST[origin][anchor] == 1:
            # Extend the adjacent direction by one cell. No lateral splash.
            x, y = CENTERS[origin]
            a, b = CENTERS[anchor]
            yield primary, power
            for j in foes:
                if CENTERS[self.units[j].cell] == (2 * a - x, 2 * b - y):
                    yield j, power
            return
        if u.key == BEAM:
            # Re-ranking the whole group here can discard the locked primary.
            secondary_power = power * 8 // 15
            if self.allocate_at_contact and len(foes) == 1:
                yield primary, power + secondary_power
                return
            yield primary, power
            others = [
                j
                for j in foes
                if j != primary
                and (
                    self.secondary_radius is None
                    or DIST[anchor][self.units[j].cell] <= self.secondary_radius
                )
            ]
            if others:
                secondary = min(
                    others,
                    key=lambda j: (RADII[origin][self.units[j].cell], self.units[j].tie),
                )
                yield secondary, secondary_power
            return
        yield from super().distribute(i, foes, primary, spell, power)

    def queue_spell(self, hit: Packet, delay: int) -> None:
        if self.units[hit.source].key == STREAM:
            # Test reacquisition of a lost target for outstanding streams.
            hit = hit._replace(tracking=True)
        super().queue_spell(hit, delay)

    def emit_spell(self, i: int, foes: list[int], primary: int, spell: Effect, power: int) -> None:
        u = self.units[i]
        if u.key == BEAM and self.allocate_at_contact:
            self.queue_spell(_Beam(i, primary, power, True), round(spell.delay * HZ))
            return
        if u.key != FIELD:
            super().emit_spell(i, foes, primary, spell, power)
            return
        # Three observed release-to-contact intervals were about one second.
        # Split the already scaled budget, including the remainder, exactly once.
        direct = power * FIELD_DIRECT[u.tier] // spell.power[u.tier]
        self.queue(Packet(i, primary, direct, False, tracking=True), HZ)
        field = power - direct
        for n in range(PULSES):
            amount = field * (n + 1) // PULSES - field * n // PULSES
            if amount:
                self.queue(_Pulse(i, primary, amount, False), HZ + n * HZ // 2)

    def resolve(self, hit: Packet) -> None:
        if isinstance(hit, _Beam):
            foes = self.available(self.side(hit.target))
            if not foes:
                return
            i = hit.source
            anchor = hit.target if hit.target in foes else self.nearest(i, foes)[0]
            # Freeze both recipients before the first hit can remove either one.
            parts = tuple(self.distribute(i, foes, anchor, self.ability(BEAM), hit.raw))
            for j, amount in parts:
                super().resolve(hit._replace(target=j, raw=amount))
            return
        if not isinstance(hit, _Pulse):
            super().resolve(hit)
            return
        foes = self.available(self.side(hit.target))
        if not foes:
            return
        center = self.units[hit.target].cell
        if hit.target not in foes:
            # Movement after a death is inferred. Test relocation to the
            # closest remaining unit, without looking at future positions.
            nearest = min(
                foes, key=lambda j: (RADII[center][self.units[j].cell], self.units[j].tie)
            )
            center = self.units[nearest].cell
        recipients = [j for j in foes if DIST[center][self.units[j].cell] <= 1]
        share, remainder = divmod(hit.raw, len(recipients))
        for position, j in enumerate(recipients):
            amount = share + int(position < remainder)
            if amount:
                super().resolve(hit._replace(target=j, raw=amount))
