//! What travels between a player and the session server.
//!
//! Every datagram is a [`crate::seal`]ed packet: a clear header (who sends
//! which kind, numbered) and a body only holders of the session password can
//! read or make. The bodies are the [`Message`]s here, little-endian.

/// The version both ends must speak.
pub const VERSION: u8 = 2;
/// The most players one session takes.
pub const MAX_PLAYERS: usize = 16;
/// The longest player name, in bytes of UTF-8.
pub const MAX_NAME: usize = 24;
/// The port a session server listens on unless told otherwise.
pub const DEFAULT_PORT: u16 = 47600;

/// The sender byte of the server, and of a player who has no number yet.
pub const SERVER: u8 = 0xff;
pub const NEWCOMER: u8 = 0xfe;

/// What a player is doing, as bits of [`PlayerState::flags`].
pub mod flag {
    /// In a vehicle: the vehicle fields are sent.
    pub const IN_VEHICLE: u16 = 1 << 0;
    pub const JUMPING: u16 = 1 << 1;
    /// Off the ground and not swimming: falling, or thrown.
    pub const IN_AIR: u16 = 1 << 2;
    pub const SWIMMING: u16 = 1 << 3;
    pub const RAGDOLL: u16 = 1 << 4;
    pub const DEAD: u16 = 1 << 5;
    pub const AIMING: u16 = 1 << 6;
    pub const SHOOTING: u16 = 1 << 7;
}

/// How fast a player on foot moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Gait {
    #[default]
    Still = 0,
    Walk = 1,
    Run = 2,
    Sprint = 3,
}

impl Gait {
    fn from_byte(b: u8) -> Gait {
        match b {
            1 => Gait::Walk,
            2 => Gait::Run,
            3 => Gait::Sprint,
            _ => Gait::Still,
        }
    }
}

/// The vehicle a player is in.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VehicleState {
    /// The title's model key.
    pub model: u64,
    pub position: [f32; 3],
    /// Radians, as the title's script commands give them: pitch, roll, yaw
    /// (its rotation order 2).
    pub rotation: [f32; 3],
    pub velocity: [f32; 3],
    /// -1: the driver's.
    pub seat: i8,
}

/// One player at one moment, as their own game has them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerState {
    /// The sender's clock, in ms; it only has to run evenly.
    pub time: u32,
    pub flags: u16,
    pub gait: Gait,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    /// Radians, as the title's script commands count them: 0 is north,
    /// counter-clockwise, up to a full turn.
    pub heading: f32,
    pub health: u16,
    /// The title's model key of the player's character.
    pub model: u64,
    /// The weapon in hand (0: none).
    pub weapon: u32,
    /// The outfit the character wears, by the title's name for it (0: not
    /// known; the others then see the model's default).
    pub outfit: u32,
    /// With [`flag::AIMING`]: the point aimed at.
    pub aim: [f32; 3],
    /// With [`flag::IN_VEHICLE`].
    pub vehicle: VehicleState,
}

impl PlayerState {
    pub fn has(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }
}

/// Where a player's packets reach the server from, as the server sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Via {
    #[default]
    Unknown = 0,
    /// The server's own machine.
    ThisPc = 1,
    /// The server's home network.
    Home = 2,
    /// A private network laid over the internet (Tailscale and the like).
    Private = 3,
    /// The internet.
    Internet = 4,
}

impl Via {
    fn from_byte(b: u8) -> Via {
        match b {
            1 => Via::ThisPc,
            2 => Via::Home,
            3 => Via::Private,
            4 => Via::Internet,
            _ => Via::Unknown,
        }
    }

    /// Where `address` is, seen from a server that got a packet from it.
    pub fn of(address: std::net::IpAddr) -> Via {
        match address.to_canonical() {
            ip if ip.is_loopback() => Via::ThisPc,
            std::net::IpAddr::V4(ip) => {
                let o = ip.octets();
                if o[0] == 100 && (64..128).contains(&o[1]) {
                    Via::Private
                } else if ip.is_private() || ip.is_link_local() {
                    Via::Home
                } else {
                    Via::Internet
                }
            }
            // A home network's own (fe80::/10, fc00::/7), else the internet.
            std::net::IpAddr::V6(ip) => match ip.segments()[0] {
                s if s & 0xffc0 == 0xfe80 || s & 0xfe00 == 0xfc00 => Via::Home,
                _ => Via::Internet,
            },
        }
    }

