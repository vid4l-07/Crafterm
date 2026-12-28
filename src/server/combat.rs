use super::actions::Outcome;
use super::*;

pub(super) struct Projectile {
    pub loc: Location,
    owner: Option<String>,
    path: std::vec::IntoIter<Pos>,
    damage: u16,
    next: u64,
}

impl Game {
    pub(super) fn damage(&mut self, n: &str, raw: u16, hunger: bool) {
        if self.player(n).hp == 0 {
            return;
        }
        if self.online[n].sleeping {
            self.wake(n, "El daño te ha despertado");
        }
        let mut damage = raw;
        if !hunger {
            let reduction = self
                .armor(n)
                .saturating_mul(self.state.rules.armor_percent)
                .min(85);
            damage = ((raw as u32 * (100 - reduction) as u32) / 100).max(1) as u16;
            for i in BAG..BAG + ARMOR {
                self.wear(n, i)
            }
        }
        let p = self.player_mut(n);
        p.hp = p.hp.saturating_sub(damage);
        if p.hp == 0 {
            let loc = p.loc;
            p.death = Some(loc);
            let bag = std::mem::take(&mut p.bag);
            for stack in bag.slots.into_iter().flatten() {
                self.drop_at(loc, stack)
            }
            *self.session(n) = Session::default();
        }
    }
    fn strike(&mut self, target: Location, owner: Option<&str>, damage: u16) -> bool {
        if owner.is_some()
            && let Some(i) = self.state.mobs.iter().position(|m| m.loc == target)
        {
            let mob = &mut self.state.mobs[i];
            mob.hp = mob.hp.saturating_sub(damage);
            mob.flee = self.state.tick + 3 * self.state.rules.hz;
            if mob.hp == 0 {
                let dead = self.state.mobs.swap_remove(i);
                for (id, k) in self.data.mobs[&dead.kind].drops.clone() {
                    self.drop_at(target, self.data.stack(&id, k))
                }
            }
            return true;
        }
        let victim = self
            .active()
            .find(|(n, p)| p.loc == target && Some(n.as_str()) != owner)
            .map(|(n, _)| n.clone());
        if let Some(name) = victim {
            if owner.is_none() || self.pvp {
                self.damage(&name, damage, false)
            }
            return true;
        }
        false
    }
    pub(super) fn hit(&mut self, n: &str, l: Location) -> Outcome {
        let now = self.state.tick;
        if now < self.online[n].attack {
            return Err("Espera al siguiente golpe".into());
        }
        let a = self.player(n).loc;
        let item = self.held(n).map(|s| &self.data.items[&s.id]);
        let bow = item.is_some_and(|i| i.tool == "bow");
        let range = item.map_or(1, |i| i.range);
        let damage = item.map_or(self.state.rules.hand_damage, |i| i.damage);
        let cooldown = self.delay(item.map_or(self.state.rules.hand_cooldown, |i| i.cooldown));
        if !bow && !self.occupied_except(l, n) {
            return self.start_work(n, l);
        }
        if a == l || !a.near(l, (range as f32).max(1.42)) || !self.sight(a, l) {
            return Err("Objetivo fuera de alcance".into());
        }
        if bow {
            self.player_mut(n).bag.remove("arrow", 1)?;
            self.shoot(a, l.pos, Some(n.into()), damage)
        } else {
            self.strike(l, Some(n), damage);
        }
        self.wear(n, self.player(n).slot);
        let s = self.session(n);
        s.work = None;
        s.attack = now + cooldown;
        Ok(())
    }
    pub(super) fn shoot(&mut self, a: Location, dst: Pos, owner: Option<String>, damage: u16) {
        let dx = dst.x - a.pos.x;
        let dy = dst.y - a.pos.y;
        let steps = dx.abs().max(dy.abs());
        let path = (1..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                a.pos.offset(
                    (dx as f32 * t).round() as i32,
                    (dy as f32 * t).round() as i32,
                )
            })
            .collect::<Vec<_>>()
            .into_iter();
        self.shots.push(Projectile {
            loc: a,
            owner,
            path,
            damage,
            next: self.state.tick + 1,
        })
    }
    pub(super) fn fly(&mut self) {
        let now = self.state.tick;
        for mut shot in std::mem::take(&mut self.shots) {
            if shot.next <= now {
                let Some(p) = shot.path.next() else { continue };
                let l = shot.loc.at(p);
                let tile = self.tile(l);
                let obstacle = tile
                    .object
                    .clone()
                    .is_some_and(|s| self.data.blocks[&s].solid);
                if obstacle
                    || !self.sight(shot.loc, l)
                    || self.strike(l, shot.owner.as_deref(), shot.damage)
                {
                    continue;
                }
                shot.loc = l;
                shot.next = now
                    + self
                        .state
                        .rules
                        .hz
                        .div_ceil(self.state.rules.projectile_speed);
            }
            self.shots.push(shot)
        }
    }
}
