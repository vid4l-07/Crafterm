//! Construcción de vistas por conexión. El filtrado ocurre antes de serializar:
//! no basta con esconder los sprites en el cliente.
use super::*;
use std::collections::HashSet;
use world::{Light, LitCell};

#[derive(Default)]
pub(super) struct View {
    size: (i32, i32),
    last: Option<Scene>,
    cells: HashMap<Pos, Cell>,
    visible: HashSet<Pos>,
    actors: Option<Vec<Actor>>,
    status: Option<Status>,
    bag: Option<Inventory>,
    chest: Option<Inventory>,
    stations: Vec<String>,
}

#[derive(PartialEq)]
struct Scene {
    loc: Location,
    revision: u64,
    ambient: Rgb,
    players: Vec<Pos>,
}

impl Game {
    fn ambient(&self, zone: Zone) -> Rgb {
        if zone == Zone::Surface {
            world::daylight(self.phase())
        } else {
            [35, 38, 53]
        }
    }
    fn sources(&self, loc: Location, radius: i32) -> Vec<Light> {
        let mut lights = Vec::new();
        let mut add = |at: Location, g: &Glow, grants_vision: bool| {
            if loc.near(at, radius as f32 * 1.42 + g.radius) {
                lights.push(Light {
                    pos: at.pos,
                    radius: g.radius,
                    color: g.color,
                    intensity: g.intensity,
                    grants_vision,
                })
            }
        };
        for (_, p) in self.active() {
            add(p.loc, &self.state.rules.personal, false)
        }
        for (&at, c) in &self.state.changes {
            if let Some(id) = &c.tile.object
                && let Some(block) = self.data.blocks.get(id)
                && let Some(g) = &block.light
            {
                add(at, g, block.grants_vision)
            }
        }
        lights
    }
    fn lights(&mut self, l: Location, r: i32, ambient: Rgb) -> HashMap<Pos, LitCell> {
        let sources = self.sources(l, r);
        world::lighting(l.pos, r, ambient, &sources, |p| {
            let id = self.tile(l.at(p)).object.clone();
            id.is_some_and(|id| self.data.blocks[&id].opaque)
        })
    }
    pub(super) fn light_at(&mut self, l: Location) -> Rgb {
        self.lights(l, 0, self.ambient(l.zone))[&l.pos].color
    }
}

