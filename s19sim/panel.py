"""Post-fight measurement model for a panel with a separate gray shield segment.

Hypothesis being checked: green and gray share a scale of maximum HP + shield.
The printed numerator may include shield. Never return it as exact bare HP.
"""

from dataclasses import dataclass
from math import ceil, floor


@dataclass(frozen=True, slots=True)
class ShieldPanel:
    current: int
    maximum: int
    width: int
    green: int
    gray: int
    uncertainty: int = 2

    def __post_init__(self) -> None:
        if any(
            type(n) is not int or n <= 0
            for n in (
                self.current,
                self.maximum,
                self.width,
                self.green,
                self.gray,
                self.uncertainty,
            )
        ):
            raise ValueError("use positive integer panel measurements in pixels and health points")
        if self.green + self.gray > self.width or self.gray + self.uncertainty >= self.width:
            raise ValueError("invalid panel geometry")

    @property
    def decoded_hp(self) -> float:
        return self.maximum * self.green / (self.width - self.gray)

    @property
    def decoded_shield(self) -> float:
        return self.maximum * self.gray / (self.width - self.gray)

    def bounds(self) -> tuple[int, int]:
        """Conservative HP interval. Require agreement of both segments with the total."""
        # Allow the measured green and gray lengths to vary independently.
        lo, hi = self.gray - self.uncertainty, self.gray + self.uncertainty
        if lo <= 0:
            raise ValueError("gray segment is unresolved")
        lower = max(
            1,
            self.current - 1 - self.maximum * hi / (self.width - hi),
            self.maximum * (self.green - self.uncertainty) / (self.width - lo),
        )
        upper = min(
            self.maximum,
            self.current + 1 - self.maximum * lo / (self.width - lo),
            self.maximum * (self.green + self.uncertainty) / (self.width - hi),
        )
        if lower > upper:
            raise ValueError("panel number and segments disagree")
        return floor(lower), ceil(upper)
