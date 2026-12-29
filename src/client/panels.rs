use super::*;
use scene::{item_info, landscape, slot};

const GRID_TOP: i32 = 3;
const SEARCH_ROW: i32 = 2;
const RECIPE_TOP: i32 = SEARCH_ROW + 1;
const SEARCH_LIMIT: usize = 34;
const RECIPE_WIDTH: i32 = 58;

fn recipe_rows(s: &Screen) -> std::ops::Range<i32> {
    RECIPE_TOP..s.h - 7
}

fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|&ch| ch != '\u{301}' && ch != '\u{308}')
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            _ => c,
        })
        .collect()
}

fn recipe_ids(data: &Data, input: &str) -> Vec<usize> {
    let query = normalize(input);
    let words: Vec<_> = query.split_whitespace().collect();
    if words.is_empty() {
        return (0..data.recipes.len()).collect();
    }
    data.recipes
        .iter()
        .enumerate()
        .filter_map(|(id, recipe)| {
            let name = normalize(&data.items[&recipe.out.0].name);
            words.iter().all(|word| name.contains(word)).then_some(id)
        })
        .collect()
}

impl Play {
    fn craft_key(&mut self, data: &Data, code: KeyCode) -> io::Result<()> {
        use KeyCode::*;
        if !self.searching {
            if matches!(code, Char('/') | Tab) {
                self.searching = true;
                return Ok(());
            }
            return self.navigate_recipes(code);
        }

        match code {
            Esc => {
                let recipe = self.recipe_ids.get(self.cursor).copied().unwrap_or_default();
                self.open_craft(data, recipe);
                return Ok(());
            }
            Backspace => {
                self.input.pop();
            }
            Char(ch) if !ch.is_control() && self.input.chars().count() < SEARCH_LIMIT => {
                self.input.push(ch);
            }
            _ => return self.navigate_recipes(code),
        }
        self.recipe_ids = recipe_ids(data, &self.input);
        self.cursor = 0;
        Ok(())
    }

    fn navigate_recipes(&mut self, code: KeyCode) -> io::Result<()> {
        use KeyCode::*;
        let n = self.recipe_ids.len();
        if n == 0 {
            return Ok(());
        }
        match code {
            Up => self.cursor = (self.cursor + n - 1) % n,
            Down => self.cursor = (self.cursor + 1) % n,
            PageUp => self.cursor = self.cursor.saturating_sub(8),
            PageDown => self.cursor = (self.cursor + 8).min(n - 1),
            Enter => self.link.send(Action::Craft(self.recipe_ids[self.cursor]))?,
            _ => {}
        }
        Ok(())
    }

