//! The session server: it takes players in, tells everyone who is there, and
//! passes each player's state on to the others. It knows nothing of the
//! game; it runs inside the host's game or on its own
//! (`xmem-online-server`).

use std::io;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use std::sync::{Arc, Mutex};

use crate::proto::{self, Member, Message, PlayerState, Refusal, Via, WorldState};
use crate::seal::{self, Header, Key, Window};
use crate::story::Story;

/// The story a host shares with those who join, kept current by the host's
/// game (a save made later takes its place); `None` while none is shared.
pub type Shared = Arc<Mutex<Option<Arc<Story>>>>;

/// A player not heard from for this long is gone.
const SILENCE: Duration = Duration::from_secs(8);
/// How often everyone is told who is there, whether or not it changed.
const ROSTER_EVERY: Duration = Duration::from_secs(1);

struct Client {
    id: u8,
    addr: SocketAddr,
    name: String,
    /// The run the player joined with: packets of another are not theirs.
    run: u32,
    window: Window,
    heard: Instant,
    /// A test player, not a game.
    test: bool,
}

/// A session server on one UDP port.
pub struct Server {
    socket: UdpSocket,
    key: Key,
    run: u32,
    number: u32,
    /// What cookies are made from; new at every start.
    secret: [u8; 32],
    clients: Vec<Client>,
    max_players: usize,
    /// Whether test players are let in.
    test_players: bool,
    roster_sent: Instant,
    /// The story those who join may fetch.
    story: Shared,
    /// A world this server gives out by itself (a server that is not in a
    /// game, for trying): told to everyone with the roster.
    own_world: Option<WorldState>,
    /// Said once per change: who joined, who left.
    log: Box<dyn FnMut(&str) + Send>,
}

impl Server {
    /// A server listening on `addr` for the session with `password`.
    pub fn bind(addr: impl ToSocketAddrs, password: &str, max_players: usize) -> io::Result<Server> {
        let socket = UdpSocket::bind(addr)?;
        let mut secret = [0u8; 32];
        for chunk in secret.chunks_mut(4) {
            chunk.copy_from_slice(&seal::new_run().to_le_bytes());
        }
        Ok(Server {
            socket,
            key: Key::from_password(password),
            run: seal::new_run(),
            number: 0,
            secret,
            clients: Vec::new(),
            max_players: max_players.clamp(1, proto::MAX_PLAYERS),
            test_players: false,
            roster_sent: Instant::now(),
            story: Shared::default(),
            own_world: None,
            log: Box::new(|_| {}),
        })
    }

    /// Lets test players in (the keyboard-steered one, the one that repeats
    /// someone), or turns them away, as it does until told otherwise.
    pub fn allow_test_players(&mut self, allow: bool) {
        self.test_players = allow;
    }

    /// The story this server gives to those who ask: whatever `story`
    /// holds at the time.
    pub fn share(&mut self, story: Shared) {
        self.story = story;
    }

    /// Has the server tell everyone this world, once a second: for a
    /// server that is not in a host's game (trying things out). A host's
    /// game tells its own world instead.
    pub fn tell_world(&mut self, world: Option<WorldState>) {
        self.own_world = world;
    }

    /// Where joins and leaves are said.
    pub fn log_to(&mut self, log: impl FnMut(&str) + Send + 'static) {
        self.log = Box::new(log);
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Everyone in the session.
    pub fn members(&self) -> Vec<Member> {
        self.clients
            .iter()
            .map(|c| Member {
                id: c.id,
                name: c.name.clone(),
                test: c.test,
                via: Via::of(c.addr.ip()),
            })
            .collect()
    }

    /// Serves until `stop` is set.
    pub fn run(mut self, stop: &AtomicBool) {
        while !stop.load(Ordering::Relaxed) {
            // Short turns: whoever ends the session waits for this one.
            if let Err(e) = self.turn(Duration::from_millis(25)) {
                (self.log)(&format!("the session server stopped: {e}"));
                return;
            }
        }
    }

    /// Waits up to `wait` for a packet and handles it, then does what is due.
    pub fn turn(&mut self, wait: Duration) -> io::Result<()> {
        self.socket.set_read_timeout(Some(wait.max(Duration::from_millis(1))))?;
        let mut buffer = [0u8; seal::MAX_PACKET];
        match self.socket.recv_from(&mut buffer) {
            Ok((len, from)) => self.packet(&buffer[..len], from),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        // Windows reports an unreachable peer of an earlier
                        // send on the next receive: that peer is gone, the
                        // socket is fine.
                        | io::ErrorKind::ConnectionReset
                ) => {}
            Err(e) => return Err(e),
        }
        let now = Instant::now();
        let before = self.clients.len();
        let mut gone = Vec::new();
        self.clients.retain(|c| {
            let keep = now.duration_since(c.heard) < SILENCE;
            if !keep {
                gone.push(c.name.clone());
            }
            keep
        });
        for name in gone {
            (self.log)(&format!("{name} is gone (not heard from)"));
        }
        if self.clients.len() != before || now.duration_since(self.roster_sent) >= ROSTER_EVERY {
            self.send_roster();
        }
        Ok(())
    }

