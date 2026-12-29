//! Catálogo compartido por la simulación y la interfaz.
//! Los identificadores son claves estables del guardado y del protocolo.

mod inventory;

use crate::shared::{Tile, Zone};
use serde::Deserialize;
use std::collections::BTreeMap;

pub use inventory::{ARMOR, BAG, Inventory, Stack};

#[derive(Clone, Debug)]
pub struct Data {
    pub items: BTreeMap<String, Item>,
    pub blocks: BTreeMap<String, Block>,
    pub mobs: BTreeMap<String, MobDef>,
    pub recipes: Vec<Recipe>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Item {
    pub name: String,
    pub stack: u16,
    pub durability: u16,
    pub tool: String,
    pub tier: u16,
    pub damage: u16,
    pub cooldown: f32,
    pub range: u16,
    pub armor: u16,
    pub equip: Option<usize>,
    pub food: u16,
    pub place: Option<String>,
}

impl Default for Item {
    fn default() -> Self {
        Self {
            name: String::new(),
            stack: 64,
            durability: 0,
            tool: String::new(),
            tier: 0,
            damage: 2,
            cooldown: 0.48,
            range: 1,
            armor: 0,
            equip: None,
            food: 0,
            place: None,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Block {
    pub name: String,
    pub solid: bool,
    pub opaque: bool,
    /// Las vetas forman parte de la pared en cuevas y son rocas sueltas en superficie.
    pub opaque_in_caves: bool,
    /// Construcción fija cuyo aspecto puede recordar cada jugador.
    pub structure: bool,
    pub tool: String,
    pub tier: u16,
    /// El valor cero indica un bloque permanente.
    pub seconds: f32,
    pub drops: Vec<(String, u16)>,
    /// Permite observar desde el bloque las casillas alcanzadas por su luz.
    pub grants_vision: bool,
    pub light: Option<Glow>,
}

#[derive(Clone, Debug, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Glow {
    pub radius: f32,
    pub intensity: f32,
    pub color: [u8; 3],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MobDef {
    pub name: String,
    pub hostile: bool,
    pub grounds: Vec<String>,
    pub night: bool,
    pub chance: f32,
    pub hp: u16,
    pub damage: u16,
    pub range: u16,
    pub speed: f32,
    pub drops: Vec<(String, u16)>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub out: (String, u16),
    pub cost: Vec<(String, u16)>,
    pub station: Option<String>,
}

impl Data {
    pub fn load() -> Result<Self, String> {
        fn read<T: serde::de::DeserializeOwned>(file: &str, json: &str) -> Result<T, String> {
            serde_json::from_str(json).map_err(|e| format!("{file}: {e}"))
        }
        let data = Self {
            items: read("items.json", include_str!("../../assets/items.json"))?,
            blocks: read("blocks.json", include_str!("../../assets/blocks.json"))?,
            mobs: read("mobs.json", include_str!("../../assets/mobs.json"))?,
            recipes: read("recipes.json", include_str!("../../assets/recipes.json"))?,
        };
        data.validate()?;
        Ok(data)
    }

    pub fn blocks_sight(&self, tile: &Tile, zone: Zone) -> bool {
        tile.object
            .as_ref()
            .and_then(|id| self.blocks.get(id))
            .is_some_and(|b| b.opaque || (b.opaque_in_caves && matches!(zone, Zone::Cave(_))))
    }

    pub fn stack(&self, id: &str, n: u16) -> Stack {
        Stack {
            id: id.into(),
            count: n,
            wear: self.items.get(id).map_or(0, |item| item.durability),
        }
    }

    fn validate(&self) -> Result<(), String> {
        let valid_stack = |(id, count): &(String, u16)| {
            self.items
                .get(id)
                .is_some_and(|item| (1..=item.stack).contains(count))
        };
        for (id, item) in &self.items {
            if id.is_empty()
                || item.name.is_empty()
                || item.stack == 0
                || item.range == 0
                || !(0.05..=30.0).contains(&item.cooldown)
                || (item.durability > 0 || item.equip.is_some()) && item.stack != 1
                || item.equip.is_some_and(|index| index >= ARMOR)
                || item
                    .place
                    .as_ref()
                    .is_some_and(|block| !self.blocks.contains_key(block))
            {
                return Err(format!("Objeto incorrecto en items.json: {id}"));
            }
        }
        for (id, block) in &self.blocks {
            if id.is_empty()
                || block.name.is_empty()
                || !block.seconds.is_finite()
                || block.seconds < 0.0
                || !block.drops.iter().all(valid_stack)
                || block.tool.is_empty() && block.tier > 0
                || !block.tool.is_empty()
                    && !self
                        .items
                        .values()
                        .any(|item| item.tool == block.tool && item.tier >= block.tier)
                || block.light.as_ref().is_some_and(|light| {
                    !(0.1..=32.0).contains(&light.radius) || !(0.0..=8.0).contains(&light.intensity)
                })
            {
                return Err(format!("Bloque incorrecto en blocks.json: {id}"));
            }
        }
        for (id, mob) in &self.mobs {
            if id.is_empty()
                || mob.name.is_empty()
                || mob.hp == 0
                || mob.grounds.is_empty()
                || !mob.chance.is_finite()
                || mob.chance < 0.0
                || !(0.01..=20.0).contains(&mob.speed)
                || !mob.drops.iter().all(valid_stack)
            {
                return Err(format!("Criatura incorrecta en mobs.json: {id}"));
            }
        }
        if self.recipes.is_empty() {
            return Err("Se necesita al menos una receta".into());
        }
        for recipe in &self.recipes {
            if !valid_stack(&recipe.out)
                || recipe.cost.is_empty()
                || recipe
                    .cost
                    .iter()
                    .any(|(id, n)| *n == 0 || !self.items.contains_key(id))
                || recipe
                    .station
                    .as_ref()
                    .is_some_and(|id| !self.blocks.contains_key(id))
            {
                return Err(format!(
                    "Receta incorrecta en recipes.json: {}",
                    recipe.out.0
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
