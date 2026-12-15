"""Personal counters derived from an opening or a completed numerical fight.

Missing trait events are never inferred from the eventual winner. Offline
reviews can supply cumulative measurements using reviewed_unlocks().
"""

from collections.abc import Iterable, Sequence
from typing import NamedTuple

from .formation import CELLS, Piece
from .groups import GROUPS
from .rules import TIER

HYPER = GROUPS[9]
REVIEW_ONLY = frozenset({62, 72, 75, 84, 90, 93})


class Contribution(NamedTuple):
    casts: int
    takedowns: int


class Progress(NamedTuple):
    casts: int = 0
    kills: int = 0
    heat_x2: int = 0
    damage_with_65: int = 0  # Allied HP damage, separate from the player damage counter.

    def after_pvp(
        self, team: Sequence[tuple[Piece, int, int]], stats: Sequence[Contribution], kills: int
    ) -> "Progress":
        """Track whole-team kills, member casts and damage-assisted takedowns."""
        keys = {p.key for p, _, _ in team}
        damage = sum(d for _, _, d in team) if 65 in keys else 0
        members = len(keys & HYPER)
        casts = heat = 0
        if members >= 2:
            for (p, _, _), contribution in zip(team, stats, strict=True):
                if p.key in HYPER:
                    casts += contribution.casts
                    heat += (3, 6, 12, 40)[p.stars - 1] + contribution.takedowns
            # Half-points are kept across rounds, including the 1.5x and 2.5x tiers.
            heat *= (2, 3, 5, 6)[members - 2]
        return Progress(
            self.casts + casts,
            self.kills + (kills if members >= 2 else 0),
            self.heat_x2 + heat,
            self.damage_with_65 + damage,
        )

    def rewards(self) -> Iterable[int]:
        if self.casts >= 10:
            yield 24
        if self.kills >= 5:
            yield 32
        if self.damage_with_65 >= 25_000:
            yield 64
        if self.heat_x2 >= 1800:
            yield 85


def reviewed_unlocks(
    board: Sequence[Piece],
    level: int,
    *,
    charm_ms: int = 0,
    earnings: int = 0,
    cheers: int = 0,
    song_cells: Sequence[int] = (),
    band_members: int = 0,
    strongest_43_damage: int = 0,
    inspirations_pvp: int = 0,
) -> tuple[int, ...]:
    """Evaluate only explicitly recorded cumulative signals. Defaults give no credit.

    song_cells must list active tiles at the start of this specific fight.
    Each tier uses its own occupant. The two legendary prices share a tier.
    """
    counters = (charm_ms, earnings, cheers, band_members, strongest_43_damage, inspirations_pvp)
    if any(type(v) is not int or v < 0 for v in counters) or band_members > 5:
        raise ValueError("expected nonnegative cumulative counts and at most five band members")
    if any(type(c) is not int or c not in range(CELLS) for c in song_cells):
        raise ValueError("expected occupied-side tile coordinates")
    tiers = {TIER[p.key] for p in board if p.cell in song_cells}
    checks = (
        (62, charm_ms >= 275_000),
        (72, earnings >= 320),
        (75, cheers >= 250),
        (84, len(tiers) == 5),
        (90, band_members == 5 and strongest_43_damage >= 60_000),
        (93, level >= 10 and inspirations_pvp >= 20),
    )
    return tuple(key for key, ready in checks if ready)
