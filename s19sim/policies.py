"""Reproducible sanity checks. None of these heuristics are game rules."""

from collections.abc import Callable
from random import Random

from .arena import BACK, FRONT
from .combat import rating
from .formation import COLUMNS, GUARD, PARTS, RECIPES, VITALITY
from .player import COLLECT, END, INDEX, ROLL, TACTICAL_INDEX, XP_BUY, Action, Observation, Unit
from .rules import COST

Policy = Callable[[Observation], int]


def baseline(obs: Observation) -> int:
    """Fill slots, improve a unit, then invest excess gold."""
    if obs.phase and obs.phase.offers:
        return max(
            zip(obs.phase.offers, obs.legal, strict=True),
            key=lambda pair: pair[0].gold + pair[0].xp,
        )[1]
    if obs.phase and obs.phase.upgrades:
        return obs.legal[0]
    reserve = 30 if obs.hp > 35 else 0
    if obs.bench:
        best = max(range(len(obs.bench)), key=lambda i: rating(obs.bench[i]))
        if len(obs.board) < obs.level:
            return INDEX[Action("field", best)]
        worst = min(range(len(obs.board)), key=lambda i: rating(obs.board[i]))
        if rating(obs.bench[best]) > rating(obs.board[worst]):
            return INDEX[Action("swap", best, worst)]
    owned = obs.board + obs.bench
    offers = []
    for i, key in enumerate(obs.shop):
        if key is None:
            continue
        action = INDEX[Action("buy", i)]
        if action not in obs.legal:
            continue
        unit = Unit(key)
        pairs = sum(u.key == key and u.stars == 1 for u in owned)
        if pairs == 2:
            return action
        if len(obs.board) < obs.level or (
            len(obs.bench) < 7
            and (pairs or rating(unit) > min(map(rating, obs.board)))
            and obs.gold - COST[key] >= reserve
        ):
            offers.append((pairs, rating(unit), action))
    if offers:
        return max(offers)[2]
    if COLLECT in obs.legal and obs.gold - obs.season.offer >= reserve:
        return COLLECT
    if XP_BUY in obs.legal and obs.gold >= reserve + 4:
        return XP_BUY
    if ROLL in obs.legal and obs.gold >= reserve + 2 and len(obs.bench) < 8:
        return ROLL
    return plan_formation(obs) if obs.bag is not None else END


def plan_formation(obs: Observation) -> int:
    """A simple, convergent positioning and crafting policy for tactical runs."""
    if not obs.board:
        return END
    if obs.bag:
        want_front = RECIPES[obs.bag[0]][0] in (GUARD, VITALITY)
        candidates = [
            j for j in range(len(obs.board)) if TACTICAL_INDEX[Action("equip", 0, j)] in obs.legal
        ]

        def priority(j: int) -> tuple[bool, bool, int]:
            piece = obs.board[j]
            return (
                any(k in PARTS for k in piece.items),
                piece.key in (FRONT if want_front else BACK),
                rating(piece),
            )

        if candidates:
            return TACTICAL_INDEX[Action("equip", 0, max(candidates, key=priority))]
    # Preserve columns when upgrades reorder the compact board list.
    preferred = [0 if u.key in FRONT else 3 if u.key in BACK else 1 for u in obs.board]
    settled = {
        u.cell for u, row in zip(obs.board, preferred, strict=True) if u.cell // COLUMNS == row
    }
    occupied = {u.cell for u in obs.board}
    for i, row in enumerate(preferred):
        if obs.board[i].cell in settled:
            continue
        candidates = [
            row * COLUMNS + c for c in (3, 2, 4, 1, 5, 0, 6) if row * COLUMNS + c not in settled
        ]
        if candidates:
            cell = next((c for c in candidates if c not in occupied), candidates[0])
            return TACTICAL_INDEX[Action("move", i, cell)]
    return END


def make_policy(name: str, seed: int, seat: int) -> Policy:
    if name == "baseline":
        return baseline
    if name == "hold":
        return lambda obs: END if END in obs.legal else obs.legal[0]
    if name == "random":
        rng = Random(f"{seed}/policy/{seat}")
        return lambda obs: (
            END if END in obs.legal and rng.random() < 0.25 else rng.choice(obs.legal)
        )
    raise ValueError(f"unknown policy {name}")
