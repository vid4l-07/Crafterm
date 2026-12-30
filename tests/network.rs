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
        name: "Test".into(),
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
            ("Alice", Pos::default()),
            ("Bob", Pos::new(0, 1)),
            ("Carol", Pos::new(11, 0)),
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
            Some(Reply::Error(reason)) => panic!("Protocol error: {reason}"),
            Some(_) => (),
            None => thread::sleep(Duration::from_millis(5)),
        }
    }
    panic!("Timed out");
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
    assert_eq!(notice, ("Test".into(), server.addr.port(), true));

    let mut alice = login(server.addr, "Alice");
    let mut bob = login(server.addr, "Bob");
    let mut carol = login(server.addr, "Carol");
    let mut duplicate = connect(server.addr);
    duplicate.send(&hello("Bob")).unwrap();
    wait_for(&mut duplicate, |r| matches!(r, Reply::Error(_)));

    carol.send(&Request::Act(Action::Use(ENTRANCE))).unwrap();
    let first = wait_for(
        &mut carol,
        |r| matches!(r, Reply::State(s) if s.status.as_ref().is_some_and(|p| p.loc.zone==Zone::Cave(ENTRANCE))),
    );
    // The server withholds the coal until the player's personal light reaches it.
    let Reply::State(view) = first else {
        unreachable!()
    };
    let coal = view.status.unwrap().loc.pos.offset(3, 0);
    assert!(
        view.cells
            .iter()
            .any(|c| c.pos == coal && c.drop.is_none() && !c.known)
    );
    carol.send(&Request::Act(Action::Move(1, 0))).unwrap();
    wait_for(&mut carol, |r| {
        matches!(r, Reply::State(s)
        if s.cells.iter().any(|c| c.pos==coal && c.drop.as_deref()==Some("coal")))
    });
    bob.send(&Request::Act(Action::Chat("Hello".into())))
        .unwrap();
    for client in [&mut alice, &mut bob, &mut carol] {
        wait_for(
            client,
            |r| matches!(r,Reply::Chat(text) if text=="<Bob> Hello"),
        );
    }

    // Both request the same tile. Only one stack can be consumed.
    let target = Pos::new(1, 0);
    alice.send(&Request::Act(Action::Pause(true))).unwrap();
    for client in [&mut alice, &mut bob] {
        client.send(&Request::Act(Action::Place(target))).unwrap();
    }
    for client in [&mut alice, &mut bob] {
        wait_for(
            client,
            |r| matches!(r,Reply::State(s) if s.cells.iter().any(|c|c.pos==target && c.tile.object.as_deref()==Some("wall"))),
        );
    }
    alice.send(&Request::Act(Action::Map(Pos::default())))
        .unwrap();
    wait_for(
        &mut alice,
        |r| matches!(r,Reply::Map(Zone::Surface, cells) if cells.iter().any(|(pos,_)| *pos==Pos::default())),
    );
    alice.send(&Request::Act(Action::Map(Pos::new(i32::MIN, i32::MAX))))
        .unwrap();
    wait_for(
        &mut alice,
        |r| matches!(r,Reply::Map(Zone::Surface, cells) if cells.is_empty()),
    );
    alice.send(&Request::Act(Action::Move(-1, 0))).unwrap();
    wait_for(
        &mut alice,
        |r| matches!(r,Reply::State(s) if s.status.as_ref().is_some_and(|p|p.loc.pos==Pos::new(-1,0))),
    );
    drop(alice);
    bob.send(&Request::Act(Action::Select(2))).unwrap();
    wait_for(
        &mut bob,
        |r| matches!(r,Reply::State(s) if s.status.as_ref().is_some_and(|p|p.slot==2)),
    );
    let _alice = login(server.addr, "Alice");
    let state = server.finish();
    assert_eq!(state.players["Alice"].loc.pos, Pos::new(-1, 0));
    assert_eq!(state.players["Carol"].loc.zone, Zone::Cave(ENTRANCE));
    assert_eq!(
        state.players["Bob"].bag.count("wall") + state.players["Alice"].bag.count("wall"),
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
            name: "Alice".into(),
            password: "local".into(),
        },
        Request::Hello {
            version: VERSION,
            name: "Alice".into(),
            password: "incorrecta".into(),
        },
        hello("Alice\x1b"),
    ] {
        let mut client = connect(server.addr);
        client.send(&request).unwrap();
        wait_for(&mut client, |r| matches!(r, Reply::Error(_)));
    }

    let mut alice = login(server.addr, "Alice");
    for action in [
        Action::Chat("\x1b[2J".into()),
        Action::Move(i32::MIN, 0),
        Action::Select(99),
    ] {
        alice.send(&Request::Act(action)).unwrap();
        wait_for(&mut alice, |r| matches!(r, Reply::Notice(_)));
    }
    alice.send(&Request::Act(Action::Pause(true))).unwrap();
    alice.send(&Request::Act(Action::Move(-1, 0))).unwrap();
    alice.send(&Request::Act(Action::Map(Pos::default())))
        .unwrap();
    wait_for(&mut alice, |r| matches!(r, Reply::Map(..)));
    alice.send(&Request::Act(Action::Pause(false))).unwrap();
    alice.send(&Request::Act(Action::Chat("Back again".into())))
        .unwrap();
    wait_for(&mut alice, |r| matches!(r, Reply::Chat(_)));
    let state = server.finish();
    assert_eq!(state.players["Alice"].slot, 0);
    assert_eq!(state.players["Alice"].loc.pos, Pos::default());
}
