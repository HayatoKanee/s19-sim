//! Direction is recorded at cast time. Occupants are sampled after movement.
//! Estimated speeds in hexes per tick. In the reviewed 2-5 web, the
//! projectile crosses about four spacings between +1060 and +1080 at 60 fps.
//! The windup is already included in the observed interval from the reset.
use super::{hits::Allocation, *};

impl Fight {
    pub(super) fn launch_projectile(&mut self, i: usize, j: usize, raw: i32, critical: bool) {
        let u = &self.units[i];
        let path = Allocation::Projectile(self.units[i].cell as u8, self.units[j].cell as u8);
        self.queue(
            Hit {
                allocate: path,
                spill: u.key == 14,
                stun: u.stats().stun,
                critical,
                ..Hit::new(i, j, raw, true)
            },
            2,
        );
    }

    pub(super) fn advance_projectile(&mut self, h: &mut Hit) -> bool {
        let Allocation::Projectile(from, to) = h.allocate else {
            return true;
        };
        let (from, to) = (from as usize, to as usize);
        let t = self.now - h.launch - 1;
        let speed = if self.units[h.src].key == 0 { 5 } else { 1 };
        let len = radius(from, to);
        let step = 4 * speed * speed;
        // ray gives an unnormalised projection. Compare squared projections
        // in (t-1, t] without a floating point square root.
        let crossed = |p: i32| {
            let square = p * p;
            step * (t - 1).pow(2) * len < square && square <= step * t.pow(2) * len
        };
        let first = self.sides[self.side(h.dst)]
            .iter()
            .filter_map(|&j| {
                let v = &self.units[j];
                if v.hp <= 0 || v.recovery > self.now || v.phased(self.now) {
                    return None;
                }
                let p = ray(from, to, v.cell)?;
                crossed(p).then_some((p, v.tie, j))
            })
            .min();
        if let Some((_, _, j)) = first {
            h.dst = j;
            h.allocate = Allocation::Single;
            return true;
        }
        if step * t * t < len {
            if let Some(q) = self.pending.get_mut(self.now as usize + 1) {
                // Preserve launch tick and source across intermediate steps.
                q.push(*h);
            }
        }
        false
    }
}
