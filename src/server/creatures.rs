use super::*;
use std::collections::{HashSet, VecDeque};

impl Game {
    pub(super) fn update_mobs(&mut self) {
        let now = self.state.tick;
        let hz = self.state.rules.hz;
        let players: Vec<_> = self.active().map(|(n, p)| (n.clone(), p.loc)).collect();
        if players.is_empty() {
            return;
        }
        if now.is_multiple_of(hz * self.state.rules.spawn_seconds) {
            // Al abandonar una región cesan sus encuentros. Los objetos que
            // soltaron las criaturas siguen en el índice persistente.
            self.state
                .mobs
                .retain(|m| players.iter().any(|(_, l)| l.near(m.loc, 40.)));
            for (_, l) in &players {
                self.spawn(*l)
            }
        }
        for i in 0..self.state.mobs.len() {
            let m = &self.state.mobs[i];
            if m.next > now {
                continue;
            }
            let a = m.loc;
            let Some((name, b)) = players
                .iter()
                .filter(|(_, l)| l.near(a, 25.))
                .min_by_key(|(_, l)| (l.pos.dist(a.pos) * 100.) as u32)
            else {
                continue;
            };
            let def = &self.data.mobs[&m.kind];
            let hostile = def.hostile;
            let flee = !hostile && m.flee > now;
            let attack = m.attack;
            let (damage, range, speed) = (def.damage, def.range, def.speed);
            self.state.mobs[i].next = now + self.delay(1. / speed);
            let pursue = hostile && a.near(*b, self.state.rules.detection as f32);
            if pursue && a.near(*b, (range as f32).max(1.42)) && self.sight(a, *b) {
                if now >= attack {
                    self.state.mobs[i].attack = now + self.delay(self.state.rules.mob_cooldown);
                    if range > 1 {
                        self.shoot(a, b.pos, None, damage)
                    } else {
                        self.damage(name, damage, false)
                    }
                }
                continue;
            }
            let step = if pursue {
                self.path(a, *b)
            } else if flee {
                a.pos
                    .neighbors()
                    .map(|p| a.at(p))
                    .filter(|&l| self.can_step(a, l) && !self.occupied_except(l, ""))
                    .max_by_key(|l| (l.pos.dist(b.pos) * 100.) as u32)
            } else {
                // Patrullas cortas, cambiando de rumbo cada tres segundos.
                let dir = if hostile {
                    (now / (3 * hz) + i as u64) % 8
                } else {
                    self.rand() % 14
                };
                a.pos.neighbors().nth(dir as usize).map(|p| a.at(p))
            };
            if let Some(dst) = step
                && self.can_step(a, dst)
                && !self.occupied_except(dst, "")
            {
                self.state.mobs[i].loc = dst;
                self.state.mobs[i].next = now + self.delay(a.pos.dist(dst.pos) / speed)
            }
        }
    }
    fn path(&mut self, start: Location, goal: Location) -> Option<Location> {
        let towards = start.pos.offset(
            (goal.pos.x - start.pos.x).signum(),
            (goal.pos.y - start.pos.y).signum(),
        );
        let direct = start.at(towards);
        if self.can_step(start, direct)
            && !self.occupied_except(direct, "")
            && self.sight(start, goal)
        {
            return Some(direct);
        }
        // Solo se busca al tropezar, con un presupuesto por decisión de movimiento.
        let mut queue = VecDeque::from([(start, None)]);
        let mut seen = HashSet::from([start]);
        while let Some((l, first)) = queue.pop_front() {
            if seen.len() > 180 {
                break;
            }
            for p in l.pos.neighbors() {
                let next = l.at(p);
                if !seen.contains(&next) && self.can_step(l, next) {
                    if next == goal {
                        return first;
                    }
                    if self.occupied_except(next, "") {
                        continue;
                    }
                    seen.insert(next);
                    queue.push_back((next, first.or(Some(next))));
                }
            }
        }
        None
    }
    fn spawn(&mut self, center: Location) {
        if self
            .state
            .mobs
            .iter()
            .filter(|m| m.loc.near(center, 24.))
            .count()
            >= self.state.rules.mob_limit
        {
            return;
        }
        // Reservar huecos para los encuentros al caer la noche.
        let animals = self
            .state
            .mobs
            .iter()
            .filter(|m| m.loc.near(center, 24.) && !self.data.mobs[&m.kind].hostile)
            .count();
        let allow_animal = animals < self.state.rules.mob_limit.div_ceil(2);
        for _ in 0..18 {
            let l = center.at(center.pos.offset(
                (self.rand() % 25) as i32 - 12,
                (self.rand() % 25) as i32 - 12,
            ));
            if self.active().any(|(_, p)| l.near(p.loc, 5.))
                || self.solid(l)
                || self.occupied_except(l, "")
            {
                continue;
            }
            let ground = self.tile(l).ground.clone();
            let dark = self.light_at(l).into_iter().max().unwrap() < self.state.rules.threshold;
            let dice = (self.rand() % 10000) as f32 / 10000.;
            let mut choices = Vec::new();
            let mut total = 0.;
            for (id, d) in &self.data.mobs {
                if (d.hostile || allow_animal)
                    && d.grounds.contains(&ground)
                    && (!d.night || dark)
                    && (!d.hostile || dark || ground != "cave")
                {
                    total += d.chance;
                    choices.push((total, id, d.hp));
                }
            }
            if let Some((_, kind, hp)) = choices
                .into_iter()
                .find(|(weight, _, _)| *weight > dice * total)
            {
                self.state.mobs.push(Mob {
                    loc: l,
                    kind: kind.clone(),
                    hp,
                    next: 0,
                    attack: 0,
                    flee: 0,
                });
                break;
            }
        }
    }
}
