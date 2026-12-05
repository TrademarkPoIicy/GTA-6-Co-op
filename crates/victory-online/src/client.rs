//! A player's end of the session: it asks the server in, sends the player's
//! own state, and keeps what arrives of the others ([`Remote`]) so the game
//! can show each of them a moment in the past, smoothly.

use std::collections::VecDeque;
use std::io;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::Arc;

use crate::proto::{self, Member, Message, PlayerState, Refusal, VehicleState, WorldState, flag};
use crate::seal::{self, Header, Key, Window};
use crate::story::Story;

/// How far in the past the others are shown: room for the next packet to
/// arrive before it is needed.
pub const DELAY_MS: f64 = 100.0;
/// How far past the newest packet a player is moved on along their speed.
const COAST_MS: f64 = 250.0;
/// A player whose packets stopped for this long is not shown.
const STALE_MS: f64 = 3000.0;
/// How often the player's own state is sent, if it carries no time of its
/// own.
const SEND_EVERY_MS: f64 = 50.0;
/// A state that carries the time it was read at is sent when it is new, no
/// more often than this; and told again this often while none is newer.
const SEND_AT_MOST_EVERY_MS: f64 = 15.0;
const SEND_AGAIN_MS: f64 = 200.0;
const HELLO_EVERY_MS: f64 = 500.0;
const PING_EVERY_MS: f64 = 1000.0;
/// A server not heard from for this long is lost; the client asks in again.
const LOST_MS: f64 = 6000.0;
const SAMPLES: usize = 32;

/// Where the client stands with the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Off,
    /// Asking in; no answer yet.
    Connecting,
    Joined,
    /// Was in; the server went quiet. Asking in again.
    Lost,
    /// The server turned the player away.
    Refused(Refusal),
}

/// One of the other players, as their packets tell.
#[derive(Debug, Clone)]
pub struct Remote {
    pub id: u8,
    samples: VecDeque<PlayerState>,
    /// This clock minus theirs, by the packet that took the shortest way.
    skew: f64,
    heard_ms: f64,
}

/// One of the others at the moment shown.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub id: u8,
    pub name: String,
    pub state: PlayerState,
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

/// Between two angles in radians, the short way round; in 0..2 pi.
fn mix_angle(a: f32, b: f32, t: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let turn = (b - a + 3.0 * PI).rem_euclid(TAU) - PI;
    (a + turn * t).rem_euclid(TAU)
}

fn mix_angles(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        mix_angle(a[0], b[0], t),
        mix_angle(a[1], b[1], t),
        mix_angle(a[2], b[2], t),
    ]
}

fn step(p: [f32; 3], v: [f32; 3], seconds: f32) -> [f32; 3] {
    [
        p[0] + v[0] * seconds,
        p[1] + v[1] * seconds,
        p[2] + v[2] * seconds,
    ]
}

impl Remote {
    fn new(id: u8) -> Remote {
        Remote {
            id,
            samples: VecDeque::with_capacity(SAMPLES),
            skew: 0.0,
            heard_ms: 0.0,
        }
    }

    /// Takes a state that arrived at `now_ms` of this clock.
    fn push(&mut self, state: PlayerState, now_ms: f64) {
        let skew = now_ms - f64::from(state.time);
        match self.samples.back() {
            // Older than what is there (it took a longer way), or theirs
            // started again far back: the newest stays, or all starts over.
            Some(last) if state.time <= last.time => {
                if last.time - state.time < 10_000 {
                    // The same reading told again (their game is paused, or
                    // loading): they are still there, where they were.
                    if state.time == last.time {
                        self.heard_ms = now_ms;
                    }
                    return;
                }
                self.samples.clear();
                self.skew = skew;
            }
            // The least delayed packet tells the clocks apart; the estimate
            // may creep up, for clocks that do not run alike.
            Some(_) => self.skew = skew.min(self.skew + 0.2),
            None => self.skew = skew,
        }
        if self.samples.len() == SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(state);
        self.heard_ms = now_ms;
    }

