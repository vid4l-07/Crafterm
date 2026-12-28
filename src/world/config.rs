use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldConfig {
    pub chunk_size: i32,
    pub load_distance: i32,
    pub biome_scale: i32,
    pub river_scale: i32,
    pub river_width: f64,
    pub lake_threshold: f64,
    pub entrance_probability: f64,
    pub biomes: Vec<Biome>,
    pub cave_size: i32,
    pub cave_iterations: u8,
    pub cave_wall_probability: f64,
    pub cave_ores: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Biome {
    pub ground: String,
    pub height: f64,
    pub moisture: f64,
    pub objects: BTreeMap<String, f64>,
}

impl Default for WorldConfig {
    fn default() -> Self {
        serde_json::from_str(include_str!("../../assets/world.json"))
            .expect("assets/world.json inválido")
    }
}

impl WorldConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !(4..=128).contains(&self.chunk_size)
            || !(1..=16).contains(&self.load_distance)
            || self.biome_scale < 8
            || self.river_scale < 8
            || !(25..=191).contains(&self.cave_size)
            || !(1..=12).contains(&self.cave_iterations)
            || self.biomes.is_empty()
        {
            return Err("Dimensiones o iteraciones del mundo fuera de rango".into());
        }
        let fraction = |value: &f64| (0.0..=1.0).contains(value);
        let distribution = |weights: &BTreeMap<String, f64>| {
            weights.values().all(fraction) && weights.values().sum::<f64>() <= 1.0
        };
        if ![
            self.river_width,
            self.lake_threshold,
            self.entrance_probability,
            self.cave_wall_probability,
        ]
        .iter()
        .all(fraction)
            || !distribution(&self.cave_ores)
            || self.biomes.iter().any(|b| {
                b.ground.is_empty()
                    || !fraction(&b.height)
                    || !fraction(&b.moisture)
                    || !distribution(&b.objects)
            })
        {
            return Err("Bioma o probabilidades del mundo inválidos".into());
        }
        Ok(())
    }
}
