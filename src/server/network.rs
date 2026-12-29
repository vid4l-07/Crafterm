//! El mismo bucle atiende las conexiones y ejecuta la simulación. Ningún
//! cliente puede hacer esperar al resto por una lectura o escritura parcial.
use super::{Game, Player, Save, view::View};
use crate::{protocol::*, shared::*};
use std::{
    fs::{self, File},
    io::{self, ErrorKind},
    net::{SocketAddr, TcpListener, UdpSocket},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const MAX_CLIENTS: usize = 16;
const COMMANDS_PER_TICK: usize = 8;
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10);
const CHAT_INTERVAL: Duration = Duration::from_millis(500);
const MAP_INTERVAL: Duration = Duration::from_millis(100);

pub struct Options {
    pub addr: String,
    pub name: String,
    /// Sin ruta, el mundo existe únicamente en memoria.
    pub path: Option<PathBuf>,
    pub seed: u64,
    pub pvp: bool,
    pub password: String,
    pub lan: bool,
}

pub struct Server {
    options: Options,
    game: Game,
    listener: TcpListener,
    discovery: Option<UdpSocket>,
    peers: Vec<Peer>,
    // El archivo de partida se reemplaza en cada guardado. Bloquear un
    // archivo contiguo mantiene la exclusión incluso después del rename.
    _lock: Option<File>,
}

impl Server {
    pub fn bind(options: Options) -> io::Result<Self> {
        let (state, lock, create) = if let Some(path) = &options.path {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let file = File::options()
                .create(true)
                .write(true)
                .truncate(false)
                .open(path.with_extension("lock"))?;
            file.try_lock()
                .map_err(|e| io::Error::other(format!("No se puede bloquear el mundo: {e}")))?;
            if path.try_exists()? {
                (Save::load(path)?, Some(file), false)
            } else {
                (Save::new(options.seed), Some(file), true)
            }
        } else {
            (Save::new(options.seed), None, false)
        };
        let game = Game::new(state, options.pvp).map_err(io::Error::other)?;
        let listener = TcpListener::bind(&options.addr)?;
        listener.set_nonblocking(true)?;
        let discovery = if options.lan {
            let addr = SocketAddr::new(listener.local_addr()?.ip(), LAN_PORT);
            match UdpSocket::bind(addr) {
                Ok(socket) => {
                    socket.set_nonblocking(true)?;
                    Some(socket)
                }
                // Otro mundo en la misma máquina puede anunciarse ya.
                Err(e) if e.kind() == ErrorKind::AddrInUse => None,
                Err(e) => return Err(e),
            }
        } else {
            None
        };
        let server = Self {
            options,
            game,
            listener,
            discovery,
            peers: Vec::new(),
            _lock: lock,
        };
        if create {
            server.save()?;
        }
        Ok(server)
    }

    fn save(&self) -> io::Result<()> {
        if let Some(path) = &self.options.path {
            self.game.state.store(path)?;
        }
        Ok(())
    }

    pub fn addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    pub fn run(mut self, stop: Arc<AtomicBool>) -> io::Result<()> {
        let result = self.run_loop(&stop);
        self.save()?;
        result
    }

