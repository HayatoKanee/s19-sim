//! 8 rows of 7 staggered hexes. Path ties use the mover's own orientation.
use std::sync::LazyLock;
pub fn center(p: usize) -> (i32, i32) {
    ((2 * (p % 7) + p / 7 % 2) as i32, (p / 7) as i32)
}
pub fn radius(p: usize, g: usize) -> i32 {
    let (x, y) = center(p);
    let (a, b) = center(g);
    (x - a).pow(2) + 3 * (y - b).pow(2)
}
pub fn ray(p: usize, g: usize, k: usize) -> Option<i32> {
    let (x, y) = center(p);
    let (a, b) = center(g);
    let (c, d) = center(k);
    let (dx, dy, cx, cy) = (a - x, b - y, c - x, d - y);
    let proj = dx * cx + 3 * dy * cy;
    let len = radius(p, g);
    (proj > 0 && proj <= len && 3 * (dx * cy - dy * cx).pow(2) <= len).then_some(proj)
}
fn hex(p: usize, g: usize) -> i32 {
    let axial = |i: usize| ((i % 7) as i32 - (i / 14) as i32, (i / 7) as i32);
    let (a, b) = axial(p);
    let (x, y) = axial(g);
    (x - a).abs().max((y - b).abs()).max((x + y - a - b).abs())
}
pub static DIST: LazyLock<[[i32; 56]; 56]> =
    LazyLock::new(|| std::array::from_fn(|i| std::array::from_fn(|j| hex(i, j))));
pub(crate) static NEIGHBORS: LazyLock<[Vec<usize>; 56]> =
    LazyLock::new(|| std::array::from_fn(|i| (0..56).filter(|&n| DIST[i][n] == 1).collect()));
/// A deterministic total order of the six neighbouring cells, before
/// removing occupied/visited cells. Filtering commutes with this sort.
/// Keep one 56-cell array per destination so the BFS only looks it up once.
pub(crate) struct Order {
    cells: [u8; 6],
    len: u8,
}
impl Order {
    pub(crate) fn cells(&self) -> impl Iterator<Item = usize> + '_ {
        self.cells[..usize::from(self.len)]
            .iter()
            .map(|&n| usize::from(n))
    }
}
type Paths = Vec<[Order; 56]>;
fn orders(study: bool) -> Paths {
    (0..112)
        .map(|i| {
            let reverse = i >= 56;
            let goal = i % 56;
            std::array::from_fn(|p| {
                let row = p / 7;
                let rear = if reverse { row < 3 } else { row > 4 };
                let len = NEIGHBORS[p].len();
                let mut cells = [0u8; 6];
                for (d, &s) in cells.iter_mut().zip(&NEIGHBORS[p]) {
                    *d = s as u8;
                }
                cells[..len].sort_unstable_by_key(|&n| {
                    let n = usize::from(n);
                    (
                        DIST[n][goal],
                        if study {
                            radius(n, goal)
                        } else {
                            i32::from((n / 7 == row) == rear)
                        },
                        if reverse { 55 - n } else { n },
                    )
                });
                Order {
                    cells,
                    len: len as u8,
                }
            })
        })
        .collect()
}

pub(crate) fn toward(goal: usize, reverse: bool, study: bool) -> &'static [Order; 56] {
    static LEGACY: LazyLock<Paths> = LazyLock::new(|| orders(false));
    static APPROACH: LazyLock<Paths> = LazyLock::new(|| orders(true));
    let paths = if study { &APPROACH } else { &LEGACY };
    &paths[goal + 56 * usize::from(reverse)]
}

pub fn route(
    start: usize,
    goal: usize,
    reach: i32,
    mut occupied: u64,
    reverse: bool,
) -> Option<usize> {
    let order = toward(goal, reverse, false);
    let mut queue = [(0, 0); 56];
    queue[0] = (start, start);
    let (mut head, mut tail) = (0, 1);
    occupied |= 1 << start;
    while head < tail {
        let (p, first) = queue[head];
        head += 1;
        for n in order[p].cells() {
            if occupied & (1 << n) != 0 {
                continue;
            }
            let step = if p == start { n } else { first };
            if DIST[n][goal] <= reach {
                return Some(step);
            }
            occupied |= 1 << n;
            queue[tail] = (n, step);
            tail += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_neighbors_keep_the_original_route_order_for_both_sides() {
        for cell in 0..56 {
            let row = cell / 7;
            let neighbors = &NEIGHBORS[cell];
            for target in 0..56 {
                for reverse in [false, true] {
                    let rear = if reverse { row < 3 } else { row > 4 };
                    let tie = |n| if reverse { 55 - n } else { n };
                    for study in [false, true] {
                        let order = &toward(target, reverse, study)[cell];
                        for deleted in 0..1 << neighbors.len() {
                            let mut blocked = 0u64;
                            let mut original = Vec::new();
                            for (j, &n) in neighbors.iter().enumerate() {
                                if deleted & (1 << j) != 0 {
                                    blocked |= 1 << n;
                                } else {
                                    original.push(n);
                                }
                            }
                            if study {
                                original.sort_unstable_by_key(|&n| {
                                    (DIST[n][target], radius(n, target), tie(n))
                                });
                            } else {
                                original.sort_unstable_by_key(|&n| {
                                    (DIST[n][target], (n / 7 == row) == rear, tie(n))
                                });
                            }
                            assert!(order.cells().filter(|&n|blocked&(1<<n)==0).eq(original),
                                "cell {cell} to {target}, reverse {reverse}, study {study}, blocked {blocked:x}");
                        }
                    }
                }
            }
        }
    }
}
