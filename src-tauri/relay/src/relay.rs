//! The server side: the tunnel port the hosts' agents talk to, and a pool of
//! UDP ports, one per match a player hosts, that the other players join.

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::proto::{Msg, MAX_DATAGRAM};

/// A tunnel is live while its HELLOs keep coming (one every 2 s).
const TUNNEL_LIVE: Duration = Duration::from_secs(10);
/// A tunnel silent this long is forgotten.
const TUNNEL_FORGET: Duration = Duration::from_secs(60);
/// The tunnels the relay keeps track of at most.
const MAX_TUNNELS: usize = 4096;
/// A match port without traffic this long goes back to the pool.
const MATCH_IDLE: Duration = Duration::from_secs(180);
/// The players a match port tells apart; datagrams from more are dropped.
const MAX_PLAYERS: usize = 64;

/// The relay; clones share it. Its threads run for the life of the process.
#[derive(Clone)]
pub struct Relay {
    inner: Arc<Inner>,
}

struct Inner {
    tunnel: UdpSocket,
    tunnel_port: u16,
    /// The match ports and their sockets.
    ports: Vec<(u16, UdpSocket)>,
    state: Mutex<State>,
}

struct State {
    /// The agents' tunnels, by session.
    tunnels: HashMap<u64, Tunnel>,
    /// The match on each port of the pool (same order as `Inner::ports`).
    matches: Vec<Option<Match>>,
    /// When each port was last given back; None: never used.
    freed: Vec<Option<Instant>>,
}

struct Tunnel {
    addr: SocketAddr,
    seen: Instant,
    /// The agent's game listens for players (it hosts).
    listening: bool,
}

impl Tunnel {
    fn live(&self, now: Instant) -> bool {
        now.duration_since(self.seen) < TUNNEL_LIVE
    }

    fn live_from(&self, host: IpAddr, now: Instant) -> bool {
        self.live(now) && self.addr.ip().to_canonical() == host
    }
}

struct Match {
    /// The host's address, as the server saw it when the match opened.
    host: IpAddr,
    last: Instant,
    /// The players' addresses; a player's slot is its index.
    players: Vec<SocketAddr>,
    /// The tunnel that answered for this match: it keeps it while live, also
    /// from another address (the host changed network).
    tunnel: Option<u64>,
}

impl Relay {
    /// Binds the tunnel port `tunnel` and the match ports `ports`, and starts
    /// relaying.
    pub fn start(tunnel: SocketAddr, ports: &[SocketAddr]) -> io::Result<Relay> {
        let tunnel = UdpSocket::bind(tunnel)?;
        let tunnel_port = tunnel.local_addr()?.port();
        let ports = ports
            .iter()
            .map(|&addr| {
                let socket = UdpSocket::bind(addr)?;
                Ok((socket.local_addr()?.port(), socket))
            })
            .collect::<io::Result<Vec<_>>>()?;
        let count = ports.len();
        let inner = Arc::new(Inner {
            tunnel,
            tunnel_port,
            ports,
            state: Mutex::new(State {
                tunnels: HashMap::new(),
                matches: (0..count).map(|_| None).collect(),
                freed: vec![None; count],
            }),
        });
        let spawn = |name: String, run: Box<dyn FnOnce() + Send>| {
            std::thread::Builder::new().name(name).spawn(run)
        };
        let tunnel_side = inner.clone();
        spawn(
            format!("relay-tunnel-{tunnel_port}"),
            Box::new(move || run_tunnel(&tunnel_side)),
        )?;
        for index in 0..count {
            let port_side = inner.clone();
            let port = inner.ports[index].0;
            spawn(
                format!("relay-match-{port}"),
                Box::new(move || run_match_port(&port_side, index)),
            )?;
        }
        Ok(Relay { inner })
    }

    /// The port the agents' tunnels reach.
    pub fn tunnel_port(&self) -> u16 {
        self.inner.tunnel_port
    }

    /// The match ports of the pool.
    pub fn ports(&self) -> Vec<u16> {
        self.inner.ports.iter().map(|(port, _)| *port).collect()
    }

