use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Tank,
    Fighter,
    Caster,
    Assassin,
    Specialist,
    Marksman,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Stats {
    pub key: usize,
    pub cost: i32,
    pub gated: bool,
    pub supply: i32,
    pub role: Role,
    pub groups: u32,
    pub hp: [i32; 4],
    pub ad: [i32; 3],
    pub speed: i32,
    pub armor: i32,
    pub resist: i32,
    pub reach: i32,
    pub start: i32,
    pub cap: i32,
    pub mana_lock: i32,
    pub action_lock: i32,
    pub delay: i32,
    pub stun: i32,
    pub power: [i32; 3],
    pub physical: bool,
    pub shield: [i32; 3],
    pub heal: [i32; 3],
    pub share: bool,
    pub area: i32,
    pub duration: i32,
    pub repeat: i32,
    pub shield_pct: i32,
    pub heal_pct: i32,
    pub health_power: i32,
    pub lifesteal: i32,
    pub nearest: usize,
    pub self_centered: bool,
    pub gain_health: [i32; 3],
}
impl Stats {
    pub fn has(&self, n: usize) -> bool {
        self.groups & (1 << n) != 0
    }
}
#[derive(Deserialize)]
pub struct Rules {
    pub units: Vec<Stats>,
    pub odds: [[i32; 5]; 11],
}
pub static RULES: LazyLock<Rules> = LazyLock::new(|| {
    serde_json::from_str(include_str!("client.data")).expect("pinned client rules")
});
pub const PVP: [i32; 9] = [0, 0, 2, 6, 7, 10, 12, 17, 150];
pub const PVE: [i32; 9] = [0, 0, 2, 4, 6, 9, 12, 18, 30];
pub const RECIPES: [&[usize]; 14] = [
    &[0],
    &[1],
    &[2],
    &[3],
    &[0, 0],
    &[0, 1],
    &[0, 2],
    &[0, 3],
    &[1, 1],
    &[1, 2],
    &[1, 3],
    &[2, 2],
    &[2, 3],
    &[3, 3],
];
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Piece(
    pub usize,
    pub usize,
    pub i32,
    #[serde(default)] pub Vec<usize>,
);
pub fn counts(team: &[Piece]) -> [usize; 27] {
    let mut counts = [0; 27];
    let mut seen = 0u128;
    for p in team {
        if seen & (1 << p.0) == 0 {
            seen |= 1 << p.0;
            for (n, c) in counts.iter_mut().enumerate() {
                *c += RULES.units[p.0].has(n) as usize;
            }
        }
    }
    counts
}
