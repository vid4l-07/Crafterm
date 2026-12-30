mod link;
mod menu;
mod panels;
mod play;
mod scene;

use out_of_bounds::{content::*, graphics::*, protocol::*, shared::*};
use crossterm::{
    event::{
        self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
    },
    terminal,
};
use link::{Browser, Link};
use menu::Menu;
use play::{Panel, Play};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const INK: Rgb = [16, 22, 38];
const PANEL: Rgb = [30, 39, 59];
const HOTBAR: Rgb = [41, 52, 74];
const FAINT: Rgb = [157, 178, 188];
const TEXT: Rgb = [246, 238, 208];
const GOLD: Rgb = [255, 196, 86];
const GREEN: Rgb = [103, 229, 169];
const SELECT: Rgb = [51, 82, 92];
const RED: Rgb = [251, 119, 97];
const WHITE: Rgb = [255; 3];
const HUD: i32 = 6;
const HOTBAR_SLOTS: usize = 9;

#[derive(Serialize, Deserialize)]
struct Settings {
    name: String,
    fps: u32,
    zoom: i32,
    margin: i32,
    port: u16,
    pvp: bool,
    keys: BTreeMap<String, String>,
}
impl Settings {
    fn defaults() -> io::Result<Self> {
        let settings = serde_json::from_str(include_str!("../../assets/settings.json"))?;
        Ok(settings)
    }
    fn load() -> io::Result<Self> {
        let mut defaults = Self::defaults()?;
        let mut user: Self = match fs::read("settings.json") {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                defaults.save()?;
                return Ok(defaults);
            }
            Err(e) => return Err(e),
        };
        for (action, key) in defaults.keys.iter_mut() {
            if let Some(v) = user.keys.remove(action) {
                *key = v
            }
        }
        user.keys = defaults.keys;
        if !(5..=120).contains(&user.fps)
            || !(0..=10).contains(&user.margin)
            || ![2, 4, 6, 8, 10, 12].contains(&user.zoom)
            || !safe_name(&user.name)
            || user.port == 0
        {
            return Err(io::Error::other("Check the values in settings.json"));
        }
        Ok(user)
    }
    fn save(&self) -> io::Result<()> {
        fs::write("settings.json", serde_json::to_string_pretty(self)?)
    }
    fn action(&self, code: KeyCode) -> &str {
        let key = match code {
            KeyCode::Char(c) => c.to_lowercase().to_string(),
            _ => format!("{code:?}"),
        };
        if let Some((id, _)) = self.keys.iter().find(|(_, k)| **k == key) {
            return id;
        }
        // Some terminals report the base key for Shift + =.
        if key == "=" && self.keys["zoom_in"] == "+" {
            return "zoom_in";
        }
        ""
    }
}

struct Screen {
    frame: Frame,
    sprites: Sprites,
    data: Data,
    w: i32,
    h: i32,
}
impl Screen {
    fn text(&mut self, x: i32, y: i32, s: &str, fg: Rgb, bg: Rgb) {
        self.frame.text(x, y, s, fg, bg)
    }
    fn center(&mut self, y: i32, s: &str, fg: Rgb, bg: Rgb) {
        self.text((self.w - s.chars().count() as i32) / 2, y, s, fg, bg)
    }
    fn bar(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgb) {
        self.frame.rect(x, y * 2, w, h * 2, color)
    }
    fn sprite(&mut self, id: &str, x: i32, y: i32, size: i32, light: Rgb) {
        self.sprites.draw(&mut self.frame, id, x, y, size, light)
    }
}

pub fn run(stop: Arc<AtomicBool>, demo: bool) -> io::Result<()> {
    let mut settings = if demo {
        Settings::defaults()?
    } else {
        Settings::load()?
    };
    let mut screen = Screen {
        w: 0,
        h: 0,
        frame: Frame::new(0, 0),
        sprites: Sprites::load()?,
        data: Data::load().map_err(io::Error::other)?,
    };
    let mut term = Terminal::enter()?;
    let mut menu = Menu::new();
    let mut play = if demo {
        Some(Play::new(Link::demo(&settings.name)?, true))
    } else {
        None
    };
    let mut quitting = false;
    while !quitting && !stop.load(Ordering::Relaxed) {
        let start = Instant::now();
        let (w, h) = terminal::size()?;
        if (screen.w, screen.h) != (w.into(), h.into()) {
            screen.w = w.into();
            screen.h = h.into();
            screen.frame = Frame::new(w.into(), h.into());
        }
        let small = w < 64 || h < 24;
        let mut events = Vec::new();
        while events.len() < 128 && event::poll(Duration::ZERO)? {
            let ev = event::read()?;
            if let Event::Key(k) = ev {
                if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
                    quitting = true;
                    break;
                }
                if small && k.code == KeyCode::Esc {
                    quitting = true
                }
            }
            if !small {
                events.push(ev)
            }
        }
        screen.frame.clear(INK);
        if let Some(game) = play.as_mut() {
            let result = game.frame(&mut screen, &mut settings, events);
            if game.leave || result.is_err() {
                let close = play.take().unwrap().link.close();
                if demo {
                    return close.and(result);
                }
                menu = Menu::new();
                if let Err(e) = close.and(result) {
                    menu.message = e.to_string()
                }
                settings.save()?;
            }
        } else if !small {
            if let Some(link) = menu.frame(&mut screen, &mut settings, events)? {
                play = Some(Play::new(link, false));
            }
            quitting |= menu.quit;
        }
        if small {
            screen.frame.clear(INK);
            screen.center(1, "Resize to at least 64 × 24 · Esc to exit", GOLD, INK)
        }
        term.draw(&screen.frame)?;
        let period = Duration::from_secs_f64(1. / settings.fps as f64);
        std::thread::sleep(period.saturating_sub(start.elapsed()));
    }
    if let Some(game) = play {
        game.link.close()?;
        if !demo {
            settings.save()?
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zoom_accepts_plus_and_equals_without_overriding_custom_keys() {
        let mut settings = Settings::defaults().unwrap();
        assert_eq!(settings.action(KeyCode::Char('+')), "zoom_in");
        assert_eq!(settings.action(KeyCode::Char('=')), "zoom_in");
        assert_eq!(settings.action(KeyCode::Char('-')), "zoom_out");
        settings.keys.insert("bag".into(), "=".into());
        assert_eq!(settings.action(KeyCode::Char('=')), "bag");
        settings.keys.insert("bag".into(), "e".into());
        settings.keys.insert("zoom_in".into(), "z".into());
        assert_eq!(settings.action(KeyCode::Char('=')), "");
        assert_eq!(settings.action(KeyCode::Char('z')), "zoom_in");
    }
}