    /// The player [`DELAY_MS`] ago, between the two states around that
    /// moment; moved on along their speed for a little if the next state
    /// has not come; `None` once they have gone quiet.
    pub fn at(&self, now_ms: f64) -> Option<PlayerState> {
        if now_ms - self.heard_ms > STALE_MS {
            return None;
        }
        let newest = *self.samples.back()?;
        let when = now_ms - self.skew - DELAY_MS;
        if when >= f64::from(newest.time) {
            let seconds = ((when - f64::from(newest.time)).min(COAST_MS) / 1000.0) as f32;
            let mut s = newest;
            s.position = step(s.position, s.velocity, seconds);
            s.vehicle.position = step(s.vehicle.position, s.vehicle.velocity, seconds);
            return Some(s);
        }
        let after = self
            .samples
            .iter()
            .position(|s| f64::from(s.time) > when)
            .unwrap_or(self.samples.len() - 1);
        if after == 0 {
            return Some(self.samples[0]);
        }
        let (a, b) = (self.samples[after - 1], self.samples[after]);
        let span = f64::from(b.time - a.time).max(1.0);
        let t = ((when - f64::from(a.time)) / span).clamp(0.0, 1.0) as f32;
        // What a player is doing does not blend: the nearer state says.
        let mut s = if t < 0.5 { a } else { b };
        s.position = mix3(a.position, b.position, t);
        s.velocity = mix3(a.velocity, b.velocity, t);
        s.heading = mix_angle(a.heading, b.heading, t);
        s.aim = mix3(a.aim, b.aim, t);
        if a.has(flag::IN_VEHICLE) && b.has(flag::IN_VEHICLE) && a.vehicle.model == b.vehicle.model
        {
            s.vehicle = VehicleState {
                position: mix3(a.vehicle.position, b.vehicle.position, t),
                rotation: mix_angles(a.vehicle.rotation, b.vehicle.rotation, t),
                velocity: mix3(a.vehicle.velocity, b.vehicle.velocity, t),
                ..s.vehicle
            };
        }
        Some(s)
    }
}

/// Where the fetching of the host's story stands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Fetch {
    /// Not asked for.
    #[default]
    Off,
    /// The host is being asked what it shares.
    Asking,
    /// The host shares none.
    NoneShared,
    /// The host's story is the one this player has already.
    Same([u8; 16]),
    /// Parts are arriving: so many of so many.
    Getting { got: u32, of: u32 },
    /// All of it has arrived, and it is what the host said it was.
    Ready(Arc<Story>),
}

/// A story on its way in.
struct Fetching {
    id: [u8; 16],
    bytes: Vec<u8>,
    have: Vec<bool>,
    /// When each part was last asked for.
    asked_ms: Vec<f64>,
    got: u32,
    heard_ms: f64,
}

/// No more of the host's people than this are kept; one not told of for
/// this long has gone.
const CROWD_MOST: usize = 64;
const CROWD_GONE_MS: f64 = 1_500.0;

/// Who a hit was dealt to: another player, or one of the host's people
/// (their number, and the check that it is still them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Struck {
    Player(u8),
    OfTheCrowd(u16, u32),
}

/// A hit is sent this many times, this far apart: one that is lost on the
/// way does not go unfelt.
const HIT_SENDS: u8 = 5;
const HIT_EVERY_MS: f64 = 120.0;

/// The host is asked what it shares this often while that is not known,
/// and this often afterwards (a save made later is another story).
const STORY_ASK_EVERY_MS: f64 = 1_000.0;
const STORY_ASK_AGAIN_MS: f64 = 10_000.0;
/// A part asked for and not arrived is asked for again after this long;
/// no more than so many are asked for in one turn.
const PART_AGAIN_MS: f64 = 400.0;
const PARTS_A_TURN: usize = 16;
/// Parts stopped coming for this long: the host is asked anew.
const STORY_QUIET_MS: f64 = 5_000.0;

