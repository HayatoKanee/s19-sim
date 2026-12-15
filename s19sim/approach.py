"""Deployment-only hypotheses for the 19.1C position and timing study.

No observation, end state, encounter ID or recorded route is an input. Source
and destination are absolute board cells. Rotate by 180 degrees on side swap.
"""

from functools import lru_cache

from .arena import DIST, NEIGHBORS
from .duel import CENTERS, HZ, PRIORITY
from .ordered import ClientEncounter


def _squared(origin: int, target: int) -> int:
    x, y = CENTERS[origin]
    a, b = CENTERS[target]
    return (x - a) ** 2 + 3 * (y - b) ** 2


# Four times squared center distance, in units of neighboring hexes.
RADII = tuple(tuple(_squared(i, j) for j in range(len(DIST))) for i in range(len(DIST)))


def within(origin: int, goal: int, reach: int) -> bool:
    # A four-range unit at a diagonal offset can be in range even when
    # the graph distance is five. The straight fifth hex is still out.
    if reach == 4:
        return RADII[origin][goal] < 4 * (reach + 1) ** 2
    return DIST[origin][goal] <= reach


@lru_cache(maxsize=16384)
def approach(
    origin: int, goal: int, reach: int, blocked: frozenset[int], reverse: bool
) -> tuple[int, int | None] | None:
    """Shortest walk to a free firing hex, including alternative destinations."""
    if within(origin, goal, reach):
        return 0, None
    # At equal cost, favor the endpoint closest to the starting location.
    # Earlier layers retain the first hop and never permit crossing a unit.
    seen = set(blocked)
    seen.add(origin)
    frontier = {origin: origin}
    depth = 0
    direction = -1 if reverse else 1
    while frontier:
        depth += 1
        following = {}
        for pos, first in frontier.items():
            options = sorted(
                (n for n in NEIGHBORS[pos] if n not in seen),
                key=lambda n: (DIST[n][goal], RADII[n][goal], direction * n),
            )
            for n in options:
                seen.add(n)
                following[n] = n if pos == origin else first
        ends = [n for n in following if within(n, goal, reach)]
        if ends:
            # In an exact tie take the rear firing position. Use the attacker's
            # orientation, never the loading order of the two supplied rosters.
            dest = min(ends, key=lambda n: (RADII[origin][n], -direction * n))
            return depth, following[dest]
        frontier = following
    return None


class ApproachStudy(ClientEncounter):
    """Evaluate legal attack positions before committing to a target."""

    def movement_due(self, i: int) -> bool:
        # Three advances per second on the 4 Hz clock during a continuous walk.
        return self.now % HZ != HZ // 2

    def aim(self, i: int, foes: list[int], occupied: set[int]) -> int | None:
        u = self.units[i]
        if u.target in foes and within(u.cell, self.units[u.target].cell, u.reach):
            return None

        blocked = frozenset(occupied)
        reverse = i >= self.split
        candidates = []
        for j in foes:
            v = self.units[j]
            route = approach(u.cell, v.cell, u.reach, blocked, reverse)
            if route is None:
                continue
            steps, first = route
            rank = (
                steps,
                DIST[u.cell][v.cell],
                RADII[u.cell][v.cell],
                PRIORITY.get(v.role, 1),
                j != u.target,
                v.tie,
                self.slot[j],
            )
            candidates.append((rank, j, first))
        if not candidates:
            u.target = -1
            return None
        nearest = min(candidates)
        rank, anchor, _ = nearest
        # Only neighbors of the original candidate can intercept. Resolving
        # from a fixed anchor avoids chaining through a row of protectors.
        protectors = (
            (other, j, step)
            for other, j, step in candidates
            if other[:2] == rank[:2]
            and other[3] < rank[3]
            and DIST[self.units[anchor].cell][self.units[j].cell] == 1
        )
        _, best, first = min(protectors, key=lambda c: (c[0][3], c[0]), default=nearest)
        u.target = best
        if u.reach == 4 and self.now == 1 and first is not None:
            # Wait for the opening melee step, without firing out of range.
            u.target = -1
            return None
        return first
