mod client;

use out_of_bounds::{
    protocol::DEFAULT_PORT,
    server::{Options, Server},
    shared::safe_name,
};
use std::{
    io,
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};

fn seed() -> u64 {
    use std::hash::{BuildHasher, RandomState};
    RandomState::new().hash_one(std::time::SystemTime::now())
}

fn path(world: &str) -> PathBuf {
    PathBuf::from("saves").join(format!("{world}.json"))
}

fn main() -> io::Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGHUP,
    ] {
        signal_hook::flag::register(signal, stop.clone())?;
    }
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        None => client::run(stop, false),
        Some("--demo") if args.next().is_none() => client::run(stop, true),
        Some("--server") => {
            let name = args
                .next()
                .filter(|s| safe_name(s))
                .ok_or_else(|| io::Error::other("Provide a valid world name"))?;
            let mut opts = Options {
                name: name.clone(),
                path: Some(path(&name)),
                addr: format!("0.0.0.0:{DEFAULT_PORT}"),
                password: std::env::var("OUT_OF_BOUNDS_PASSWORD").unwrap_or_default(),
                pvp: false,
                lan: true,
                seed: seed(),
            };
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--pvp" => opts.pvp = true,
                    "--bind" => {
                        opts.addr = args
                            .next()
                            .ok_or_else(|| io::Error::other("Missing address:port"))?
                    }
                    "--seed" => {
                        opts.seed = args
                            .next()
                            .and_then(|s| s.parse().ok())
                            .ok_or_else(|| io::Error::other("Invalid seed"))?
                    }
                    _ => return Err(io::Error::other("Unknown option. Use --help")),
                }
            }
            let server = Server::bind(opts)?;
            println!(
                "Out of Bounds · {name} · {} · Ctrl+C to save and exit",
                server.addr()?
            );
            server.run(stop)
        }
        Some("--help" | "-h") => {
            println!(
                "out-of-bounds [--demo | --server WORLD [--bind IP:PORT] [--seed N] [--pvp]]\n\
                 --demo starts a single-player game without saving. Press Esc, then Q to exit.\n\
                 The optional server password is read from OUT_OF_BOUNDS_PASSWORD."
            );
            Ok(())
        }
        _ => Err(io::Error::other("Unknown option. Use --help")),
    }
}
