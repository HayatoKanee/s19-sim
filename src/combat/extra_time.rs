//! The calibrated profile starts the first stack at 30.00s. Legacy profiles
//! retain their original 30.25s boundary and scaling. CC immunity and movement
//! after the boundary remain provisional.
use super::Fight;

impl Fight {
    pub(super) fn update_overtime(&mut self) {
        let t = self.now;
        if t < 120 || t % 4 != 0 {
            return;
        }
        self.ot = 10 * (1 + (t - 120) / 4).min(15);
        for u in &mut self.units {
            u.sustain = (100 - self.ot).max(30);
            if t >= 152 {
                u.overtime_immune = true;
                u.slow = 0;
                u.stun = 0;
            }
        }
    }
}
