"""Finite market. Visible shop offers reserve real copies."""

from collections import Counter
from random import Random

from .player import Player
from .rules import BY_TIER, ODDS, SHOP, SUPPLY, TIER


class Market:
    def __init__(self) -> None:
        self.stock = list(SUPPLY)

    def release(self, player: Player, *, leaving: bool = False) -> None:
        owned = {unit.key for unit in player.inventory()}
        for key in player.shop:
            if key is not None:
                self.stock[key] += 1
        for key in (set(player.shop) & player.gated) - owned:
            player.ignored[key] = min(4, player.ignored.get(key, 0) + 1)
        player.shop = [None] * SHOP
        if leaving:
            for unit in player.inventory():
                self.stock[unit.key] += unit.copies
            player.board.clear()
            player.bench.clear()

    def weight(self, key: int, player: Player, held: Counter, unlocked: Counter) -> int:
        if key not in player.gated:
            return 100 * self.stock[key]
        if key not in player.unlocked:
            return 0
        percent = 100 if held[key] else 100 - 20 * player.ignored.get(key, 0)
        if TIER[key] >= 4 and held[key] >= 3 and unlocked[key] < 4:
            percent //= 2
        return percent * self.stock[key]

    def fill(self, player: Player, rng: Random, unlocked: Counter) -> None:
        held = Counter()
        for unit in player.inventory():
            held[unit.key] += unit.copies
        if player.pending and self.stock[player.pending[0]]:
            key = player.pending.pop(0)
            player.shop[-1] = key
            self.stock[key] -= 1
        tiers = list(ODDS[player.level])
        for slot in range(SHOP):
            if player.shop[slot] is not None:
                continue
            while any(tiers):
                tier = rng.choices(range(5), weights=tiers)[0]
                units = BY_TIER[tier]
                weights = [self.weight(key, player, held, unlocked) for key in units]
                if not any(weights):
                    tiers[tier] = 0
                    continue
                key = rng.choices(units, weights=weights)[0]
                self.stock[key] -= 1
                player.shop[slot] = key
                break

    def refresh(
        self, seats: list[Player], live: list[Player], streams: list[Random], order: Random
    ) -> None:
        unlocked = Counter(key for p in live for key in p.unlocked)
        for player in seats:
            self.release(player)
        order.shuffle(seats)
        for player in seats:
            self.fill(player, streams[player.seat], unlocked)