    /// In words, for the host: "from the internet".
    pub fn words(self) -> &'static str {
        match self {
            Via::Unknown => "",
            Via::ThisPc => "on this PC",
            Via::Home => "from the home network",
            Via::Private => "over a private network",
            Via::Internet => "from the internet",
        }
    }
}

/// A player as the roster lists them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Member {
    pub id: u8,
    pub name: String,
    /// A test player (steered by keys, or repeating someone), not a game.
    pub test: bool,
    pub via: Via,
}

/// Why a server turns a player away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Refusal {
    Full = 1,
    /// The two ends speak different versions.
    Version = 2,
    /// A test player, and the host does not let test players in.
    TestOff = 3,
}

/// The host's world, for everyone in the session: the game's clock and
/// its weather (two weather types, by the game's own names for them as
/// hashes, and how far it is from the first to the second, 0 to 1).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WorldState {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub weather: u32,
    pub weather_next: u32,
    pub weather_mix: f32,
}

impl WorldState {
    /// The clock as seconds since midnight.
    pub fn seconds(&self) -> i32 {
        i32::from(self.hour) * 3600 + i32::from(self.minute) * 60 + i32::from(self.second)
    }

    /// How far this clock is from `other`'s, in seconds, the short way
    /// round midnight.
    pub fn clock_apart(&self, other: &WorldState) -> i32 {
        let apart = (self.seconds() - other.seconds()).rem_euclid(86_400);
        apart.min(86_400 - apart)
    }
}

/// The body of one packet.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// A player asks in. `cookie` is what the server's [`Message::Challenge`]
    /// gave this player (0 at first): it shows the player really is at the
    /// address the packet names.
    Hello {
        version: u8,
        name: String,
        cookie: u64,
        /// A test player, not a game.
        test: bool,
    },
    /// The server's answer to a first `Hello`: ask again with this.
    Challenge(u64),
    /// The server takes the player in under `id`.
    Welcome { id: u8, max_players: u8 },
    Refused(Refusal),
    /// A player's own state, to the server.
    State(PlayerState),
    /// Other players' states, from the server.
    Peers(Vec<(u8, PlayerState)>),
    /// Everyone in the session, from the server.
    Roster(Vec<Member>),
    /// A player leaves.
    Bye,
    /// A player's clock, sent back as it came in [`Message::Pong`].
    Ping(u32),
    Pong(u32),
    /// The host's world as it is now (its clock, its weather): from the
    /// host's game to the server, and from the server to everyone else.
    World(WorldState),
    /// The people of the host's world near the host, each with a number
    /// that stays theirs while they are there: from the host's game to the
    /// server, and from the server to everyone else. No more than
    /// [`CROWD_AT_ONCE`] in one message.
    Crowd(Vec<(u16, PlayerState)>),
    /// A hit: damage one player's game saw done to another's stand-in.
    /// From the game that saw it, `other` is the player hit; passed on to
    /// that player, `other` is who dealt it. `seq` numbers the hits of the
    /// one who dealt them: a hit is sent a few times and counted once.
    Hit { other: u8, seq: u32, amount: u16 },
    /// A hit on one of the host's people, seen by a joined player's game
    /// on its stand-in for them: for the host's game, which does it to the
    /// one themselves. `number` is theirs among the host's people, `check`
    /// tells that it is still the same one (their model, in short). From
    /// the game that saw it `other` is nothing; passed on to the host it is
    /// who dealt it. Numbered and sent as a hit on a player is.
    CrowdHit {
        other: u8,
        number: u16,
        check: u32,
        seq: u32,
        amount: u16,
    },
    /// A player asks what story the host shares.
    StoryAsk,
    /// The story the host shares: its id and size in bytes (0: none).
    StoryIs { id: [u8; 16], size: u32 },
    /// A player asks for part `index` of the story `id`.
    StoryGet { id: [u8; 16], index: u32 },
    /// Part `index` of the story `id`.
    StoryPart {
        id: [u8; 16],
        index: u32,
        bytes: Vec<u8>,
    },
}