    fn run_loop(&mut self, stop: &AtomicBool) -> io::Result<()> {
        let period = Duration::from_secs_f64(1.0 / self.game.state.rules.hz as f64);
        let autosave = Duration::from_secs(self.game.state.rules.autosave_seconds);
        let mut next = Instant::now();
        let mut last_save = next;
        while !stop.load(Ordering::Relaxed) {
            self.discover()?;
            self.accept()?;
            self.step();
            if self.options.path.is_some() && last_save.elapsed() >= autosave {
                self.save()?;
                last_save = Instant::now();
            }
            // Evitar una ráfaga de actualizaciones tras un guardado lento.
            next = (next + period).max(Instant::now());
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
        Ok(())
    }

    fn discover(&self) -> io::Result<()> {
        let Some(socket) = &self.discovery else {
            return Ok(());
        };
        let mut buffer = [0; 32];
        for _ in 0..MAX_CLIENTS {
            match socket.recv_from(&mut buffer) {
                Ok((len, addr)) if &buffer[..len] == b"LUMBRE/1" => {
                    let reply = (
                        &self.options.name,
                        self.addr()?.port(),
                        !self.options.password.is_empty(),
                    );
                    let _ = socket.send_to(&serde_json::to_vec(&reply)?, addr);
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn accept(&mut self) -> io::Result<()> {
        let limit = if self.options.lan { MAX_CLIENTS } else { 1 };
        for _ in 0..MAX_CLIENTS {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    let Ok(mut wire) = Wire::new(stream) else {
                        continue;
                    };
                    if self.peers.len() < limit {
                        self.peers.push(Peer::new(wire));
                    } else {
                        let _ = wire.send(&Reply::Error("Servidor lleno".into()));
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::ConnectionAborted | ErrorKind::Interrupted
                    ) =>
                {
                    continue;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn step(&mut self) {
        let mut messages = Vec::new();
        self.peers.retain_mut(|peer| {
            let result = peer.receive(&mut self.game, &self.options, &mut messages);
            peer.keep_if_connected(&mut self.game, result)
        });
        if !self.peers.iter().any(|peer| peer.paused) {
            self.game.tick();
        }
        self.peers.retain_mut(|peer| {
            let result = peer.update(&mut self.game, &messages);
            peer.keep_if_connected(&mut self.game, result)
        });
    }
}

struct Peer {
    wire: Wire,
    name: Option<String>,
    login_deadline: Instant,
    next_chat: Instant,
    next_map: Instant,
    map_center: Option<Pos>,
    paused: bool,
    view: View,
}

impl Peer {
    fn new(wire: Wire) -> Self {
        let now = Instant::now();
        Self {
            wire,
            name: None,
            login_deadline: now + LOGIN_TIMEOUT,
            next_chat: now,
            next_map: now,
            map_center: None,
            paused: false,
            view: View::default(),
        }
    }

    fn keep_if_connected(&self, game: &mut Game, result: io::Result<()>) -> bool {
        if result.is_err()
            && let Some(name) = &self.name
        {
            game.leave(name);
        }
        result.is_ok()
    }

    fn reject(&mut self, reason: &str) -> io::Result<()> {
        self.wire.send(&Reply::Error(reason.into()))?;
        Err(io::Error::new(ErrorKind::InvalidData, reason.to_owned()))
    }

    fn receive(
        &mut self,
        game: &mut Game,
        options: &Options,
        messages: &mut Vec<Reply>,
    ) -> io::Result<()> {
        if self.name.is_none() && Instant::now() >= self.login_deadline {
            return self.reject("Tiempo de identificación agotado");
        }
        for _ in 0..COMMANDS_PER_TICK {
            let Some(request) = self.wire.recv::<Request>(MAX_COMMAND)? else {
                break;
            };
            match (self.name.as_deref(), request) {
                (
                    None,
                    Request::Hello {
                        version,
                        name,
                        password,
                    },
                ) => {
                    if version != VERSION {
                        return self.reject("Versión de protocolo incompatible");
                    }
                    if !options.password.is_empty() && password != options.password {
                        return self.reject("Contraseña incorrecta");
                    }
                    if let Err(reason) = game.join(&name) {
                        return self.reject(&reason);
                    }
                    self.name = Some(name);
                    self.wire.send(&Reply::Welcome(VERSION))?;
                }
                (Some(name), Request::Act(action)) => {
                    let now = Instant::now();
                    match action {
                        Action::Chat(text) => {
                            if !safe_text(&text, 240)
                                || text.trim().is_empty()
                                || now < self.next_chat
                            {
                                self.wire.send(&Reply::Notice(
                                    "Mensaje inválido o demasiado frecuente".into(),
                                ))?;
                            } else {
                                self.next_chat = now + CHAT_INTERVAL;
                                messages.push(Reply::Chat(format!("<{name}> {}", text.trim())));
                            }
                        }
                        Action::View(x, y) => {
                            let max = game.state.rules.vision;
                            self.view.resize(x.clamp(1, max), y.clamp(1, max));
                        }
                        Action::Map(center) => self.map_center = Some(center),
                        Action::Pause(value) => self.paused = !options.lan && value,
                        _ if self.paused => {}
                        _ => {
                            let craft = match action {
                                Action::Craft(i) => game.data.recipes.get(i).map(|r| {
                                    if r.station.as_deref() == Some("furnace") {
                                        "Horno encendido · recoge el resultado con F".to_string()
                                    } else {
                                        format!(
                                            "Creado · {} ×{}",
                                            game.data.items[&r.out.0].name, r.out.1
                                        )
                                    }
                                }),
                                _ => None,
                            };
                            match game.act(name, action) {
                                Err(reason) => self.wire.send(&Reply::Notice(reason))?,
                                Ok(()) => {
                                    if let Some(msg) = craft {
                                        self.wire.send(&Reply::Notice(msg))?
                                    }
                                }
                            }
                        }
                    }
                }
                _ => return self.reject("Identificación fuera de secuencia"),
            }
        }
        Ok(())
    }

    fn update(&mut self, game: &mut Game, messages: &[Reply]) -> io::Result<()> {
        let Some(name) = &self.name else {
            return Ok(());
        };
        for message in messages {
            self.wire.send(message)?;
        }
        if let Some(notice) = game.session(name).notice.take() {
            self.wire.send(&Reply::Notice(notice))?;
        }
        if let Some(update) = self.view.update(game, name) {
            self.wire.send(&Reply::State(Box::new(update)))?;
        }
        if Instant::now() >= self.next_map
            && let Some(center) = self.map_center.take()
        {
            self.next_map = Instant::now() + MAP_INTERVAL;
            self.wire.send(&map_area(game.player(name), center))?;
        }
        self.wire.flush()
    }
}

fn map_area(player: &Player, center: Pos) -> Reply {
    let min = center.offset(-MAP_RADIUS, -MAP_RADIUS);
    let max = center.offset(MAP_RADIUS, MAP_RADIUS);
    let mut cells = Vec::new();
    // Location se ordena por zona, x, y. Buscar solo el segmento de cada
    // columna visible evita recorrer todo el historial del jugador.
    for x in min.x..=max.x {
        let column = |y| player.loc.at(Pos::new(x, y));
        for (loc, ground) in player.explored.range(column(min.y)..=column(max.y)) {
            cells.push((loc.pos, ground.clone()));
        }
    }
    Reply::Map(player.loc.zone, cells)
}