    /// A match port for a match the player at `host` hosts, or None when no
    /// live tunnel comes from `host` (no launcher there: the players connect
    /// to the host directly) or every port is taken.
    pub fn open(&self, host: IpAddr) -> Option<u16> {
        let host = host.to_canonical();
        let now = Instant::now();
        let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        state.expire(now);
        if !state.tunnels.values().any(|t| t.live_from(host, now)) {
            return None;
        }
        // The port given back longest ago, so that late datagrams of an old
        // match do not reach a new one.
        let index = (0..state.matches.len())
            .filter(|&i| state.matches[i].is_none())
            .min_by_key(|&i| state.freed[i])?;
        state.matches[index] = Some(Match {
            host,
            last: now,
            players: Vec::new(),
            tunnel: None,
        });
        Some(self.inner.ports[index].0)
    }

    /// Gives the match port `port` back to the pool.
    pub fn close(&self, port: u16) {
        let Some(index) = self.inner.ports.iter().position(|(p, _)| *p == port) else {
            return;
        };
        let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        state.matches[index] = None;
        state.freed[index] = Some(Instant::now());
    }
}

impl State {
    /// Gives back the ports of matches without traffic, and forgets silent
    /// tunnels.
    fn expire(&mut self, now: Instant) {
        for (slot, freed) in self.matches.iter_mut().zip(&mut self.freed) {
            if slot
                .as_ref()
                .is_some_and(|m| now.duration_since(m.last) > MATCH_IDLE)
            {
                *slot = None;
                *freed = Some(now);
            }
        }
        self.tunnels
            .retain(|_, t| now.duration_since(t.seen) < TUNNEL_FORGET);
    }

    /// A datagram from player `from` to the match on port `index`: the
    /// player's slot and the tunnel to pass it through.
    fn route_from_player(
        &mut self,
        index: usize,
        from: SocketAddr,
        now: Instant,
    ) -> Option<(u16, SocketAddr)> {
        let m = self.matches[index].as_mut()?;
        let slot = match m.players.iter().position(|&p| p == from) {
            Some(slot) => slot,
            None if m.players.len() < MAX_PLAYERS => {
                m.players.push(from);
                m.players.len() - 1
            }
            None => return None,
        };
        let host = m.host;
        // The tunnel that answered keeps the match while live; else the
        // host's live tunnel whose game listens, the latest heard first.
        let tunnel = m
            .tunnel
            .and_then(|session| self.tunnels.get(&session))
            .filter(|t| t.live(now))
            .or_else(|| {
                self.tunnels
                    .values()
                    .filter(|t| t.live_from(host, now))
                    .max_by_key(|t| (t.listening, t.seen))
            })?;
        m.last = now;
        Some((slot as u16, tunnel.addr))
    }

    /// An answer from the tunnel at `from` for the player in `slot` of the
    /// match on `port`: the port's index and the player's address.
    fn route_from_tunnel(
        &mut self,
        ports: &[(u16, UdpSocket)],
        port: u16,
        slot: u16,
        from: SocketAddr,
        now: Instant,
    ) -> Option<(usize, SocketAddr)> {
        let index = ports.iter().position(|(p, _)| *p == port)?;
        let m = self.matches[index].as_mut()?;
        // Only the match's tunnel, or a live one from its host, answers for it.
        let (&session, _) = self.tunnels.iter().find(|(&session, t)| {
            t.addr == from
                && (t.live_from(m.host, now) || (m.tunnel == Some(session) && t.live(now)))
        })?;
        let player = *m.players.get(usize::from(slot))?;
        m.tunnel = Some(session);
        m.last = now;
        Some((index, player))
    }
}

