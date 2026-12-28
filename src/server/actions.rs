use super::*;

pub(super) type Outcome = Result<(), String>;

impl Game {
    pub fn act(&mut self, n: &str, a: Action) -> Outcome {
        if !self.online.contains_key(n) {
            return Err("Jugador desconectado".into());
        }
        if self.player(n).hp == 0 {
            if matches!(a, Action::Respawn) {
                let loc = self.free_near(self.player(n).spawn, n);
                let player = self.player_mut(n);
                player.loc = loc;
                player.hp = 100;
                player.food = 100;
                return Ok(());
            }
            return Err("Debes reaparecer".into());
        }
        let here = self.player(n).loc;
        if self.online[n].sleeping {
            self.wake(n, "Te has levantado");
            if matches!(a, Action::Use(pos) if here.at(pos)==self.player(n).spawn) {
                return Ok(());
            }
        }
        match a {
            Action::Move(x, y) => self.walk(n, x, y),
            Action::Select(slot) if slot < 9 => {
                if self.player(n).slot != slot {
                    self.session(n).work = None;
                    self.player_mut(n).slot = slot
                }
                Ok(())
            }
            Action::Hit(p) => self.hit(n, here.at(p)),
            Action::Use(p) => self.interact(n, here.at(p)),
            Action::Place(p) => self.place(n, here.at(p)),
            Action::Eat => {
                let food = self.held(n).map_or(0, |s| self.data.items[&s.id].food);
                if food == 0 || self.player(n).food == 100 {
                    return Err("No puedes comer eso ahora".into());
                }
                let p = self.player_mut(n);
                p.bag.take(p.slot, 1)?;
                p.food = p.food.saturating_add(food).min(100);
                Ok(())
            }
            Action::Pickup => self.pickup(n, here),
            Action::Drop(slot, count) => {
                self.session(n).work = None;
                let stack = self.player_mut(n).bag.take(slot, count)?;
                self.drop_at(here, stack);
                Ok(())
            }
            Action::Transfer { from, to, count } => {
                self.session(n).work = None;
                let location = self.open_chest(n);
                let chest = location.and_then(|l| self.state.changes.get_mut(&l)?.chest.as_mut());
                self.state
                    .players
                    .get_mut(n)
                    .unwrap()
                    .bag
                    .transfer(&self.data, chest, from, to, count)
            }
            Action::Close => {
                self.session(n).chest = None;
                Ok(())
            }
            Action::Craft(i) => self.craft(n, i, here),
            _ => Err("Acción inválida".into()),
        }
    }
    fn walk(&mut self, n: &str, x: i32, y: i32) -> Outcome {
        if x.unsigned_abs() > 1 || y.unsigned_abs() > 1 || (x, y) == (0, 0) {
            return Err("Dirección inválida".into());
        }
        let now = self.state.tick;
        if self.online[n].step > now {
            return Ok(());
        }
        let a = self.player(n).loc;
        let b = a.at(a.pos.offset(x, y));
        if !self.can_step(a, b) || self.occupied_except(b, n) {
            return Err("Paso bloqueado".into());
        }
        let delay = self.delay(a.pos.dist(b.pos) / self.state.rules.speed);
        let s = self.session(n);
        s.step = now + delay;
        s.work = None;
        s.chest = None;
        self.player_mut(n).loc = b;
        if self.state.drops.contains_key(&b) {
            self.pickup(n, b)?
        }
        Ok(())
    }
    pub(super) fn reachable(&mut self, n: &str, l: Location) -> bool {
        let here = self.player(n).loc;
        here.near(l, self.state.rules.reach) && self.sight(here, l)
    }
    pub(super) fn open_chest(&mut self, n: &str) -> Option<Location> {
        let l = self.online[n].chest?;
        if self.reachable(n, l) && self.tile(l).object.as_deref() == Some("chest") {
            return Some(l);
        }
        self.session(n).chest = None;
        None
    }
    pub(super) fn drop_at(&mut self, loc: Location, s: Stack) {
        self.state.drops.entry(loc).or_default().push(s);
        self.revision += 1;
    }
    fn pickup(&mut self, n: &str, l: Location) -> Outcome {
        let Some(stacks) = self.state.drops.get_mut(&l) else {
            return Ok(());
        };
        self.revision += 1;
        while let Some(s) = stacks.last() {
            self.state
                .players
                .get_mut(n)
                .unwrap()
                .bag
                .add(&self.data, s.clone())?;
            stacks.pop();
        }
        self.state.drops.remove(&l);
        Ok(())
    }
    pub(super) fn stations(&mut self, loc: Location) -> Vec<(Location, String)> {
        let r = self.state.rules.reach.ceil() as i32;
        let mut list = Vec::new();
        for x in -r..=r {
            for y in -r..=r {
                let l = loc.at(loc.pos.offset(x, y));
                if loc.near(l, self.state.rules.reach)
                    && let Some(id) = self.tile(l).object.clone()
                    && self
                        .data
                        .recipes
                        .iter()
                        .any(|r| r.station.as_ref() == Some(&id))
                    && self.sight(loc, l)
                {
                    list.push((l, id))
                }
            }
        }
        list
    }
    fn craft(&mut self, n: &str, i: usize, loc: Location) -> Outcome {
        let stations = self.stations(loc);
        let recipe = self.data.recipes.get(i).ok_or("Receta inexistente")?;
        let bag = &mut self.state.players.get_mut(n).unwrap().bag;
        if recipe.station.as_deref() == Some("furnace") {
            let (at, _) = stations
                .iter()
                .find(|(l, id)| {
                    id == "furnace"
                        && self
                            .state
                            .changes
                            .get(l)
                            .is_none_or(|c| c.furnace.is_none())
                })
                .ok_or("Necesitas un horno libre cerca")?;
            let output = bag.consume(&self.data, i, &["furnace".into()])?;
            let finish = self.state.tick + self.state.rules.furnace_seconds * self.state.rules.hz;
            self.edit(*at).furnace = Some((finish, output));
            return Ok(());
        }
        bag.craft(
            &self.data,
            i,
            &stations.into_iter().map(|(_, id)| id).collect::<Vec<_>>(),
        )
    }
    pub(super) fn production(&mut self) {
        let now = self.state.tick;
        for (&l, c) in &mut self.state.changes {
            if c.ripe_at.is_some_and(|t| t <= now) {
                c.tile.object = Some("wheat".into());
                c.ripe_at = None;
                self.revision += 1;
            }
            if c.furnace.as_ref().is_some_and(|(t, _)| *t <= now) {
                let (_, s) = c.furnace.take().unwrap();
                self.state.drops.entry(l).or_default().push(s);
                self.revision += 1;
            }
        }
    }
    fn interact(&mut self, n: &str, l: Location) -> Outcome {
        if !self.reachable(n, l) {
            return Err("Fuera de alcance".into());
        }
        if self.state.drops.contains_key(&l) {
            return self.pickup(n, l);
        }
        let object = self.tile(l).object.clone();
        match object.as_deref() {
            Some("entrance" | "exit") => {
                let target = match l.zone {
                    Zone::Surface => Location {
                        zone: Zone::Cave(l.pos),
                        pos: self.world.cave_spawn(l.pos),
                    },
                    Zone::Cave(pos) => Location {
                        zone: Zone::Surface,
                        pos,
                    },
                };
                let free = self.free_near(target, n);
                self.player_mut(n).loc = free;
                let session = self.session(n);
                session.chest = None;
                session.work = None;
            }
            Some("door") => self.edit(l).tile.object = Some("open_door".into()),
            Some("open_door") => {
                if self.occupied_except(l, "") {
                    return Err("Puerta ocupada".into());
                }
                self.edit(l).tile.object = Some("door".into())
            }
            Some("bed") => self.use_bed(n, l),
            Some("chest") => {
                self.edit(l).chest.get_or_insert_with(Inventory::chest);
                self.session(n).chest = Some(l)
            }
            Some("wheat" | "bush" | "grass_tuft") => return self.start_work(n, l),
            Some(id)
                if self
                    .data
                    .recipes
                    .iter()
                    .any(|r| r.station.as_deref() == Some(id)) => {}
            _ => return Err("Nada que usar aquí".into()),
        }
        self.remember_structure(n, l);
        Ok(())
    }
    fn place(&mut self, n: &str, l: Location) -> Outcome {
        if !self.reachable(n, l) {
            return Err("Fuera de alcance".into());
        }
        let held = self.held(n).ok_or("Selecciona un objeto")?;
        let item = &self.data.items[&held.id];
        let till = item.tool == "hoe";
        let id = if till {
            "farmland".into()
        } else {
            item.place.clone().ok_or("Objeto no colocable")?
        };
        let tile = self.tile(l);
        if tile.object.is_some()
            || ((id == "floor" || till) && tile.floor.is_some())
            || (tile.ground == "water" && tile.floor.is_none() && id != "floor")
            || (id == "crop" && tile.floor.as_deref() != Some("farmland"))
            || (self.data.blocks[&id].solid && self.occupied_except(l, ""))
        {
            return Err("Casilla incompatible u ocupada".into());
        }
        let slot = self.player(n).slot;
        if till {
            self.wear(n, slot)
        } else {
            self.player_mut(n).bag.take(slot, 1)?;
        }
        let ripe = self.state.tick + self.state.rules.hz * self.state.rules.crop_seconds;
        let c = self.edit(l);
        if id == "floor" || till {
            c.tile.floor = Some(id)
        } else {
            if id == "chest" {
                c.chest = Some(Inventory::chest())
            }
            if id == "crop" {
                c.ripe_at = Some(ripe)
            }
            c.tile.object = Some(id)
        }
        self.remember_structure(n, l);
        Ok(())
    }
    pub(super) fn wear(&mut self, n: &str, slot: usize) {
        let cell = &mut self.player_mut(n).bag.slots[slot];
        if let Some(s) = cell
            && s.wear > 0
        {
            s.wear -= 1;
            if s.wear == 0 {
                *cell = None
            }
        }
    }
    pub(super) fn start_work(&mut self, n: &str, l: Location) -> Outcome {
        if !self.reachable(n, l) {
            return Err("Fuera de alcance".into());
        }
        let t = self.tile(l);
        let id = t
            .object
            .as_ref()
            .or(t.floor.as_ref())
            .ok_or("No hay nada que extraer")?
            .clone();
        if self
            .state
            .changes
            .get(&l)
            .is_some_and(|c| c.furnace.is_some())
        {
            return Err("Horno en marcha".into());
        }
        let b = &self.data.blocks[&id];
        if b.seconds == 0. {
            return Err("Estructura permanente".into());
        }
        let tier = self
            .held(n)
            .map(|s| &self.data.items[&s.id])
            .filter(|i| i.tool == b.tool)
            .map_or(0, |i| i.tier);
        if tier < b.tier {
            return Err(format!("Necesitas {} de nivel {}", b.tool, b.tier));
        }
        if self.online[n].work.as_ref().is_some_and(|w| w.loc == l) {
            return Ok(());
        }
        let start = self.state.tick;
        let finish = start + self.delay(b.seconds / (1. + tier as f32 * 0.8));
        let slot = self.player(n).slot;
        self.session(n).work = Some(Work {
            loc: l,
            id,
            slot,
            start,
            finish,
        });
        Ok(())
    }
    pub(super) fn finish_work(&mut self, n: &str) {
        if self.online[n]
            .work
            .as_ref()
            .is_none_or(|w| w.finish > self.state.tick)
        {
            return;
        }
        let w = self.session(n).work.take().unwrap();
        let l = w.loc;
        if !self.reachable(n, l) {
            return;
        }
        if self
            .state
            .changes
            .get(&l)
            .is_some_and(|c| c.furnace.is_some())
        {
            return;
        }
        let t = self.tile(l);
        if t.object.as_ref().or(t.floor.as_ref()) != Some(&w.id) {
            return;
        }
        if t.ground == "water" && t.object.is_none() && self.occupied_except(l, "") {
            return;
        }
        let block = &self.data.blocks[&w.id];
        let matching = self
            .held(n)
            .map(|s| &self.data.items[&s.id])
            .filter(|i| i.tool == block.tool);
        if matching.map_or(0, |i| i.tier) < block.tier {
            return;
        }
        let mut loot: Vec<_> = block
            .drops
            .iter()
            .map(|(id, k)| self.data.stack(id, *k))
            .collect();
        if matching.is_some() {
            self.wear(n, w.slot)
        }
        let c = self.edit(l);
        if c.tile.object.take().is_none() {
            c.tile.floor = None
        }
        c.known_as.clear();
        c.ripe_at = None;
        if let Some(inv) = c.chest.take() {
            loot.extend(inv.slots.into_iter().flatten())
        }

        for s in loot {
            self.drop_at(l, s)
        }
        let _ = self.pickup(n, l);
    }
}