/// A player's connection to a session server.
pub struct Client {
    socket: UdpSocket,
    server: SocketAddr,
    key: Key,
    name: String,
    /// A test player, not a game: said when asking in.
    test: bool,
    run: u32,
    number: u32,
    /// The server's run, once it answered: packets of another are not its.
    server_run: Option<u32>,
    window: Window,
    cookie: u64,
    pub phase: Phase,
    pub id: Option<u8>,
    pub roster: Vec<Member>,
    pub remotes: Vec<Remote>,
    pub ping_ms: Option<u32>,
    hello_ms: f64,
    sent_ms: f64,
    /// The time the state last sent was read at.
    sent_time: u32,
    ping_sent_ms: f64,
    heard_ms: f64,
    /// Hits this player's game dealt, on their way out: (who was hit, the
    /// hit's number, the damage, times sent, when last).
    hits_out: Vec<(Struck, u32, u16, u8, f64)>,
    /// Hits on this game's people (it hosts) that joined players' games
    /// saw, not yet handed to the game: (who dealt it, the one hit, the
    /// check that it is still them, how much).
    crowd_damage: Vec<(u8, u16, u32, u16)>,
    hit_seq: u32,
    /// Hits taken: which of each player's were counted already, and the
    /// damage not yet handed to the game: (who dealt it, how much).
    hits_seen: Vec<(u8, Window)>,
    damage: Vec<(u8, u16)>,
    /// The host's people, as told: each by their number, kept as a
    /// player's states are, to be shown a moment in the past, smoothly.
    crowd: Vec<(u16, Remote)>,
    /// The host's world as last told, and when (this player's clock).
    pub world: Option<(WorldState, f64)>,
    /// The host's story: whether it is wanted, the one the player has
    /// already, where the fetching stands.
    story_wanted: bool,
    story_have: Option<[u8; 16]>,
    pub story: Fetch,
    fetching: Option<Fetching>,
    story_asked_ms: f64,
}

impl Client {
    /// A client for the server at `server` (`host`, `host:port`, an address;
    /// the default port if none is named), asking in as `name`.
    pub fn connect(server: &str, name: &str, password: &str) -> io::Result<Client> {
        Client::connect_as(server, name, password, false)
    }

