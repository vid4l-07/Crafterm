use super::*;

pub(super) fn landscape(terrain: &str) -> Rgb {
    match terrain {
        "grass" => [125, 178, 89],
        "forest" => [46, 112, 78],
        "rock" => [147, 151, 167],
        "sand" => [228, 187, 115],
        "water" => [53, 132, 180],
        "cave" => [120, 102, 142],
        _ => FAINT,
    }
}
pub(super) fn slot(
    s: &mut Screen,
    x: i32,
    y: i32,
    stack: Option<&Stack>,
    selected: bool,
    height: i32,
    background: Rgb,
) {
    let bg = if selected { SELECT } else { background };
    s.bar(x, y, 5, height, bg);
    s.frame.rect(x, y * 2, 5, 1, INK);
    if let Some(item) = stack {
        s.sprite(
            &item.id,
            x,
            y * 2 + 1,
            if height == 2 { 3 } else { 4 },
            WHITE,
        );
        let qty = if item.wear > 0 {
            item.wear.to_string()
        } else {
            item.count.to_string()
        };
        s.text(
            x + 5 - qty.len() as i32,
            y + height - 1,
            &qty,
            if item.wear > 0 { GOLD } else { TEXT },
            bg,
        )
    }
    if selected {
        s.frame.rect(x, y * 2, 5, 1, GOLD)
    }
}

impl Play {
    fn light_samples(&self, cell: &Cell, data: &Data) -> [[Rgb; 3]; 3] {
        let wall = |c: &Cell| {
            c.tile
                .object
                .as_ref()
                .is_some_and(|id| data.blocks.get(id).is_some_and(|b| b.opaque))
        };
        let mut samples = [[cell.light; 3]; 3];
        if wall(cell) {
            return samples;
        }
        let at = |x, y| self.cells.get(&cell.pos.offset(x, y)).filter(|n| !wall(n));
        for dy in -1..=1 {
            for dx in -1..=1 {
                // No suavizar a través de una pared ni de su esquina.
                if let Some(other) = at(dx, dy)
                    && (dx == 0 || dy == 0 || (at(dx, 0).is_some() && at(0, dy).is_some()))
                {
                    samples[(dy + 1) as usize][(dx + 1) as usize] = other.light;
                }
            }
        }
        samples
    }

