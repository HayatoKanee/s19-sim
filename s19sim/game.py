"""Synchronous multi-agent transitions. Policies receive only frozen observations."""

from collections.abc import Mapping
from random import Random
from typing import NamedTuple

from .arena import Battle, battle
from .combat import Contest, contest
from .formation import OFF_BOARD, PARTS, Piece, attach, check_layout, first_empty, move
from .groups import board_unlocks
from .market import Market
from .player import ACTIONS, TACTICAL_ACTIONS, Observation, Player, Public, Unit
from .rules import (
    BENCH,
    BY_TIER,
    GATED,
    MAX_ACTIONS,
    OPEN,
    PROFILE,
    PROFILES,
    ROUNDS,
    SEATS,
    SHOP,
    SUPPLY,
    TACTICAL,
    XP,
    Round,
    income,
)


class Fight(NamedTuple):
    left: int
    right: int
    ghost: bool
    damage: int


class TacticalFight(NamedTuple):
    left: int
    right: int
    ghost: bool
    damage: int
    detail: Battle


class Game:
    def __init__(self, seed: int = 0, *, resolve: Contest | None = None, profile: str = PROFILE):
        if profile not in PROFILES.values():
            raise ValueError("unknown simulation profile")
        self.profile = profile
        self.tactical = profile == TACTICAL
        self.actions = TACTICAL_ACTIONS if self.tactical else ACTIONS
        default_contest = battle if self.tactical else contest
        self.resolve = default_contest if resolve is None else resolve
        self.players = [Player(i, bag=[] if self.tactical else None) for i in range(SEATS)]
        self._loot = [Random(f"{seed}/loot/{i}") for i in range(SEATS)]
        self.market = Market()
        self.index = 0
        self.placements = [0] * SEATS
        self._shops = [Random(f"{seed}/shop/{i}") for i in range(SEATS)]
        self._draw_order = Random(f"{seed}/order")
        self._pairs = Random(f"{seed}/pairs")
        self._battles = Random(f"{seed}/battles")
        self._ties = Random(f"{seed}/ties")
        starters = [key for key in BY_TIER[0] if key in OPEN]
        for p in self.players:
            if self.tactical:
                for _ in range(2):
                    p.grant(self._loot[p.seat].choice(PARTS))
            for cell, key in zip((2, 4, 24), self._shops[p.seat].sample(starters, 3), strict=True):
                p.board.append(Piece(key, cell=cell) if self.tactical else Unit(key))
                self.market.stock[key] -= 1
        self._refresh(self.players.copy())

    @property
    def round(self) -> Round:
        return ROUNDS[self.index]

    @property
    def done(self) -> bool:
        return all(self.placements)

    @property
    def live(self) -> list[Player]:
        return [p for p in self.players if not self.placements[p.seat]]

    @property
    def ready(self) -> tuple[int, ...]:
        return tuple(p.seat for p in self.live if p.remaining)

    def _refresh(self, seats: list[Player]) -> None:
        if seats:
            self.market.refresh(seats, self.live, self._shops, self._draw_order)

    def observe(self, seat: int) -> Observation:
        if seat not in self.ready:
            raise ValueError("seat is not awaiting a decision")
        p = self.players[seat]
        others = tuple(
            Public(q.seat, q.hp, q.level, tuple(q.board)) for q in self.live if q is not p
        )
        return Observation(
            seat,
            self.round.label,
            p.hp,
            p.level,
            p.xp,
            p.gold,
            p.streak,
            tuple(p.board),
            tuple(p.bench),
            tuple(p.shop),
            p.locked,
            tuple(sorted(p.unlocked)),
            tuple(p.pending),
            p.early_rolls,
            p.interest_with_65,
            p.damage_with_65,
            p.high_level_streak,
            others,
            p.remaining,
            p.legal(),
            tuple(p.bag) if p.bag is not None else None,
        )

    def step(self, actions: Mapping[int, int]) -> tuple[Fight | TacticalFight, ...]:
        """Commit one action per ready seat after validating the entire batch."""
        seats = self.ready
        if not seats or set(actions) != set(seats) or any(type(i) is not int for i in actions):
            raise ValueError(f"expected one action for each ready seat {seats}")
        for i in seats:
            if type(actions[i]) is not int or actions[i] not in self.players[i].legal():
                raise ValueError(f"invalid action for seat {i}")
        rolling = []
        for i in seats:
            p = self.players[i]
            kind, src, dst = self.actions[actions[i]]
            p.remaining -= 1
            match kind:
                case "end":
                    p.remaining = 0
                case "roll":
                    p.gold -= 2
                    rolling.append(p)
                case "xp":
                    p.gold -= 4
                    p.add_xp(4)
                case "lock":
                    p.locked = not p.locked
                case "buy":
                    p.buy(src)
                case "sell_board" | "sell_bench":
                    unit = (p.board if kind == "sell_board" else p.bench).pop(src)
                    if p.bag is not None:
                        p.bag.extend(unit.items)
                    p.gold += unit.refund
                    self.market.stock[unit.key] += unit.copies
                case "field":
                    unit = p.bench.pop(src)
                    p.board.append(
                        unit._replace(cell=first_empty(p.board)) if self.tactical else unit
                    )
                case "recall":
                    unit = p.board.pop(src)
                    p.bench.append(unit._replace(cell=OFF_BOARD) if self.tactical else unit)
                case "swap":
                    incoming, outgoing = p.bench[src], p.board[dst]
                    if self.tactical:
                        incoming = incoming._replace(cell=outgoing.cell)
                        outgoing = outgoing._replace(cell=OFF_BOARD)
                    p.bench[src], p.board[dst] = outgoing, incoming
                case "move":
                    move(p.board, src, dst)
                case "equip":
                    piece = p.board[dst]
                    items = attach(piece.items, p.bag[src])
                    if items is None:
                        raise AssertionError("equipment mask mismatch")
                    p.bag.pop(src)
                    p.board[dst] = piece._replace(items=items)
                case _:
                    raise RuntimeError(f"unhandled action {kind}")
        self._refresh(rolling)
        for p in rolling:
            p.record_roll(self.round)
        return () if self.ready else self._advance()

    def _fight(self, a: Player, b: Player, ghost: bool) -> Fight | TacticalFight:
        outcome = self.resolve(tuple(a.board), tuple(b.board), self.round.stage, self._battles)
        if self.resolve is battle:
            damage, detail = outcome
        else:
            damage, detail = outcome, None
        if type(damage) is not int or damage == 0:
            raise ValueError("contest must return nonzero signed integer damage")
        for player, signed in ((a, damage), (b, -damage)):
            if ghost and player is b:
                continue
            player.hp += min(0, signed)
            player.gold += int(signed > 0)
            player.record_combat(signed > 0, max(0, signed))
        if detail is not None:
            return TacticalFight(a.seat, b.seat, ghost, damage, detail)
        return Fight(a.seat, b.seat, ghost, damage)

    def _advance(self) -> tuple[Fight | TacticalFight, ...]:
        lineup = self.live
        for player in lineup:
            for key in board_unlocks(player.board, player.level):
                player.unlock(key)
        fights = []
        if self.round.pvp:
            self._pairs.shuffle(lineup)
            for i in range(0, len(lineup) - 1, 2):
                fights.append(self._fight(lineup[i], lineup[i + 1], False))
            if len(lineup) % 2:
                fights.append(self._fight(lineup[-1], self._pairs.choice(lineup[:-1]), True))
        # Elimination is simultaneous. Ties use a separate, seeded random stream.
        remaining = len(lineup)
        self._ties.shuffle(lineup)
        for p in sorted(lineup, key=lambda q: q.hp):
            if p.hp > 0 and remaining > 1 and self.index < len(ROUNDS) - 1:
                break
            self.placements[p.seat] = remaining
            remaining -= 1
            self.market.release(p, leaving=True)
        if not self.done:
            self.index += 1
            refresh = []
            for p in self.live:
                if self.tactical and self.round.number == 1:
                    p.grant(self._loot[p.seat].choice(PARTS))
                total, interest = income(p.gold, p.streak)
                p.record_interest(interest)
                p.gold += total
                p.add_xp(2)
                p.remaining = MAX_ACTIONS
                if not p.locked:
                    refresh.append(p)
                p.locked = False
            self._refresh(refresh)
        return tuple(fights)

    def check(self) -> None:
        """Expensive invariants for tests and dataset generation."""
        counts = self.market.stock.copy()
        if min(counts) < 0:
            raise AssertionError("negative stock")
        for p in self.players:
            if not (
                p.gold >= 0
                and len(p.bench) <= BENCH
                and len(p.board) <= p.level
                and len(p.shop) == SHOP
                and 0 <= p.remaining <= MAX_ACTIONS
                and 3 <= p.level <= 10
                and 0 <= p.xp < XP.get(p.level, 1)
            ):
                raise AssertionError(f"invalid economy or capacity on seat {p.seat}")
            if self.tactical and not self.placements[p.seat]:
                check_layout(p.board, p.bench, p.bag, p.grants)
                if len(p.grants) != self.round.stage:
                    raise AssertionError("incorrect stage loot")
            if not set(p.pending) <= p.unlocked <= GATED:
                raise AssertionError("invalid unlock queue")
            for key in p.shop:
                if key is not None:
                    if key in GATED and key not in p.unlocked:
                        raise AssertionError("locked offer")
                    counts[key] += 1
            for unit in p.inventory():
                counts[unit.key] += unit.copies
        if tuple(counts) != SUPPLY:
            raise AssertionError("lost or duplicated copies")
        ranks = sorted(rank for rank in self.placements if rank)
        if ranks != list(range(SEATS + 1 - len(ranks), SEATS + 1)):
            raise AssertionError("invalid placement sequence")
        if self.done and tuple(self.market.stock) != SUPPLY:
            raise AssertionError("terminal market is not empty of reservations")