/// Receives on the tunnel port: HELLOs (answered with a WELCOME) and the
/// listen servers' answers to their players.
fn run_tunnel(inner: &Inner) {
    let mut buf = vec![0u8; MAX_DATAGRAM];
    let mut out = Vec::with_capacity(16);
    loop {
        let (len, from) = match inner.tunnel.recv_from(&mut buf) {
            Ok(received) => received,
            Err(_) => {
                // Windows reports an earlier datagram's ICMP error here.
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
        };
        let now = Instant::now();
        match Msg::decode(&buf[..len]) {
            Some(Msg::Hello {
                session,
                listen_port,
            }) => {
                {
                    let mut state = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    if state.tunnels.len() >= MAX_TUNNELS && !state.tunnels.contains_key(&session) {
                        state.expire(now);
                        if state.tunnels.len() >= MAX_TUNNELS {
                            continue;
                        }
                    }
                    state.tunnels.insert(
                        session,
                        Tunnel {
                            addr: from,
                            seen: now,
                            listening: listen_port != 0,
                        },
                    );
                }
                Msg::Welcome.encode(&mut out);
                let _ = inner.tunnel.send_to(&out, from);
            }
            Some(Msg::Data {
                port,
                slot,
                payload,
            }) => {
                let target = inner
                    .state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .route_from_tunnel(&inner.ports, port, slot, from, now);
                if let Some((index, player)) = target {
                    let _ = inner.ports[index].1.send_to(payload, player);
                }
            }
            _ => {}
        }
    }
}

/// Receives the players' datagrams on match port `index` and passes them
/// through the host's tunnel.
fn run_match_port(inner: &Inner, index: usize) {
    let (port, socket) = &inner.ports[index];
    let mut buf = vec![0u8; MAX_DATAGRAM];
    let mut out = Vec::with_capacity(2048);
    loop {
        let (len, from) = match socket.recv_from(&mut buf) {
            Ok(received) => received,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
        };
        let target = inner
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .route_from_player(index, from, Instant::now());
        if let Some((slot, tunnel)) = target {
            Msg::Data {
                port: *port,
                slot,
                payload: &buf[..len],
            }
            .encode(&mut out);
            let _ = inner.tunnel.send_to(&out, tunnel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Agent;
    use std::sync::mpsc::{sync_channel, SyncSender, TryRecvError};

    const LOCAL: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

    fn any() -> SocketAddr {
        SocketAddr::new(LOCAL, 0)
    }

    fn socket() -> UdpSocket {
        let socket = UdpSocket::bind(any()).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        socket
    }

    fn wait_until(what: &str, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "timed out waiting for {what}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn recv(socket: &UdpSocket) -> (Vec<u8>, SocketAddr) {
        let mut buf = vec![0u8; MAX_DATAGRAM];
        let (len, from) = socket.recv_from(&mut buf).unwrap();
        (buf[..len].to_vec(), from)
    }

    /// Says HELLO on `tunnel` as agent `session` and waits for the WELCOME.
    fn hello(relay: &Relay, tunnel: &UdpSocket, session: u64, listen_port: u16) {
        let mut hello = Vec::new();
        Msg::Hello {
            session,
            listen_port,
        }
        .encode(&mut hello);
        tunnel
            .send_to(&hello, (LOCAL, relay.tunnel_port()))
            .unwrap();
        assert_eq!(Msg::decode(&recv(tunnel).0), Some(Msg::Welcome));
    }

    /// A fake agent's tunnel.
    fn fake_tunnel(relay: &Relay, session: u64, listen_port: u16) -> UdpSocket {
        let tunnel = socket();
        hello(relay, &tunnel, session, listen_port);
        tunnel
    }

    #[test]
    fn players_reach_the_hosts_listen_server_through_its_tunnel() {
        let relay = Relay::start(any(), &[any(), any()]).unwrap();
        // The host's game, listening for players.
        let game = socket();
        let game_port = game.local_addr().unwrap().port();
        let agent = Agent::start(SocketAddr::new(LOCAL, relay.tunnel_port()), move || {
            Some(game_port)
        })
        .unwrap();
        wait_until("the WELCOME", || agent.connected());
        assert_eq!(agent.listen_port(), Some(game_port));
        let port = relay.open(LOCAL).expect("a live tunnel from the host");

        let player = socket();
        player.send_to(b"hello host", (LOCAL, port)).unwrap();
        let (got, peer) = recv(&game);
        assert_eq!(got, b"hello host");
        game.send_to(b"hello player", peer).unwrap();
        let (got, from) = recv(&player);
        assert_eq!(got, b"hello player");
        assert_eq!(
            from,
            SocketAddr::new(LOCAL, port),
            "the answer comes from the match port"
        );

        // A second player is another peer for the listen server.
        let other = socket();
        other.send_to(b"me too", (LOCAL, port)).unwrap();
        let (got, other_peer) = recv(&game);
        assert_eq!(got, b"me too");
        assert_ne!(other_peer, peer);
        game.send_to(b"welcome", other_peer).unwrap();
        assert_eq!(recv(&other).0, b"welcome");
        // And the first player's link still works.
        player.send_to(b"again", (LOCAL, port)).unwrap();
        assert_eq!(recv(&game), (b"again".to_vec(), peer));
    }

    /// The host's router: it passes the agent's datagrams on to the relay from
    /// its own address, and the answers back. On another network it has
    /// another address, and nothing comes through what was open before.
    struct Router {
        inside: SocketAddr,
        change: SyncSender<()>,
    }

    impl Router {
        fn start(relay: &Relay) -> Router {
            let inside = UdpSocket::bind(any()).unwrap();
            let outside = [[127, 0, 0, 1], [127, 0, 0, 2]].map(|ip| {
                let socket = UdpSocket::bind((IpAddr::from(ip), 0)).unwrap();
                socket.connect((LOCAL, relay.tunnel_port())).unwrap();
                socket.set_nonblocking(true).unwrap();
                socket
            });
            inside
                .set_read_timeout(Some(Duration::from_millis(5)))
                .unwrap();
            let (change, changed) = sync_channel(0);
            let router = Router {
                inside: inside.local_addr().unwrap(),
                change,
            };
            std::thread::spawn(move || {
                let mut agents: [Option<SocketAddr>; 2] = [None; 2];
                let mut network = 0;
                let mut buf = vec![0u8; MAX_DATAGRAM];
                loop {
                    match changed.try_recv() {
                        Ok(()) => network = 1,
                        Err(TryRecvError::Empty) => {}
                        Err(TryRecvError::Disconnected) => return,
                    }
                    if let Ok((len, from)) = inside.recv_from(&mut buf) {
                        if network == 0 || agents[0] != Some(from) {
                            agents[network] = Some(from);
                            let _ = outside[network].send(&buf[..len]);
                        }
                    }
                    while let Ok(len) = outside[network].recv(&mut buf) {
                        if let Some(agent) = agents[network] {
                            let _ = inside.send_to(&buf[..len], agent);
                        }
                    }
                }
            });
            router
        }

        /// Returns once the old network is gone.
        fn change_network(&self) {
            self.change.send(()).unwrap();
        }
    }

    #[test]
    fn a_host_that_changes_network_keeps_its_players() {
        let relay = Relay::start(any(), &[any()]).unwrap();
        let router = Router::start(&relay);
        let game = socket();
        let game_port = game.local_addr().unwrap().port();
        let agent = Agent::start(router.inside, move || Some(game_port)).unwrap();
        wait_until("the WELCOME", || agent.connected());
        let port = relay.open(LOCAL).expect("a live tunnel from the host");
        let player = socket();
        player.send_to(b"join", (LOCAL, port)).unwrap();
        let (_, peer) = recv(&game);
        game.send_to(b"welcome", peer).unwrap();
        assert_eq!(recv(&player).0, b"welcome");

        // The player goes on sending, as a game does.
        router.change_network();
        let start = Instant::now();
        game.set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let mut buf = [0u8; 16];
        let (len, from) = loop {
            // The game gives a silent player up after this long.
            assert!(
                start.elapsed() < Duration::from_secs(15),
                "the host is lost"
            );
            player.send_to(b"still here", (LOCAL, port)).unwrap();
            if let Ok(received) = game.recv_from(&mut buf) {
                break received;
            }
        };
        assert_eq!(&buf[..len], b"still here");
        assert_eq!(from, peer, "the same player for the listen server");
        game.send_to(b"me too", peer).unwrap();
        assert_eq!(recv(&player).0, b"me too");
    }

    #[test]
    fn a_match_follows_its_tunnel_to_another_address() {
        let relay = Relay::start(any(), &[any()]).unwrap();
        let from = |ip: [u8; 4], session| {
            let tunnel = UdpSocket::bind((IpAddr::from(ip), 0)).unwrap();
            tunnel
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            hello(&relay, &tunnel, session, 7777);
            tunnel
        };
        let answer = |tunnel: &UdpSocket, port, payload: &[u8]| {
            let mut data = Vec::new();
            Msg::Data {
                port,
                slot: 0,
                payload,
            }
            .encode(&mut data);
            tunnel.send_to(&data, (LOCAL, relay.tunnel_port())).unwrap();
        };
        let before = from([127, 0, 0, 1], 1);
        let port = relay.open(LOCAL).unwrap();
        let player = socket();
        player.send_to(b"join", (LOCAL, port)).unwrap();
        recv(&before);
        answer(&before, port, b"welcome");
        assert_eq!(recv(&player).0, b"welcome");

        // The same launcher from another address, and somebody else's.
        let after = from([127, 0, 0, 2], 1);
        let other = from([127, 0, 0, 3], 2);
        answer(&other, port, b"spoofed");
        player.send_to(b"still here", (LOCAL, port)).unwrap();
        let (got, _) = recv(&after);
        assert_eq!(
            Msg::decode(&got),
            Some(Msg::Data {
                port,
                slot: 0,
                payload: b"still here"
            })
        );
        answer(&after, port, b"me too");
        assert_eq!(recv(&player).0, b"me too");
    }

    #[test]
    fn a_host_without_a_tunnel_gets_no_port() {
        let relay = Relay::start(any(), &[any()]).unwrap();
        assert_eq!(relay.open(LOCAL), None, "no tunnel at all");
        let _tunnel = fake_tunnel(&relay, 1, 7777);
        assert_eq!(
            relay.open("203.0.113.9".parse().unwrap()),
            None,
            "a tunnel from another address"
        );
        assert!(relay.open(LOCAL).is_some());
        assert_eq!(relay.open(LOCAL), None, "every port taken");
    }

    #[test]
    fn ports_come_back_oldest_first() {
        let relay = Relay::start(any(), &[any(), any(), any()]).unwrap();
        let _tunnel = fake_tunnel(&relay, 1, 7777);
        let ports = relay.ports();
        let opened: Vec<u16> = (0..3).map(|_| relay.open(LOCAL).unwrap()).collect();
        assert_eq!(opened, ports, "unused ports first, in order");
        relay.close(ports[1]);
        std::thread::sleep(Duration::from_millis(5));
        relay.close(ports[0]);
        assert_eq!(relay.open(LOCAL), Some(ports[1]));
        assert_eq!(relay.open(LOCAL), Some(ports[0]));
    }

    #[test]
    fn the_hosting_tunnel_gets_the_match_and_keeps_it() {
        let relay = Relay::start(any(), &[any()]).unwrap();
        // Two launchers behind the host's address; only one game listens,
        // and the other launcher is the latest heard.
        let idle = fake_tunnel(&relay, 1, 0);
        let hosting = fake_tunnel(&relay, 2, 7777);
        hello(&relay, &idle, 1, 0);
        let port = relay.open(LOCAL).unwrap();
        let player = socket();
        player.send_to(b"join", (LOCAL, port)).unwrap();
        let (got, _) = recv(&hosting);
        assert_eq!(
            Msg::decode(&got),
            Some(Msg::Data {
                port,
                slot: 0,
                payload: b"join"
            })
        );

        // A socket that is no tunnel cannot answer for the match.
        let mut answer = Vec::new();
        Msg::Data {
            port,
            slot: 0,
            payload: b"spoofed",
        }
        .encode(&mut answer);
        socket()
            .send_to(&answer, (LOCAL, relay.tunnel_port()))
            .unwrap();
        Msg::Data {
            port,
            slot: 0,
            payload: b"accepted",
        }
        .encode(&mut answer);
        hosting
            .send_to(&answer, (LOCAL, relay.tunnel_port()))
            .unwrap();
        assert_eq!(recv(&player).0, b"accepted");

        // Once it answered, the match stays with it even when the other one
        // starts hosting too.
        hello(&relay, &idle, 1, 7777);
        player.send_to(b"still you", (LOCAL, port)).unwrap();
        let (got, _) = recv(&hosting);
        assert_eq!(
            Msg::decode(&got),
            Some(Msg::Data {
                port,
                slot: 0,
                payload: b"still you"
            })
        );
    }
}
