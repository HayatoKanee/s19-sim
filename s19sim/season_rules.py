"""Opt-in 19.1C opening decisions and seat-local event accounting.

No hidden fields from another seat are needed to evaluate a milestone.
The shop trial and the placement heuristic are assumptions, see docs/season.md.
"""

from collections.abc import Sequence
from dataclasses import dataclass
from itertools import combinations
from random import Random
from typing import NamedTuple

from .arena import DIST
from .formation import CELLS, PARTS, Piece
from .groups import GROUPS
from .quests import reviewed_unlocks
from .rules import ODDS

# Public group intersections (19.1C) in stable numeric catalog order.
# A single set of guest members is sampled for the entire lobby.
COLLABS = (
    (10, 17, 18, 44, 47, 74),
    (1, 17, 26, 61, 69),
    (4, 9, 22, 34, 39, 86),
    (6, 17, 22, 35, 52),
    (3, 10, 28, 34, 61),
    (1, 4, 19, 33, 52),
    (3, 11, 20, 22, 47, 54),
    (0, 3, 22, 43, 55),
    (9, 12, 27, 35, 65),
    (1, 4, 18, 28, 39, 59),
    (3, 12, 26, 39, 44, 81),
    (1, 12, 19, 27, 46, 88),
    (11, 14, 26, 34, 37),
    (0, 1, 18, 19, 27, 56),
    (2, 25, 29, 39, 41, 83),
    (6, 20, 28, 36, 60),
    (2, 14, 19, 43, 53),
    (6, 9, 28, 37, 56, 87),
    (6, 18, 29, 43, 56, 89),
    (2, 12, 29, 37, 49),
    (2, 10, 22, 40, 65),
    (9, 14, 28, 44, 47, 83),
    (12, 14, 20, 41, 55),
    (11, 25, 29, 35, 53),
    (9, 19, 22, 36, 69),
    (6, 25, 27, 34, 68),
    (0, 19, 28, 37, 54),
    (1, 10, 20, 43, 49),
    (2, 11, 20, 44, 47, 86),
    (0, 14, 26, 35, 67),
    (10, 11, 27, 36, 63, 78),
    (6, 12, 18, 40, 53),
    (1, 19, 29, 41, 60),
    (4, 22, 29, 37, 67),
    (9, 11, 26, 43, 52),
    (4, 14, 25, 39, 40, 74),
    (2, 6, 22, 46, 56, 81),
    (3, 28, 29, 35, 39, 74),
    (14, 17, 20, 34, 65),
    (0, 22, 27, 41, 49),
)
CLASSICAL = GROUPS[4]
IONIC = GROUPS[0]
TRUE_DAMAGE = GROUPS[7]
BEACH = GROUPS[15]


def instrument_limit(board: Sequence[Piece]) -> int:
    count = len({u.key for u in board} & BEACH)
    return int(count >= 3) + int(count >= 5)


def empowered_cells(board: Sequence[Piece], instruments: Sequence[int]) -> tuple[int, ...]:
    occupied = {u.cell for u in board}
    if (
        len(instruments) > instrument_limit(board)
        or any(type(c) is not int or c not in range(CELLS) or c in occupied for c in instruments)
        or len(set(instruments)) != len(instruments)
    ):
        raise ValueError("invalid instrument placement or insufficient active members")
    return tuple(
        sorted(
            c for c in occupied if any(DIST[CELLS + c][CELLS + tile] == 1 for tile in instruments)
        )
    )


def choose_instruments(board: Sequence[Piece]) -> tuple[int, ...]:
    """Maximize distinct adjacent allies. Break ties in local cell order."""
    count = instrument_limit(board)
    if not count:
        return ()
    occupied = {u.cell for u in board}
    coverage = {
        c: {u for u in occupied if DIST[CELLS + c][CELLS + u] == 1}
        for c in range(CELLS)
        if c not in occupied
    }
    return max(
        combinations(coverage, count),
        key=lambda tiles: len(set().union(*(coverage[t] for t in tiles))),
    )


def deployment_unlocks(board: Sequence[Piece], level: int) -> tuple[int, ...]:
    tiles = choose_instruments(board)
    if not tiles:
        return ()
    return reviewed_unlocks(board, level, song_cells=empowered_cells(board, tiles))