const HELLO: u8 = 1;
const WELCOME: u8 = 2;
const REFUSED: u8 = 3;
const STATE: u8 = 4;
const PEERS: u8 = 5;
const ROSTER: u8 = 6;
const BYE: u8 = 7;
const PING: u8 = 8;
const PONG: u8 = 9;
const CHALLENGE: u8 = 10;
const WORLD: u8 = 15;
const HIT: u8 = 16;
const CROWD: u8 = 17;
const CROWD_HIT: u8 = 18;
/// How many of the host's people one message tells of.
pub const CROWD_AT_ONCE: usize = 10;
const STORY_ASK: u8 = 11;
const STORY_IS: u8 = 12;
const STORY_GET: u8 = 13;
const STORY_PART: u8 = 14;

struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend(v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend(v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend(v.to_le_bytes());
    }
    fn vector(&mut self, v: [f32; 3]) {
        for c in v {
            self.f32(c);
        }
    }
    fn name(&mut self, name: &str) {
        let name = clean_name(name);
        self.u8(name.len() as u8);
        self.0.extend(name.as_bytes());
    }
    fn state(&mut self, s: &PlayerState) {
        self.u32(s.time);
        self.u16(s.flags);
        self.u8(s.gait as u8);
        self.vector(s.position);
        self.vector(s.velocity);
        self.f32(s.heading);
        self.u16(s.health);
        self.u64(s.model);
        self.u32(s.weapon);
        self.u32(s.outfit);
        if s.has(flag::AIMING) {
            self.vector(s.aim);
        }
        if s.has(flag::IN_VEHICLE) {
            self.u64(s.vehicle.model);
            self.vector(s.vehicle.position);
            self.vector(s.vehicle.rotation);
            self.vector(s.vehicle.velocity);
            self.u8(s.vehicle.seat as u8);
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
    fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_le_bytes)
    }
    /// A number that is one: not a NaN, not infinite.
    fn f32(&mut self) -> Option<f32> {
        self.take().map(f32::from_le_bytes).filter(|v| v.is_finite())
    }
    fn vector(&mut self) -> Option<[f32; 3]> {
        Some([self.f32()?, self.f32()?, self.f32()?])
    }
    fn name(&mut self) -> Option<String> {
        let len = usize::from(self.u8()?);
        if len > MAX_NAME || len > self.0.len() {
            return None;
        }
        let (bytes, rest) = self.0.split_at(len);
        self.0 = rest;
        Some(clean_name(std::str::from_utf8(bytes).ok()?))
    }
    fn state(&mut self) -> Option<PlayerState> {
        let mut s = PlayerState {
            time: self.u32()?,
            flags: self.u16()?,
            gait: Gait::from_byte(self.u8()?),
            position: self.vector()?,
            velocity: self.vector()?,
            heading: self.f32()?,
            health: self.u16()?,
            model: self.u64()?,
            weapon: self.u32()?,
            outfit: self.u32()?,
            ..PlayerState::default()
        };
        if s.has(flag::AIMING) {
            s.aim = self.vector()?;
        }
        if s.has(flag::IN_VEHICLE) {
            s.vehicle = VehicleState {
                model: self.u64()?,
                position: self.vector()?,
                rotation: self.vector()?,
                velocity: self.vector()?,
                seat: self.u8()? as i8,
            };
        }
        Some(s)
    }
}

/// A name as it is shown: printable, no more than [`MAX_NAME`] bytes, and
/// never empty.
pub fn clean_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > MAX_NAME {
            break;
        }
        out.push(c);
    }
    if out.is_empty() {
        out.push_str("Player");
    }
    out
}