    /// [`Client::connect`], as a test player if `test`: a host lets those in
    /// only while its switch for them is on.
    pub fn connect_as(server: &str, name: &str, password: &str, test: bool) -> io::Result<Client> {
        let addr = resolve(server)?;
        let socket = UdpSocket::bind(if addr.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        })?;
        socket.set_nonblocking(true)?;
        Ok(Client {
            socket,
            server: addr,
            key: Key::from_password(password),
            name: proto::clean_name(name),
            test,
            run: seal::new_run(),
            number: 0,
            server_run: None,
            window: Window::default(),
            cookie: 0,
            phase: Phase::Connecting,
            id: None,
            roster: Vec::new(),
            remotes: Vec::new(),
            ping_ms: None,
            hello_ms: f64::MIN,
            sent_ms: f64::MIN,
            sent_time: 0,
            ping_sent_ms: f64::MIN,
            heard_ms: f64::MIN,
            hits_out: Vec::new(),
            // Numbered from the clock: a game started again numbers its
            // hits above those of before.
            hit_seq: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| (d.as_millis() & 0xffff_ffff) as u32),
            hits_seen: Vec::new(),
            damage: Vec::new(),
            crowd_damage: Vec::new(),
            crowd: Vec::new(),
            world: None,
            story_wanted: false,
            story_have: None,
            story: Fetch::Off,
            fetching: None,
            story_asked_ms: f64::MIN,
        })
    }

    /// Tells the session the people of this game's world (the host's
    /// game does): as many messages as they take.
    pub fn tell_crowd(&mut self, people: &[(u16, PlayerState)], now_ms: f64) {
        if self.phase != Phase::Joined {
            return;
        }
        for some in people.chunks(proto::CROWD_AT_ONCE) {
            let some = some
                .iter()
                .map(|(number, state)| {
                    (
                        *number,
                        PlayerState {
                            time: if state.time != 0 { state.time } else { now_ms as u32 },
                            ..*state
                        },
                    )
                })
                .collect();
            self.send(&Message::Crowd(some));
        }
    }

    /// The host's people as they are to be shown now: (number, state).
    pub fn crowd_views(&self, now_ms: f64) -> Vec<(u16, PlayerState)> {
        self.crowd
            .iter()
            .filter_map(|(number, remote)| Some((*number, remote.at(now_ms)?)))
            .collect()
    }

    /// This player's game saw `amount` of damage done to the stand-in of
    /// player `to`: told to that player's game.
    pub fn hit(&mut self, to: u8, amount: u16) {
        if amount == 0 || self.phase != Phase::Joined || self.hits_out.len() >= 256 {
            return;
        }
        self.hit_seq = self.hit_seq.wrapping_add(1);
        self.hits_out.push((Struck::Player(to), self.hit_seq, amount, 0, f64::MIN));
    }

    /// This player's game saw `amount` of damage done to its stand-in for
    /// one of the host's people (`number` among them; `check` their model
    /// in short): told to the host's game.
    pub fn crowd_hit(&mut self, number: u16, check: u32, amount: u16) {
        if amount == 0 || self.phase != Phase::Joined || self.hits_out.len() >= 256 {
            return;
        }
        self.hit_seq = self.hit_seq.wrapping_add(1);
        self.hits_out.push((Struck::OfTheCrowd(number, check), self.hit_seq, amount, 0, f64::MIN));
    }

    /// Hosting: the hits on this game's people that joined players' games
    /// saw since last asked: (who dealt it, the one hit, the check, how
    /// much).
    pub fn take_crowd_damage(&mut self) -> Vec<(u8, u16, u32, u16)> {
        std::mem::take(&mut self.crowd_damage)
    }

    /// The damage other players' games dealt this player since last asked:
    /// (who dealt it, how much).
    pub fn take_damage(&mut self) -> Vec<(u8, u16)> {
        std::mem::take(&mut self.damage)
    }

    /// Whether hit `seq` of player `from` is one not counted yet (hits on
    /// a player and on the host's people are numbered as one row).
    fn hit_is_new(&mut self, from: u8, seq: u32) -> bool {
        let at = match self.hits_seen.iter().position(|(who, _)| *who == from) {
            Some(at) => at,
            None => {
                self.hits_seen.push((from, Window::default()));
                self.hits_seen.len() - 1
            }
        };
        self.hits_seen[at].1.take(seq)
    }

    /// Hits on their way out: each is sent [`HIT_SENDS`] times.
    fn hits_turn(&mut self, now_ms: f64) {
        let mut due = Vec::new();
        for hit in &mut self.hits_out {
            if now_ms - hit.4 >= HIT_EVERY_MS {
                hit.3 += 1;
                hit.4 = now_ms;
                due.push((hit.0, hit.1, hit.2));
            }
        }
        self.hits_out.retain(|hit| hit.3 < HIT_SENDS);
        for (struck, seq, amount) in due {
            self.send(&match struck {
                Struck::Player(other) => Message::Hit { other, seq, amount },
                Struck::OfTheCrowd(number, check) => Message::CrowdHit {
                    other: 0,
                    number,
                    check,
                    seq,
                    amount,
                },
            });
        }
    }

    /// Tells the session this game's world (the host's game does).
    pub fn tell_world(&mut self, world: &WorldState) {
        if self.phase == Phase::Joined {
            self.send(&Message::World(*world));
        }
    }

    /// Asks for the host's story once in the session; `have` is the one
    /// the player has in place already, which is not fetched again.
    pub fn want_story(&mut self, have: Option<[u8; 16]>) {
        self.story_wanted = true;
        self.story_have = have;
        self.story = Fetch::Asking;
        self.fetching = None;
        self.story_asked_ms = f64::MIN;
    }

    /// What is due for the host's story: asking what it is, asking for the
    /// parts that have not come.
    fn story_turn(&mut self, now_ms: f64) {
        if !self.story_wanted {
            return;
        }
        if let Some(fetching) = &mut self.fetching {
            if now_ms - fetching.heard_ms > STORY_QUIET_MS {
                self.fetching = None;
                self.story = Fetch::Asking;
                self.story_asked_ms = f64::MIN;
                return;
            }
            let id = fetching.id;
            let due: Vec<u32> = (0..fetching.have.len())
                .filter(|i| !fetching.have[*i] && now_ms - fetching.asked_ms[*i] >= PART_AGAIN_MS)
                .take(PARTS_A_TURN)
                .map(|i| i as u32)
                .collect();
            for index in &due {
                fetching.asked_ms[*index as usize] = now_ms;
            }
            for index in due {
                self.send(&Message::StoryGet { id, index });
            }
            return;
        }
        let every = if self.story == Fetch::Asking {
            STORY_ASK_EVERY_MS
        } else {
            STORY_ASK_AGAIN_MS
        };
        if now_ms - self.story_asked_ms >= every {
            self.story_asked_ms = now_ms;
            self.send(&Message::StoryAsk);
        }
    }

    /// The host said what story it shares.
    fn story_is(&mut self, id: [u8; 16], size: u32, now_ms: f64) {
        if !self.story_wanted {
            return;
        }
        let size = size as usize;
        if size == 0 || size > crate::story::MAX_STORY {
            self.fetching = None;
            self.story = Fetch::NoneShared;
            return;
        }
        if self.story_have == Some(id) {
            self.fetching = None;
            self.story = Fetch::Same(id);
            return;
        }
        let known = self.fetching.as_ref().is_some_and(|f| f.id == id)
            || matches!(&self.story, Fetch::Ready(story) if story.id == id);
        if known {
            return;
        }
        let parts = size.div_ceil(crate::story::PART);
        self.fetching = Some(Fetching {
            id,
            bytes: vec![0; size],
            have: vec![false; parts],
            asked_ms: vec![f64::MIN; parts],
            got: 0,
            heard_ms: now_ms,
        });
        self.story = Fetch::Getting { got: 0, of: parts as u32 };
    }

    /// A part of the story came.
    fn story_part(&mut self, id: [u8; 16], index: u32, bytes: &[u8], now_ms: f64) {
        let Some(fetching) = self.fetching.as_mut().filter(|f| f.id == id) else {
            return;
        };
        let at = index as usize;
        let start = at.saturating_mul(crate::story::PART);
        if at >= fetching.have.len() || fetching.have[at] {
            return;
        }
        let expected = (fetching.bytes.len() - start).min(crate::story::PART);
        if bytes.len() != expected {
            return;
        }
        fetching.bytes[start..start + expected].copy_from_slice(bytes);
        fetching.have[at] = true;
        fetching.got += 1;
        fetching.heard_ms = now_ms;
        let (got, of) = (fetching.got, fetching.have.len() as u32);
        if got < of {
            self.story = Fetch::Getting { got, of };
            return;
        }
        // All of it: it is the host's story only if it is what was named.
        let story = Story::from_bytes(std::mem::take(&mut fetching.bytes));
        self.fetching = None;
        if story.id == id && story.containers().is_some() {
            self.story = Fetch::Ready(Arc::new(story));
        } else {
            self.story = Fetch::Asking;
            self.story_asked_ms = f64::MIN;
        }
    }

    pub fn server(&self) -> SocketAddr {
        self.server
    }

    fn send(&mut self, message: &Message) {
        let (kind, body) = message.encode();
        self.number = self.number.wrapping_add(1);
        let packet = seal::seal(
            &self.key,
            Header {
                kind,
                sender: self.id.unwrap_or(proto::NEWCOMER),
                run: self.run,
                number: self.number,
            },
            &body,
        );
        let _ = self.socket.send_to(&packet, self.server);
    }

    /// Takes what has arrived and sends what is due. `now_ms` is this
    /// player's clock; `local` their own state, if the game has one.
    pub fn turn(&mut self, now_ms: f64, local: Option<&PlayerState>) {
        let mut buffer = [0u8; seal::MAX_PACKET];
        // No more than a burst at once: the caller comes back.
        for _ in 0..256 {
            match self.socket.recv_from(&mut buffer) {
                Ok((len, from)) if from == self.server => self.packet(&buffer[..len], now_ms),
                Ok(_) => {}
                // Windows reports an unreachable server of an earlier send
                // here: nothing came, ask again later.
                Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {}
                Err(_) => break,
            }
        }
        match self.phase {
            Phase::Off | Phase::Refused(_) => {}
            Phase::Connecting | Phase::Lost => {
                if now_ms - self.hello_ms >= HELLO_EVERY_MS {
                    self.hello_ms = now_ms;
                    self.send(&Message::Hello {
                        version: proto::VERSION,
                        name: self.name.clone(),
                        cookie: self.cookie,
                        test: self.test,
                    });
                }
            }
            Phase::Joined => {
                if now_ms - self.heard_ms > LOST_MS {
                    self.phase = Phase::Lost;
                    self.id = None;
                    self.server_run = None;
                    self.window = Window::default();
                    self.remotes.clear();
                    self.ping_ms = None;
                    return;
                }
                if let Some(state) = local {
                    // A reading that carries its own time (the moment the
                    // game read it) is sent as soon as it is new, and told
                    // again now and then while there is no newer one. One
                    // without (a test player's) is stamped here, at the
                    // steady pace of before.
                    let stamped = state.time != 0;
                    let since = now_ms - self.sent_ms;
                    let due = if stamped {
                        (state.time != self.sent_time && since >= SEND_AT_MOST_EVERY_MS) || since >= SEND_AGAIN_MS
                    } else {
                        since >= SEND_EVERY_MS
                    };
                    if due {
                        self.sent_ms = now_ms;
                        self.sent_time = state.time;
                        self.send(&Message::State(PlayerState {
                            time: if stamped { state.time } else { now_ms as u32 },
                            ..*state
                        }));
                    }
                }
                if now_ms - self.ping_sent_ms >= PING_EVERY_MS {
                    self.ping_sent_ms = now_ms;
                    self.send(&Message::Ping(now_ms as u32));
                }
                self.hits_turn(now_ms);
                self.story_turn(now_ms);
            }
        }
        let quiet = self.remotes.iter().position(|r| now_ms - r.heard_ms > 2.0 * STALE_MS);
        if let Some(at) = quiet {
            self.remotes.remove(at);
        }
        // One of the host's people not told of any more has gone from there.
        self.crowd.retain(|(_, r)| now_ms - r.heard_ms <= CROWD_GONE_MS);
    }

    fn packet(&mut self, packet: &[u8], now_ms: f64) {
        let Some((header, body)) = seal::open(&self.key, packet) else {
            return;
        };
        if header.sender != proto::SERVER {
            return;
        }
        let Some(message) = Message::decode(header.kind, &body) else {
            return;
        };
        match self.server_run {
            Some(run) if run != header.run => return,
            Some(_) => {
                if !self.window.take(header.number) {
                    return;
                }
            }
            // Not in yet: the answers to asking in are taken as they come,
            // and the server's run is the one that lets the player in.
            None => {}
        }
        self.heard_ms = now_ms;
        match message {
            Message::Challenge(cookie) if self.server_run.is_none() => {
                self.cookie = cookie;
                // Ask again at once, with the cookie.
                self.hello_ms = f64::MIN;
            }
            Message::Welcome { id, .. } if self.server_run.is_none() => {
                self.server_run = Some(header.run);
                self.window = Window::default();
                self.window.take(header.number);
                self.id = Some(id);
                self.phase = Phase::Joined;
            }
            Message::Refused(why) if self.server_run.is_none() => self.phase = Phase::Refused(why),
            Message::Roster(members) if self.server_run.is_some() => {
                self.remotes
                    .retain(|r| members.iter().any(|m| m.id == r.id));
                self.hits_seen.retain(|(from, _)| members.iter().any(|m| m.id == *from));
                self.roster = members;
            }
            Message::Peers(peers) if self.server_run.is_some() => {
                for (id, state) in peers {
                    if Some(id) == self.id {
                        continue;
                    }
                    let at = match self.remotes.iter().position(|r| r.id == id) {
                        Some(at) => at,
                        None => {
                            self.remotes.push(Remote::new(id));
                            self.remotes.len() - 1
                        }
                    };
                    self.remotes[at].push(state, now_ms);
                }
            }
            Message::Pong(sent) if self.server_run.is_some() => {
                let took = (now_ms as u32).wrapping_sub(sent);
                if took < 10_000 {
                    self.ping_ms = Some(took);
                }
            }
            Message::World(world) if self.server_run.is_some() => self.world = Some((world, now_ms)),
            Message::Crowd(people) if self.server_run.is_some() => {
                for (number, state) in people {
                    let at = match self.crowd.iter().position(|(n, _)| *n == number) {
                        Some(at) => at,
                        None => {
                            if self.crowd.len() >= CROWD_MOST {
                                continue;
                            }
                            self.crowd.push((number, Remote::new(0)));
                            self.crowd.len() - 1
                        }
                    };
                    self.crowd[at].1.push(state, now_ms);
                }
            }
            Message::Hit { other, seq, amount } if self.server_run.is_some() => {
                if self.hit_is_new(other, seq) && self.damage.len() < 1024 {
                    self.damage.push((other, amount));
                }
            }
            Message::CrowdHit {
                other,
                number,
                check,
                seq,
                amount,
            } if self.server_run.is_some() => {
                if self.hit_is_new(other, seq) && self.crowd_damage.len() < 1024 {
                    self.crowd_damage.push((other, number, check, amount));
                }
            }
            Message::StoryIs { id, size } if self.server_run.is_some() => self.story_is(id, size, now_ms),
            Message::StoryPart { id, index, bytes } if self.server_run.is_some() => {
                self.story_part(id, index, &bytes, now_ms);
            }
            _ => {}
        }
    }

    /// The others as they are to be shown now.
    pub fn views(&self, now_ms: f64) -> Vec<View> {
        self.remotes
            .iter()
            .filter_map(|r| {
                let state = r.at(now_ms)?;
                let name = self
                    .roster
                    .iter()
                    .find(|m| m.id == r.id)
                    .map_or_else(|| format!("Player {}", r.id + 1), |m| m.name.clone());
                Some(View {
                    id: r.id,
                    name,
                    state,
                })
            })
            .collect()
    }

    /// Tells the server the player leaves.
    pub fn bye(&mut self) {
        if self.phase == Phase::Joined {
            self.send(&Message::Bye);
        }
        self.phase = Phase::Off;
    }
}