    pub fn scene(&self, s: &mut Screen, c: &Settings) {
        let z = c.zoom;
        let status = self.status.as_ref().unwrap();
        let here = status.loc.pos;
        let limit = (s.h - HUD) * 2;
        let lo = self.camera.world(0, 0);
        let hi = self.camera.world(s.w - 1, limit - 1);
        for j in lo.y..=hi.y {
            for i in lo.x..=hi.x {
                let p = Pos::new(i, j);
                let Some(cell) = self.cells.get(&p) else {
                    continue;
                };
                let (x, y) = self.camera.screen(p);
                let t = &cell.tile;
                for id in std::iter::once(&t.ground)
                    .chain(t.floor.iter())
                    .chain(t.object.iter())
                {
                    s.sprite(id, x, y, z, WHITE)
                }
                s.frame.shade(x, y, z, self.light_samples(cell, &s.data));
                if let Some(drop) = &cell.drop {
                    let size = (z * 2 / 3).max(2);
                    s.frame.rect(x, y + z - 1, z, 1, GOLD);
                    s.sprite(drop, x + (z - size) / 2, y + z - size, size, cell.light)
                }
            }
        }
        let mut target = String::new();
        if let Some(cell) = self.cells.get(&self.target()) {
            if let Some(id) = cell.tile.object.as_ref().or(cell.tile.floor.as_ref())
                && let Some(b) = s.data.blocks.get(id)
            {
                target = b.name.clone()
            }
            if let Some(id) = &cell.drop
                && let Some(item) = s.data.items.get(id)
            {
                target = format!("Recoger {}", item.name)
            }
        }
        for a in &self.actors {
            let (x, y) = self.camera.screen(a.pos);
            let light = self.cells.get(&a.pos).map_or(WHITE, |c| c.light);
            s.sprite(&a.sprite, x, y, z, light);
            if a.sprite == "player" && a.name != c.name {
                s.text(
                    x - (a.name.chars().count() as i32 - z) / 2,
                    y / 2 - 1,
                    &a.name,
                    GREEN,
                    INK,
                )
            } else if a.pos == self.target()
                && let Some(d) = s.data.mobs.get(&a.sprite)
            {
                target = format!("{} · {} PV", d.name, a.hp)
            }
        }
        let (x, y) = self.camera.screen(self.target());
        if self.panel == Panel::World {
            for i in [x, x + z - 1] {
                for j in [y, y + z - 1] {
                    if z > 2 {
                        s.frame.pixel(i, j, GOLD);
                    } else {
                        s.frame.pixel(i, j + if j == y { -1 } else { 1 }, GOLD);
                    }
                    if z >= 6 {
                        s.frame.pixel(if i == x { i + 1 } else { i - 1 }, j, GOLD)
                    }
                }
            }
        }
        s.bar(s.w - 13, 0, 13, 7, INK);
        for dx in -5..=5 {
            for dy in -5..=5 {
                if let Some(cell) = self.cells.get(&here.offset(dx, dy))
                    && cell.known
                {
                    s.frame
                        .pixel(s.w - 7 + dx, 6 + dy, landscape(&cell.tile.ground))
                }
            }
        }
        s.frame.pixel(s.w - 7, 6, WHITE);
        let row = s.h - HUD;
        s.bar(0, row, s.w, HUD, INK);
        let time = format!(
            "X:{} Y:{}  Día {}  {:02}:{:02}",
            here.x,
            here.y,
            status.day,
            status.minute / 60,
            status.minute % 60
        );
        let time_x = s.w - 1 - time.chars().count() as i32;
        // Reservar espacio para coordenadas largas en terminales estrechas.
        if time_x >= 36 {
            s.text(1, row, &format!("Vida {:3}", status.hp), RED, INK);
            s.text(11, row, &format!("Comida {:3}", status.food), GOLD, INK);
            s.text(23, row, &format!("Armadura {}", status.armor), GREEN, INK);
        } else {
            s.text(1, row, &format!("V:{}", status.hp), RED, INK);
            s.text(7, row, &format!("C:{}", status.food), GOLD, INK);
            s.text(13, row, &format!("A:{}", status.armor), GREEN, INK);
        }
        s.text(time_x, row, &time, TEXT, INK);
        let left = (s.w - 54) / 2;
        if left >= 17 {
            for (x, value, color) in [(2, status.hp, RED), (s.w - 14, status.food, GOLD)] {
                s.frame.rect(x, (row + 3) * 2, 12, 2, PANEL);
                s.frame
                    .rect(x, (row + 3) * 2, 12 * i32::from(value) / 100, 2, color)
            }
        }
        for i in 0..HOTBAR_SLOTS {
            let x = left + i as i32 * 6;
            slot(
                s,
                x,
                row + 2,
                self.bag.slots[i].as_ref(),
                status.slot == i,
                3,
                PANEL,
            );
            s.text(
                x,
                row + 1,
                &(i + 1).to_string(),
                if i == status.slot { GOLD } else { FAINT },
                INK,
            )
        }
        let name = self.bag.slots[status.slot]
            .as_ref()
            .map_or_else(|| "Mano".into(), |st| item_info(&s.data, st));
        let right = if status.progress > 0 {
            format!("{}  {}%", target, status.progress)
        } else {
            target
        };
        s.text(1, s.h - 1, &name, TEXT, INK);
        s.text(
            s.w - right.chars().count() as i32 - 1,
            s.h - 1,
            &right,
            GOLD,
            INK,
        );
        if self.panel == Panel::World {
            for (i, (line, t)) in self.log.iter().take(3).enumerate() {
                if t.elapsed() < Duration::from_secs(5) {
                    s.text(0, row - 1 - i as i32, line, TEXT, INK)
                }
            }
        }
    }
}

pub(super) fn item_info(data: &Data, stack: &Stack) -> String {
    let Some(item) = data.items.get(&stack.id) else {
        return "?".into();
    };
    let mut info = format!("{} ×{}", item.name, stack.count);
    if item.durability > 0 {
        info += &format!(
            " · {}/{} · daño {}",
            stack.wear, item.durability, item.damage
        )
    }
    if item.armor > 0 {
        info += &format!(" · defensa {}", item.armor)
    }
    if item.food > 0 {
        info += &format!(" · comida +{}", item.food)
    }
    info
}