impl Message {
    /// The kind byte of the packet's header, and the body.
    pub fn encode(&self) -> (u8, Vec<u8>) {
        let mut w = Writer(Vec::with_capacity(96));
        let kind = match self {
            Message::Hello {
                version,
                name,
                cookie,
                test,
            } => {
                w.u8(*version);
                w.name(name);
                w.u64(*cookie);
                w.u8(u8::from(*test));
                HELLO
            }
            Message::Challenge(cookie) => {
                w.u64(*cookie);
                CHALLENGE
            }
            Message::Welcome { id, max_players } => {
                w.u8(*id);
                w.u8(*max_players);
                WELCOME
            }
            Message::Refused(why) => {
                w.u8(*why as u8);
                REFUSED
            }
            Message::State(s) => {
                w.state(s);
                STATE
            }
            Message::Peers(peers) => {
                w.u8(peers.len().min(MAX_PLAYERS) as u8);
                for (id, s) in peers.iter().take(MAX_PLAYERS) {
                    w.u8(*id);
                    w.state(s);
                }
                PEERS
            }
            Message::Roster(members) => {
                w.u8(members.len().min(MAX_PLAYERS) as u8);
                for m in members.iter().take(MAX_PLAYERS) {
                    w.u8(m.id);
                    w.u8(u8::from(m.test) | (m.via as u8) << 1);
                    w.name(&m.name);
                }
                ROSTER
            }
            Message::Bye => BYE,
            Message::Ping(t) => {
                w.u32(*t);
                PING
            }
            Message::Pong(t) => {
                w.u32(*t);
                PONG
            }
            Message::World(world) => {
                w.u8(world.hour);
                w.u8(world.minute);
                w.u8(world.second);
                w.u32(world.weather);
                w.u32(world.weather_next);
                w.f32(world.weather_mix);
                WORLD
            }
            Message::Crowd(people) => {
                w.u8(people.len().min(CROWD_AT_ONCE) as u8);
                for (number, state) in people.iter().take(CROWD_AT_ONCE) {
                    w.u16(*number);
                    w.state(state);
                }
                CROWD
            }
            Message::Hit { other, seq, amount } => {
                w.u8(*other);
                w.u32(*seq);
                w.u16(*amount);
                HIT
            }
            Message::CrowdHit {
                other,
                number,
                check,
                seq,
                amount,
            } => {
                w.u8(*other);
                w.u16(*number);
                w.u32(*check);
                w.u32(*seq);
                w.u16(*amount);
                CROWD_HIT
            }
            Message::StoryAsk => STORY_ASK,
            Message::StoryIs { id, size } => {
                w.0.extend(id);
                w.u32(*size);
                STORY_IS
            }
            Message::StoryGet { id, index } => {
                w.0.extend(id);
                w.u32(*index);
                STORY_GET
            }
            Message::StoryPart { id, index, bytes } => {
                w.0.extend(id);
                w.u32(*index);
                w.0.extend(&bytes[..bytes.len().min(crate::story::PART)]);
                STORY_PART
            }
        };
        (kind, w.0)
    }

