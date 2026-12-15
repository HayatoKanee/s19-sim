"""Distance-sensitive variant of the fixed-delay cast study, for offline comparison."""

from math import hypot, sqrt

from .duel import CENTERS, Packet
from .timing_study import TimingStudy


def travel_ticks(origin: int, target: int) -> int:
    """Approximate delay in quarter seconds, using launch positions only."""
    x, y = CENTERS[origin]
    a, b = CENTERS[target]
    distance = hypot(x - a, (y - b) * sqrt(3)) / 2
    return round(5 + distance / 3)


class FlightStudy(TimingStudy):
    def queue_spell(self, hit: Packet, delay: int) -> None:
        source = self.units[hit.source]
        if source.key == 14:
            travel = travel_ticks(source.cell, self.units[hit.target].cell)
            delay += travel - self.clocks[source.key].effect
        super().queue_spell(hit, delay)
