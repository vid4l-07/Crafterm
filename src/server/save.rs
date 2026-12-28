use crate::{
    content::{Glow, Inventory, Stack},
    shared::*,
    world::WorldConfig,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufReader, BufWriter, Write},
    path::Path,
};

const FORMAT: u16 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rules {
    pub hz: u64,
    pub speed: f32,
    pub day_seconds: u64,
    pub autosave_seconds: u64,
    pub hunger_seconds: u64,
    pub heal_seconds: u64,
    pub heal_amount: u16,
    pub heal_food: u16,
    pub furnace_seconds: u64,
    pub starve_damage: u16,
    pub crop_seconds: u64,
    pub reach: f32,
    pub armor_percent: u16,
    pub hand_damage: u16,
    pub hand_cooldown: f32,
    pub spawn_seconds: u64,
    pub mob_limit: usize,
    pub detection: i32,
    pub mob_cooldown: f32,
    pub projectile_speed: u64,
    pub vision: i32,
    pub threshold: u8,
    pub personal: Glow,
}
impl Default for Rules {
    fn default() -> Self {
        serde_json::from_str(include_str!("../../assets/rules.json")).expect("rules.json")
    }
}
impl Rules {
    pub(super) fn validate(&self) -> bool {
        (5..=100).contains(&self.hz)
            && (0.1..=self.hz as f32).contains(&self.speed)
            && [
                self.day_seconds,
                self.autosave_seconds,
                self.hunger_seconds,
                self.heal_seconds,
                self.furnace_seconds,
                self.crop_seconds,
                self.spawn_seconds,
                self.projectile_speed,
            ]
            .iter()
            .all(|n| (1..=1_000_000).contains(n))
            && (1.5..=6.).contains(&self.reach)
            && (8..=64).contains(&self.vision)
            && (1..=32).contains(&self.detection)
            && self.mob_limit <= 100
            && self.armor_percent <= 100
            && self.heal_food <= 100
            && (0.1..=32.).contains(&self.personal.radius)
            && (0.0..=8.).contains(&self.personal.intensity)
            && (0.05..=30.).contains(&self.hand_cooldown)
            && (0.05..=30.).contains(&self.mob_cooldown)
    }
}

// JSON exige claves de texto. Los índices espaciales se escriben como pares.
mod spatial {
    use super::*;
    pub fn serialize<S: serde::Serializer, T: Serialize>(
        map: &BTreeMap<Location, T>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        s.collect_seq(map.iter())
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
        d: D,
    ) -> Result<BTreeMap<Location, T>, D::Error> {
        Ok(Vec::<(Location, T)>::deserialize(d)?.into_iter().collect())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Player {
    pub loc: Location,
    pub spawn: Location,
    pub hp: u16,
    pub food: u16,
    pub slot: usize,
    pub bag: Inventory,
    pub death: Option<Location>,
    #[serde(with = "spatial")]
    pub explored: BTreeMap<Location, String>,
}
impl Default for Player {
    fn default() -> Self {
        Self {
            loc: Location::default(),
            spawn: Location::default(),
            hp: 100,
            food: 100,
            slot: 0,
            bag: Inventory::default(),
            death: None,
            explored: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct Change {
    pub tile: Tile,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub known_as: BTreeMap<String, String>,
    pub chest: Option<Inventory>,
    pub ripe_at: Option<u64>,
    pub furnace: Option<(u64, Stack)>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Mob {
    pub kind: String,
    pub loc: Location,
    pub hp: u16,
    pub next: u64,
    pub attack: u64,
    pub flee: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Save {
    pub format: u16,
    pub seed: u64,
    pub tick: u64,
    #[serde(default)]
    pub skipped_ticks: u64,
    pub generation: WorldConfig,
    pub rules: Rules,
    pub players: BTreeMap<String, Player>,
    #[serde(with = "spatial")]
    pub changes: BTreeMap<Location, Change>,
    #[serde(with = "spatial")]
    pub drops: BTreeMap<Location, Vec<Stack>>,
    pub mobs: Vec<Mob>,
}
impl Save {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            format: FORMAT,
            tick: 0,
            skipped_ticks: 0,
            generation: WorldConfig::default(),
            rules: Rules::default(),
            players: BTreeMap::new(),
            changes: BTreeMap::new(),
            drops: BTreeMap::new(),
            mobs: Vec::new(),
        }
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        let s: Self = serde_json::from_reader(BufReader::new(File::open(path)?))?;
        if s.format != FORMAT
            || !s.rules.validate()
            || s.generation.validate().is_err()
            || s.players
                .values()
                .any(|p| p.slot >= 9 || p.bag.slots.len() != 29)
        {
            return Err(io::Error::other(
                "Versión o parámetros de partida incompatibles",
            ));
        }
        Ok(s)
    }
    pub fn store(&self, path: &Path) -> io::Result<()> {
        let temp = path.with_extension("tmp");
        let mut file = BufWriter::new(File::create(&temp)?);
        serde_json::to_writer(&mut file, self)?;
        file.flush()?;
        file.get_ref().sync_all()?;
        fs::rename(&temp, path)?;
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            File::open(parent)?.sync_all()?
        }
        Ok(())
    }
}

impl Save {
    /// Los IDs sobreviven a las actualizaciones de contenido. Detectar
    /// referencias obsoletas antes de abrir o reescribir el mundo.
    pub(super) fn check_catalog(&self, data: &crate::content::Data) -> Result<(), String> {
        let check_stack = |s: &Stack| {
            data.items.get(&s.id).is_some_and(|item| {
                (1..=item.stack).contains(&s.count)
                    && s.wear <= item.durability
                    && (item.durability == 0 || s.wear > 0)
            })
        };
        let check_bag = |b: &Inventory| b.slots.iter().flatten().all(check_stack);
        if self
            .generation
            .biomes
            .iter()
            .flat_map(|b| b.objects.keys())
            .chain(self.generation.cave_ores.keys())
            .any(|id| !data.blocks.contains_key(id))
        {
            return Err("Bloque de generación desconocido".into());
        }
        for p in self.players.values() {
            if p.bag.slots.len() != 29
                || p.slot >= 9
                || p.food > 100
                || p.hp > 100
                || !check_bag(&p.bag)
                || p.bag.slots[27..].iter().enumerate().any(|(i, s)| {
                    s.as_ref()
                        .is_some_and(|s| data.items[&s.id].equip != Some(i))
                })
            {
                return Err("Datos de jugador incompatibles".into());
            }
        }
        for c in self.changes.values() {
            if c.tile
                .object
                .iter()
                .chain(&c.tile.floor)
                .chain(c.known_as.values())
                .any(|s| !data.blocks.contains_key(s))
                || c.chest
                    .as_ref()
                    .is_some_and(|inv| inv.slots.len() != 27 || !check_bag(inv))
                || c.furnace.as_ref().is_some_and(|(_, s)| !check_stack(s))
            {
                return Err("Construcción incompatible con el catálogo".into());
            }
        }
        if self.mobs.iter().any(|m| !data.mobs.contains_key(&m.kind))
            || !self.drops.values().flatten().all(check_stack)
        {
            return Err("Criatura u objeto de la partida desconocido".into());
        }
        Ok(())
    }
}