    /// The message of a packet of `kind` with `body`; `None` if it is not
    /// one (cut short, a number that is none, an unknown kind).
    pub fn decode(kind: u8, body: &[u8]) -> Option<Message> {
        let mut r = Reader(body);
        Some(match kind {
            HELLO => {
                let version = r.u8()?;
                // Another version's asking may be laid out otherwise: only
                // its version is taken, for the answer that says so.
                if version != VERSION {
                    return Some(Message::Hello {
                        version,
                        name: String::new(),
                        cookie: 0,
                        test: false,
                    });
                }
                Message::Hello {
                    version,
                    name: r.name()?,
                    cookie: r.u64()?,
                    test: r.u8()? & 1 != 0,
                }
            }
            CHALLENGE => Message::Challenge(r.u64()?),
            WELCOME => Message::Welcome {
                id: r.u8()?,
                max_players: r.u8()?,
            },
            REFUSED => Message::Refused(match r.u8()? {
                1 => Refusal::Full,
                3 => Refusal::TestOff,
                _ => Refusal::Version,
            }),
            STATE => Message::State(r.state()?),
            PEERS => {
                let n = usize::from(r.u8()?);
                if n > MAX_PLAYERS {
                    return None;
                }
                let mut peers = Vec::with_capacity(n);
                for _ in 0..n {
                    peers.push((r.u8()?, r.state()?));
                }
                Message::Peers(peers)
            }
            ROSTER => {
                let n = usize::from(r.u8()?);
                if n > MAX_PLAYERS {
                    return None;
                }
                let mut members = Vec::with_capacity(n);
                for _ in 0..n {
                    let (id, marks) = (r.u8()?, r.u8()?);
                    members.push(Member {
                        id,
                        name: r.name()?,
                        test: marks & 1 != 0,
                        via: Via::from_byte(marks >> 1),
                    });
                }
                Message::Roster(members)
            }
            BYE => Message::Bye,
            PING => Message::Ping(r.u32()?),
            PONG => Message::Pong(r.u32()?),
            WORLD => {
                let world = WorldState {
                    hour: r.u8()?,
                    minute: r.u8()?,
                    second: r.u8()?,
                    weather: r.u32()?,
                    weather_next: r.u32()?,
                    weather_mix: r.f32()?,
                };
                if world.hour > 23 || world.minute > 59 || world.second > 59 || !(0.0..=1.0).contains(&world.weather_mix) {
                    return None;
                }
                Message::World(world)
            }
            CROWD => {
                let n = usize::from(r.u8()?);
                if n > CROWD_AT_ONCE {
                    return None;
                }
                let mut people = Vec::with_capacity(n);
                for _ in 0..n {
                    people.push((r.u16()?, r.state()?));
                }
                Message::Crowd(people)
            }
            HIT => Message::Hit {
                other: r.u8()?,
                seq: r.u32()?,
                amount: r.u16()?,
            },
            CROWD_HIT => Message::CrowdHit {
                other: r.u8()?,
                number: r.u16()?,
                check: r.u32()?,
                seq: r.u32()?,
                amount: r.u16()?,
            },
            STORY_ASK => Message::StoryAsk,
            STORY_IS => Message::StoryIs {
                id: r.take()?,
                size: r.u32()?,
            },
            STORY_GET => Message::StoryGet {
                id: r.take()?,
                index: r.u32()?,
            },
            STORY_PART => {
                let (id, index) = (r.take()?, r.u32()?);
                if r.0.len() > crate::story::PART {
                    return None;
                }
                Message::StoryPart {
                    id,
                    index,
                    bytes: r.0.to_vec(),
                }
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(m: Message) {
        let (kind, body) = m.encode();
        assert_eq!(Message::decode(kind, &body), Some(m));
    }

    #[test]
    fn the_hosts_world_comes_back_as_sent_and_a_clock_that_is_none_is_refused() {
        let world = WorldState {
            hour: 23,
            minute: 59,
            second: 30,
            weather: 0x97aa_0a79,
            weather_next: 0x36a8_3d84,
            weather_mix: 0.25,
        };
        round(Message::World(world));
        round(Message::Hit { other: 3, seq: 0xfff0_0001, amount: 34 });
        round(Message::CrowdHit {
            other: 2,
            number: 311,
            check: 0x3f95_9856,
            seq: 77,
            amount: 120,
        });
        // The host's people: as many as one message takes, each as a
        // player's state is; with them all in vehicles it still fits.
        let people: Vec<(u16, PlayerState)> = (0..CROWD_AT_ONCE as u16).map(|n| (n * 7, driving())).collect();
        let (_, body) = Message::Crowd(people.clone()).encode();
        assert!(body.len() + crate::seal::HEADER + crate::seal::TAG <= crate::seal::MAX_PACKET, "{}", body.len());
        round(Message::Crowd(people));
        round(Message::Crowd(Vec::new()));
        let (kind, mut body) = Message::World(world).encode();
        body[0] = 24;
        assert_eq!(Message::decode(kind, &body), None);
        // Half a minute to midnight and half a minute past are a minute apart.
        let past = WorldState { hour: 0, minute: 0, second: 30, ..world };
        assert_eq!(world.clock_apart(&past), 60);
        assert_eq!(past.clock_apart(&world), 60);
    }

    #[test]
    fn the_storys_messages_come_back_as_sent() {
        round(Message::StoryAsk);
        round(Message::StoryIs { id: [7; 16], size: 377_296 });
        round(Message::StoryGet { id: [7; 16], index: 368 });
        round(Message::StoryPart {
            id: [7; 16],
            index: 368,
            bytes: vec![9; crate::story::PART],
        });
        round(Message::StoryPart { id: [7; 16], index: 0, bytes: Vec::new() });
        // A part larger than parts are is none.
        let (kind, mut body) = Message::StoryPart { id: [7; 16], index: 1, bytes: vec![1; 8] }.encode();
        body.extend(vec![0u8; crate::story::PART]);
        assert_eq!(Message::decode(kind, &body), None);
    }

    fn driving() -> PlayerState {
        PlayerState {
            time: 123_456,
            flags: flag::IN_VEHICLE | flag::AIMING,
            gait: Gait::Still,
            position: [-2174.5, -5767.25, 6.0],
            velocity: [12.0, -3.5, 0.25],
            heading: 271.5,
            health: 200,
            model: 0x6b13_b6b4_3f95_9856,
            weapon: 0xdead_beef,
            outfit: 0x0bad_cafe,
            aim: [1.0, 2.0, 3.0],
            vehicle: VehicleState {
                model: 0x1122_3344_5566_7788,
                position: [-2174.0, -5767.0, 5.5],
                rotation: [1.5, -2.0, 271.0],
                velocity: [12.0, -3.5, 0.0],
                seat: -1,
            },
        }
    }

    #[test]
    fn every_message_comes_back_as_it_went() {
        round(Message::Hello {
            version: VERSION,
            name: "Sam".into(),
            cookie: 0x0123_4567_89ab_cdef,
            test: true,
        });
        round(Message::Refused(Refusal::TestOff));
        round(Message::Challenge(42));
        round(Message::Welcome {
            id: 3,
            max_players: 16,
        });
        round(Message::Refused(Refusal::Full));
        round(Message::State(driving()));
        round(Message::State(PlayerState {
            gait: Gait::Sprint,
            flags: flag::JUMPING,
            ..PlayerState::default()
        }));
        round(Message::Peers(vec![
            (0, driving()),
            (5, PlayerState::default()),
        ]));
        round(Message::Roster(vec![
            Member {
                id: 0,
                name: "Anna".into(),
                test: false,
                via: Via::ThisPc,
            },
            Member {
                id: 1,
                name: "Mo".into(),
                test: true,
                via: Via::Internet,
            },
        ]));
        round(Message::Bye);
        round(Message::Ping(77));
        round(Message::Pong(77));
    }

    #[test]
    fn a_state_on_foot_is_53_bytes_and_one_driving_and_aiming_110() {
        assert_eq!(Message::State(PlayerState::default()).encode().1.len(), 53);
        assert_eq!(Message::State(driving()).encode().1.len(), 53 + 12 + 45);
    }

    #[test]
    fn what_is_not_a_message_is_refused() {
        let (kind, body) = Message::State(driving()).encode();
        for cut in 0..body.len() {
            assert_eq!(Message::decode(kind, &body[..cut]), None, "cut at {cut}");
        }
        // A position that is no number.
        let mut bad = body.clone();
        bad[7..11].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(Message::decode(kind, &bad), None);
        assert_eq!(Message::decode(200, &body), None);
        // More peers than a session holds.
        assert_eq!(Message::decode(PEERS, &[17]), None);
    }

    #[test]
    fn where_a_player_comes_from_is_told_by_their_address() {
        for (address, via) in [
            ("127.0.0.1", Via::ThisPc),
            ("192.168.1.201", Via::Home),
            ("10.0.0.7", Via::Home),
            ("100.101.102.103", Via::Private),
            ("203.0.113.9", Via::Internet),
            ("::1", Via::ThisPc),
            ("fe80::1", Via::Home),
            ("2001:db8::1", Via::Internet),
            ("::ffff:192.168.1.5", Via::Home),
        ] {
            assert_eq!(Via::of(address.parse().unwrap()), via, "{address}");
        }
        assert_eq!(Via::Internet.words(), "from the internet");
    }

    #[test]
    fn another_versions_asking_is_still_read_for_its_version() {
        // Version 1 had no test mark at the end: its body is one byte short.
        let mut body = vec![1u8, 4];
        body.extend(b"Anna");
        body.extend(7u64.to_le_bytes());
        let Some(Message::Hello { version, .. }) = Message::decode(HELLO, &body) else {
            panic!("not read");
        };
        assert_eq!(version, 1);
    }

    #[test]
    fn names_are_made_showable() {
        assert_eq!(clean_name("  Anna \n"), "Anna");
        assert_eq!(clean_name(""), "Player");
        assert_eq!(clean_name("a\u{7}b"), "ab");
        let long = clean_name(&"é".repeat(40));
        assert!(long.len() <= MAX_NAME && long.chars().all(|c| c == 'é'));
    }
}
