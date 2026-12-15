"""Synchronous multi-agent transitions. Policies receive only frozen observations."""

from collections.abc import Mapping
from random import Random
from typing import NamedTuple

from .arena import Battle, battle
from .baseline import CLIENT, CLIENT_V3, CURRENT_PROFILES, SEASON
from .combat import Contest, contest
from .duel import HZ, duel
from .formation import OFF_BOARD, PARTS, Piece, attach, check_layout, first_empty, move
from .groups import board_unlocks, item_unlocks
from .market import Market
from .match import NEUTRAL, Match
from .ordered import duel_client, duel_client_v3, duel_v3
from .player import (
    ACTIONS,
    COLLECT,
    MATCH_ACTIONS,
    SEASON_ACTIONS,
    TACTICAL_ACTIONS,
    Observation,
    Player,
    Public,
    Unit,
)
from .refined import duel_v2
from .rules import (
    BENCH,
    BOARD_PROFILES,
    BY_TIER,
    MATCH_PROFILES,
    MATCH_ROUNDS,
    MAX_ACTIONS,
    OPEN,
    ORDERED_PROFILES,
    PROFILE,
    PROFILES,
    REFINED_PROFILES,
    ROLE_PROFILES,
    ROUNDS,
    SEATS,
    SHOP,
    STAGE_DAMAGE,
    SUPPLY,
    TACTICAL,
    TACTICAL_V2,
    Round,
    damage_schedule,
    income,
    thresholds,
)
from .season import duel_season
from .season_rules import COLLABS, CombatTotals, SeasonState, deployment_unlocks
from .skirmish import Skirmish, skirmish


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
    detail: Battle | Skirmish


