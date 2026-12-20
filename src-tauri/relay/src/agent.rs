//! The host side: the launcher's tunnel to the [`crate::Relay`].
//!
//! The agent says HELLO every 2 s (which keeps the host's router mapping
//! open and tells the relay whether the game listens), and gives each player
//! the relay passes through a socket of its own on this machine, so that the
//! listen server sees one peer per player.

use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::proto::{Msg, MAX_DATAGRAM};

/// The game's listen port when the agent was not told another one
/// (Unreal's default).
pub const DEFAULT_LISTEN_PORT: u16 = 7777;
/// How often the agent says HELLO.
const HELLO_EVERY: Duration = Duration::from_secs(2);
/// The agent counts as connected while WELCOMEs come this recently.
const CONNECTED: Duration = Duration::from_secs(10);
/// A player's link without traffic this long is closed.
const LINK_IDLE: Duration = Duration::from_secs(60);
/// How long a blocked receive waits before the thread checks for a stop.
const POLL: Duration = Duration::from_millis(250);

/// A running tunnel; dropping it stops it within a second.
pub struct Agent {
    inner: Arc<Inner>,
}

struct Inner {
    /// Connected to the relay's tunnel port.
    socket: UdpSocket,
    session: u64,
    stop: AtomicBool,
    welcomed: Mutex<Option<Instant>>,
    /// The game's listen port at the last HELLO; 0: it does not listen.
    listen_port: AtomicU16,
    /// The players' links, by (match port, slot).
    links: Mutex<HashMap<(u16, u16), Arc<Link>>>,
}

/// A player's socket, connected to the game's listen server.
struct Link {
    socket: UdpSocket,
    last: Mutex<Instant>,
}

impl Agent {
    /// Starts a tunnel to the relay at `relay`. `listen_port` tells, at each
    /// HELLO, the UDP port the game listens on for players (None: it hosts
    /// nothing now).
    pub fn start(
        relay: SocketAddr,
        listen_port: impl Fn() -> Option<u16> + Send + 'static,
    ) -> io::Result<Agent> {
        let local: SocketAddr = if relay.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        }
        .parse()
        .expect("an address");
        let socket = UdpSocket::bind(local)?;
        socket.connect(relay)?;
        socket.set_read_timeout(Some(POLL))?;
        let inner = Arc::new(Inner {
            socket,
            session: random_session(),
            stop: AtomicBool::new(false),
            welcomed: Mutex::new(None),
            listen_port: AtomicU16::new(0),
            links: Mutex::new(HashMap::new()),
        });
        let hello_side = inner.clone();
        std::thread::Builder::new()
            .name("relay-agent-hello".into())
            .spawn(move || {
                let mut out = Vec::with_capacity(16);
                while !hello_side.stop.load(Ordering::Relaxed) {
                    let port = listen_port().unwrap_or(0);
                    hello_side.listen_port.store(port, Ordering::Relaxed);
                    Msg::Hello {
                        session: hello_side.session,
                        listen_port: port,
                    }
                    .encode(&mut out);
                    let _ = hello_side.socket.send(&out);
                    let said = Instant::now();
                    while said.elapsed() < HELLO_EVERY && !hello_side.stop.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            })?;
        let tunnel_side = inner.clone();
        std::thread::Builder::new()
            .name("relay-agent-tunnel".into())
            .spawn(move || run_tunnel(&tunnel_side))?;
        Ok(Agent { inner })
    }

    /// The relay answered lately.
    pub fn connected(&self) -> bool {
        lock(&self.inner.welcomed).is_some_and(|at| at.elapsed() < CONNECTED)
    }

    /// The game's listen port at the last HELLO (None: it hosts nothing).
    pub fn listen_port(&self) -> Option<u16> {
        Some(self.inner.listen_port.load(Ordering::Relaxed)).filter(|&port| port != 0)
    }

    /// The players connected through the tunnel now.
    pub fn players(&self) -> usize {
        lock(&self.inner.links).len()
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::Relaxed);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A number no other agent draws (std's hasher keys are random per process).
fn random_session() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    hasher.write_u128(now.as_nanos());
    hasher.write_u32(std::process::id());
    hasher.finish()
}

/// Receives from the relay: WELCOMEs, and the players' datagrams, each sent
/// on to the listen server through the player's link.
fn run_tunnel(inner: &Arc<Inner>) {
    let mut buf = vec![0u8; MAX_DATAGRAM];
    while !inner.stop.load(Ordering::Relaxed) {
        let len = match inner.socket.recv(&mut buf) {
            Ok(len) => len,
            Err(e) => {
                // Timeouts end the wait; anything else (the relay unreachable
                // for a moment) must not spin.
                if !matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                continue;
            }
        };
        match Msg::decode(&buf[..len]) {
            Some(Msg::Welcome) => *lock(&inner.welcomed) = Some(Instant::now()),
            Some(Msg::Data {
                port,
                slot,
                payload,
            }) => {
                if let Some(link) = link(inner, port, slot) {
                    *lock(&link.last) = Instant::now();
                    let _ = link.socket.send(payload);
                }
            }
            _ => {}
        }
    }
}

/// The link of the player in `slot` of the match on `port`, opened on its
/// first datagram.
fn link(inner: &Arc<Inner>, port: u16, slot: u16) -> Option<Arc<Link>> {
    let mut links = lock(&inner.links);
    if let Some(link) = links.get(&(port, slot)) {
        return Some(link.clone());
    }
    let target = match inner.listen_port.load(Ordering::Relaxed) {
        0 => DEFAULT_LISTEN_PORT,
        port => port,
    };
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    socket.connect((Ipv4Addr::LOCALHOST, target)).ok()?;
    socket.set_read_timeout(Some(POLL)).ok()?;
    let link = Arc::new(Link {
        socket,
        last: Mutex::new(Instant::now()),
    });
    links.insert((port, slot), link.clone());
    let (inner, reader) = (inner.clone(), link.clone());
    let spawned = std::thread::Builder::new()
        .name(format!("relay-agent-link-{port}-{slot}"))
        .spawn(move || run_link(&inner, port, slot, &reader));
    if spawned.is_err() {
        links.remove(&(port, slot));
        return None;
    }
    Some(link)
}

/// Passes the listen server's answers to the player in `slot` back through
/// the tunnel, until the link goes idle or the agent stops.
fn run_link(inner: &Inner, port: u16, slot: u16, link: &Arc<Link>) {
    let mut buf = vec![0u8; MAX_DATAGRAM];
    let mut out = Vec::with_capacity(2048);
    while !inner.stop.load(Ordering::Relaxed) && lock(&link.last).elapsed() < LINK_IDLE {
        match link.socket.recv(&mut buf) {
            Ok(len) => {
                *lock(&link.last) = Instant::now();
                Msg::Data {
                    port,
                    slot,
                    payload: &buf[..len],
                }
                .encode(&mut out);
                let _ = inner.socket.send(&out);
            }
            // Nothing listens on the port (yet): Windows reports it here.
            Err(e)
                if !matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {}
        }
    }
    let mut links = lock(&inner.links);
    if links
        .get(&(port, slot))
        .is_some_and(|current| Arc::ptr_eq(current, link))
    {
        links.remove(&(port, slot));
    }
}
