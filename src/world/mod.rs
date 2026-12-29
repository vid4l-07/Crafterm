//! Solo terreno original. El servidor aplica las modificaciones persistentes
//! aparte, de modo que expulsar un chunk no requiere escribirlo en disco.
mod cave;
mod config;
mod light;
mod surface;

use crate::shared::{Pos, Tile, Zone};
use std::collections::{BTreeMap, HashMap};

use cave::Cave;
pub use config::{Biome, WorldConfig};
pub use light::{Light, LitCell, daylight, lighting, visible};

pub struct World {
    seed: u64,
    config: WorldConfig,
    chunks: HashMap<Pos, Vec<Tile>>,
    caves: HashMap<Pos, Cave>,
    boundary: Tile,
}

impl World {
    pub fn new(seed: u64, config: WorldConfig) -> Self {
        Self {
            seed,
            config,
            chunks: HashMap::new(),
            caves: HashMap::new(),
            boundary: tile("cave", Some("bedrock")),
        }
    }

    pub fn tile(&mut self, zone: Zone, p: Pos) -> &Tile {
        match zone {
            Zone::Surface => {
                let size = self.config.chunk_size;
                let key = chunk(p, size);
                let tiles = self
                    .chunks
                    .entry(key)
                    .or_insert_with(|| surface::generate_chunk(self.seed, &self.config, key));
                let index = p.y.rem_euclid(size) * size + p.x.rem_euclid(size);
                &tiles[index as usize]
            }
            Zone::Cave(entrance) => {
                let cave = self
                    .caves
                    .entry(entrance)
                    .or_insert_with(|| Cave::generate(self.seed, entrance, &self.config));
                cave.get(p).unwrap_or(&self.boundary)
            }
        }
    }

    pub fn cave_spawn(&mut self, entrance: Pos) -> Pos {
        self.caves
            .entry(entrance)
            .or_insert_with(|| Cave::generate(self.seed, entrance, &self.config))
            .spawn
    }

    pub fn retain(&mut self, players: &[(Zone, Pos)]) {
        let size = self.config.chunk_size;
        let distance = self.config.load_distance as u32;
        self.chunks.retain(|key, _| {
            players.iter().any(|&(zone, pos)| {
                let center = chunk(pos, size);
                zone == Zone::Surface
                    && center.x.abs_diff(key.x) <= distance
                    && center.y.abs_diff(key.y) <= distance
            })
        });
        self.caves.retain(|&entrance, _| {
            players
                .iter()
                .any(|&(zone, _)| zone == Zone::Cave(entrance))
        });
    }
}

fn chunk(p: Pos, size: i32) -> Pos {
    Pos::new(p.x.div_euclid(size), p.y.div_euclid(size))
}

fn tile(ground: &str, object: Option<&str>) -> Tile {
    Tile {
        ground: ground.to_owned(),
        object: object.map(str::to_owned),
        floor: None,
    }
}

// Mezcla SplitMix64 sobre coordenadas completas. Cada campo usa una sal
// diferente para desacoplar, por ejemplo, humedad y distribución de árboles.
fn hash(seed: u64, p: Pos, salt: u64) -> u64 {
    let xy = (u64::from(p.x as u32) << 32) | u64::from(p.y as u32);
    let mut z = xy ^ seed.wrapping_mul(0x9e3779b97f4a7c15) ^ salt.wrapping_mul(0xd1b54a32d192ed03);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn random(seed: u64, p: Pos, salt: u64) -> f64 {
    (hash(seed, p, salt) >> 11) as f64 / (1_u64 << 53) as f64
}

// El orden léxico de BTreeMap preserva la selección entre ejecuciones.
fn select(weights: &BTreeMap<String, f64>, mut roll: f64) -> Option<&str> {
    for (id, probability) in weights {
        if roll < *probability {
            return Some(id);
        }
        roll -= probability;
    }
    None
}

#[cfg(test)]
mod tests;
