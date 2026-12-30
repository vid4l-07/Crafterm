//! Todos los modos hablan el mismo protocolo, incluso el cliente local.
use super::*;
use out_of_bounds::server::{Options, Server};
use std::net::{TcpStream, ToSocketAddrs, UdpSocket};
use std::thread::{self, JoinHandle};

struct Host {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<io::Result<()>>>,
}
impl Host {
    fn close(&mut self) -> io::Result<()> {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            h.join()
                .map_err(|_| io::Error::other("El servidor local falló"))??
        }
        Ok(())
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

pub(super) struct Link {
    wire: Wire,
    host: Option<Host>,
}
impl Link {
    pub fn demo(name: &str) -> io::Result<Self> {
        let opts = Options {
            name: "Demo".into(),
            addr: "127.0.0.1:0".into(),
            path: None,
            seed: crate::seed(),
            password: String::new(),
            pvp: false,
            lan: false,
        };
        Self::start(opts, name)
    }
    pub fn start(opts: Options, name: &str) -> io::Result<Self> {
        let password = opts.password.clone();
        let server = Server::bind(opts)?;
        let address = format!("127.0.0.1:{}", server.addr()?.port());
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let host = Host {
            stop,
            handle: Some(thread::spawn(move || server.run(flag))),
        };
        let mut link = Self::join(&address, name, &password)?;
        link.host = Some(host);
        Ok(link)
    }
    pub fn join(address: &str, name: &str, password: &str) -> io::Result<Self> {
        let stream = address
            .to_socket_addrs()?
            .find_map(|addr| TcpStream::connect_timeout(&addr, Duration::from_secs(3)).ok())
            .ok_or_else(|| io::Error::other("Servidor inaccesible"))?;
        let mut wire = Wire::new(stream)?;
        wire.send(&Request::Hello {
            version: VERSION,
            name: name.into(),
            password: password.into(),
        })?;
        Ok(Self { wire, host: None })
    }
    pub fn send(&mut self, a: Action) -> io::Result<()> {
        self.wire.send(&Request::Act(a))
    }
    pub fn recv(&mut self) -> io::Result<Option<Reply>> {
        self.wire.flush()?;
        self.wire.recv(MAX_UPDATE)
    }
    pub fn close(mut self) -> io::Result<()> {
        if let Some(host) = self.host.as_mut() {
            host.close()?
        }
        Ok(())
    }
}

pub(super) struct Browser {
    socket: UdpSocket,
    last: Instant,
    pub entries: BTreeMap<String, String>,
}
impl Browser {
    pub fn new() -> io::Result<Self> {
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.set_nonblocking(true)?;
        socket.set_broadcast(true)?;
        Ok(Self {
            socket,
            last: Instant::now() - Duration::from_secs(4),
            entries: BTreeMap::new(),
        })
    }
    pub fn poll(&mut self) -> io::Result<()> {
        if self.last.elapsed() >= Duration::from_secs(3) {
            self.last = Instant::now();
            for ip in ["255.255.255.255", "127.0.0.1"] {
                let _ = self.socket.send_to(LAN_QUERY, (ip, LAN_PORT));
            }
        }
        let mut buf = [0; 512];
        for _ in 0..16 {
            match self.socket.recv_from(&mut buf) {
                Ok((n, source)) => {
                    if let Ok((name, port, locked)) =
                        serde_json::from_slice::<(String, u16, bool)>(&buf[..n])
                        && safe_name(&name)
                        && self.entries.len() < 64
                    {
                        let address = format!("{}:{port}", source.ip());
                        let lock = if locked { " *" } else { "" };
                        self.entries
                            .insert(address.clone(), format!("{name}{lock} · {address}"));
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}
