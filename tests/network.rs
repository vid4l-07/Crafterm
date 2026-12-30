use out_of_bounds::{
    content::Stack,
    protocol::*,
    server::{Options, Player, Save, Server},
    shared::{Location, Pos, Zone},
};
use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpStream, UdpSocket},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

struct Running {
    dir: TestDir,
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<std::io::Result<()>>>,
}

struct TestDir(PathBuf);

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const ENTRANCE: Pos = Pos::new(12, 0);

fn options(dir: &std::path::Path, lan: bool) -> Options {
    Options {
        addr: "127.0.0.1:0".into(),
        name: "Prueba".into(),
        path: Some(dir.join("world.json")),
        seed: 77,
        pvp: false,
        password: "local".into(),
        lan,
    }
}

impl Running {
    fn start(lan: bool) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("out-of-bounds-{}-{nanos}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let dir = TestDir(dir);
        let settings = options(&dir.0, lan);
        let mut state = Save::new(settings.seed);
        state.rules.mob_limit = 0;
        state.rules.personal.radius = 3.0;
        let center = state.generation.cave_size / 2;
        state.drops.insert(
            Location {
                zone: Zone::Cave(ENTRANCE),
                pos: Pos::new(center + 3, center),
            },
            vec![Stack {
                id: "coal".into(),
                count: 1,
                wear: 0,
            }],
        );
        for (name, pos) in [
            ("Ana", Pos::default()),
            ("Luis", Pos::new(0, 1)),
            ("Paz", Pos::new(11, 0)),
        ] {
            let mut player = Player::default();
            player.loc.pos = pos;
            player.bag.slots[0] = Some(Stack {
                id: "wall".into(),
                count: 1,
                wear: 0,
            });
            state.players.insert(name.to_owned(), player);
        }
        state.store(settings.path.as_ref().unwrap()).unwrap();
        let server = Server::bind(settings).unwrap();
        assert!(Server::bind(options(&dir.0, lan)).is_err());
        let addr = server.addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let worker = Some(thread::spawn(move || server.run(flag)));
        Self {
            dir,
            addr,
            stop,
            worker,
        }
    }

