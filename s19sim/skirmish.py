"""Original, deterministic formation experiment. Durations are simulation ticks."""

from collections import deque
from collections.abc import Sequence
from dataclasses import dataclass
from random import Random
from typing import NamedTuple

from .arena import DIST, NEIGHBORS, Fighter, item_buffs
from .formation import CELLS, GUARD, POWER, TEMPO, VITALITY, Piece
from .groups import group_counts
from .rules import STAGE_DAMAGE, player_loss
from .stats import TABLE

TICKS_PER_SECOND = 2
LIMIT = 60 * TICKS_PER_SECOND
OVERTIME = 40 * TICKS_PER_SECOND
SWING = 100 * TICKS_PER_SECOND


class Trial(NamedTuple):
    """Optional controls for paired measurement. Cells are local to each deployment."""

    attack_counters: bool = False
    left_speed: frozenset[int] = frozenset()
    right_speed: frozenset[int] = frozenset()


CONTROL = Trial()


class Frame(NamedTuple):
    cell: int
    hp: int
    dealt: int
    mana: int
    shield: int
    target: int  # Index in deployment order across both armies, or -1.
    action: str
    absorbed: int
    cap: int


class Skirmish(NamedTuple):
    ticks: int
    left: tuple[tuple[Piece, int, int], ...]
    right: tuple[tuple[Piece, int, int], ...]
    frames: tuple[tuple[Frame, ...], ...]
    draw_loss: int


@dataclass(slots=True)
class Actor(Fighter):
    mana: int = 0
    shield: int = 0
    target: int = -1
    action: str = "idle"
    absorbed: int = 0
    resist: int = 0
    cap: int = 0
    counter_speed: int = 0
    stacking_speed: int = 0

    def frame(self) -> Frame:
        return Frame(
            self.cell,
            self.hp,
            self.dealt,
            self.mana,
            self.shield,
            self.target,
            self.action,
            self.absorbed,
            self.cap,
        )


