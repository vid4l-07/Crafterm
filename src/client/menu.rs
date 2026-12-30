use super::*;
use out_of_bounds::server::Options;

#[derive(PartialEq, Eq, Clone, Copy)]
enum Page {
    Home,
    Worlds,
    New,
    Join,
    Lan,
    Settings,
    Host,
}

pub(super) struct Menu {
    page: Page,
    cursor: usize,
    worlds: Vec<String>,
    world: String,
    seed: String,
    address: String,
    password: String,
    hosting: bool,
    edit: Option<String>,
    browser: Option<Browser>,
    pub message: String,
    pub quit: bool,
}

impl Menu {
    pub fn new() -> Self {
        Self {
            page: Page::Home,
            cursor: 0,
            worlds: Vec::new(),
            world: String::new(),
            seed: String::new(),
            address: format!("127.0.0.1:{DEFAULT_PORT}"),
            password: String::new(),
            hosting: false,
            edit: None,
            browser: None,
            message: String::new(),
            quit: false,
        }
    }
    fn show(&mut self, page: Page) {
        if page == Page::Home {
            self.password.clear();
            self.browser = None;
        }
        self.page = page;
        self.cursor = 0;
        self.message.clear();
        self.edit = None;
    }
    fn worlds(&mut self) -> io::Result<()> {
        fs::create_dir_all("saves")?;
        self.worlds.clear();
        for entry in fs::read_dir("saves")? {
            let path = entry?.path();
            if path.extension().is_some_and(|s| s == "json")
                && let Some(n) = path.file_stem().and_then(|s| s.to_str())
                && safe_name(n)
            {
                self.worlds.push(n.into())
            }
        }
        self.worlds.sort();
        self.show(Page::Worlds);
        Ok(())
    }
    fn rows(&self, c: &Settings) -> (&'static str, Vec<String>) {
        let password = format!(
            "Clave   {}",
            if self.password.is_empty() {
                "opcional".into()
            } else {
                "*".repeat(self.password.chars().count())
            }
        );
        let player = format!("Nombre  {}", c.name);
        let pvp = format!("PvP     {}", if c.pvp { "sí" } else { "no" });
        let port = format!("Puerto  {}", c.port);
        match self.page {
            Page::Home => (
                "SUPERVIVENCIA",
                [
                    "Un jugador",
                    "Alojar en LAN",
                    "Conexión directa",
                    "Buscar en LAN",
                    "Configuración",
                    "Salir",
                ]
                .map(str::to_string)
                .to_vec(),
            ),
            Page::Worlds => (
                if self.hosting {
                    "ALOJAR EN LAN"
                } else {
                    "TUS MUNDOS"
                },
                std::iter::once("+ Crear mundo".into())
                    .chain(self.worlds.clone())
                    .collect(),
            ),
            Page::New => (
                "NUEVO MUNDO",
                vec![
                    format!("Mundo   {}", self.world),
                    format!(
                        "Semilla {}",
                        if self.seed.is_empty() {
                            "aleatoria"
                        } else {
                            &self.seed
                        }
                    ),
                    "Crear y jugar".into(),
                ],
            ),
            Page::Join => (
                "CONECTAR",
                vec![
                    format!("Destino {}", self.address),
                    player,
                    password,
                    "Entrar".into(),
                ],
            ),
            Page::Host => (
                "ABRIR PARTIDA",
                vec![port, password, pvp, format!("Alojar {}", self.world)],
            ),
            Page::Lan => (
                "BUSCANDO EN LAN",
                std::iter::once("Conexión directa".into())
                    .chain(
                        self.browser
                            .iter()
                            .flat_map(|b| b.entries.values().cloned()),
                    )
                    .collect(),
            ),
            Page::Settings => (
                "CONFIGURACIÓN",
                vec![
                    player,
                    format!("FPS     {}", c.fps),
                    format!("Zoom    {} px", c.zoom),
                    format!("Margen  {}", c.margin),
                    port,
                    pvp,
                    "Guardar y volver".into(),
                ],
            ),
        }
    }
    fn start(&mut self, c: &Settings) -> io::Result<Option<Link>> {
        if self.hosting && self.page != Page::Host {
            self.password.clear();
            self.show(Page::Host);
            return Ok(None);
        }
        let addr = if self.hosting {
            format!("0.0.0.0:{}", c.port)
        } else {
            "127.0.0.1:0".into()
        };
        let opts = Options {
            name: self.world.clone(),
            path: Some(crate::path(&self.world)),
            addr,
            seed: self.seed.parse().unwrap_or_else(|_| crate::seed()),
            password: if self.hosting {
                self.password.clone()
            } else {
                String::new()
            },
            lan: self.hosting,
            pvp: self.hosting && c.pvp,
        };
        Link::start(opts, &c.name).map(Some)
    }
    fn confirm(&mut self, c: &mut Settings) -> io::Result<Option<Link>> {
        let i = self.cursor;
        match (self.page, i) {
            (Page::Home, 0 | 1) => {
                self.hosting = i == 1;
                self.worlds()?
            }
            (Page::Home, 2) => self.show(Page::Join),
            (Page::Home, 3) => {
                self.browser = Some(Browser::new()?);
                self.show(Page::Lan)
            }
            (Page::Home, 4) => self.show(Page::Settings),
            (Page::Home, _) => self.quit = true,
            (Page::Lan, _) => {
                if let Some((addr, _)) = self
                    .browser
                    .as_ref()
                    .and_then(|b| b.entries.iter().nth(i.wrapping_sub(1)))
                {
                    self.address = addr.clone()
                }
                self.show(Page::Join)
            }
            (Page::Worlds, 0) => {
                self.world.clear();
                self.seed.clear();
                self.show(Page::New);
                self.edit = Some(String::new())
            }
            (Page::Worlds, _) => {
                self.world = self.worlds[i - 1].clone();
                return self.start(c);
            }
            (Page::New, 2) => {
                if !safe_name(&self.world) || crate::path(&self.world).try_exists()? {
                    return Err(io::Error::other("Nombre no válido o ya utilizado"));
                }
                return self.start(c);
            }
            (Page::Host, 3) => return self.start(c),
            (Page::Join, 3) => return Link::join(&self.address, &c.name, &self.password).map(Some),
            (Page::Settings, 6) => {
                c.save()?;
                self.show(Page::Home)
            }
            (Page::Settings, 5) | (Page::Host, 2) => c.pvp = !c.pvp,
            _ => self.edit = Some(String::new()),
        }
        Ok(None)
    }
    fn commit(&mut self, c: &mut Settings, s: String) -> io::Result<()> {
        let v = s.parse::<u32>().ok();
        match (self.page, self.cursor) {
            (Page::New, 0) if safe_name(&s) => self.world = s,
            (Page::New, 1) if s.is_empty() || s.parse::<u64>().is_ok() => self.seed = s,
            (Page::Join, 0) if !s.is_empty() => self.address = s,
            (Page::Join, 1) | (Page::Settings, 0) if safe_name(&s) => c.name = s,
            (Page::Join, 2) | (Page::Host, 1) => self.password = s,
            (Page::Host, 0) | (Page::Settings, 4) if matches!(v, Some(1..=65535)) => {
                c.port = v.unwrap() as u16
            }
            (Page::Settings, 1) if matches!(v, Some(5..=120)) => c.fps = v.unwrap(),
            (Page::Settings, 2) if matches!(v, Some(2 | 4 | 6 | 8 | 10 | 12)) => {
                c.zoom = v.unwrap() as i32
            }
            (Page::Settings, 3) if matches!(v, Some(0..=10)) => c.margin = v.unwrap() as i32,
            _ => {
                self.message = "Valor inválido".into();
                return Ok(());
            }
        }
        self.edit = None;
        self.message.clear();
        self.cursor += 1;
        c.save()
    }
    pub fn frame(
        &mut self,
        s: &mut Screen,
        c: &mut Settings,
        events: Vec<Event>,
    ) -> io::Result<Option<Link>> {
        if self.page == Page::Lan
            && let Some(b) = &mut self.browser
        {
            b.poll()?
        }
        let top = (s.h / 2 - 2).max(9);
        let height = (s.h - top - 3) as usize;
        for event in events {
            let count = self.rows(c).1.len();
            let scroll = self.cursor.saturating_sub(height - 1);
            let code = match event {
                Event::Key(k) if k.kind != KeyEventKind::Release => k.code,
                Event::Mouse(m)
                    if m.kind == MouseEventKind::Down(MouseButton::Left) && self.edit.is_none() =>
                {
                    let y = m.row as i32 - top;
                    if y < 0
                        || y as usize + scroll >= count
                        || (m.column as i32 - s.w / 2).abs() > 22
                    {
                        continue;
                    }
                    self.cursor = scroll + y as usize;
                    KeyCode::Enter
                }
                _ => continue,
            };
            if let Some(input) = &mut self.edit {
                match code {
                    KeyCode::Esc => {
                        self.edit = None;
                        self.message.clear()
                    }
                    KeyCode::Char(ch) if input.len() < 96 && !ch.is_control() => input.push(ch),
                    KeyCode::Backspace => {
                        input.pop();
                    }
                    KeyCode::Enter => {
                        let value = input.clone();
                        self.commit(c, value)?
                    }
                    _ => {}
                }
                continue;
            }
            match code {
                KeyCode::Esc if self.page == Page::Home => self.quit = true,
                KeyCode::Esc => self.show(Page::Home),
                KeyCode::Up => self.cursor = (self.cursor + count - 1) % count,
                KeyCode::Down | KeyCode::Tab => self.cursor = (self.cursor + 1) % count,
                KeyCode::Enter => match self.confirm(c) {
                    Ok(Some(link)) => return Ok(Some(link)),
                    Err(e) => self.message = e.to_string(),
                    _ => {}
                },
                _ => {}
            }
        }
        self.paint(s, c, top, height);
        Ok(None)
    }
    fn paint(&self, s: &mut Screen, c: &Settings, top: i32, height: usize) {
        skyline(s, top);
        let (title, rows) = self.rows(c);
        let left = s.w / 2 - 23;
        let visible = rows.len().min(height) as i32;
        s.bar(left, top - 2, 46, visible + 3, INK);
        s.center(top - 2, title, GREEN, INK);
        let scroll = self.cursor.saturating_sub(height - 1);
        for (i, item) in rows.iter().enumerate().skip(scroll).take(height) {
            let selected = self.cursor == i;
            let y = top + (i - scroll) as i32;
            let bg = if selected { SELECT } else { INK };
            s.bar(left + 2, y, 42, 1, bg);
            let mut label = item.clone();
            if selected {
                s.text(left + 3, y, "›", GOLD, bg);
                if let Some(v) = &self.edit {
                    let value = if matches!((self.page, i), (Page::Join, 2) | (Page::Host, 1)) {
                        "*".repeat(v.chars().count())
                    } else {
                        v.clone()
                    };
                    label = format!(
                        "{} {}_",
                        item.split_whitespace().next().unwrap_or(""),
                        value
                    )
                }
            }
            s.text(
                left + 5,
                y,
                &label.chars().take(38).collect::<String>(),
                if selected { GOLD } else { TEXT },
                bg,
            );
        }
        s.bar(0, s.h - 2, s.w, 2, INK);
        let hint = if self.edit.is_some() {
            "Escribe el valor · Intro acepta · Esc cancela"
        } else {
            "↑ ↓ Elegir   Intro Aceptar   Esc Volver"
        };
        s.center(s.h - 2, hint, FAINT, INK);
        let msg = if self.message.is_empty() {
            format!("{}  ·  Out of Bounds   0.1", c.name)
        } else {
            self.message.clone()
        };
        s.center(s.h - 1, &msg, GOLD, INK);
    }
}

