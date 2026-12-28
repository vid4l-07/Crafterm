use serde::{Deserialize, Serialize};

pub type Rgb = [u8; 3];

#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
}

impl Pos {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
    pub fn offset(self, dx: i32, dy: i32) -> Self {
        Self::new(self.x.saturating_add(dx), self.y.saturating_add(dy))
    }
    pub fn dist(self, other: Self) -> f32 {
        (self.x.abs_diff(other.x) as f32).hypot(self.y.abs_diff(other.y) as f32)
    }
    pub fn neighbors(self) -> impl Iterator<Item = Pos> {
        [
            (0, 1),
            (0, -1),
            (-1, 0),
            (1, 0),
            (-1, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
        ]
        .into_iter()
        .map(move |(x, y)| self.offset(x, y))
    }
}
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub enum Zone {
    #[default]
    Surface,
    Cave(Pos),
}

#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct Location {
    pub zone: Zone,
    pub pos: Pos,
}
impl Location {
    pub fn at(self, pos: Pos) -> Self {
        Self { pos, ..self }
    }
    pub fn near(self, other: Self, r: f32) -> bool {
        self.zone == other.zone && self.pos.dist(other.pos) <= r
    }
}
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tile {
    pub ground: String,
    pub floor: Option<String>,
    pub object: Option<String>,
}

pub fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
}
pub fn safe_text(s: &str, limit: usize) -> bool {
    s.len() <= limit && !s.chars().any(char::is_control)
}