    fn finish(&mut self) -> Save {
        self.stop.store(true, Ordering::Relaxed);
        self.worker.take().unwrap().join().unwrap().unwrap();
        Save::load(&self.dir.0.join("world.json")).unwrap()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn connect(addr: SocketAddr) -> Wire {
    Wire::new(TcpStream::connect(addr).unwrap()).unwrap()
}

fn wait_for(wire: &mut Wire, matches: impl Fn(&Reply) -> bool) -> Reply {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match wire.recv::<Reply>(MAX_UPDATE).unwrap() {
            Some(reply) if matches(&reply) => return reply,
            Some(Reply::Error(reason)) => panic!("Error de protocolo: {reason}"),
            Some(_) => (),
            None => thread::sleep(Duration::from_millis(5)),
        }
    }
    panic!("Tiempo de espera agotado");
}

fn hello(name: &str) -> Request {
    Request::Hello {
        version: VERSION,
        name: name.into(),
        password: "local".into(),
    }
}

fn login(addr: SocketAddr, name: &str) -> Wire {
    let mut wire = connect(addr);
    wire.send(&hello(name)).unwrap();
    wire.send(&Request::Act(Action::View(7, 6))).unwrap();
    wait_for(&mut wire, |r| matches!(r, Reply::Welcome(VERSION)));
    wait_for(&mut wire, |r| {
        matches!(r,Reply::State(update)
        if update.bag.is_some() && update.status.is_some() && !update.cells.is_empty())
    });
    wire
}

#[test]
fn multiplayer_discovery_chat_shared_build_cave_and_reconnect() {
    let mut server = Running::start(true);
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    udp.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    udp.send_to(b"OUT_OF_BOUNDS/1", ("127.0.0.1", LAN_PORT)).unwrap();
    let mut buf = [0; 512];
    let len = udp.recv(&mut buf).unwrap();
    let notice: (String, u16, bool) = serde_json::from_slice(&buf[..len]).unwrap();
    assert_eq!(notice, ("Prueba".into(), server.addr.port(), true));

    let mut ana = login(server.addr, "Ana");
    let mut luis = login(server.addr, "Luis");
    let mut paz = login(server.addr, "Paz");
    let mut duplicate = connect(server.addr);
    duplicate.send(&hello("Luis")).unwrap();
    wait_for(&mut duplicate, |r| matches!(r, Reply::Error(_)));

    paz.send(&Request::Act(Action::Use(ENTRANCE))).unwrap();
    let first = wait_for(
        &mut paz,
        |r| matches!(r, Reply::State(s) if s.status.as_ref().is_some_and(|p| p.loc.zone==Zone::Cave(ENTRANCE))),
    );
    // El servidor no entrega el carbón hasta que la luz personal lo alcanza.
    let Reply::State(view) = first else {
        unreachable!()
    };
    let coal = view.status.unwrap().loc.pos.offset(3, 0);
    assert!(
        view.cells
            .iter()
            .any(|c| c.pos == coal && c.drop.is_none() && !c.known)
    );
    paz.send(&Request::Act(Action::Move(1, 0))).unwrap();
    wait_for(&mut paz, |r| {
        matches!(r, Reply::State(s)
        if s.cells.iter().any(|c| c.pos==coal && c.drop.as_deref()==Some("coal")))
    });
    luis.send(&Request::Act(Action::Chat("Hola".into())))
        .unwrap();
    for client in [&mut ana, &mut luis, &mut paz] {
        wait_for(
            client,
            |r| matches!(r,Reply::Chat(text) if text=="<Luis> Hola"),
        );
    }

    // Ambos solicitan la misma casilla. Solo una pila puede consumirse.
    let target = Pos::new(1, 0);
    ana.send(&Request::Act(Action::Pause(true))).unwrap();
    for client in [&mut ana, &mut luis] {
        client.send(&Request::Act(Action::Place(target))).unwrap();
    }
    for client in [&mut ana, &mut luis] {
        wait_for(
            client,
            |r| matches!(r,Reply::State(s) if s.cells.iter().any(|c|c.pos==target && c.tile.object.as_deref()==Some("wall"))),
        );
    }
    ana.send(&Request::Act(Action::Map(Pos::default())))
        .unwrap();
    wait_for(
        &mut ana,
        |r| matches!(r,Reply::Map(Zone::Surface, cells) if cells.iter().any(|(pos,_)| *pos==Pos::default())),
    );
    ana.send(&Request::Act(Action::Map(Pos::new(i32::MIN, i32::MAX))))
        .unwrap();
    wait_for(
        &mut ana,
        |r| matches!(r,Reply::Map(Zone::Surface, cells) if cells.is_empty()),
    );
    ana.send(&Request::Act(Action::Move(-1, 0))).unwrap();
    wait_for(
        &mut ana,
        |r| matches!(r,Reply::State(s) if s.status.as_ref().is_some_and(|p|p.loc.pos==Pos::new(-1,0))),
    );
    drop(ana);
    luis.send(&Request::Act(Action::Select(2))).unwrap();
    wait_for(
        &mut luis,
        |r| matches!(r,Reply::State(s) if s.status.as_ref().is_some_and(|p|p.slot==2)),
    );
    let _ana = login(server.addr, "Ana");
    let state = server.finish();
    assert_eq!(state.players["Ana"].loc.pos, Pos::new(-1, 0));
    assert_eq!(state.players["Paz"].loc.zone, Zone::Cave(ENTRANCE));
    assert_eq!(
        state.players["Luis"].bag.count("wall") + state.players["Ana"].bag.count("wall"),
        1
    );
    assert!(state.tick > 0);
}

#[test]
fn malformed_frames_rejected_without_stopping_simulation() {
    let mut server = Running::start(false);
    for invalid in [0_u32, MAX_COMMAND as u32 + 1] {
        let mut client = TcpStream::connect(server.addr).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        client.write_all(&invalid.to_be_bytes()).unwrap();
        assert_eq!(client.read(&mut [0]).unwrap(), 0);
    }
    for request in [
        Request::Act(Action::Pickup),
        Request::Hello {
            version: VERSION + 1,
            name: "Ana".into(),
            password: "local".into(),
        },
        Request::Hello {
            version: VERSION,
            name: "Ana".into(),
            password: "incorrecta".into(),
        },
        hello("Ana\x1b"),
    ] {
        let mut client = connect(server.addr);
        client.send(&request).unwrap();
        wait_for(&mut client, |r| matches!(r, Reply::Error(_)));
    }

    let mut ana = login(server.addr, "Ana");
    for action in [
        Action::Chat("\x1b[2J".into()),
        Action::Move(i32::MIN, 0),
        Action::Select(99),
    ] {
        ana.send(&Request::Act(action)).unwrap();
        wait_for(&mut ana, |r| matches!(r, Reply::Notice(_)));
    }
    ana.send(&Request::Act(Action::Pause(true))).unwrap();
    ana.send(&Request::Act(Action::Move(-1, 0))).unwrap();
    ana.send(&Request::Act(Action::Map(Pos::default())))
        .unwrap();
    wait_for(&mut ana, |r| matches!(r, Reply::Map(..)));
    ana.send(&Request::Act(Action::Pause(false))).unwrap();
    ana.send(&Request::Act(Action::Chat("De vuelta".into())))
        .unwrap();
    wait_for(&mut ana, |r| matches!(r, Reply::Chat(_)));
    let state = server.finish();
    assert_eq!(state.players["Ana"].slot, 0);
    assert_eq!(state.players["Ana"].loc.pos, Pos::default());
}
