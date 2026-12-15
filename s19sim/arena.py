"""A small simultaneous-turn model for controlled formation experiments.

Cells 0..27 start at the front of a player's formation. Right-side coordinates
are rotated through 180 degrees. All modifiers here are research assumptions.
"""

from dataclasses import dataclass
from random import Random
from typing import NamedTuple

from .formation import CELLS, COLUMNS, GUARD, POWER, RECIPES, TEMPO, VITALITY, Piece
from .groups import GROUPS, group_counts
from .rules import COST, STAGE_DAMAGE

LIMIT = 32
FRONT = GROUPS[1] | GROUPS[8] | GROUPS[14]
BACK = (GROUPS[3] | GROUPS[11] | GROUPS[16] | GROUPS[17] | GROUPS[21]) - FRONT


def _axial(i: int) -> tuple[int, int]:
    row, col = divmod(i, COLUMNS)
    return col - row // 2, row


def distance(a: int, b: int) -> int:
    ax, ay = _axial(a)
    bx, by = _axial(b)
    return max(abs(ax - bx), abs(ay - by), abs(ax + ay - bx - by))


GRID = range(2 * CELLS)
DIST = tuple(tuple(distance(i, j) for j in GRID) for i in GRID)
NEIGHBORS = tuple(tuple(j for j in GRID if row[j] == 1) for row in DIST)


@dataclass(slots=True)
class Fighter:
    cell: int
    hp: int
    attack: int
    guard: int
    reach: int
    tempo: int
    charge: int = 0
    dealt: int = 0


class Battle(NamedTuple):
    ticks: int
    # In deployment order. Each row gives starting piece, remaining HP and damage dealt.
    left: tuple[tuple[Piece, int, int], ...]
    right: tuple[tuple[Piece, int, int], ...]
    # One snapshot at deployment, then one per tick, left followed by right.
    frames: tuple[tuple[tuple[int, int, int], ...], ...]


def item_buffs(piece: Piece) -> list[int]:
    buffs = [0] * 4
    for item in piece.items:
        for part in RECIPES[item]:
            buffs[part] += 5 if len(RECIPES[item]) == 2 else 4
    return buffs


def spawn(piece: Piece, right: bool, links: int) -> Fighter:
    level = (100, 165, 270)[piece.stars - 1] * (9 + COST[piece.key])
    front = piece.key in FRONT
    back = piece.key in BACK
    buffs = item_buffs(piece)
    return Fighter(
        CELLS - 1 - piece.cell if right else CELLS + piece.cell,
        level * (125 if front else 90 if back else 100) // 100 + 40 * buffs[VITALITY],
        level * (12 if front else 16 if back else 15) // 100 + 6 * buffs[POWER] + links,
        (25 if front else 5) + 6 * buffs[GUARD],
        1 if front else 4 if back else 2,
        100 + 5 * buffs[TEMPO],
    )


def _team(units: tuple[Piece, ...], right: bool) -> list[Fighter]:
    links = sum(min(2, n // 2) for n in group_counts(units))
    return [spawn(piece, right, links) for piece in units]


def _tick(teams: tuple[list[Fighter], list[Fighter]], rng: Random) -> None:
    # Choose all targets against the same state. Never reuse a vacated cell this tick.
    living = [[f for f in team if f.hp > 0] for team in teams]
    occupied = {f.cell for team in living for f in team}
    moves: dict[int, list[Fighter]] = {}
    attacks = []
    for side, team in enumerate(living):
        for f in team:
            dist = DIST[f.cell]

            def priority(g: Fighter, d=dist, reverse=side) -> tuple[int, int, int]:
                return d[g.cell], g.hp, -g.cell if reverse else g.cell

            target = min(living[1 - side], key=priority)
            if dist[target.cell] <= f.reach:
                f.charge += f.tempo
                while f.charge >= 100:
                    f.charge -= 100
                    damage = max(1, f.attack * rng.randint(94, 106) // (100 + target.guard))
                    attacks.append((f, target, damage))
            else:
                options = [
                    c
                    for c in NEIGHBORS[f.cell]
                    if c not in occupied and DIST[c][target.cell] < dist[target.cell]
                ]
                if options:
                    dest = max(options) if side else min(options)
                    moves.setdefault(dest, []).append(f)
    for cell, candidates in moves.items():
        mover = candidates[0] if len(candidates) == 1 else rng.choice(candidates)
        mover.cell = cell
    # Simultaneous hits can trade kills. Cap attribution at actual HP removed.
    for actor, target, damage in attacks:
        hit = min(target.hp, damage)
        actor.dealt += hit
        target.hp -= hit


def battle(
    left: tuple[Piece, ...],
    right: tuple[Piece, ...],
    stage: int,
    rng: Random,
    *,
    capture_frames: bool = True,
) -> tuple[int, Battle]:
    teams = _team(left, False), _team(right, True)

    def snapshot():
        return tuple((f.cell, f.hp, f.dealt) for team in teams for f in team)

    frames = [snapshot()] if capture_frames else []
    ticks = 0
    while ticks < LIMIT and all(any(f.hp for f in team) for team in teams):
        _tick(teams, rng)
        if capture_frames:
            frames.append(snapshot())
        ticks += 1
    diff = sum(f.hp for f in teams[0]) - sum(f.hp for f in teams[1])
    winner = 0 if diff > 0 else 1 if diff < 0 else rng.randrange(2)
    survivors = sum(f.hp > 0 for f in teams[winner])
    damage = STAGE_DAMAGE[stage] + max(1, survivors)
    summary = Battle(
        ticks,
        *(
            tuple((unit, f.hp, f.dealt) for unit, f in zip(board, team, strict=True))
            for board, team in zip((left, right), teams, strict=True)
        ),
        tuple(frames),
    )
    return (damage if winner == 0 else -damage), summary
