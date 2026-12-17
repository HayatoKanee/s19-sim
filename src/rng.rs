//! Replay-compatible integer and UTF-8 seeds, rejection sampling and 53-bit draws.
use sha2::{Digest, Sha512};

pub struct Random {
    state: [u32; 624],
    index: usize,
}

impl Random {
    pub fn named(name: &str) -> Self {
        let mut bytes = name.as_bytes().to_vec();
        bytes.extend(Sha512::digest(name.as_bytes()));
        bytes.reverse();
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        let words = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b))
            .collect::<Vec<_>>();
        Self::seed(&words)
    }

    pub fn seed(words: &[u32]) -> Self {
        let length = words.iter().rposition(|x| *x != 0).unwrap_or(0) + 1;
        let mut mt = [0u32; 624];
        mt[0] = 19650218;
        for i in 1..624 {
            mt[i] = (mt[i - 1] ^ (mt[i - 1] >> 30))
                .wrapping_mul(1812433253)
                .wrapping_add(i as u32);
        }
        let mut i = 1;
        for pass in 0..2 {
            let count = if pass == 0 { 624.max(length) } else { 623 };
            for j in 0..count {
                let v = mt[i - 1] ^ (mt[i - 1] >> 30);
                mt[i] = if pass == 0 {
                    (mt[i] ^ v.wrapping_mul(1664525))
                        .wrapping_add(words.get(j % length).copied().unwrap_or_default())
                        .wrapping_add((j % length) as u32)
                } else {
                    (mt[i] ^ v.wrapping_mul(1566083941)).wrapping_sub(i as u32)
                };
                i += 1;
                if i == 624 {
                    mt[0] = mt[623];
                    i = 1;
                }
            }
        }
        mt[0] = 1 << 31;
        Self {
            state: mt,
            index: 624,
        }
    }

    pub fn word(&mut self) -> u32 {
        if self.index == 624 {
            for k in 0..624 {
                let y = (self.state[k] & 0x80000000) | (self.state[(k + 1) % 624] & 0x7fffffff);
                self.state[k] = self.state[(k + 397) % 624]
                    ^ (y >> 1)
                    ^ if y & 1 == 1 { 0x9908b0df } else { 0 };
            }
            self.index = 0;
        }
        let mut y = self.state[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c5680;
        y ^= (y << 15) & 0xefc60000;
        y ^ (y >> 18)
    }
    pub fn tie(&mut self) -> u64 {
        ((self.word() as u64 >> 5) << 26) | (self.word() as u64 >> 6)
    }
    pub fn below(&mut self, n: usize) -> usize {
        assert!(n > 0 && n <= u32::MAX as usize);
        loop {
            let k = self.word() >> (n as u32).leading_zeros();
            if (k as usize) < n {
                return k as usize;
            }
        }
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1))
        }
    }
    pub fn battle_key(&mut self, n: usize) -> [u32; 5] {
        for _ in 0..n {
            self.tie();
        }
        let mut words = [0; 5];
        for i in 0..4 {
            let x = self.word();
            words[i] |= x << 16;
            words[i + 1] = x >> 16;
        }
        words
    }
}