/// The address `server` names: `host`, `host:port`, `1.2.3.4`, `[::1]:47600`.
pub fn resolve(server: &str) -> io::Result<SocketAddr> {
    let server = server.trim();
    let with_port = if server.parse::<std::net::IpAddr>().is_ok() {
        // A bare address; an IPv6 one needs its brackets.
        if server.contains(':') {
            format!("[{server}]:{}", proto::DEFAULT_PORT)
        } else {
            format!("{server}:{}", proto::DEFAULT_PORT)
        }
    } else if server.rsplit_once(':').is_some_and(|(_, port)| port.parse::<u16>().is_ok()) {
        server.to_owned()
    } else {
        format!("{server}:{}", proto::DEFAULT_PORT)
    };
    let mut addrs: Vec<SocketAddr> = with_port.to_socket_addrs()?.collect();
    // The IPv4 address first: the host's own router usually forwards that.
    addrs.sort_by_key(|a| !a.is_ipv4());
    addrs.into_iter().next().ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, format!("no address for {server}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Gait;

    /// `heading` in degrees, for the tests' sake; states carry radians.
    fn at(time: u32, x: f32, heading: f32) -> PlayerState {
        PlayerState {
            time,
            position: [x, 0.0, 0.0],
            velocity: [10.0, 0.0, 0.0],
            heading: heading.to_radians(),
            gait: Gait::Run,
            ..PlayerState::default()
        }
    }

    #[test]
    fn a_player_is_shown_between_the_states_around_the_moment() {
        // Their clock is 5000 ms behind ours, packets take 20 ms.
        let mut r = Remote::new(1);
        for k in 0..10u32 {
            let theirs = 1000 + 50 * k;
            r.push(at(theirs, k as f32 * 0.5, 350.0 + 2.0 * k as f32), f64::from(theirs) + 5020.0);
        }
        // Now = their 1470 as it would arrive: shown is their 1370, between
        // the states of 1350 (x 3.5) and 1400 (x 4.0).
        let s = r.at(1470.0 + 5020.0).expect("shown");
        assert!((s.position[0] - 3.7).abs() < 1e-3, "{}", s.position[0]);
        // Heading passes the full turn the short way: 364 and 366 degrees
        // are 4 and 6.
        assert!((s.heading.to_degrees() - 4.8).abs() < 1e-2, "{}", s.heading);
        assert_eq!(s.gait, Gait::Run);
    }

    #[test]
    fn past_the_newest_state_a_player_moves_on_a_little_then_stops_then_goes() {
        let mut r = Remote::new(1);
        r.push(at(1000, 0.0, 0.0), 1000.0);
        r.push(at(1050, 0.5, 0.0), 1050.0);
        // 150 ms after the newest was shown: 100 ms of coasting at 10 m/s.
        let s = r.at(1250.0).expect("shown");
        assert!((s.position[0] - 1.5).abs() < 1e-3, "{}", s.position[0]);
        // Coasting ends after 250 ms.
        let s = r.at(2900.0).expect("shown");
        assert!((s.position[0] - 3.0).abs() < 1e-3, "{}", s.position[0]);
        assert_eq!(r.at(1050.0 + STALE_MS + 1.0), None);
    }

    #[test]
    fn a_late_packet_does_not_move_a_player_back() {
        let mut r = Remote::new(1);
        r.push(at(1000, 0.0, 0.0), 1000.0);
        r.push(at(1100, 1.0, 0.0), 1100.0);
        r.push(at(1050, 0.5, 0.0), 1101.0);
        assert_eq!(r.samples.len(), 2);
        // A jitter-delayed packet does not shift the clocks either.
        r.push(at(1150, 1.5, 0.0), 1230.0);
        assert!(r.skew < 1.0, "{}", r.skew);
    }

    #[test]
    fn angles_turn_the_short_way() {
        let mix = |a: f32, b: f32| mix_angle(a.to_radians(), b.to_radians(), 0.5).to_degrees();
        let near = |got: f32, want: f32| (got - want).abs() < 1e-3 || (got - want).abs() > 359.999;
        assert!(near(mix(350.0, 10.0), 0.0), "{}", mix(350.0, 10.0));
        assert!(near(mix(10.0, 350.0), 0.0), "{}", mix(10.0, 350.0));
        assert!(near(mix(90.0, 180.0), 135.0), "{}", mix(90.0, 180.0));
        assert!(near(mix(-170.0, 170.0), 180.0), "{}", mix(-170.0, 170.0));
    }

    #[test]
    fn a_server_is_named_with_or_without_its_port() {
        let port = proto::DEFAULT_PORT;
        assert_eq!(resolve("127.0.0.1").unwrap(), format!("127.0.0.1:{port}").parse().unwrap());
        assert_eq!(resolve("127.0.0.1:5000").unwrap(), "127.0.0.1:5000".parse().unwrap());
        assert_eq!(resolve("::1").unwrap(), format!("[::1]:{port}").parse().unwrap());
        assert_eq!(resolve(" [::1]:5000 ").unwrap(), "[::1]:5000".parse().unwrap());
        assert_eq!(resolve("localhost:5000").unwrap().port(), 5000);
        assert_eq!(resolve("localhost").unwrap().port(), port);
    }
}
