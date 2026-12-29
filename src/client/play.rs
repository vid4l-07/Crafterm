use super::*;
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Panel {
    World,
    Bag,
    Craft,
    Map,
    Chat,
    Pause,
    Dead,
}

pub(super) struct Play {
    pub link: Link,
    pub leave: bool,
    pub demo: bool,
    pub camera: Camera,
    pub status: Option<Status>,
    pub bag: Inventory,
    pub chest: Option<Inventory>,
    pub cells: HashMap<Pos, Cell>,
    pub actors: Vec<Actor>,
    pub panel: Panel,
    pub aim: Pos,
    pub cursor: usize,
    pub carry: Option<(usize, u16)>,
    pub map: Vec<(Pos, String)>,
    pub center: Pos,
    pub input: String,
    pub searching: bool,
    /// Fila de la lista de fabricación → índice de la receta en el protocolo.
    pub recipe_ids: Vec<usize>,
    pub log: VecDeque<(String, Instant)>,
    pub view: (i32, i32),
    held: HashMap<KeyCode, (i32, i32)>,
    last_step: Instant,
    kitty_keyboard: bool,
}
impl Play {
    pub fn new(link: Link, demo: bool) -> Self {
        Self {
            link,
            leave: false,
            demo,
            camera: Camera::default(),
            status: None,
            bag: Inventory::default(),
            chest: None,
            cells: HashMap::new(),
            actors: Vec::new(),
            panel: Panel::World,
            aim: Pos::new(1, 0),
            cursor: 0,
            carry: None,
            map: Vec::new(),
            center: Pos::default(),
            input: String::new(),
            searching: false,
            recipe_ids: Vec::new(),
            log: VecDeque::new(),
            view: (0, 0),
            held: HashMap::new(),
            last_step: Instant::now(),
            kitty_keyboard: std::env::var("TERM").is_ok_and(|s| s.contains("kitty")),
        }
    }
    fn show(&mut self, p: Panel) {
        self.panel = p;
        self.cursor = 0;
        self.carry = None;
        self.held.clear();
        self.searching = false;
        self.input.clear()
    }
    pub(super) fn open_craft(&mut self, data: &Data, recipe: usize) {
        self.show(Panel::Craft);
        self.recipe_ids = (0..data.recipes.len()).collect();
        self.cursor = recipe;
    }
    fn notify(&mut self, s: String) {
        self.log.push_front((s, Instant::now()));
        self.log.truncate(10)
    }
    fn apply(&mut self, u: Update) -> io::Result<()> {
        if u.status
            .as_ref()
            .is_some_and(|s| s.slot >= 9 || s.hp > 100 || s.food > 100)
            || u.bag.as_ref().is_some_and(|b| b.slots.len() != BAG + ARMOR)
            || u.chest.as_ref().is_some_and(|b| b.slots.len() != BAG)
        {
            return Err(io::Error::other("Estado de jugador incompatible"));
        }
        if let Some(status) = u.status {
            if self
                .status
                .as_ref()
                .is_none_or(|s| s.loc.zone != status.loc.zone)
            {
                self.cells.clear();
                self.camera = Camera::default();
                self.map.clear();
                self.aim = Pos::new(1, 0)
            }
            if status.hp == 0 {
                self.show(Panel::Dead)
            } else if self.panel == Panel::Dead {
                self.show(Panel::World)
            }
            if let Some(old) = &self.status {
                if old.hp > status.hp {
                    self.notify(format!("−{} de vida", old.hp - status.hp))
                } else if old.spawn != status.spawn {
                    self.notify(format!(
                        "Reaparición en {}, {}",
                        status.spawn.pos.x, status.spawn.pos.y
                    ))
                }
            }
            self.status = Some(status)
        }
        if let Some(b) = u.bag {
            self.bag = b
        }
        if let Some(chest) = u.chest {
            if self.chest.is_none() {
                self.show(Panel::Bag)
            }
            self.chest = Some(chest)
        }
        if u.close_chest {
            self.chest = None;
            self.cursor = 0;
            self.carry = None
        }
        if let Some(actors) = u.actors {
            self.actors = actors
        }
        if let Some((lo, hi)) = u.bounds {
            self.cells
                .retain(|p, _| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y)
        }
        for cell in u.cells {
            self.cells.insert(cell.pos, cell);
        }
        Ok(())
    }
    pub fn frame(
        &mut self,
        s: &mut Screen,
        c: &mut Settings,
        events: Vec<Event>,
    ) -> io::Result<()> {
        for _ in 0..64 {
            let Some(reply) = self.link.recv()? else {
                break;
            };
            match reply {
                Reply::Error(e) => return Err(io::Error::other(e)),
                Reply::Notice(msg) | Reply::Chat(msg) => self.notify(msg),
                Reply::State(u) => self.apply(*u)?,
                Reply::Map(zone, map) => {
                    if self.status.as_ref().is_some_and(|p| p.loc.zone == zone) {
                        self.map = map
                    }
                }
                Reply::Welcome(v) if v != VERSION => {
                    return Err(io::Error::other("Versión incompatible"));
                }
                Reply::Welcome(_) => {}
            }
        }
        let h = (s.h - HUD) * 2;
        let size = (
            s.w / (2 * c.zoom) + c.margin + 2,
            h / (2 * c.zoom) + c.margin + 2,
        );
        if self.view != size {
            self.link.send(Action::View(size.0, size.1))?;
            self.view = size
        }
        let Some(status) = &self.status else {
            s.center(s.h / 2, "Entrando en el mundo…", TEXT, INK);
            if events
                .iter()
                .any(|e| matches!(e,Event::Key(k) if k.code==KeyCode::Esc))
            {
                self.leave = true
            }
            return Ok(());
        };
        self.camera.follow(status.loc.pos, s.w, h, c.zoom, c.margin);
        for e in events {
            match e {
                Event::Key(k) if k.kind == KeyEventKind::Release => {
                    self.held.remove(&k.code);
                }
                Event::Key(k) => self.key(s, c, k)?,
                Event::Mouse(m) => self.mouse(s, m)?,
                Event::FocusLost => self.held.clear(),
                _ => {}
            }
        }
        if !self.held.is_empty() && self.last_step.elapsed() >= Duration::from_millis(50) {
            self.step()?
        }
        self.camera.follow(
            self.status.as_ref().unwrap().loc.pos,
            s.w,
            h,
            c.zoom,
            c.margin,
        );
        self.scene(s, c);
        self.overlay(s, c);
        Ok(())
    }
    fn step(&mut self) -> io::Result<()> {
        let (x, y) = self
            .held
            .values()
            .fold((0i32, 0i32), |(x, y), (dx, dy)| (x + dx, y + dy));
        let (x, y) = (x.signum(), y.signum());
        if (x, y) != (0, 0) {
            self.aim = Pos::new(x, y);
            self.link.send(Action::Move(x, y))?
        }
        self.last_step = Instant::now();
        Ok(())
    }
    pub fn target(&self) -> Pos {
        self.status
            .as_ref()
            .unwrap()
            .loc
            .pos
            .offset(self.aim.x, self.aim.y)
    }
    fn interact(&mut self, data: &Data, right: bool) -> io::Result<()> {
        let p = self.target();
        let obj = self
            .cells
            .get(&p)
            .and_then(|cell| cell.tile.object.as_deref());
        let item = self.bag.slots[self.status.as_ref().unwrap().slot].as_ref();
        if right && obj.is_none() && self.cells.get(&p).is_none_or(|t| t.drop.is_none()) {
            if item.is_some_and(|s| data.items.get(&s.id).is_some_and(|item| item.food > 0)) {
                return self.link.send(Action::Eat);
            }
            return self.link.send(Action::Place(p));
        }
        self.link.send(Action::Use(p))?;
        if self.cells.get(&p).is_some_and(|t| t.drop.is_none())
            && self
                .status
                .as_ref()
                .unwrap()
                .stations
                .iter()
                .any(|id| Some(id.as_str()) == obj)
        {
            let recipe = data
                .recipes
                .iter()
                .position(|r| r.station.as_deref() == obj)
                .unwrap_or_default();
            self.open_craft(data, recipe);
        }
        Ok(())
    }
    fn key(&mut self, s: &Screen, c: &mut Settings, k: KeyEvent) -> io::Result<()> {
        let code = k.code;
        let action = c.action(code);
        let status = self.status.as_ref().unwrap();
        if self.panel != Panel::World {
            if self.panel == Panel::Dead {
                if code == KeyCode::Enter {
                    self.link.send(Action::Respawn)?
                }
                if code == KeyCode::Esc {
                    self.leave = true
                }
                return Ok(());
            }
            if self.panel == Panel::Craft && self.searching {
                return self.panel_key(s, c, code);
            }
            if code == KeyCode::Esc
                || matches!(
                    (self.panel, action),
                    (Panel::Bag, "bag") | (Panel::Map, "map") | (Panel::Craft, "craft")
                )
            {
                if self.panel == Panel::Pause {
                    self.link.send(Action::Pause(false))?
                }
                if self.chest.is_some() {
                    self.link.send(Action::Close)?;
                    self.chest = None
                }
                self.show(Panel::World);
                return Ok(());
            }
            return self.panel_key(s, c, code);
        }
        let movement = match action {
            "left" => (-1, 0),
            "right" => (1, 0),
            "up" => (0, -1),
            "down" => (0, 1),
            "nw" => (-1, -1),
            "ne" => (1, -1),
            "sw" => (-1, 1),
            "se" => (1, 1),
            _ => (0, 0),
        };
        if movement != (0, 0) {
            self.held.insert(code, movement);
            self.step()?;
            if !self.kitty_keyboard {
                self.held.clear()
            }
            return Ok(());
        }
        let slot = status.slot;
        match action {
            "bag" => {
                self.show(Panel::Bag);
                self.cursor = slot
            }
            "craft" => self.open_craft(&s.data, 0),
            "map" => {
                self.center = status.loc.pos;
                self.link.send(Action::Map(self.center))?;
                self.show(Panel::Map)
            }
            "pause" => {
                self.link.send(Action::Pause(true))?;
                self.show(Panel::Pause)
            }
            "chat" => self.show(Panel::Chat),
            "hit" => self.link.send(Action::Hit(self.target()))?,
            "place" => self.link.send(Action::Place(self.target()))?,
            "use" => self.interact(&s.data, false)?,
            "pickup" => self.link.send(Action::Pickup)?,
            "eat" => self.link.send(Action::Eat)?,
            "drop" => self.link.send(Action::Drop(slot, 1))?,
            "zoom_in" => c.zoom = (c.zoom + 2).min(12),
            "zoom_out" => c.zoom = (c.zoom - 2).max(2),
            "center" => self.aim = Pos::default(),
            "aim_left" => self.aim.x = (self.aim.x - 1).max(-20),
            "aim_right" => self.aim.x = (self.aim.x + 1).min(20),
            "aim_up" => self.aim.y = (self.aim.y - 1).max(-20),
            "aim_down" => self.aim.y = (self.aim.y + 1).min(20),
            id if id.starts_with("slot") => {
                if let Ok(i @ 1..=9) = id[4..].parse::<usize>() {
                    self.link.send(Action::Select(i - 1))?
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn mouse(&mut self, s: &Screen, m: event::MouseEvent) -> io::Result<()> {
        let (x, y) = (m.column as i32, m.row as i32);
        if self.panel != Panel::World {
            return self.panel_mouse(s, m);
        }
        let i = self.status.as_ref().unwrap().slot;
        if matches!(
            m.kind,
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
        ) {
            return self.link.send(Action::Select(
                (i + if m.kind == MouseEventKind::ScrollUp {
                    8
                } else {
                    1
                }) % 9,
            ));
        }
        if y >= s.h - HUD {
            let col = x - (s.w - 54) / 2;
            if matches!(m.kind, MouseEventKind::Down(_)) && (0..54).contains(&col) {
                self.link.send(Action::Select(col as usize / 6))?
            }
            return Ok(());
        }
        if x >= s.w - 13 && y < 7 {
            return Ok(());
        }
        let pos = self.camera.world(x, y * 2);
        let p = self.status.as_ref().unwrap().loc.pos;
        self.aim = Pos::new(pos.x - p.x, pos.y - p.y);
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => self.link.send(Action::Hit(pos))?,
            MouseEventKind::Down(MouseButton::Right) => self.interact(&s.data, true)?,
            _ => {}
        }
        Ok(())
    }
}
