"""One seat's economy, inventory and unlock counters."""

from dataclasses import dataclass, field
from typing import NamedTuple

from .rules import BENCH, COST, GATED, MAX_ACTIONS, SHOP, XP, Round


class Unit(NamedTuple):
    key: int
    stars: int = 1

    @property
    def copies(self) -> int:
        return 3 ** (self.stars - 1)

    @property
    def refund(self) -> int:
        cost = COST[self.key]
        return self.copies * cost - int(cost > 1 and self.stars > 1)


class Action(NamedTuple):
    kind: str
    index: int = -1
    target: int = -1


# Stable global IDs. Observation.legal contains a sparse mask over this table.
ACTIONS = (
    Action("end"),
    Action("roll"),
    Action("xp"),
    Action("lock"),
    *(Action("buy", i) for i in range(SHOP)),
    *(Action("sell_board", i) for i in range(10)),
    *(Action("sell_bench", i) for i in range(BENCH)),
    *(Action("field", i) for i in range(BENCH)),
    *(Action("recall", i) for i in range(10)),
    *(Action("swap", i, j) for i in range(BENCH) for j in range(10)),
)
INDEX = {action: i for i, action in enumerate(ACTIONS)}
END, ROLL, XP_BUY, LOCK = range(4)


class Public(NamedTuple):
    seat: int
    hp: int
    level: int
    board: tuple[Unit, ...]


class Observation(NamedTuple):
    seat: int
    round: str
    hp: int
    level: int
    xp: int
    gold: int
    streak: int
    board: tuple[Unit, ...]
    bench: tuple[Unit, ...]
    shop: tuple[int | None, ...]
    locked: bool
    unlocked: tuple[int, ...]
    pending: tuple[int, ...]
    early_rolls: int
    interest_with_65: int
    damage_with_65: int
    high_level_streak: int
    opponents: tuple[Public, ...]
    remaining: int
    legal: tuple[int, ...]


@dataclass
class Player:
    seat: int
    gold: int = 10
    level: int = 3
    xp: int = 2
    hp: int = 100
    streak: int = 0
    board: list[Unit] = field(default_factory=list)
    bench: list[Unit] = field(default_factory=list)
    shop: list[int | None] = field(default_factory=lambda: [None] * SHOP)
    locked: bool = False
    unlocked: set[int] = field(default_factory=set)
    pending: list[int] = field(default_factory=list)
    ignored: dict[int, int] = field(default_factory=dict)
    early_rolls: int = 0
    interest_with_65: int = 0
    damage_with_65: int = 0
    high_level_streak: int = 0
    remaining: int = MAX_ACTIONS

    def inventory(self) -> list[Unit]:
        return self.board + self.bench

    def add_xp(self, amount: int) -> None:
        self.xp += amount
        while self.level in XP and self.xp >= XP[self.level]:
            self.xp -= XP[self.level]
            self.level += 1
        if self.level not in XP:
            self.xp = 0

    def unlock(self, key: int) -> None:
        if key not in GATED:
            raise ValueError("ordinary unit")
        if key not in self.unlocked:
            self.unlocked.add(key)
            self.pending.append(key)

    def record_roll(self, rnd: Round) -> None:
        if rnd < (2, 4):
            self.early_rolls += 1
            if self.early_rolls >= 4:
                self.unlock(31)

    def record_combat(self, won: bool, damage_dealt: int) -> None:
        def advance(streak: int) -> int:
            return max(0, streak) + 1 if won else min(0, streak) - 1

        self.streak = advance(self.streak)
        if self.level >= 8:
            self.high_level_streak = advance(self.high_level_streak)
            if self.high_level_streak >= 4 or self.high_level_streak <= -3:
                self.unlock(91)
        if self.level >= 7 and self.gold >= 85:
            self.unlock(82)
        if any(unit.key == 65 for unit in self.board):
            self.damage_with_65 += damage_dealt
            if self.damage_with_65 >= 40:
                self.unlock(77)

    def record_interest(self, amount: int) -> None:
        if any(unit.key == 65 for unit in self.board):
            self.interest_with_65 += amount
            if self.interest_with_65 >= 25:
                self.unlock(76)

    def legal(self) -> tuple[int, ...]:
        if self.remaining <= 0 or self.hp <= 0:
            return ()
        result = [END, LOCK]
        if self.gold >= 2:
            result.append(ROLL)
        if self.gold >= 4 and self.level in XP:
            result.append(XP_BUY)
        board, bench = len(self.board), len(self.bench)
        for i, key in enumerate(self.shop):
            if key is None or COST[key] > self.gold:
                continue
            if bench < BENCH or self.inventory().count(Unit(key)) >= 2:
                result.append(INDEX[Action("buy", i)])
        for i in range(board):
            result.append(INDEX[Action("sell_board", i)])
            if bench < BENCH:
                result.append(INDEX[Action("recall", i)])
        for i in range(bench):
            result.append(INDEX[Action("sell_bench", i)])
            if board < self.level:
                result.append(INDEX[Action("field", i)])
            result.extend(range(INDEX[Action("swap", i, 0)], INDEX[Action("swap", i, 0)] + board))
        return tuple(result)

    def buy(self, slot: int) -> None:
        key = self.shop[slot]
        if key is None:
            raise ValueError("empty slot")
        self.shop[slot] = None
        self.gold -= COST[key]
        self.ignored.pop(key, None)
        self.bench.append(Unit(key))
        for stars in (1, 2):
            old = Unit(key, stars)
            if self.inventory().count(old) < 3:
                break
            # Prefer carrying the result forward on the board.
            destination = self.board if old in self.board else self.bench
            for _ in range(3):
                (self.bench if old in self.bench else self.board).remove(old)
            destination.append(Unit(key, stars + 1))
        if key in (51, 67) and any(u.key == key and u.stars >= 2 for u in self.inventory()):
            self.unlock(73)
