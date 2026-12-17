//! Stage-relative action recognition. Non-transactional actions don't
//! participate. Preserve the longest suffix that is also a prefix on error.
use super::schedule::Gift;
use serde::Serialize;

#[derive(Default, Serialize)]
pub struct Code {
    pub stage: usize,
    pub card: u16,
    pub steps: &'static str,
    pub index: usize,
    pub done: bool,
    variant: usize,
}

pub fn variants(stage: usize) -> &'static [&'static str] {
    match stage {
        2 => &["BXRS"],
        3 => &["RBRBRRS", "XBRSXBR", "XRBBBBB"],
        4 => &["BRSBBRS", "BBXXSSR"],
        5 => &["XXRRBSBSXR", "BXSBXRBXSBXR"],
        _ => &["RSSSSBBBBX", "BSBSXXXRBS"],
    }
}
pub fn symbol(id: usize) -> Option<u8> {
    match id {
        1 => Some(b'R'),
        2 => Some(b'X'),
        4..=8 => Some(b'B'),
        9..=27 | 600..=617 => Some(b'S'),
        _ => None,
    }
}
impl Code {
    pub fn begin(&mut self, stage: usize, card: u16, choice: usize, level: usize) {
        if self.stage >= stage {
            return;
        }
        let variant = if stage >= 7 && self.stage == stage - 1 {
            1 - self.variant
        } else {
            choice
        };
        let steps = variants(stage)[variant];
        *self = Self {
            stage,
            card,
            steps,
            variant,
            ..Default::default()
        };
        self.skip(level);
    }
    fn skip(&mut self, level: usize) {
        if level >= 10 {
            while self.steps.as_bytes().get(self.index) == Some(&b'X') {
                self.index += 1;
            }
        }
    }
    pub fn enter(&mut self, id: usize, before: usize, after: usize) -> &'static [Gift] {
        if self.done || self.steps.is_empty() {
            return &[];
        }
        self.skip(before);
        if let Some(action) = symbol(id) {
            let active = |&&v: &&u8| before < 10 || v != b'X';
            let seq = self.steps.as_bytes();
            let prev = &seq[..self.index];
            if seq.get(self.index) == Some(&action) {
                self.index += 1;
            } else {
                let mut recent = prev.iter().filter(active).copied().collect::<Vec<_>>();
                recent.push(action);
                self.index = (0..=recent.len().min(seq.len()))
                    .rev()
                    .find_map(|len| {
                        let prefix = &recent[recent.len() - len..];
                        let mut pos = 0;
                        for &v in prefix {
                            while before >= 10 && seq.get(pos) == Some(&b'X') {
                                pos += 1;
                            }
                            if seq.get(pos) != Some(&v) {
                                return None;
                            }
                            pos += 1;
                        }
                        Some(pos)
                    })
                    .unwrap_or(0);
            }
        }
        self.skip(after);
        if self.index < self.steps.len() {
            return &[];
        }
        self.done = true;
        use Gift::*;
        match (self.stage, self.card) {
            (2, 340) => &[Component],
            (2, 341) => &[Component, Gold(3)],
            (2, 342) => &[Component, Gold(6)],
            (3, 340) => &[Gold(4), Cost(3), Cost(3)],
            (3, 341) => &[Gold(3), Cost(3), Cost(3), Cost(3)],
            (3, 342) => &[Gold(6), Cost(3), Cost(3), Cost(3)],
            (4, 340) => &[Gold(5), Cost(4), Cost(4)],
            (4, 341) => &[Gold(4), Cost(4), Cost(4), Cost(4)],
            (4, 342) => &[Cost(4); 5],
            (5, 340) => &[Gold(12), Cost(5), Cost(5)],
            (5, 341) => &[Gold(10), Cost(5), Cost(5), Cost(5)],
            (5, 342) => &[Gold(10), Cost(5), Cost(5), Cost(5), Cost(5)],
            (_, 340) => &[Gold(20)],
            (_, 341) => &[Gold(23)],
            (_, 342) => &[Gold(28)],
            _ => unreachable!(),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn id(b: u8) -> usize {
        match b {
            b'X' => 2,
            b'R' => 1,
            b'B' => 4,
            b'S' => 9,
            _ => unreachable!(),
        }
    }
    #[test]
    fn all_tiers_variants_and_levels_pay_exactly_once() {
        for stage in 2..=8 {
            for tier in 340..=342 {
                for (n, s) in variants(stage).iter().enumerate() {
                    for level in [9, 10] {
                        let mut code = Code::default();
                        code.begin(stage, tier, n, level);
                        let mut paid = 0;
                        for b in s.bytes().cycle().take(2 * s.len()) {
                            if level == 10 && b == b'X' {
                                continue;
                            }
                            let out = code.enter(id(b), level, level);
                            paid += usize::from(!out.is_empty());
                        }
                        assert!(code.done);
                        assert_eq!(paid, 1);
                    }
                }
            }
        }
    }
    #[test]
    fn reset_retains_an_overlapping_prefix_and_skips_non_actions() {
        let mut code = Code::default();
        code.begin(3, 341, 0, 5);
        for b in b"RBRBRB" {
            code.enter(id(*b), 5, 5);
        }
        assert_eq!(code.index, 4);
        code.enter(352, 5, 5);
        assert_eq!(code.index, 4);
        for b in b"RRS" {
            code.enter(id(*b), 5, 5);
        }
        assert!(code.done);
        code.begin(6, 341, 0, 9);
        code.begin(7, 341, 0, 9);
        assert_eq!(code.steps, variants(7)[1]);
    }
}