fn skyline(s: &mut Screen, top: i32) {
    let h = s.h * 2;
    for y in 0..h {
        let t = y as f32 / h as f32;
        let color = [
            (18. + 137. * t) as u8,
            (25. + 56. * t) as u8,
            (55. + 44. * t) as u8,
        ];
        s.frame.rect(0, y, s.w, 1, color);
    }
    for x in 0..s.w {
        let u = x as f32;
        if x % 5 == 1 {
            s.frame.pixel(x, (x * 41 + 15) % s.h, [227, 191, 159])
        }
        for (level, amplitude, color) in [
            (0.64, 8., [61, 53, 86]),
            (0.73, 6., [42, 46, 73]),
            (0.84, 4., [22, 33, 52]),
        ] {
            let ridge = (h as f32 * level
                + amplitude * (u * 0.075 + level * 44.).sin()
                + 3. * (u * 0.19).cos()) as i32;
            s.frame.rect(x, ridge, 1, h, color)
        }
    }
    for x in (0..s.w).step_by(7) {
        s.sprite("tree", x - 3, h - 14 - x % 5, 12, [99, 131, 144])
    }
    s.sprite("player", s.w / 2 - 11, h - 13, 8, WHITE);
    s.sprite("fire", s.w / 2 + 2, h - 13, 8, WHITE);
    // El título completo también debe caber en la ventana mínima de 64 columnas.
    let letters = [
        [14, 17, 17, 17, 14], // O
        [17, 17, 17, 17, 14], // U
        [31, 4, 4, 4, 4],     // T
        [14, 17, 17, 17, 14], // O
        [31, 16, 30, 16, 16], // F
        [30, 17, 30, 17, 30], // B
        [14, 17, 17, 17, 14], // O
        [17, 17, 17, 17, 14], // U
        [17, 25, 21, 19, 17], // N
        [30, 17, 17, 17, 30], // D
        [15, 16, 14, 1, 30],  // S
    ];
    let width = letters.len() as i32 * 6 - 1 + 6;
    if s.w < width + 2 {
        s.center(top - 5, "O U T   O F   B O U N D S", GOLD, INK);
        return;
    }
    let size = if s.w >= width * 2 + 6 { 2 } else { 1 };
    let mut left = (s.w - width * size) / 2;
    for (i, letter) in letters.iter().enumerate() {
        if i == 3 || i == 5 {
            left += 3 * size;
        }
        for (row, bits) in letter.iter().enumerate() {
            for x in 0..5 {
                if bits & (16 >> x) != 0 {
                    let px = left + x * size;
                    let py = (top - 3) * 2 - 5 * size + row as i32 * size;
                    s.frame.rect(px, py + 1, size, size, [152, 74, 57]);
                    s.frame
                        .rect(px, py, size, size, if row < 3 { TEXT } else { GOLD });
                }
            }
        }
        left += 6 * size;
    }
}
