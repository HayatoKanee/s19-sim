"""One seat's economy, inventory and unlock counters."""

from dataclasses import dataclass, field
from typing import NamedTuple

from .baseline import CLIENT, CURRENT_PROFILES
from .formation import BAG_SIZE, CELLS, Piece, attach, merge_pieces
from .quests import Progress, reviewed_unlocks
from .rules import BENCH, COST, MAX_ACTIONS, SEATS, SHOP, XP, Round, gated_for, sale_price
from .season_rules import SeasonState


class Unit(NamedTuple):
    key: int
    stars: int = 1

    @property
    def copies(self) -> int:
        return 3 ** (self.stars - 1)

    @property
    def refund(self) -> int:
        return sale_price(self.key, self.copies)


Token = Unit | Piece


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
TACTICAL_ACTIONS = ACTIONS + (
    *(Action("move", i, j) for i in range(10) for j in range(CELLS)),
    *(Action("equip", i, j) for i in range(BAG_SIZE) for j in range(10)),
)
TACTICAL_INDEX = {a: i for i, a in enumerate(TACTICAL_ACTIONS)}
DRAFT = len(TACTICAL_ACTIONS)
UPGRADE = DRAFT + SEATS
MATCH_ACTIONS = (
    TACTICAL_ACTIONS
    + tuple(Action("draft", i) for i in range(SEATS))
    + tuple(Action("upgrade", i) for i in range(3))
)


COLLECT = len(MATCH_ACTIONS)
SEASON_ACTIONS = MATCH_ACTIONS + (Action("collect"),)


class Offer(NamedTuple):
    key: int | None
    part: int
    gold: int
    xp: int


class Phase(NamedTuple):
    kind: str
    offers: tuple[Offer, ...]
    upgrades: tuple[str, ...]
    perks: tuple[str, ...]


class Public(NamedTuple):
    seat: int
    hp: int
    level: int
    board: tuple[Token, ...]


class Observation(NamedTuple):
    seat: int
    round: str
    hp: int
    level: int
    xp: int
    gold: int
    streak: int
    board: tuple[Token, ...]
    bench: tuple[Token, ...]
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
    bag: tuple[int, ...] | None = None
    phase: Phase | None = None
    progress: Progress | None = None
    season: SeasonState | None = None


@dataclass
class Player:
    seat: int
    gold: int = 10
    level: int = 3
    xp: int = 2
    hp: int = 100
    streak: int = 0
    board: list[Token] = field(default_factory=list)
    bench: list[Token] = field(default_factory=list)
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
    bag: list[int] | None = None
    grants: list[int] = field(default_factory=list)
    costs: dict[int, int] = field(default_factory=lambda: XP)

    profile: str = CLIENT
    progress: Progress = field(default_factory=Progress)
    season: SeasonState | None = None

    @property
    def gated(self) -> frozenset[int]:
        return gated_for(self.profile)

    def grant(self, part: int) -> None:
        if self.bag is None or len(self.grants) >= BAG_SIZE:
            raise ValueError("unexpected component grant")
        self.grants.append(part)
        self.bag.append(part)

    def inventory(self) -> list[Token]:
        return self.board + self.bench

    def add_xp(self, amount: int) -> None:
        self.xp += amount
        while self.level in self.costs and self.xp >= self.costs[self.level]:
            self.xp -= self.costs[self.level]
            self.level += 1
        if self.level not in self.costs:
            self.xp = 0

    def unlock(self, key: int) -> None:
        if key not in self.gated:
            raise ValueError("ordinary unit")
        if (
            self.profile in CURRENT_PROFILES
            and key in (71, 72)
            and self.unlocked.intersection((71, 72))
        ):
            return  # The two forms are mutually exclusive per seat.
        if key not in self.unlocked:
            self.unlocked.add(key)
            self.pending.append(key)

    def record_review(self, **measurements) -> None:
        """Apply observed cumulative milestone data only in explicit offline reviews."""
        if self.profile not in CURRENT_PROFILES:
            raise ValueError("observed milestones require the current client profile")
        for key in reviewed_unlocks(self.board, self.level, **measurements):
            self.unlock(key)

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
        if self.gold >= 4 and self.level in self.costs:
            result.append(XP_BUY)
        board, bench = len(self.board), len(self.bench)
        for i, key in enumerate(self.shop):
            if key is None or COST[key] > self.gold:
                continue
            if bench < BENCH or sum(u.key == key and u.stars == 1 for u in self.inventory()) >= 2:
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
        if self.bag is not None:
            for i, piece in enumerate(self.board):
                start = TACTICAL_INDEX[Action("move", i, 0)]
                result.extend(range(start, start + piece.cell))
                result.extend(range(start + piece.cell + 1, start + CELLS))
                for j, item in enumerate(self.bag):
                    if attach(piece.items, item) is not None:
                        result.append(TACTICAL_INDEX[Action("equip", j, i)])
        return tuple(result)

    def buy(self, slot: int) -> None:
        key = self.shop[slot]
        if key is None:
            raise ValueError("empty slot")
        self.shop[slot] = None
        self.gold -= COST[key]
        self.ignored.pop(key, None)
        self.bench.append(Unit(key) if self.bag is None else Piece(key))
        can_four_star = self.profile in CURRENT_PROFILES and COST[key] == 1
        for stars in (1, 2, 3) if can_four_star else (1, 2):
            matches = [u for u in self.inventory() if u.key == key and u.stars == stars]
            if len(matches) < 3:
                break
            # Board entries come first. Keep the field position and all materials.
            selected = matches[:3]
            destination = self.board if selected[0] in self.board else self.bench
            for old in selected:
                (self.bench if old in self.bench else self.board).remove(old)
            destination.append(
                Unit(key, stars + 1) if self.bag is None else merge_pieces(selected, self.bag)
            )
        if key in (51, 67) and any(u.key == key and u.stars >= 2 for u in self.inventory()):
            self.unlock(73)
