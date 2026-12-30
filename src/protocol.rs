//! Mensajes compartidos y transporte TCP con longitud explícita.
use crate::{content::Inventory, shared::*};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    io::{self, ErrorKind, Read, Write},
    net::TcpStream,
};

pub const VERSION: u16 = 1;
pub const LAN_PORT: u16 = 42618;
pub const LAN_QUERY: &[u8] = b"OUT_OF_BOUNDS/1";
pub const DEFAULT_PORT: u16 = 42617;
pub const MAX_COMMAND: usize = 2048;
pub const MAX_UPDATE: usize = 2 * 1024 * 1024;
pub const MAP_RADIUS: i32 = 60;

#[derive(Debug, Serialize, Deserialize)]
pub enum Request {
    Hello {
        version: u16,
        name: String,
        password: String,
    },
    Act(Action),
}
#[derive(Debug, Serialize, Deserialize)]
pub enum Action {
    Move(i32, i32),
    Select(usize),
    Hit(Pos),
    Use(Pos),
    Place(Pos),
    Eat,
    Pickup,
    Drop(usize, u16),
    Transfer { from: usize, to: usize, count: u16 },
    Craft(usize),
    Close,
    Respawn,
    Chat(String),
    Map(Pos),
    View(i32, i32),
    Pause(bool),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Cell {
    pub pos: Pos,
    pub tile: Tile,
    pub light: Rgb,
    pub known: bool,
    pub drop: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Actor {
    pub pos: Pos,
    pub sprite: String,
    pub name: String,
    pub hp: u16,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Status {
    pub loc: Location,
    pub spawn: Location,
    pub hp: u16,
    pub food: u16,
    pub armor: u16,
    pub slot: usize,
    pub day: u64,
    pub minute: u16,
    pub stations: Vec<String>,
    pub progress: u8,
    pub death: Option<Location>,
}
#[derive(Debug, Serialize, Deserialize, Default)]
pub struct Update {
    pub status: Option<Status>,
    pub bag: Option<Inventory>,
    pub chest: Option<Inventory>,
    pub close_chest: bool,
    pub cells: Vec<Cell>,
    pub actors: Option<Vec<Actor>>,
    pub bounds: Option<(Pos, Pos)>,
}
#[derive(Debug, Serialize, Deserialize)]
pub enum Reply {
    Welcome(u16),
    Error(String),
    Notice(String),
    Chat(String),
    State(Box<Update>),
    Map(Zone, Vec<(Pos, String)>),
}

/// Cada conexión mantiene sus propias lecturas y escrituras parciales.
/// Un receptor lento se desconecta antes de acumular una cola ilimitada.
pub struct Wire {
    stream: TcpStream,
    input: Vec<u8>,
    output: Vec<u8>,
    written: usize,
}
fn invalid(reason: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, reason)
}
impl Wire {
    pub fn new(stream: TcpStream) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        stream.set_nodelay(true)?;
        Ok(Self {
            stream,
            input: Vec::new(),
            output: Vec::new(),
            written: 0,
        })
    }
    pub fn send(&mut self, msg: &impl Serialize) -> io::Result<()> {
        let bytes = serde_json::to_vec(msg)?;
        if bytes.len() > MAX_UPDATE || self.output.len() + bytes.len() > MAX_UPDATE * 3 {
            return Err(invalid("Cola de envío llena"));
        }
        self.output
            .extend_from_slice(&(bytes.len() as u32).to_be_bytes());
        self.output.extend(bytes);
        self.flush()
    }
    pub fn flush(&mut self) -> io::Result<()> {
        while self.written < self.output.len() {
            match self.stream.write(&self.output[self.written..]) {
                Ok(0) => return Err(invalid("Canal cerrado")),
                Ok(n) => self.written += n,
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(()),
                Err(e) => return Err(e),
            }
        }
        self.output.clear();
        self.written = 0;
        Ok(())
    }
    pub fn recv<T: DeserializeOwned>(&mut self, max: usize) -> io::Result<Option<T>> {
        loop {
            if self.input.len() >= 4 {
                let len = u32::from_be_bytes(self.input[..4].try_into().unwrap()) as usize;
                if len == 0 || len > max {
                    return Err(invalid("Longitud incorrecta"));
                }
                if self.input.len() >= len + 4 {
                    let msg = serde_json::from_slice(&self.input[4..4 + len])?;
                    self.input.drain(..4 + len);
                    return Ok(Some(msg));
                }
            }
            let mut buf = [0; 8192];
            match self.stream.read(&mut buf) {
                Ok(0) => return Err(io::Error::new(ErrorKind::UnexpectedEof, "Conexión cerrada")),
                Ok(n) => self.input.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(None),
                Err(e) => return Err(e),
            }
        }
    }
}