    fn stack(&self, i: usize) -> Option<&Stack> {
        if i < 29 {
            self.bag.slots.get(i)?.as_ref()
        } else {
            self.chest.as_ref()?.slots.get(i - 29)?.as_ref()
        }
    }
    fn select(&mut self, split: bool) -> io::Result<()> {
        if let Some((from, count)) = self.carry.take() {
            if from != self.cursor {
                self.link.send(Action::Transfer {
                    from,
                    to: self.cursor,
                    count,
                })?
            }
        } else if let Some(stack) = self.stack(self.cursor) {
            self.carry = Some((self.cursor, if split { stack.count.div_ceil(2) } else { 0 }))
        }
        Ok(())
    }
    pub fn panel_key(&mut self, s: &Screen, c: &Settings, code: KeyCode) -> io::Result<()> {
        use KeyCode::*;
        match self.panel {
            Panel::Pause => match code {
                Enter => {
                    self.link.send(Action::Pause(false))?;
                    self.panel = Panel::World
                }
                Char('q') => self.leave = true,
                _ => {}
            },
            Panel::Chat => match code {
                Enter => {
                    if !self.input.is_empty() {
                        self.link
                            .send(Action::Chat(std::mem::take(&mut self.input)))?
                    }
                    self.panel = Panel::World
                }
                Backspace => {
                    self.input.pop();
                }
                Char(ch) if self.input.len() + ch.len_utf8() <= 240 && !ch.is_control() => {
                    self.input.push(ch)
                }
                _ => {}
            },
            Panel::Map => {
                let (x, y) = match code {
                    Left => (-10, 0),
                    Right => (10, 0),
                    Up => (0, -10),
                    Down => (0, 10),
                    Home => (0, 0),
                    _ => return Ok(()),
                };
                self.center = if code == Home {
                    self.status.as_ref().unwrap().loc.pos
                } else {
                    self.center.offset(x, y)
                };
                self.link.send(Action::Map(self.center))?
            }
            Panel::Craft => self.craft_key(&s.data, code)?,
            Panel::Bag => {
                let n = if self.chest.is_some() { 56 } else { 29 };
                let i = self.cursor;
                match code {
                    Right | Tab => self.cursor = (i + 1) % n,
                    Left => self.cursor = (i + n - 1) % n,
                    Down | Up => {
                        let (row, col) = grid(i);
                        let rows = if n == 56 { 7 } else { 4 };
                        let next = (row + if code == Down { 1 } else { rows - 1 }) % rows;
                        self.cursor = index(next, if next == 3 { col.min(1) } else { col }).unwrap()
                    }
                    Enter | Char(' ') => self.select(false)?,
                    Char('h') => self.select(true)?,
                    _ if c.action(code) == "drop" && i < 29 => {
                        self.carry = None;
                        self.link.send(Action::Drop(i, 1))?
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub fn panel_mouse(&mut self, s: &Screen, m: event::MouseEvent) -> io::Result<()> {
        let x = m.column as i32;
        let y = m.row as i32;
        if self.panel == Panel::Bag
            && let MouseEventKind::Down(button) = m.kind
        {
            let col = (x - (s.w - 54) / 2).div_euclid(6);
            let row = (y - GRID_TOP).div_euclid(self.row_height(s));
            if let Some(i) = index(row, col)
                && (i < 29 || self.chest.is_some())
            {
                self.cursor = i;
                self.select(button == MouseButton::Right)?
            }
        }
        if self.panel == Panel::Craft {
            let left = (s.w - RECIPE_WIDTH) / 2;
            if matches!(m.kind, MouseEventKind::Down(_)) && !(left..left + RECIPE_WIDTH).contains(&x) {
                return Ok(());
            }
            let n = self.recipe_ids.len();
            match m.kind {
                MouseEventKind::Down(MouseButton::Left) if y == SEARCH_ROW => {
                    self.searching = true;
                }
                _ if n == 0 => {}
                MouseEventKind::ScrollUp => self.cursor = self.cursor.saturating_sub(1),
                MouseEventKind::ScrollDown => self.cursor = (self.cursor + 1).min(n - 1),
                MouseEventKind::Down(MouseButton::Left) if recipe_rows(s).contains(&y) => {
                    let i = self.scroll(s) + (y - RECIPE_TOP) as usize;
                    if i < n {
                        if self.cursor == i {
                            self.link.send(Action::Craft(self.recipe_ids[i]))?
                        }
                        self.cursor = i
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn row_height(&self, s: &Screen) -> i32 {
        if self.chest.is_some() && s.h < 29 {
            2
        } else {
            3
        }
    }
    fn scroll(&self, s: &Screen) -> usize {
        self.cursor
            .saturating_sub(recipe_rows(s).len().saturating_sub(1))
    }
    pub fn overlay(&self, s: &mut Screen, c: &Settings) {
        let mid = s.h / 2;
        let status = self.status.as_ref().unwrap();
        match self.panel {
            Panel::World => return,
            Panel::Dead | Panel::Pause => {
                s.bar(s.w / 2 - 28, mid - 5, 56, 11, INK);
                if self.panel == Panel::Dead {
                    s.center(mid - 3, "HAS CAÍDO", RED, INK);
                    s.center(
                        mid - 1,
                        &format!(
                            "Tu equipo queda en {}, {}",
                            status.loc.pos.x, status.loc.pos.y
                        ),
                        TEXT,
                        INK,
                    );
                    s.center(mid + 2, "Intro · Reaparecer     Esc · Salir", GOLD, INK)
                } else {
                    s.center(mid - 4, "L U M B R E", GOLD, INK);
                    s.center(
                        mid - 2,
                        "Intro · Continuar    Q · Volver al menú",
                        TEXT,
                        INK,
                    );
                    let keys = |id: &str| c.keys[id].as_str();
                    s.center(
                        mid,
                        &format!(
                            "{} Mochila   {} Fabricar   {} Usar   {} Mapa",
                            keys("bag"),
                            keys("craft"),
                            keys("use"),
                            keys("map")
                        ),
                        GREEN,
                        INK,
                    );
                    s.center(
                        mid + 2,
                        "Flechas · Apuntar    Espacio · Golpear",
                        FAINT,
                        INK,
                    );
                    s.center(mid + 3, "En LAN el mundo sigue en marcha", FAINT, INK)
                }
            }
            Panel::Chat => {
                s.bar(0, s.h - 12, s.w, 12, INK);
                for (i, (line, _)) in self.log.iter().enumerate() {
                    s.text(1, s.h - 3 - i as i32, line, FAINT, INK)
                }
                s.text(1, s.h - 1, &format!("› {}_", self.input), TEXT, INK)
            }
            Panel::Map => {
                s.frame.clear(INK);
                let x = s.w / 2;
                let y = s.h;
                for (p, g) in &self.map {
                    let dx = p.x.saturating_sub(self.center.x);
                    let dy = p.y.saturating_sub(self.center.y);
                    if dx.unsigned_abs() <= MAP_RADIUS as u32
                        && dy.unsigned_abs() <= MAP_RADIUS as u32
                    {
                        s.frame.pixel(x + dx, y + dy, landscape(g))
                    }
                }
                let point = |s: &mut Screen, p: Pos, color| {
                    if p.dist(self.center) < 100. {
                        s.frame.rect(
                            x + p.x - self.center.x - 1,
                            y + p.y - self.center.y - 1,
                            3,
                            3,
                            color,
                        )
                    }
                };
                if let Some(l) = status.death
                    && l.zone == status.loc.zone
                {
                    point(s, l.pos, RED)
                }
                point(s, status.loc.pos, WHITE);
                s.frame.pixel(x, y, GOLD);
                let area = if status.loc.zone == Zone::Surface {
                    "Superficie"
                } else {
                    "Mazmorra"
                };
                s.text(
                    1,
                    0,
                    &format!(
                        "{area} · {}, {}   Centro {}, {}",
                        status.loc.pos.x, status.loc.pos.y, self.center.x, self.center.y
                    ),
                    TEXT,
                    INK,
                );
                s.center(
                    s.h - 1,
                    "Flechas · Desplazar   Inicio · Centrar   Rojo · Muerte",
                    FAINT,
                    INK,
                )
            }
            Panel::Bag => self.inventory(s),
            Panel::Craft => self.recipes(s),
        }
        if matches!(self.panel, Panel::Craft | Panel::Bag)
            && let Some((line, t)) = self.log.front()
            && t.elapsed() < Duration::from_secs(3)
        {
            s.center(1, line, GOLD, INK)
        }
    }
    fn inventory(&self, s: &mut Screen) {
        s.frame.clear(INK);
        let left = (s.w - 54) / 2;
        let h = self.row_height(s);
        s.center(0, "M O C H I L A", GREEN, INK);
        for i in 0..if self.chest.is_some() { 56 } else { 29 } {
            let (r, col) = grid(i);
            let x = left + col * 6;
            let y = GRID_TOP + r * h;
            slot(s, x, y, self.stack(i), self.cursor == i, h);
            if self.carry.is_some_and(|(from, _)| from == i) {
                s.frame.rect(x, y * 2, 5, 1, GREEN)
            }
        }
        s.text(left + 13, GRID_TOP + h * 3, "Casco · Coraza", FAINT, INK);
        if self.chest.is_some() {
            s.text(left + 42, GRID_TOP + h * 4 - 1, "COFRE ↓", GOLD, INK)
        }
        if let Some(st) = self.stack(self.cursor) {
            s.center(s.h - 4, &item_info(&s.data, st), TEXT, INK)
        }
        let action = if let Some((_, n)) = self.carry {
            if n == 0 {
                "Mover pila · elige destino"
            } else {
                "Mover mitad · elige destino"
            }
        } else {
            "Intro / clic · mover   H / derecho · dividir   Q · soltar"
        };
        s.center(s.h - 2, action, GOLD, INK);
        s.center(
            s.h - 1,
            "Flechas · Seleccionar     Esc · Cerrar",
            FAINT,
            INK,
        )
    }
    fn recipes(&self, s: &mut Screen) {
        s.frame.clear(INK);
        s.center(0, "F A B R I C A C I Ó N", GREEN, INK);
        let left = (s.w - RECIPE_WIDTH) / 2;
        let p = self.status.as_ref().unwrap();
        let search = if self.searching {
            format!("Buscar: {}_", self.input)
        } else {
            "/ o Tab · Buscar por nombre".into()
        };
        s.bar(left, SEARCH_ROW, RECIPE_WIDTH, 1, PANEL);
        s.text(left + 1, SEARCH_ROW, &search, GOLD, PANEL);
        let count = format!("{} / {}", self.recipe_ids.len(), s.data.recipes.len());
        s.text(
            left + RECIPE_WIDTH - 1 - count.len() as i32,
            SEARCH_ROW,
            &count,
            TEXT,
            PANEL,
        );
        let hint = if self.searching {
            "↑ ↓ Elegir · Intro Fabricar · Esc Quitar filtro"
        } else {
            "↑ ↓ Elegir · Intro Fabricar · Esc Cerrar"
        };
        s.center(s.h - 1, hint, FAINT, INK);
        if self.recipe_ids.is_empty() {
            s.center(
                s.h / 2,
                "Sin resultados · Retroceso para corregir",
                FAINT,
                INK,
            );
            return;
        }
        for (i, &id) in self
            .recipe_ids
            .iter()
            .enumerate()
            .skip(self.scroll(s))
            .take(recipe_rows(s).len())
        {
            let r = &s.data.recipes[id];
            let y = RECIPE_TOP + (i - self.scroll(s)) as i32;
            let station = r
                .station
                .as_ref()
                .map_or("A mano", |id| &s.data.blocks[id].name);
            let ok = r.cost.iter().all(|(id, k)| self.bag.count(id) >= *k)
                && r.station.as_ref().is_none_or(|id| p.stations.contains(id));
            let bg = if self.cursor == i { SELECT } else { INK };
            s.frame.rect(left, y * 2, RECIPE_WIDTH, 2, bg);
            let name = &s.data.items[&r.out.0].name;
            s.frame.text(
                left + 1,
                y,
                &format!("{:2}  {name} ×{}", i + 1, r.out.1),
                if ok { GREEN } else { TEXT },
                bg,
            );
            s.frame
                .text(left + 37, y, station, if ok { GREEN } else { FAINT }, bg)
        }
        let r = &s.data.recipes[self.recipe_ids[self.cursor]];
        let ingredients = r
            .cost
            .iter()
            .map(|(id, k)| format!("{} {}/{}", s.data.items[id].name, self.bag.count(id), k))
            .collect::<Vec<_>>()
            .join("  ");
        let name = s.data.items[&r.out.0].name.clone();
        let id = r.out.0.clone();
        s.bar(left, s.h - 6, RECIPE_WIDTH, 4, PANEL);
        s.sprite(&id, left, (s.h - 6) * 2, 8, WHITE);
        s.text(left + 10, s.h - 5, &name, GOLD, PANEL);
        s.text(left + 10, s.h - 4, &ingredients, TEXT, PANEL);
    }
}
fn grid(i: usize) -> (i32, i32) {
    let k = if i >= 29 { i + 7 } else { i };
    ((k / 9) as i32, (k % 9) as i32)
}
fn index(row: i32, col: i32) -> Option<usize> {
    if !(0..7).contains(&row) || !(0..9).contains(&col) || (row == 3 && col > 1) {
        return None;
    }
    Some((row * 9 + col - if row >= 4 { 7 } else { 0 }) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_keeps_catalog_indices_for_crafting() {
        let data = Data::load().unwrap();
        let results = recipe_ids(&data, "  HIERRO  pico ");
        assert_eq!(results.len(), 1);
        assert_eq!(data.recipes[results[0]].out.0, "iron_pick");
        assert!(recipe_ids(&data, "pico inexistente").is_empty());
        assert_eq!(
            recipe_ids(&data, "  "),
            (0..data.recipes.len()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn search_accepts_accented_and_unaccented_names() {
        assert_eq!(normalize("CARBÓN"), normalize("carbon"));
        assert_eq!(normalize("Carbo\u{301}n"), normalize("carbón"));
    }
}
