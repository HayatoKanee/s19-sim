"""Original full-match rules. Draws, offers and encounters use separate seeded streams."""

from random import Random

from .augments import COMBAT, LEGACY
from .formation import PARTS, Piece
from .market import Market
from .player import ACTIONS, DRAFT, END, UPGRADE, Offer, Phase, Player
from .rules import AUGMENTS, BY_TIER, OPEN, SEATS, Round

NEUTRAL = -1
PERKS = LEGACY
STARTERS = tuple(k for k in BY_TIER[0] if k in OPEN)


class Match:
    def __init__(self, seed: int, *, season: bool = False):
        self.pool = ("grant", "study", "savings", *COMBAT) if season else PERKS
        self._draft = Random(f"{seed}/shared-draft")
        self._encounters = Random(f"{seed}/encounters")
        self._choices = [Random(f"{seed}/choice/{i}") for i in range(SEATS)]
        self.perks: list[list[str]] = [[] for _ in range(SEATS)]
        self.upgrades: list[tuple[str, ...]] = [()] * SEATS
        self.queue: list[int] = []
        self.offers: list[Offer] = []
        self.neutrals: tuple[Piece, ...] = ()

    def prepare(self, rnd: Round, live: list[Player]) -> None:
        self.neutrals = ()
        if rnd.draft:
            # Shuffle before the stable sort to break ties independently of seat order.
            order = live.copy()
            self._draft.shuffle(order)
            self.queue = [p.seat for p in sorted(order, key=lambda p: p.hp)]
            n = len(live)
            keys = self._draft.sample(STARTERS, n) if rnd.stage == 1 else [None] * n
            parts = list(PARTS) * 2
            self._draft.shuffle(parts)
            self.offers = [
                Offer(
                    key,
                    parts[i],
                    2 if key is None and i % 2 else 0,
                    2 if key is None and not i % 2 else 0,
                )
                for i, key in enumerate(keys)
            ]
        elif not rnd.pvp:
            # One shared practice formation. Neutral units never touch the shop pool.
            n = rnd.number if rnd.stage == 1 else rnd.stage + 1
            slots = (3, 5, 23, 1, 25, 10, 21, 26)
            self.neutrals = tuple(
                Piece(key, 1 + int(rnd.stage >= 4 and i < rnd.stage - 2), slots[i])
                for i, key in enumerate(self._encounters.sample(STARTERS, n))
            )
        if rnd in AUGMENTS:
            for p in live:
                available = [k for k in self.pool if k not in self.perks[p.seat]]
                self.upgrades[p.seat] = tuple(self._choices[p.seat].sample(available, 3))

    def phase(self, rnd: Round, seat: int) -> Phase:
        return Phase(
            "draft" if rnd.draft else "pvp" if rnd.pvp else "pve",
            tuple(self.offers),
            self.upgrades[seat],
            tuple(self.perks[seat]),
        )

    def legal(self, p: Player) -> tuple[int, ...]:
        if self.queue:
            return tuple(range(DRAFT, DRAFT + len(self.offers))) if self.queue[0] == p.seat else ()
        if self.upgrades[p.seat]:
            return tuple(range(UPGRADE, UPGRADE + len(self.upgrades[p.seat])))
        if p.level == 1:
            return tuple(a for a in p.legal() if a == END or len(ACTIONS) <= a < DRAFT)
        return p.legal()

    def draft(self, p: Player, index: int, market: Market) -> None:
        self.queue.pop(0)
        offer = self.offers.pop(index)
        if offer.key is not None:
            p.board.append(Piece(offer.key, cell=3))
            market.stock[offer.key] -= 1
        p.grant(offer.part)
        p.gold += offer.gold
        p.add_xp(offer.xp)
        p.remaining = 0

    def upgrade(self, p: Player, index: int) -> None:
        choice = self.upgrades[p.seat][index]
        self.perks[p.seat].append(choice)
        self.upgrades[p.seat] = ()
        if choice == "grant":
            p.gold += 8
        elif choice == "study":
            p.add_xp(8)

    def income_bonus(self, p: Player) -> int:
        return int("savings" in self.perks[p.seat] and p.gold >= 20)

    def check(self, rnd: Round, p: Player) -> None:
        expected = rnd.stage - int((rnd.stage > 1 and rnd.number < 4) or p.seat in self.queue)
        if len(p.grants) != expected:
            raise AssertionError("incorrect draft loot")
        if len(self.offers) != len(self.queue) or (self.queue and not rnd.draft):
            raise AssertionError("invalid shared draft")
        chosen = self.perks[p.seat]
        if len(chosen) != sum(r <= rnd for r in AUGMENTS) - bool(self.upgrades[p.seat]):
            raise AssertionError("incorrect upgrade count")
        if len(set(chosen)) != len(chosen) or not set(chosen) <= set(self.pool):
            raise AssertionError("invalid upgrade")