    fn send(&mut self, to: SocketAddr, message: &Message) {
        let (kind, body) = message.encode();
        self.number = self.number.wrapping_add(1);
        let packet = seal::seal(
            &self.key,
            Header {
                kind,
                sender: proto::SERVER,
                run: self.run,
                number: self.number,
            },
            &body,
        );
        // A player who cannot be reached is dropped by their silence.
        let _ = self.socket.send_to(&packet, to);
    }

    fn send_roster(&mut self) {
        self.roster_sent = Instant::now();
        let roster = Message::Roster(self.members());
        let to: Vec<SocketAddr> = self.clients.iter().map(|c| c.addr).collect();
        for addr in to {
            self.send(addr, &roster);
            if let Some(world) = self.own_world {
                self.send(addr, &Message::World(world));
            }
        }
    }

    /// What a player at `addr` must send back to be taken in.
    fn cookie(&self, addr: SocketAddr) -> u64 {
        let hash = blake3::keyed_hash(&self.secret, addr.to_string().as_bytes());
        let cookie = u64::from_le_bytes(hash.as_bytes()[..8].try_into().expect("8 bytes"));
        cookie.max(1)
    }

    fn packet(&mut self, packet: &[u8], from: SocketAddr) {
        let Some((header, body)) = seal::open(&self.key, packet) else {
            return;
        };
        let Some(message) = Message::decode(header.kind, &body) else {
            return;
        };
        if let Message::Hello {
            version,
            name,
            cookie,
            test,
        } = message
        {
            self.hello(from, header, version, name, cookie, test);
            return;
        }
        let Some(at) = self.clients.iter().position(|c| c.addr == from) else {
            return;
        };
        let client = &mut self.clients[at];
        if header.run != client.run || header.sender != client.id || !client.window.take(header.number)
        {
            return;
        }
        client.heard = Instant::now();
        let id = client.id;
        match message {
            Message::State(state) => self.relay(id, state),
            Message::Ping(t) => self.send(from, &Message::Pong(t)),
            // The host's world: believed only from the game on the server's
            // own PC (the host's), and passed on to everyone else.
            Message::World(world) if self.own_world.is_none() && Via::of(from.ip()) == Via::ThisPc => {
                let to: Vec<SocketAddr> = self.clients.iter().filter(|c| c.id != id).map(|c| c.addr).collect();
                for addr in to {
                    self.send(addr, &Message::World(world));
                }
            }
            // The host's people: from the game on the server's own PC only,
            // passed on to everyone else.
            Message::Crowd(people) if Via::of(from.ip()) == Via::ThisPc => {
                let to: Vec<SocketAddr> = self.clients.iter().filter(|c| c.id != id).map(|c| c.addr).collect();
                let message = Message::Crowd(people);
                for addr in to {
                    self.send(addr, &message);
                }
            }
            Message::CrowdHit {
                number,
                check,
                seq,
                amount,
                ..
            } => {
                let host = self
                    .clients
                    .iter()
                    .find(|c| c.id != id && Via::of(c.addr.ip()) == Via::ThisPc)
                    .map(|c| c.addr);
                if let Some(to) = host {
                    self.send(
                        to,
                        &Message::CrowdHit {
                            other: id,
                            number,
                            check,
                            seq,
                            amount,
                        },
                    );
                }
            }
            Message::Hit { other, seq, amount } => {
                if let Some(to) = self.clients.iter().find(|c| c.id == other && c.id != id).map(|c| c.addr) {
                    self.send(to, &Message::Hit { other: id, seq, amount });
                }
            }
            Message::StoryAsk => {
                let story = self.story.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let answer = match story {
                    Some(story) => Message::StoryIs {
                        id: story.id,
                        size: story.bytes.len() as u32,
                    },
                    None => Message::StoryIs { id: [0; 16], size: 0 },
                };
                self.send(from, &answer);
            }
            Message::StoryGet { id, index } => {
                let story = self.story.lock().unwrap_or_else(|e| e.into_inner()).clone();
                // Of the story shared now only: one asked for from before a
                // newer save is told so, and asks anew.
                match story {
                    Some(story) if story.id == id => {
                        if let Some(bytes) = story.part(index) {
                            let part = Message::StoryPart {
                                id,
                                index,
                                bytes: bytes.to_vec(),
                            };
                            self.send(from, &part);
                        }
                    }
                    Some(story) => self.send(
                        from,
                        &Message::StoryIs {
                            id: story.id,
                            size: story.bytes.len() as u32,
                        },
                    ),
                    None => self.send(from, &Message::StoryIs { id: [0; 16], size: 0 }),
                }
            }
            Message::Bye => {
                let name = self.clients.remove(at).name;
                (self.log)(&format!("{name} left"));
                self.send_roster();
            }
            _ => {}
        }
    }