class Game:
    def __init__(
        self,
        seed: int = 0,
        *,
        resolve: Contest | None = None,
        profile: str = PROFILE,
        capture_frames: bool = True,
    ):
        if profile not in PROFILES.values():
            raise ValueError("unknown simulation profile")
        self.profile = profile
        self.capture_frames = capture_frames
        self.tactical = profile in BOARD_PROFILES
        self.match = Match(seed, season=profile == SEASON) if profile in MATCH_PROFILES else None
        if self.match and resolve is not None:
            raise ValueError("full-match requires its built-in battle model")
        self.schedule = MATCH_ROUNDS if self.match else ROUNDS
        self.settlement: list[dict] | None = None
        self.actions = (
            SEASON_ACTIONS
            if profile == SEASON
            else MATCH_ACTIONS
            if self.match
            else TACTICAL_ACTIONS
            if self.tactical
            else ACTIONS
        )
        if profile == SEASON:
            default_contest = duel_season
        elif profile == CLIENT:
            default_contest = duel_client
        elif profile == CLIENT_V3:
            default_contest = duel_client_v3
        elif profile in ORDERED_PROFILES:
            default_contest = duel_v3
        elif profile in REFINED_PROFILES:
            default_contest = duel_v2
        elif self.match:
            default_contest = duel if profile in ROLE_PROFILES else skirmish
        else:
            default_contest = {TACTICAL: battle, TACTICAL_V2: skirmish}.get(profile, contest)
        self.resolve = default_contest if resolve is None else resolve
        self.players = [
            Player(i, bag=[] if self.tactical else None, profile=profile) for i in range(SEATS)
        ]
        if profile == SEASON:
            members = Random(f"{seed}/collab").choice(COLLABS)
            self._band = [Random(f"{seed}/band/{i}") for i in range(SEATS)]
            for p in self.players:
                p.season = SeasonState(members)
        self._loot = [Random(f"{seed}/loot/{i}") for i in range(SEATS)]
        self.market = Market()
        self.index = 0
        self.placements = [0] * SEATS
        self._shops = [Random(f"{seed}/shop/{i}") for i in range(SEATS)]
        self._draw_order = Random(f"{seed}/order")
        self._pairs = Random(f"{seed}/pairs")
        self._battles = Random(f"{seed}/battles")
        self._ties = Random(f"{seed}/ties")
        if self.match:
            for p in self.players:
                p.gold = p.xp = 0
                p.level = 1
                p.costs = thresholds(profile)
            self.match.prepare(self.round, self.live)
            return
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
        return self.schedule[self.index]

    @property
    def done(self) -> bool:
        return all(self.placements)

    @property
    def live(self) -> list[Player]:
        return [p for p in self.players if not self.placements[p.seat]]

    @property
    def ready(self) -> tuple[int, ...]:
        if self.match and self.match.queue:
            return (self.match.queue[0],)
        return tuple(p.seat for p in self.live if p.remaining)

    def _legal(self, p: Player) -> tuple[int, ...]:
        legal = self.match.legal(p) if self.match else p.legal()
        if (
            p.season is not None
            and not self.match.queue
            and not self.match.upgrades[p.seat]
            and p.season.can_collect(p.board, p.gold)
        ):
            return (*legal, COLLECT)
        return legal

    def _refresh(self, seats: list[Player]) -> None:
        if seats:
            self.market.refresh(seats, self.live, self._shops, self._draw_order)
            for p in seats:
                if p.season is not None:
                    p.season = p.season.refresh(p.board, p.level, self._band[p.seat])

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
            self._legal(p),
            tuple(p.bag) if p.bag is not None else None,
            self.match.phase(self.round, seat) if self.match else None,
            p.progress if self.profile in CURRENT_PROFILES else None,
            p.season,
        )

    def step(self, actions: Mapping[int, int]) -> tuple[Fight | TacticalFight, ...]:
        """Commit one action per ready seat after validating the entire batch."""
        seats = self.ready
        if not seats or set(actions) != set(seats) or any(type(i) is not int for i in actions):
            raise ValueError(f"expected one action for each ready seat {seats}")
        for i in seats:
            if type(actions[i]) is not int or actions[i] not in self._legal(self.players[i]):
                raise ValueError(f"invalid action for seat {i}")
        self.settlement = None
        rolling = []
        for i in seats:
            p = self.players[i]
            kind, src, dst = self.actions[actions[i]]
            p.remaining -= 1
            match kind:
                case "draft":
                    self.match.draft(p, src, self.market)
                case "upgrade":
                    self.match.upgrade(p, src)
                case "collect":
                    p.season, p.gold = p.season.purchase(p.board, p.gold)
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
            if self.profile in CURRENT_PROFILES and kind in {
                "equip",
                "buy",
                "field",
                "swap",
                "xp",
                "upgrade",
            }:
                for key in item_unlocks(p.board, p.level):
                    p.unlock(key)
            if p.season is not None and kind in {"xp", "collect", "upgrade"}:
                self._season_rewards(p)
        self._refresh(rolling)
        for p in rolling:
            p.record_roll(self.round)
        return () if self.ready else self._advance()

    @staticmethod
    def _season_rewards(p: Player) -> None:
        for key in p.season.rewards(p.level, HZ):
            p.unlock(key)

    def _fight(self, a: Player, b: Player, ghost: bool) -> Fight | TacticalFight:
        sides = (tuple(a.board), tuple(b.board), self.round.stage, self._battles)
        contributions = [] if self.profile in CURRENT_PROFILES else None
        options = {}
        if a.season is not None:
            totals = (CombatTotals(), CombatTotals())
            options.update(season=(a.season, b.season), totals=totals)
        if self.match:
            outcome = self.resolve(
                *sides,
                perks=(self.match.perks[a.seat], self.match.perks[b.seat]),
                schedule=damage_schedule(self.profile),
                capture_frames=self.capture_frames,
                **options,
                **({"contributions": contributions} if contributions is not None else {}),
            )
        elif self.resolve is battle or self.resolve is skirmish:
            outcome = self.resolve(*sides, capture_frames=self.capture_frames)
        else:
            outcome = self.resolve(*sides)
        if self.match or self.resolve is battle or self.resolve is skirmish:
            damage, detail = outcome
        else:
            damage, detail = outcome, None
        if type(damage) is not int or (
            damage == 0 and not self.match and self.resolve is not skirmish
        ):
            raise ValueError("contest must return nonzero signed integer damage")
        for player, signed in ((a, damage), (b, -damage)):
            if ghost and player is b:
                continue
            player.hp += -detail.draw_loss if damage == 0 else min(0, signed)
            player.gold += int(signed > 0)
            player.record_combat(signed > 0, max(0, signed))
            if contributions is not None:
                split = len(detail.left)
                if player is a:
                    own, foes, stats = detail.left, detail.right, contributions[:split]
                else:
                    own, foes, stats = detail.right, detail.left, contributions[split:]
                kills = sum(hp == 0 for _, hp, _ in foes)
                player.progress = player.progress.after_pvp(own, stats, kills)
                for key in player.progress.rewards():
                    player.unlock(key)
                if player.season is not None:
                    measured = totals[0 if player is a else 1]
                    player.season = player.season.after_pvp(
                        player.board, measured, kills, signed > 0
                    )
                    self._season_rewards(player)
        if detail is not None:
            return TacticalFight(a.seat, b.seat, ghost, damage, detail)
        return Fight(a.seat, b.seat, ghost, damage)

    def _practice(self, p: Player) -> TacticalFight:
        stage = self.round.stage
        damage, detail = self.resolve(
            tuple(p.board),
            self.match.neutrals,
            stage,
            self._battles,
            perks=(self.match.perks[p.seat], ()),
            neutral_scale=20 if stage == 1 else 30 + 10 * stage,
            schedule=STAGE_DAMAGE,
            **({"season": (p.season, None), "practice": True} if p.season is not None else {}),
            capture_frames=self.capture_frames,
        )
        # Practice has no effect on PvP streaks. Survivors earn a small bonus.
        p.gold += int(damage > 0) * (1 if stage == 1 else 2)
        if stage > 1 and damage <= 0:
            p.hp -= detail.draw_loss if damage == 0 else -damage
        return TacticalFight(p.seat, NEUTRAL, False, damage, detail)

    def _advance(self) -> tuple[Fight | TacticalFight, ...]:
        lineup = self.live
        closing = {p.seat: (p.hp, p.gold) for p in lineup} if self.match else {}
        if self.match and self.round.draft:
            self._next_round()
            self._settle(closing)
            return ()
        for player in lineup:
            if player.season is not None:
                self._season_rewards(player)
                for key in deployment_unlocks(player.board, player.level):
                    player.unlock(key)
            if self.profile in CURRENT_PROFILES:
                for key in item_unlocks(player.board, player.level):
                    player.unlock(key)
            members = player.season.collab if player.season is not None else ()
            for key in board_unlocks(
                player.board, player.level, profile=self.profile, collab=members
            ):
                player.unlock(key)
        fights = []
        if self.round.pvp:
            self._pairs.shuffle(lineup)
            for i in range(0, len(lineup) - 1, 2):
                fights.append(self._fight(lineup[i], lineup[i + 1], False))
            if len(lineup) % 2:
                fights.append(self._fight(lineup[-1], self._pairs.choice(lineup[:-1]), True))
        elif self.match:
            fights.extend(self._practice(p) for p in lineup)
        # Elimination is simultaneous. Ties use a separate, seeded random stream.
        remaining = len(lineup)
        self._ties.shuffle(lineup)
        for p in sorted(lineup, key=lambda q: q.hp):
            if p.hp > 0 and remaining > 1 and self.index < len(self.schedule) - 1:
                break
            self.placements[p.seat] = remaining
            remaining -= 1
            self.market.release(p, leaving=True)
        if not self.done:
            self._next_round()
        if self.match:
            self._settle(closing)
        return tuple(fights)

    def _settle(self, closing: dict[int, tuple[int, int]]) -> None:
        self.settlement = []
        for i, (hp, gold) in closing.items():
            p = self.players[i]
            self.settlement.append(
                {
                    "seat": i,
                    "hp": p.hp,
                    "lost": hp - p.hp,
                    "gold": p.gold,
                    "income": p.gold - gold,
                    "rank": self.placements[i],
                    "streak": p.streak,
                    "level": p.level,
                    "xp": p.xp,
                }
            )

    def _next_round(self) -> None:
        self.index += 1
        if self.match:
            self.match.prepare(self.round, self.live)
        refresh = []
        for p in self.live:
            p.remaining = MAX_ACTIONS
            if self.match and self.round.draft:
                continue
            if self.tactical and not self.match and self.round.number == 1:
                p.grant(self._loot[p.seat].choice(PARTS))
            if self.round.stage == 1:
                if self.round.number == 2:
                    continue
                p.gold += 2
                p.add_xp(2)
            else:
                total, interest = income(p.gold, p.streak)
                p.record_interest(interest)
                p.gold += total + (self.match.income_bonus(p) if self.match else 0)
                p.add_xp(2)
            if p.season is not None:
                self._season_rewards(p)
            if not p.locked:
                refresh.append(p)
            p.locked = False
        self._refresh(refresh)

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
                and min(p.costs) <= p.level <= 10
                and 0 <= p.xp < p.costs.get(p.level, 1)
            ):
                raise AssertionError(f"invalid economy or capacity on seat {p.seat}")
            if self.tactical and not self.placements[p.seat]:
                check_layout(p.board, p.bench, p.bag, p.grants)
                if self.match:
                    self.match.check(self.round, p)
                elif len(p.grants) != self.round.stage:
                    raise AssertionError("incorrect stage loot")
            if self.profile == SEASON:
                if p.season is None or p.season.collab != self.players[0].season.collab:
                    raise AssertionError("missing or inconsistent lobby group")
                p.season.check()
            if not set(p.pending) <= p.unlocked <= p.gated:
                raise AssertionError("invalid unlock queue")
            for key in p.shop:
                if key is not None:
                    if key in p.gated and key not in p.unlocked:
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
