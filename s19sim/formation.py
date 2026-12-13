"""Position and equipment primitives for the optional tactical research profile."""

from itertools import combinations_with_replacement
from typing import NamedTuple

from .rules import sale_price

COLUMNS = 7
CELLS = COLUMNS * 4
OFF_BOARD = -1
BAG_SIZE = 8
SLOTS = 3
# Original abstract modifiers. Every completed item has exactly two ingredients.
POWER, GUARD, VITALITY, TEMPO = range(4)
PARTS = range(4)
RECIPES = tuple((n,) for n in PARTS) + tuple(combinations_with_replacement(PARTS, 2))


class Piece(NamedTuple):
    key: int
    stars: int = 1
    cell: int = OFF_BOARD
    items: tuple[int, ...] = ()

    @property
    def copies(self) -> int:
        return 3 ** (self.stars - 1)

    @property
    def refund(self) -> int:
        return sale_price(self.key, self.copies)


def attach(items: tuple[int, ...], item: int) -> tuple[int, ...] | None:
    """Combine a loose component even when all three slots are occupied."""
    if item in PARTS:
        for i, existing in enumerate(items):
            if existing in PARTS:
                recipe = tuple(sorted((existing, item)))
                return items[:i] + (RECIPES.index(recipe),) + items[i + 1 :]
    if len(items) < SLOTS:
        return items + (item,)
    return None


def merge_pieces(pieces: list[Piece], bag: list[int]) -> Piece:
    """Keep the first field position. Preserve completed items before loose parts."""
    anchor = pieces[0]
    items = ()
    for item in sorted((k for p in pieces for k in p.items), key=lambda k: k in PARTS):
        combined = attach(items, item)
        if combined is None:
            bag.append(item)
        else:
            items = combined
    return Piece(anchor.key, anchor.stars + 1, anchor.cell, items)


def move(board: list[Piece], index: int, target: int) -> None:
    previous = board[index].cell
    for i, other in enumerate(board):
        if other.cell == target:
            board[i] = other._replace(cell=previous)
            break
    board[index] = board[index]._replace(cell=target)


def first_empty(board: list[Piece]) -> int:
    used = {p.cell for p in board}
    return next(i for i in range(CELLS) if i not in used)


def check_layout(board: list[Piece], bench: list[Piece], bag: list[int], grants: list[int]) -> None:
    cells = {p.cell for p in board}
    if len(cells) != len(board) or not cells <= set(range(CELLS)):
        raise AssertionError("overlapping or invalid positions")
    if any(p.cell != OFF_BOARD for p in bench):
        raise AssertionError("benched piece on the board")
    parts = []
    for equipment in [bag, *(p.items for p in board + bench)]:
        if equipment is not bag and (
            len(equipment) > SLOTS or sum(i in PARTS for i in equipment) > 1
        ):
            raise AssertionError("invalid equipment slots")
        for item in equipment:
            if item not in range(len(RECIPES)):
                raise AssertionError("unknown item")
            parts.extend(RECIPES[item])
    if len(bag) > BAG_SIZE or sorted(parts) != sorted(grants):
        raise AssertionError("lost or duplicated components")