impl View {
    pub(super) fn resize(&mut self, x: i32, y: i32) {
        let size = (x.clamp(6, 64), y.clamp(6, 48));
        if size != self.size {
            self.size = size;
            self.last = None
        }
    }
    fn terrain(&mut self, g: &mut Game, name: &str, u: &mut Update) {
        if self.size == (0, 0) {
            self.resize(16, 12)
        }
        let loc = g.player(name).loc;
        let x = self.size.0.min(g.state.rules.vision);
        let y = self.size.1.min(g.state.rules.vision);
        let scene = Scene {
            loc,
            revision: g.revision,
            ambient: g.ambient(loc.zone),
            players: g
                .active()
                .filter(|(_, p)| loc.near(p.loc, (x + y) as f32 + 8.))
                .map(|(_, p)| p.loc.pos)
                .collect(),
        };
        if self.last.as_ref() == Some(&scene) {
            return;
        }
        if self.last.as_ref().is_none_or(|s| s.loc.zone != loc.zone) {
            self.cells.clear()
        }
        let lo = loc.pos.offset(-x, -y);
        let hi = loc.pos.offset(x, y);
        u.bounds = Some((lo, hi));
        self.cells
            .retain(|p, _| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y);
        let field = g.lights(loc, x.max(y), scene.ambient);
        self.visible.clear();
        let mut opaque = HashSet::new();
        let mut structures = HashSet::new();
        for &p in field.keys() {
            if let Some(id) = g.tile(loc.at(p)).object.clone()
                && g.data.blocks[&id].opaque
            {
                opaque.insert(p);
                if !g.data.blocks[&id].scenery {
                    structures.insert(p);
                }
            }
        }
        for j in lo.y..=hi.y {
            for i in lo.x..=hi.x {
                let pos = Pos::new(i, j);
                let at = loc.at(pos);
                let sample = field[&pos];
                let light = sample.color;
                let mut tile = g.tile(at).clone();
                let lit = light.iter().any(|&v| v >= g.state.rules.threshold);
                let show = lit
                    && (sample.in_sight || world::visible(loc.pos, pos, |p| opaque.contains(&p)));
                let block = tile.object.as_ref().map(|id| &g.data.blocks[id]);
                let structure = block.is_some_and(|b| b.structure);
                let mut drop = None;
                if show {
                    self.visible.insert(pos);
                    if structure {
                        g.remember_structure(name, at);
                    }
                    g.player_mut(name)
                        .explored
                        .entry(at)
                        .or_insert_with(|| tile.ground.clone());
                    drop = g
                        .state
                        .drops
                        .get(&at)
                        .and_then(|v| v.last())
                        .map(|s| s.id.clone());
                } else if structure
                    && let Some(known) = g.state.changes.get(&at).and_then(|c| c.known_as.get(name))
                {
                    // Mantener el último aspecto visto, sin revelar a distancia
                    // que otro jugador ha abierto o cerrado una puerta.
                    tile.object = Some(known.clone());
                } else if !(lit
                    && loc.zone == Zone::Surface
                    && block.is_some_and(|b| b.scenery)
                    && world::visible(loc.pos, pos, |p| structures.contains(&p)))
                {
                    // En vista cenital el paisaje iluminado se distingue sobre
                    // otros árboles y rocas. Esta excepción solo afecta al paisaje.
                    // Las vetas de una cueva son indistinguibles de la roca desnuda.
                    tile.object = match tile.object.as_deref() {
                        Some("wall" | "door") => Some("wall".into()),
                        Some("cave_wall" | "bedrock") => Some("cave_wall".into()),
                        Some(id) if id.ends_with("_ore") && loc.zone != Zone::Surface => {
                            Some("cave_wall".into())
                        }
                        _ => None,
                    };
                }
                let cell = Cell {
                    pos,
                    tile,
                    light,
                    drop,
                    known: show || g.player(name).explored.contains_key(&at),
                };
                if self.cells.get(&pos) != Some(&cell) {
                    u.cells.push(cell.clone());
                    self.cells.insert(pos, cell);
                }
            }
        }
        self.stations = g.stations(loc).into_iter().map(|(_, id)| id).collect();
        self.last = Some(scene);
    }
    pub(super) fn update(&mut self, g: &mut Game, name: &str) -> Option<Update> {
        let mut u = Update::default();
        self.terrain(g, name, &mut u);
        let loc = g.player(name).loc;
        let visible = |l: Location| l.zone == loc.zone && self.visible.contains(&l.pos);
        let mut actors = Vec::new();
        for (n, p) in g.active().filter(|(_, p)| visible(p.loc)) {
            actors.push(Actor {
                pos: p.loc.pos,
                name: n.clone(),
                sprite: "player".into(),
                hp: p.hp,
            });
        }
        for m in g.state.mobs.iter().filter(|m| visible(m.loc)) {
            actors.push(Actor {
                pos: m.loc.pos,
                name: String::new(),
                sprite: m.kind.clone(),
                hp: m.hp,
            });
        }
        for s in g.shots.iter().filter(|s| visible(s.loc)) {
            actors.push(Actor {
                pos: s.loc.pos,
                name: String::new(),
                sprite: "arrow".into(),
                hp: 0,
            })
        }
        if self.actors.as_ref() != Some(&actors) {
            self.actors = Some(actors);
            u.actors = self.actors.clone()
        }
        let chest = g
            .open_chest(name)
            .and_then(|l| g.state.changes.get(&l)?.chest.as_ref());
        if self.chest.as_ref() != chest {
            self.chest = chest.cloned();
            u.chest = self.chest.clone();
            u.close_chest = chest.is_none()
        }
        let p = g.player(name);
        if self.bag.as_ref() != Some(&p.bag) {
            self.bag = Some(p.bag.clone());
            u.bag = self.bag.clone()
        }
        let now = g.state.tick;
        let (day, minute) = g.clock();
        let progress = g.online[name].work.as_ref().map_or(0, |w| {
            1 + ((now - w.start) * 99 / (w.finish - w.start)) as u8
        });
        let status = Status {
            loc,
            hp: p.hp,
            spawn: p.spawn,
            food: p.food,
            armor: g.armor(name),
            slot: p.slot,
            day,
            minute,
            stations: self.stations.clone(),
            progress,
            death: p.death,
        };
        if self.status.as_ref() != Some(&status) {
            self.status = Some(status);
            u.status = self.status.clone()
        }
        (u.status.is_some()
            || u.bag.is_some()
            || u.actors.is_some()
            || u.chest.is_some()
            || u.close_chest
            || u.bounds.is_some())
        .then_some(u)
    }
}
