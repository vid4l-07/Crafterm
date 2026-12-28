//! Simulación de un solo escritor. Las acciones de todos los clientes se
//! intercalan en orden de recepción antes de avanzar el reloj compartido.
mod actions;
mod combat;
mod creatures;
mod network;
mod save;
mod time;
mod view;

use crate::{
    content::*,
    protocol::*,
    shared::*,
    world::{self, World},
};
use combat::Projectile;
pub use network::{Options, Server};
use save::{Change, Mob};
pub use save::{Player, Rules, Save};
use std::collections::{BTreeMap, HashMap};

#[derive(Default)]
struct Session {
    step: u64,
    attack: u64,
    work: Option<Work>,
    chest: Option<Location>,
    sleeping: bool,
    notice: Option<String>,
}
struct Work {
    loc: Location,
    id: String,
    slot: usize,
    start: u64,
    finish: u64,
}

pub struct Game {
    pub state: Save,
    pub data: Data,
    pub pvp: bool,
    world: World,
    online: BTreeMap<String, Session>,
    shots: Vec<Projectile>,
    revision: u64,
    random: u64,
}
impl Game {
    pub fn new(state: Save, pvp: bool) -> Result<Self, String> {
        state.generation.validate()?;
        if !state.rules.validate() {
            return Err("Parámetros de simulación inválidos".into());
        }
        let data = Data::load()?;
        state.check_catalog(&data)?;
        let world = World::new(state.seed, state.generation.clone());
        Ok(Self {
            world,
            data,
            online: BTreeMap::new(),
            shots: Vec::new(),
            revision: 0,
            random: state.seed ^ state.tick,
            state,
            pvp,
        })
    }
    pub fn join(&mut self, name: &str) -> Result<(), String> {
        if !safe_name(name) || self.online.contains_key(name) {
            return Err("Nombre no válido u ocupado".into());
        }
        self.state.players.entry(name.into()).or_default();
        let loc = self.player(name).loc;
        if self.occupied_except(loc, name) || self.solid(loc) {
            let free = self.free_near(loc, name);
            self.player_mut(name).loc = free;
        }
        self.online.insert(name.into(), Session::default());
        Ok(())
    }
    pub fn leave(&mut self, name: &str) {
        self.online.remove(name);
    }
    fn player(&self, n: &str) -> &Player {
        &self.state.players[n]
    }
    fn player_mut(&mut self, n: &str) -> &mut Player {
        self.state.players.get_mut(n).unwrap()
    }
    fn session(&mut self, n: &str) -> &mut Session {
        self.online.get_mut(n).unwrap()
    }
    fn held(&self, n: &str) -> Option<&Stack> {
        let p = self.player(n);
        p.bag.slots[p.slot].as_ref()
    }
    fn delay(&self, seconds: f32) -> u64 {
        (seconds * self.state.rules.hz as f32).ceil().max(1.) as u64
    }
    fn rand(&mut self) -> u64 {
        self.random = self
            .random
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.random >> 16
    }
    fn active(&self) -> impl Iterator<Item = (&String, &Player)> {
        self.online
            .keys()
            .map(|n| (n, self.player(n)))
            .filter(|(_, p)| p.hp > 0)
    }
    pub fn tile(&mut self, loc: Location) -> &Tile {
        if let Some(change) = self.state.changes.get(&loc) {
            &change.tile
        } else {
            self.world.tile(loc.zone, loc.pos)
        }
    }
    fn edit(&mut self, loc: Location) -> &mut Change {
        self.revision += 1;
        self.state.changes.entry(loc).or_insert_with(|| Change {
            tile: self.world.tile(loc.zone, loc.pos).clone(),
            ..Default::default()
        })
    }
    // Recordar una construcción no modifica la casilla ni invalida las demás vistas.
    fn remember_structure(&mut self, name: &str, loc: Location) {
        if let Some(change) = self.state.changes.get_mut(&loc)
            && let Some(id) = &change.tile.object
            && self.data.blocks[id].structure
            && change.known_as.get(name) != Some(id)
        {
            change.known_as.insert(name.into(), id.clone());
        }
    }
    fn solid(&mut self, loc: Location) -> bool {
        let t = self.tile(loc);
        if t.ground == "water" && t.floor.is_none() {
            return true;
        }
        let id = t.object.clone();
        id.is_some_and(|id| self.data.blocks[&id].solid)
    }
    fn occupied_except(&self, loc: Location, n: &str) -> bool {
        self.active().any(|(name, p)| name != n && p.loc == loc)
            || self.state.mobs.iter().any(|m| m.loc == loc && m.hp > 0)
    }
    fn free_near(&mut self, loc: Location, n: &str) -> Location {
        for r in 0i32..=32 {
            for y in -r..=r {
                for x in -r..=r {
                    if x.abs().max(y.abs()) != r {
                        continue;
                    }
                    let dst = loc.at(loc.pos.offset(x, y));
                    if !self.solid(dst) && !self.occupied_except(dst, n) {
                        return dst;
                    }
                }
            }
        }
        loc
    }
    fn can_step(&mut self, from: Location, to: Location) -> bool {
        let a = from.pos;
        let b = to.pos;
        !self.solid(to)
            && (a.x == b.x
                || a.y == b.y
                || (!self.solid(from.at(Pos::new(a.x, b.y)))
                    && !self.solid(from.at(Pos::new(b.x, a.y)))))
    }
    fn sight(&mut self, a: Location, b: Location) -> bool {
        if a.zone != b.zone {
            return false;
        }
        // Consultas breves de interacción, independientes de la caché gráfica.

        world::visible(a.pos, b.pos, |p| {
            let blocks = |t: &Tile| {
                t.object
                    .as_ref()
                    .is_some_and(|id| self.data.blocks[id].opaque)
            };
            if let Some(c) = self.state.changes.get(&a.at(p)) {
                blocks(&c.tile)
            } else {
                blocks(self.world.tile(a.zone, p))
            }
        })
    }
    fn armor(&self, name: &str) -> u16 {
        self.player(name).bag.slots[BAG..]
            .iter()
            .flatten()
            .map(|s| self.data.items[&s.id].armor)
            .fold(0, u16::saturating_add)
    }
    pub fn tick(&mut self) {
        self.state.tick += 1;
        let now = self.state.tick;
        let hz = self.state.rules.hz;
        let names: Vec<_> = self.online.keys().cloned().collect();
        for n in &names {
            if self.player(n).hp == 0 {
                continue;
            }
            if now.is_multiple_of(hz * self.state.rules.hunger_seconds) {
                let p = self.player_mut(n);
                p.food = p.food.saturating_sub(1);
            }
            if now.is_multiple_of(hz * self.state.rules.heal_seconds) {
                if self.player(n).food == 0 {
                    self.damage(n, self.state.rules.starve_damage, true)
                } else if self.player(n).food >= self.state.rules.heal_food {
                    let amount = self.state.rules.heal_amount;
                    let p = self.player_mut(n);
                    p.hp = p.hp.saturating_add(amount).min(100);
                }
            }
            self.finish_work(n);
        }
        if now.is_multiple_of(hz) {
            let positions: Vec<_> = names
                .iter()
                .map(|n| {
                    let l = self.player(n).loc;
                    (l.zone, l.pos)
                })
                .collect();
            self.world.retain(&positions);
            self.production();
        }
        self.update_mobs();
        self.fly();
        self.check_sleep();
    }
}

#[cfg(test)]
mod tests;