def strongest_43(board: Sequence[Piece]) -> int | None:
    """Deterministic opening choice. A late damage result cannot change it."""
    return max(
        (i for i, u in enumerate(board) if u.key == 43),
        default=None,
        key=lambda i: (
            board[i].stars,
            sum(x not in PARTS for x in board[i].items),
            len(board[i].items),
            -board[i].cell,
        ),
    )


@dataclass(slots=True)
class CombatTotals:
    captivated_ticks: int = 0
    cheers: int = 0
    inspirations: int = 0
    damage43: int = 0


class RecordedSeason(NamedTuple):
    collab: tuple[int, ...] = ()
    band_counts: tuple[int, int] = (0, 0)


def recorded_season(row: dict, model: str) -> RecordedSeason | None:
    """Never synthesize shared membership or purchased instruments in a recording."""
    if not row.keys() & {"collab", "left_band", "right_band"}:
        return None
    if model != "season":
        raise ValueError("recorded Collab and band memberships require the season model")
    members = row.get("collab", [])
    if (
        not isinstance(members, list)
        or any(type(x) is not int for x in members)
        or "collab" in row
        and tuple(sorted(members)) not in COLLABS
    ):
        raise ValueError("expected one published Collab group")

    def band(side: str) -> int:
        tiers = row.get(side + "_band", [])
        if (
            not isinstance(tiers, list)
            or any(type(x) is not int or x not in range(1, 6) for x in tiers)
            or len(set(tiers)) != len(tiers)
        ):
            raise ValueError("expected distinct band tiers in 1..5")
        return len(tiers)

    return RecordedSeason(tuple(sorted(members)), (band("left"), band("right")))


class SeasonState(NamedTuple):
    collab: tuple[int, ...]
    band: tuple[int, ...] = ()
    offer: int | None = None
    captivated_ticks: int = 0
    bling: int = 0
    cheers: int = 0
    damage43: int = 0
    inspirations: int = 0

    def refresh(self, board: Sequence[Piece], level: int, rng: Random) -> "SeasonState":
        """One separate rarity trial on actual refresh. Never reserve a champion."""
        tier = None
        if len(self.band) < 5 and any(u.key == 43 for u in board):
            draw = rng.choices(range(1, 6), weights=ODDS[level], k=1)[0]
            if draw not in self.band:
                tier = draw
        return self._replace(offer=tier)

    def can_collect(self, board: Sequence[Piece], gold: int) -> bool:
        return (
            self.offer is not None
            and self.offer <= gold
            and self.offer not in self.band
            and any(u.key == 43 for u in board)
        )

    def purchase(self, board: Sequence[Piece], gold: int) -> tuple["SeasonState", int]:
        if not self.can_collect(board, gold):
            raise ValueError("unavailable instrument")
        return self._replace(
            band=tuple(sorted((*self.band, self.offer))), offer=None
        ), gold - self.offer

    def after_pvp(
        self, board: Sequence[Piece], totals: CombatTotals, kills: int, won: bool
    ) -> "SeasonState":
        count = len({p.key for p in board} & TRUE_DAMAGE)
        # A-side only. The unlock uses lifetime earnings, never the current wallet.
        earnings = 0
        if count >= 3:
            rate, victory = (4, 20) if count >= 5 else (2, 15)
            earnings = kills * rate + (victory if won else 0)
        return self._replace(
            captivated_ticks=self.captivated_ticks + totals.captivated_ticks,
            bling=self.bling + earnings,
            cheers=self.cheers + totals.cheers,
            inspirations=self.inspirations + totals.inspirations,
            damage43=self.damage43 + totals.damage43,
        )

    def rewards(self, level: int, hz: int) -> tuple[int, ...]:
        return reviewed_unlocks(
            (),
            level,
            charm_ms=self.captivated_ticks * 1000 // hz,
            earnings=self.bling,
            cheers=self.cheers,
            band_members=len(self.band),
            strongest_43_damage=self.damage43,
            inspirations_pvp=self.inspirations,
        )

    def check(self) -> None:
        if (
            self.collab not in COLLABS
            or self.band != tuple(sorted(set(self.band)))
            or any(t not in range(1, 6) for t in self.band)
            or self.offer is not None
            and (self.offer in self.band or self.offer not in range(1, 6))
            or min(self.captivated_ticks, self.cheers, self.bling, self.damage43, self.inspirations)
            < 0
        ):
            raise AssertionError("inconsistent season progress")
