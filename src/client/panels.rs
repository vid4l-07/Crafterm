use super::*;
use scene::{item_info, landscape, slot};

const GRID_TOP: i32 = 3;
const CHEST_START: usize = BAG + ARMOR;
const EQUIPMENT: [&str; ARMOR] = ["Helmet", "Chestplate"];
const SLOT_WIDTH: i32 = 5;
const EQUIPMENT_STRIDE: i32 = 10;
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
        if i < CHEST_START {
            self.bag.slots.get(i)?.as_ref()
        } else {
            self.chest.as_ref()?.slots.get(i - CHEST_START)?.as_ref()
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
                let n = self.inventory_len();
                let i = self.cursor;
                match code {
                    Right | Tab => self.cursor = (i + 1) % n,
                    Left => self.cursor = (i + n - 1) % n,
                    Down | Up => {
                        self.cursor = vertical_slot(i, code == Down, self.chest.is_some())
                    }
                    Enter | Char(' ') => self.select(false)?,
                    Char('h') => self.select(true)?,
                    _ if c.action(code) == "drop" && i < CHEST_START => {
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
            let layout = InventoryLayout::new(s.w, s.h, self.chest.is_some());
            if let Some(i) = (0..self.inventory_len()).find(|&i| layout.contains(i, x, y)) {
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
    fn inventory_len(&self) -> usize {
        CHEST_START + self.chest.as_ref().map_or(0, |chest| chest.slots.len())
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
                    s.center(mid - 3, "YOU DIED", RED, INK);
                    s.center(
                        mid - 1,
                        &format!(
                            "Your items are at {}, {}",
                            status.loc.pos.x, status.loc.pos.y
                        ),
                        TEXT,
                        INK,
                    );
                    s.center(mid + 2, "Enter · Respawn     Esc · Exit", GOLD, INK)
                } else {
                    s.center(mid - 4, "O U T   O F   B O U N D S", GOLD, INK);
                    let exit = if self.demo {
                        "Enter · Resume    Q · Exit"
                    } else {
                        "Enter · Resume    Q · Back to menu"
                    };
                    s.center(mid - 2, exit, TEXT, INK);
                    let keys = |id: &str| c.keys[id].as_str();
                    s.center(
                        mid,
                        &format!(
                            "{} Inventory   {} Craft   {} Use   {} Map",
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
                        "Arrows · Aim    Space · Attack",
                        FAINT,
                        INK,
                    );
                    let note = if self.demo {
                        "Demo · Progress is lost on exit"
                    } else {
                        "LAN games keep running while paused"
                    };
                    s.center(mid + 3, note, FAINT, INK)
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
                    "Surface"
                } else {
                    "Dungeon"
                };
                s.text(
                    1,
                    0,
                    &format!(
                        "{area} · {}, {}   Center {}, {}",
                        status.loc.pos.x, status.loc.pos.y, self.center.x, self.center.y
                    ),
                    TEXT,
                    INK,
                );
                s.center(
                    s.h - 1,
                    "Arrows · Pan   Home · Center   Red · Death",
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
        let layout = InventoryLayout::new(s.w, s.h, self.chest.is_some());
        s.center(0, "I N V E N T O R Y", GREEN, INK);
        for i in 0..self.inventory_len() {
            let (x, y, h) = layout.slot(i);
            let bg = if i < HOTBAR_SLOTS { HOTBAR } else { PANEL };
            slot(s, x, y, self.stack(i), self.cursor == i, h, bg);
            if self.carry.is_some_and(|(from, _)| from == i) {
                s.frame.rect(x, y * 2, SLOT_WIDTH, 1, GREEN)
            }
        }
        for (i, label) in EQUIPMENT.iter().enumerate() {
            let (x, y, _) = layout.slot(BAG + i);
            let label_x = x + (SLOT_WIDTH - label.chars().count() as i32) / 2;
            s.text(label_x, y - 1, label, FAINT, INK);
        }
        if self.chest.is_some() {
            s.text(layout.left + 42, layout.chest_top - 1, "CHEST ↓", GOLD, INK)
        }
        if let Some(st) = self.stack(self.cursor) {
            s.center(s.h - 4, &item_info(&s.data, st), TEXT, INK)
        }
        let action = if let Some((_, n)) = self.carry {
            if n == 0 {
                "Move stack · choose destination"
            } else {
                "Move half · choose destination"
            }
        } else {
            "Enter / click · move   H / right-click · split   Q · drop"
        };
        s.center(s.h - 2, action, GOLD, INK);
        s.center(
            s.h - 1,
            "Arrows · Select     Esc · Close",
            FAINT,
            INK,
        )
    }
    fn recipes(&self, s: &mut Screen) {
        s.frame.clear(INK);
        s.center(0, "C R A F T I N G", GREEN, INK);
        let left = (s.w - RECIPE_WIDTH) / 2;
        let p = self.status.as_ref().unwrap();
        let search = if self.searching {
            format!("Search: {}_", self.input)
        } else {
            "/ or Tab · Search by name".into()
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
            "↑ ↓ Select · Enter Craft · Esc Clear filter"
        } else {
            "↑ ↓ Select · Enter Craft · Esc Close"
        };
        s.center(s.h - 1, hint, FAINT, INK);
        if self.recipe_ids.is_empty() {
            s.center(
                s.h / 2,
                "No results · Backspace to edit",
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
                .map_or("By hand", |id| &s.data.blocks[id].name);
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

/// Drawing and mouse hit testing share bounds, including gaps between rows.
struct InventoryLayout {
    left: i32,
    height: i32,
    equipment_left: i32,
    equipment_top: i32,
    chest_top: i32,
    chest_height: i32,
}

impl InventoryLayout {
    fn new(width: i32, rows: i32, chest: bool) -> Self {
        let height = if chest && rows < 29 { 2 } else { 3 };
        // One spacer row and one row for equipment labels.
        let equipment_top = GRID_TOP + 3 * height + 2;
        let equipment_end = equipment_top + height;
        // Reserve the bottom four rows for descriptions and controls.
        let available = rows - 4 - equipment_end;
        let chest_height = if available >= 10 { 3 } else { 2 };
        let chest_top = equipment_end + (available - 3 * chest_height).clamp(1, 2);
        Self {
            left: (width - 54) / 2,
            height,
            equipment_left: (width - SLOT_WIDTH - EQUIPMENT_STRIDE) / 2,
            equipment_top,
            chest_top,
            chest_height,
        }
    }

    fn slot(&self, i: usize) -> (i32, i32, i32) {
        if (BAG..CHEST_START).contains(&i) {
            let x = self.equipment_left + (i - BAG) as i32 * EQUIPMENT_STRIDE;
            return (x, self.equipment_top, self.height);
        }
        let (offset, top, height) = if i < BAG {
            (i, GRID_TOP, self.height)
        } else {
            (i - CHEST_START, self.chest_top, self.chest_height)
        };
        let x = self.left + (offset % 9) as i32 * 6;
        let y = top + (offset / 9) as i32 * height;
        (x, y, height)
    }

    fn contains(&self, i: usize, x: i32, y: i32) -> bool {
        let (left, top, h) = self.slot(i);
        (left..left + SLOT_WIDTH).contains(&x) && (top..top + h).contains(&y)
    }
}

fn vertical_slot(i: usize, down: bool, chest: bool) -> usize {
    let (row, col) = match i {
        0..BAG => (i / 9, i % 9),
        BAG..CHEST_START => (3, 3 + (i - BAG) * 2),
        _ => (4 + (i - CHEST_START) / 9, (i - CHEST_START) % 9),
    };
    let rows = if chest { 7 } else { 4 };
    let next = (row + if down { 1 } else { rows - 1 }) % rows;
    match next {
        3 => BAG + usize::from(col > 4),
        4.. => CHEST_START + (next - 4) * 9 + col,
        _ => next * 9 + col,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equipment_is_centered_and_separate_from_the_bag_and_chest() {
        for (w, h) in [(64, 24), (81, 29), (110, 31), (110, 36)] {
            for chest in [false, true] {
                let layout = InventoryLayout::new(w, h, chest);
                let (x, y, height) = layout.slot(BAG);
                let (right, row, _) = layout.slot(BAG + 1);
                assert_eq!(y, row);
                assert!((x + right + SLOT_WIDTH - w).abs() <= 1);
                assert!(x + SLOT_WIDTH < right);
                let label_end = x + (SLOT_WIDTH - EQUIPMENT[0].len() as i32) / 2
                    + EQUIPMENT[0].len() as i32;
                let next_label = right + (SLOT_WIDTH - EQUIPMENT[1].len() as i32) / 2;
                assert!(label_end < next_label);
                assert_eq!(y, GRID_TOP + 3 * height + 2);
                for i in BAG..CHEST_START {
                    let (left, top, _) = layout.slot(i);
                    assert!(layout.contains(i, left + 2, top));
                    assert!(!layout.contains(i, left + 2, top - 1));
                    assert!(!layout.contains(i, x + SLOT_WIDTH, top));
                }
                if chest {
                    assert!(layout.chest_top > y + height);
                    let (_, last, size) = layout.slot(CHEST_START + BAG - 1);
                    assert!(last + size <= h - 4);
                }
            }
        }
    }

    #[test]
    fn arrows_follow_equipment_columns_between_bag_and_chest() {
        for (i, col) in [(BAG, 3), (BAG + 1, 5)] {
            assert_eq!(vertical_slot(i, false, true), 18 + col);
            assert_eq!(vertical_slot(18 + col, true, true), i);
            assert_eq!(vertical_slot(i, true, true), CHEST_START + col);
            assert_eq!(vertical_slot(CHEST_START + col, false, true), i);
            assert_eq!(vertical_slot(i, true, false), col);
        }
    }

    #[test]
    fn search_keeps_catalog_indices_for_crafting() {
        let data = Data::load().unwrap();
        let results = recipe_ids(&data, "  IRON  pickaxe ");
        assert_eq!(results.len(), 1);
        assert_eq!(data.recipes[results[0]].out.0, "iron_pick");
        assert!(recipe_ids(&data, "nonexistent pickaxe").is_empty());
        assert_eq!(
            recipe_ids(&data, "  "),
            (0..data.recipes.len()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn search_accepts_accented_and_unaccented_names() {
        assert_eq!(normalize("CAFÉ"), normalize("cafe"));
        assert_eq!(normalize("Cafe\u{301}"), normalize("café"));
    }
}