    fn hello(
        &mut self,
        from: SocketAddr,
        header: Header,
        version: u8,
        name: String,
        cookie: u64,
        test: bool,
    ) {
        if version != proto::VERSION {
            self.send(from, &Message::Refused(Refusal::Version));
            return;
        }
        if test && !self.test_players {
            self.send(from, &Message::Refused(Refusal::TestOff));
            return;
        }
        let expect = self.cookie(from);
        if cookie != expect {
            self.send(from, &Message::Challenge(expect));
            return;
        }
        let id = match self.clients.iter_mut().find(|c| c.addr == from) {
            // Asked again (the answer was lost), or started again.
            Some(known) => {
                if known.run != header.run {
                    known.run = header.run;
                    known.window = Window::default();
                }
                known.heard = Instant::now();
                known.id
            }
            None => {
                if self.clients.len() >= self.max_players {
                    self.send(from, &Message::Refused(Refusal::Full));
                    return;
                }
                let id = (0..self.max_players as u8)
                    .find(|id| self.clients.iter().all(|c| c.id != *id))
                    .expect("fewer players than places");
                let name = self.distinct(name);
                (self.log)(&format!(
                    "{name} joined as player {}{}, {}",
                    id + 1,
                    if test { " (a test player)" } else { "" },
                    Via::of(from.ip()).words()
                ));
                self.clients.push(Client {
                    id,
                    addr: from,
                    name,
                    run: header.run,
                    window: Window::default(),
                    heard: Instant::now(),
                    test,
                });
                id
            }
        };
        self.send(
            from,
            &Message::Welcome {
                id,
                max_players: self.max_players as u8,
            },
        );
        self.send_roster();
    }

    /// `name`, or `name (2)` and so on if someone has it.
    fn distinct(&self, name: String) -> String {
        let taken = |n: &str| self.clients.iter().any(|c| c.name == n);
        if !taken(&name) {
            return name;
        }
        (2..)
            .map(|k| {
                let suffix = format!(" ({k})");
                let mut base = name.clone();
                while base.len() + suffix.len() > proto::MAX_NAME {
                    base.pop();
                }
                base + &suffix
            })
            .find(|n| !taken(n))
            .expect("some number is free")
    }

    /// One player's state, to all the others.
    fn relay(&mut self, from: u8, state: PlayerState) {
        let message = Message::Peers(vec![(from, state)]);
        let to: Vec<SocketAddr> = self
            .clients
            .iter()
            .filter(|c| c.id != from)
            .map(|c| c.addr)
            .collect();
        for addr in to {
            self.send(addr, &message);
        }
    }
}