def _team(
    pieces: tuple[Piece, ...],
    right: bool,
    perks: Sequence[str] = (),
    scale: int = 100,
    *,
    trial: Trial = CONTROL,
) -> list[Actor]:
    links = sum(min(2, n // 2) for n in group_counts(pieces))
    result = []
    for piece in pieces:
        stats = TABLE[piece.key]
        # Key 1 uses a three-attack cycle. Other short resource bars are unverified.
        counter = trial.attack_counters and piece.key == 1
        stacking = piece.cell in (trial.right_speed if right else trial.left_speed)
        star = piece.stars - 1
        buffs = item_buffs(piece)
        result.append(
            Actor(
                CELLS - 1 - piece.cell if right else CELLS + piece.cell,
                stats.hp[star] * scale // 100 + 40 * buffs[VITALITY] + 120 * ("vigor" in perks),
                stats.ad[star] * scale // 100 + 6 * buffs[POWER] + links,
                stats.armor + 6 * buffs[GUARD] + 10 * ("armor" in perks),
                stats.reach,
                stats.speed + 5 * buffs[TEMPO] + 10 * ("haste" in perks),
                mana=0 if counter else min(stats.cap, stats.start + 15 * ("focus" in perks)),
                counter_speed=stats.speed if counter else 0,
                stacking_speed=stats.speed if stacking else 0,
                cap=stats.cap,
                resist=stats.resist + 6 * buffs[GUARD] + 10 * ("armor" in perks),
            )
        )
    return result


def _step(
    cell: int, goal: int, reach: int, occupied: set[int], reverse: bool, *, rank=None
) -> int | None:
    """First step of a shortest free route to any firing position."""
    queue = deque([(cell, cell)])
    seen = occupied.copy()
    while queue:
        pos, first = queue.popleft()
        neighbors = NEIGHBORS[pos]
        if rank is not None:
            candidates = rank(pos, goal, reverse)
        else:
            candidates = reversed(neighbors) if reverse else neighbors
        for nxt in candidates:
            if nxt in seen:
                continue
            seen.add(nxt)
            step = nxt if pos == cell else first
            if DIST[nxt][goal] <= reach:
                return step
            queue.append((nxt, step))
    return None


def _choose(
    actor: Actor, units: list[Actor], foes: list[int], occupied: set[int], reverse: bool
) -> int | None:
    """Keep a reachable target. Reconsider on death or when every route is blocked."""

    def priority(i: int) -> tuple[bool, int, int]:
        cell = units[i].cell
        return i != actor.target, DIST[actor.cell][cell], -cell if reverse else cell

    for i in sorted(foes, key=priority):
        goal = units[i].cell
        if DIST[actor.cell][goal] <= actor.reach:
            actor.target = i
            return None
        step = _step(actor.cell, goal, actor.reach, occupied, reverse)
        if step is not None:
            actor.target = i
            return step
    actor.target = -1
    return None


def _hit(source: Actor, victim: Actor, raw: int, magic: bool) -> None:
    resistance = victim.resist if magic else victim.guard
    amount = max(1, raw * 100 // (100 + resistance)) if raw else 0
    blocked = min(victim.shield, amount)
    victim.shield -= blocked
    victim.absorbed += blocked
    loss = min(victim.hp, amount - blocked)
    victim.hp -= loss
    source.dealt += loss


def _tick(units: list[Actor], split: int, rng: Random, tick: int) -> None:
    living = [i for i, u in enumerate(units) if u.hp]
    sides = ([i for i in living if i < split], [i for i in living if i >= split])
    occupied = {units[i].cell for i in living}
    moves: dict[int, list[Actor]] = {}
    hits = []
    for u in units:
        u.action = "idle" if u.hp else "out"
        if not u.hp:
            u.target = -1
    for i in living:
        u = units[i]
        foes = sides[0 if i >= split else 1]
        if not u.counter_speed:
            u.mana = min(u.cap, u.mana + 2)
        if u.charge < SWING:
            u.charge += u.tempo
            if u.stacking_speed:
                seconds = (tick - 1) // TICKS_PER_SECOND
                u.charge += round(u.stacking_speed * 7 * seconds / 100)
        dest = _choose(u, units, foes, occupied, i >= split)
        if dest is not None:
            moves.setdefault(dest, []).append(u)
            continue
        if u.target < 0:
            continue
        target = units[u.target]
        if not u.counter_speed and u.cap and u.mana == u.cap:
            u.mana = 0
            u.action = {1: "ward", 2: "pulse"}.get(u.reach, "bolt")
            if u.action == "ward":
                u.shield = max(u.shield, u.attack * 2)
                hits.append((u, target, u.attack, True))
            elif u.action == "pulse":
                for j in foes:
                    if DIST[target.cell][units[j].cell] <= 1:
                        hits.append((u, units[j], u.attack, True))
            else:
                hits.append((u, target, u.attack * 2, True))
        elif u.charge >= SWING:
            u.action = "attack"
            u.charge -= SWING
            amount = u.attack
            if u.counter_speed:
                u.mana = (u.mana + 1) % u.cap
                if not u.mana:
                    u.action = "empowered"
                    u.tempo += round(u.counter_speed * 9 / 100)
                    amount *= 3
            else:
                u.mana = min(u.cap, u.mana + 10)
            hits.append((u, target, amount, False))

    # Every action uses the opening snapshot. Wards absorb hits in this same tick.
    for dest, candidates in moves.items():
        mover = candidates[0] if len(candidates) == 1 else rng.choice(candidates)
        mover.cell, mover.action = dest, "move"
    # Experimental overtime ramps damage without altering the recorded base stats.
    scale = 100 + 5 * max(0, tick - OVERTIME)
    for source, victim, amount, magic in hits:
        _hit(source, victim, amount * scale // 100, magic)


def skirmish(
    left: tuple[Piece, ...],
    right: tuple[Piece, ...],
    stage: int,
    rng: Random,
    *,
    perks: tuple[Sequence[str], Sequence[str]] = ((), ()),
    neutral_scale: int = 100,
    schedule: tuple[int, ...] = STAGE_DAMAGE,
    trial: Trial = CONTROL,
    capture_frames: bool = True,
    maximums: list[int] | None = None,
) -> tuple[int, Skirmish]:
    teams = (
        _team(left, False, perks[0], trial=trial),
        _team(right, True, perks[1], neutral_scale, trial=trial),
    )
    units = teams[0] + teams[1]
    if maximums is not None:
        maximums.extend(u.hp for u in units)
    frames = [tuple(u.frame() for u in units)] if capture_frames else []
    ticks = 0
    for tick in range(1, LIMIT + 1):
        if not all(any(u.hp for u in team) for team in teams):
            break
        _tick(units, len(left), rng, tick)
        ticks = tick
        if capture_frames:
            frames.append(tuple(u.frame() for u in units))

    return finish(left, right, teams, ticks, frames, schedule[stage])


def finish(left, right, teams, ticks: int, frames, base: int) -> tuple[int, Skirmish]:
    """Settle only after all actions at the last instant, including mutual knockouts."""

    def summary(pieces, team):
        return tuple((p, u.hp, u.dealt) for p, u in zip(pieces, team, strict=True))

    a, b = (sum(u.hp > 0 for u in team) for team in teams)
    draw = bool(a) == bool(b)
    damage = 0 if draw else player_loss(base, a) - player_loss(base, b)
    return damage, Skirmish(
        ticks,
        summary(left, teams[0]),
        summary(right, teams[1]),
        tuple(frames),
        player_loss(base, 0, draw=True) if draw else 0,
    )
