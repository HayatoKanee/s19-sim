"""Opt-in experiments on early openings. No automatic equipment or outcome fitting."""

from random import Random
from types import MappingProxyType

from .bonuses import PRODIGY
from .duel import Event, Packet, Unit
from .gear import Equip
from .groups import GROUPS
from .ordered import OrderedEncounter
from .parameters import Effect
from .timing import CLOCKS, Clock

CHANNEL = 31
CHANNEL_TICKS = 10


def apply_duo_regen(team: list[Unit]) -> None:
    # Test the team regeneration point as additive for the two-member tier.
    prodigies = [u for u in team if u.key in GROUPS[PRODIGY]]
    if len({u.key for u in prodigies}) == 2:
        for unit in prodigies:
            unit.regen += 1


class TimingStudy(OrderedEncounter):
    """Quarter-second hypotheses, held apart from the replay and training profiles."""

    kda_reduction = 10  # Historical 19.1B study.
    clocks = MappingProxyType(
        {
            **CLOCKS,
            7: CLOCKS[7]._replace(effect=2),
            14: CLOCKS[14]._replace(effect=7),
            22: CLOCKS[22]._replace(effect=4),
            CHANNEL: Clock(CHANNEL_TICKS, CHANNEL_TICKS, 2),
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
        for team in (left, right):
            apply_duo_regen(team)

    def emit_spell(self, i: int, foes: list[int], primary: int, spell: Effect, power: int) -> None:
        if self.units[i].key != CHANNEL:
            super().emit_spell(i, foes, primary, spell, power)
            return
        # Ten time bins approximate a sustained channel. Integer splitting
        # preserves the existing pre-mitigation budget, including its remainder.
        self.burst(Packet(i, primary, power, True), self.clocks[CHANNEL].effect, CHANNEL_TICKS)
