//! xmem online: story mode, shared. Each player runs their own game; the
//! layer shows the others in it. This crate is everything of that which is
//! not the game: what travels ([`proto`]), how it is kept private
//! ([`seal`]), the session server one player hosts ([`server`]), each
//! player's end of it ([`client`]), and the one session of this process
//! (the functions here), which the game side feeds and reads and the menu
//! starts and stops.
//!
//! The title itself is not given a network by any of this: these are the
//! layer's own sockets, to the server the players chose.

pub mod client;
pub mod proto;
pub mod router;
pub mod seal;
pub mod server;
pub mod story;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub use client::{Phase, View};
pub use proto::{Gait, Member, PlayerState, VehicleState, Via, WorldState, flag};

/// What the project is called, where a player reads it: the app's window,
/// its notices, the icon. (The program's files keep the earlier name,
/// SixM.)
pub const NAME: &str = "GTA 6 Co-op";

/// The name as the small tag in the game says it: the game it is in needs
/// no naming there, and the tag is to stay about as wide as the game's
/// clock it sits under.
pub const TAG: &str = "Co-op";

/// What the player chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Off,
    /// Run the session server here and play in it.
    Host,
    /// Play in someone else's session.
    Join,
}

/// The session a player asks for (`run.conf`: `VICTORY_ONLINE_SESSION`,
/// `_SERVER`, `_PORT`, `_NAME`, `_KEY`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub mode: Mode,
    /// Join: the host's address (with a port of its own, if it names one).
    pub server: String,
    /// The session's port: served on by the host, asked at by the others.
    pub port: u16,
    pub name: String,
    /// The session password; the same for everyone in it.
    pub password: String,
    /// Host: ask the home router to let the session in from outside
    /// (`VICTORY_ONLINE_INTERNET=1`; see [`router`]).
    pub internet: bool,
    /// Host: let test players in (`VICTORY_ONLINE_TEST=1`): the ones
    /// steered by keys or repeating someone, for trying the session
    /// without a second game.
    pub test: bool,
    /// The indicator in the game (`VICTORY_ONLINE_INDICATOR`; shown unless
    /// 0): a small sign under the clock of the game's map that says where
    /// the session stands.
    pub indicator: bool,
    /// The host's clock and weather for everyone (`VICTORY_ONLINE_CLOCK`;
    /// on unless 0). Host: the game's clock and weather are told to the
    /// session. Join: this game is set to them.
    pub clock: bool,
    /// One set of people for everyone, the host's (`VICTORY_ONLINE_CROWD=1`;
    /// off unless 1: new and heavy). Host: the people near the host are
    /// told to the session. Join: this game's own people and traffic are
    /// turned off and the host's are shown.
    pub crowd: bool,
    /// The other players on the game's map (`VICTORY_ONLINE_MAP`; on
    /// unless 0).
    pub map: bool,
    /// Fighting between players (`VICTORY_ONLINE_FIGHT`; on unless 0): the
    /// others' stand-ins can be hurt here, which hurts those players; and
    /// what their games see done to this player's stand-in hurts this
    /// player. Off: stand-ins here cannot be hurt, and nothing done
    /// elsewhere hurts this player.
    pub fight: bool,
    /// Join: at the start of the session the player is put beside the host
    /// (`VICTORY_ONLINE_BESIDE`; on unless 0).
    pub beside: bool,
    /// The story (`VICTORY_ONLINE_STORY=1`). Host: those who join may fetch
    /// a copy of the host's saves. Join: the host's story is fetched and
    /// kept ready beside the player's own saves (see [`story`]).
    pub story: bool,
    /// Where the game's saves are (`VICTORY_ONLINE_SAVES`): the folder the
    /// save containers are in. The game side fills it in.
    pub saves: String,
}

/// Whether friends outside the host's home network can get in.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Outside {
    /// Not asked for.
    #[default]
    Off,
    /// The router is being asked.
    Asking,
    /// The router passes the port in; this is the address to give out.
    Open(std::net::IpAddr),
    /// The router passes the port in, but its own outside address is not
    /// one the internet can reach (another router, or the provider, stands
    /// in front).
    NotPublic(std::net::IpAddr),
    /// It did not work, and why.
    Failed(String),
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            mode: Mode::Off,
            server: String::new(),
            port: proto::DEFAULT_PORT,
            name: "Player".into(),
            password: String::new(),
            internet: false,
            test: false,
            indicator: true,
            clock: true,
            crowd: false,
            map: true,
            fight: true,
            beside: true,
            story: false,
            saves: String::new(),
        }
    }
}

impl Settings {
    /// The settings `get` has (a setting's name to its value, if set).
    pub fn from(get: impl Fn(&str) -> Option<String>) -> Settings {
        let text = |name: &str| get(name).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
        let default = Settings::default();
        Settings {
            mode: match text("VICTORY_ONLINE_SESSION").as_deref() {
                Some("host") => Mode::Host,
                Some("join") => Mode::Join,
                _ => Mode::Off,
            },
            server: text("VICTORY_ONLINE_SERVER").unwrap_or_default(),
            port: text("VICTORY_ONLINE_PORT")
                .and_then(|v| v.parse().ok())
                .filter(|p| *p != 0)
                .unwrap_or(default.port),
            // Unnamed for the session: the name the player gave the game.
            name: text("VICTORY_ONLINE_NAME")
                .or_else(|| text("VICTORY_GAMERTAG"))
                .unwrap_or(default.name),
            password: text("VICTORY_ONLINE_KEY").unwrap_or_default(),
            internet: text("VICTORY_ONLINE_INTERNET").as_deref() == Some("1"),
            test: text("VICTORY_ONLINE_TEST").as_deref() == Some("1"),
            indicator: text("VICTORY_ONLINE_INDICATOR").as_deref() != Some("0"),
            clock: text("VICTORY_ONLINE_CLOCK").as_deref() != Some("0"),
            crowd: text("VICTORY_ONLINE_CROWD").as_deref() == Some("1"),
            map: text("VICTORY_ONLINE_MAP").as_deref() != Some("0"),
            fight: text("VICTORY_ONLINE_FIGHT").as_deref() != Some("0"),
            beside: text("VICTORY_ONLINE_BESIDE").as_deref() != Some("0"),
            story: text("VICTORY_ONLINE_STORY").as_deref() == Some("1"),
            saves: text("VICTORY_ONLINE_SAVES").unwrap_or_default(),
        }
    }

    /// The settings in the environment.
    pub fn from_env() -> Settings {
        Settings::from(|name| std::env::var(name).ok())
    }
}

/// Where the session stands, for the menu and the panel.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Status {
    pub mode: Mode,
    pub phase: Phase,
    /// The server asked: its address as resolved.
    pub server: String,
    /// Hosting: the port served on.
    pub port: u16,
    /// Hosting: this PC's address on its home network, for friends there.
    pub home: Option<std::net::Ipv4Addr>,
    /// Hosting: whether friends outside can get in.
    pub outside: Outside,
    /// Hosting: the session has no password.
    pub open_to_all: bool,
    /// The player's own number in the session.
    pub me: Option<u8>,
    pub members: Vec<Member>,
    pub ping_ms: Option<u32>,
    /// What went wrong, in words, if something did.
    pub problem: String,
    /// Where the sharing or fetching of the story stands.
    pub story: StoryStatus,
}

/// Where the story stands in a session: shared by the host, fetched by a
/// player who joined.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum StoryStatus {
    /// Not asked for.
    #[default]
    Off,
    /// Host: those who join get this story (its id, its size in bytes).
    Sharing { id: [u8; 16], bytes: u32 },
    /// Host: there is none to share, and why.
    NothingToShare(String),
    /// Join: the host is being asked.
    Asking,
    /// Join: the host shares none.
    NoneShared,
    /// Join: parts are arriving.
    Getting { got: u32, of: u32 },
    /// Join: fetched and kept ready beside the player's own saves; it is
    /// put in place while the game is closed.
    Ready { id: [u8; 16], from: String },
    /// Join: the host's story is the one in place here.
    InPlace { id: [u8; 16], from: String },
    /// Join: it could not be fetched or kept, and why.
    Failed(String),
}

impl StoryStatus {
    /// One word for programs: `off`, `sharing`, `nothing`, `asking`,
    /// `none`, `getting`, `ready`, `in-place`, `failed`.
    pub fn word(&self) -> &'static str {
        match self {
            StoryStatus::Off => "off",
            StoryStatus::Sharing { .. } => "sharing",
            StoryStatus::NothingToShare(_) => "nothing",
            StoryStatus::Asking => "asking",
            StoryStatus::NoneShared => "none",
            StoryStatus::Getting { .. } => "getting",
            StoryStatus::Ready { .. } => "ready",
            StoryStatus::InPlace { .. } => "in-place",
            StoryStatus::Failed(_) => "failed",
        }
    }

    /// One line for the player; empty when there is nothing to say.
    pub fn line(&self) -> String {
        match self {
            StoryStatus::Off => String::new(),
            StoryStatus::Sharing { bytes, .. } => {
                format!("your story is shared with those who join ({} KB, your newest save)", bytes.div_ceil(1024))
            }
            StoryStatus::NothingToShare(why) => format!("your story is not shared: {why}"),
            StoryStatus::Asking => "asking the host for their story...".into(),
            StoryStatus::NoneShared => "the host does not share their story".into(),
            StoryStatus::Getting { got, of } => {
                format!("getting the host's story: {}%", u64::from(*got) * 100 / u64::from((*of).max(1)))
            }
            StoryStatus::Ready { from, .. } => format!("{from}'s story is here, ready to be put in place"),
            StoryStatus::InPlace { from, .. } => format!("you are in {from}'s story"),
            StoryStatus::Failed(why) => format!("the host's story: {why}"),
        }
    }
}

impl Status {
    /// One line for the player.
    pub fn line(&self) -> String {
        if !self.problem.is_empty() {
            return self.problem.clone();
        }
        let hosting = if self.mode == Mode::Host {
            format!("hosting on port {}, ", self.port)
        } else {
            String::new()
        };
        match self.phase {
            Phase::Off => "offline".into(),
            Phase::Connecting => format!("{hosting}asking {} in...", self.server),
            Phase::Lost => format!("{hosting}lost {}, asking again...", self.server),
            Phase::Refused(proto::Refusal::Full) => "the session is full".into(),
            Phase::Refused(proto::Refusal::Version) => {
                "the host runs another version of xmem online".into()
            }
            Phase::Refused(proto::Refusal::TestOff) => {
                "the host does not let test players in (its Test players switch)".into()
            }
            Phase::Joined => {
                let n = self.members.len().max(1);
                let ping = self.ping_ms.map_or(String::new(), |p| format!(", {p} ms"));
                format!(
                    "{hosting}in session, {n} player{}{ping}",
                    if n == 1 { "" } else { "s" }
                )
            }
        }
    }
}

/// What the indicator in the game says, and how it should look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Indicator {
    pub mood: Mood,
    pub text: String,
}

/// How the indicator's dot is coloured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    /// There, with no session.
    Quiet,
    /// On the way into a session.
    Working,
    /// In a session.
    Good,
    /// Something is wrong (what, the app's window or the menu says).
    Bad,
}

impl Status {
    /// What the indicator in the game says of this, kept as short as the
    /// game's own clock it sits under: the name, and after it the number of
    /// players in the session ("Co-op · 2"), "…" on the way in, "!" when
    /// something is wrong (what, the app's window or the menu says); the
    /// dot's colour says the rest. `always`: say so too when no session is
    /// asked for (the app, which a player has just put into the game),
    /// instead of nothing (the layer's built-in version, which is always
    /// there).
    pub fn indicator(&self, always: bool) -> Option<Indicator> {
        let say = |mood, after: &str| {
            let text = if after.is_empty() { TAG.to_owned() } else { format!("{TAG} \u{b7} {after}") };
            Some(Indicator { mood, text })
        };
        if !self.problem.is_empty() {
            return say(Mood::Bad, "!");
        }
        match self.phase {
            Phase::Off if always => say(Mood::Quiet, ""),
            Phase::Off => None,
            Phase::Connecting | Phase::Lost => say(Mood::Working, "\u{2026}"),
            Phase::Refused(_) => say(Mood::Bad, "!"),
            Phase::Joined => say(Mood::Good, &self.members.len().max(1).to_string()),
        }
    }
}

impl Status {
    /// The names of the others in the session (not the player's own).
    pub fn others(&self) -> Vec<String> {
        self.members
            .iter()
            .filter(|m| Some(m.id) != self.me)
            .map(|m| m.name.clone())
            .collect()
    }
}

/// Whether the indicator in the game is wanted: as the last settings a
/// session was started or ended with said (shown until told otherwise).
static INDICATOR: AtomicBool = AtomicBool::new(true);

/// The settings of the last [`start`].
static LAST: Mutex<Option<Settings>> = Mutex::new(None);

/// Whether the indicator in the game is wanted.
pub fn indicator_wanted() -> bool {
    INDICATOR.load(Ordering::Relaxed)
}

impl Status {
    /// Who is in the session: each name, with what a host should know of
    /// them: a test player, and where they come in from.
    pub fn who(&self) -> String {
        self.members
            .iter()
            .map(|m| {
                let from = if Some(m.id) == self.me { "" } else { m.via.words() };
                match (m.test, from.is_empty()) {
                    (true, true) => format!("{} (test)", m.name),
                    (true, false) => format!("{} (test, {from})", m.name),
                    (false, true) => m.name.clone(),
                    (false, false) => format!("{} ({from})", m.name),
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Hosting: what to tell the friends, in one line; empty otherwise.
    pub fn addresses(&self) -> String {
        if self.mode != Mode::Host {
            return String::new();
        }
        let home = self
            .home
            .map_or_else(|| "this PC's address".to_owned(), |ip| ip.to_string());
        let port = if self.port == proto::DEFAULT_PORT {
            String::new()
        } else {
            format!(", port {}", self.port)
        };
        let outside = match &self.outside {
            Outside::Off => "from outside: off (Open to the internet)".to_owned(),
            Outside::Asking => "from outside: asking the router...".to_owned(),
            Outside::Open(ip) => format!("from outside: {ip}"),
            Outside::NotPublic(ip) => format!(
                "from outside: not reachable (the router's own address, {ip}, is not a public one)"
            ),
            Outside::Failed(why) => format!("from outside: {why}"),
        };
        let lock = if self.open_to_all && matches!(self.outside, Outside::Open(_)) {
            " - SET A PASSWORD"
        } else {
            ""
        };
        format!("Friends join {home}{port} at home; {outside}{lock}")
    }
}

/// How long the router is asked to keep the port open, and how often it is
/// asked again while hosting. A router may give less than it is asked for
/// (one gave 20 minutes of the 2 hours): asked again every 5, the port
/// never runs out under a host.
const LEASE_S: u32 = 7200;
const RENEW: Duration = Duration::from_secs(300);

/// Has the home router let the session in from outside while `stop` is not
/// set, and says in `shared` how that went; takes the port back at the end.
fn keep_open(shared: &Mutex<Shared>, stop: &AtomicBool, port: u16) {
    let say = |outside: Outside| lock(shared).status.outside = outside;
    let Some(gateway) = router::find(Duration::from_secs(3)) else {
        say(Outside::Failed(
            "no router here opens ports for programs (forward the UDP port yourself)".into(),
        ));
        return;
    };
    let Some(here) = gateway
        .address()
        .and_then(router::local_address)
        .or_else(router::home_address)
    else {
        say(Outside::Failed("this PC's address on the home network is not known".into()));
        return;
    };
    loop {
        match gateway.open(port, here, LEASE_S) {
            Ok(()) => say(match gateway.outside_address() {
                Some(ip) if router::is_public(ip) => Outside::Open(ip),
                Some(ip) => Outside::NotPublic(ip),
                None => Outside::Failed("the router did not say its outside address".into()),
            }),
            Err(why) => {
                say(Outside::Failed(why.to_string()));
                return;
            }
        }
        let asked = Instant::now();
        while asked.elapsed() < RENEW {
            if stop.load(Ordering::Relaxed) {
                let _ = gateway.close(port);
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Keeps the story the host shares current while `stop` is not set: the
/// saves in `saves` are packed at the start and again whenever the game
/// has saved; `held` is what the server gives out.
fn keep_story(shared: &Mutex<Shared>, stop: &AtomicBool, held: &server::Shared, saves: &std::path::Path) {
    let mut packed: Option<u64> = None;
    while !stop.load(Ordering::Relaxed) {
        let now = story::signature(saves);
        if packed != Some(now) {
            // A save is written in steps: a moment for it to be whole.
            std::thread::sleep(Duration::from_millis(300));
            let status = match story::Story::pack(saves) {
                Ok(Some(story)) => {
                    let status = StoryStatus::Sharing {
                        id: story.id,
                        bytes: story.bytes.len() as u32,
                    };
                    *lock(held) = Some(Arc::new(story));
                    packed = Some(story::signature(saves));
                    status
                }
                Ok(None) => {
                    *lock(held) = None;
                    packed = Some(now);
                    StoryStatus::NothingToShare("there is no save yet".into())
                }
                Err(e) => StoryStatus::NothingToShare(format!("the saves could not be read: {e}")),
            };
            lock(shared).status.story = status;
        }
        for _ in 0..30 {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

struct Shared {
    /// Host: this game's world, to be told to the session; `None` when
    /// there is nothing new to tell.
    world_out: Option<WorldState>,
    /// Host: the people of this game's world, to be told likewise.
    crowd_out: Option<Vec<(u16, PlayerState)>>,
    local: Option<PlayerState>,
    client: Option<client::Client>,
    status: Status,
}

struct Session {
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    server: Option<std::thread::JoinHandle<()>>,
    client: std::thread::JoinHandle<()>,
    /// Set once the client has found the server's address: from then on
    /// its thread ends within a moment of being told to.
    found: Arc<AtomicBool>,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
/// Why the session last asked for did not start; empty if it did.
static PROBLEM: Mutex<String> = Mutex::new(String::new());

/// This process's clock, in ms.
pub fn clock_ms() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts the session `settings` ask for, ending the one that runs. With
/// [`Mode::Off`] it only ends it. Why it did not start, if it did not, is
/// also kept for [`status`].
pub fn start(settings: &Settings) -> Result<(), String> {
    INDICATOR.store(settings.indicator, Ordering::Relaxed);
    // The indicator alone turned on or off: the session goes on as it is.
    let same_session = lock(&LAST).as_ref().is_some_and(|was| {
        let mut was = was.clone();
        was.indicator = settings.indicator;
        was == *settings
    });
    if same_session {
        *lock(&LAST) = Some(settings.clone());
        return Ok(());
    }
    let result = begin(settings);
    *lock(&LAST) = Some(settings.clone());
    *lock(&PROBLEM) = result.as_ref().err().cloned().unwrap_or_default();
    result
}

fn begin(settings: &Settings) -> Result<(), String> {
    stop();
    if settings.mode == Mode::Off {
        return Ok(());
    }
    let stop_flag = Arc::new(AtomicBool::new(false));
    let mut server_thread = None;
    let shared_story = server::Shared::default();
    let server = match settings.mode {
        Mode::Host => {
            let mut server =
                server::Server::bind(("0.0.0.0", settings.port), &settings.password, proto::MAX_PLAYERS)
                    .map_err(|e| format!("port {} could not be opened: {e}", settings.port))?;
            server.log_to(|line| eprintln!("VIctory: online: {line}"));
            server.allow_test_players(settings.test);
            server.share(Arc::clone(&shared_story));
            let stop = Arc::clone(&stop_flag);
            let thread = std::thread::Builder::new()
                .name("online server".into())
                .spawn(move || server.run(&stop))
                .map_err(|e| format!("no thread for the session server: {e}"))?;
            server_thread = Some(thread);
            format!("127.0.0.1:{}", settings.port)
        }
        _ if settings.server.is_empty() => {
            return Err("to join, set the host's address".into());
        }
        // The port is its own setting; an address that names one keeps it.
        _ if settings.server.contains(':') => settings.server.clone(),
        _ => format!("{}:{}", settings.server, settings.port),
    };
    let shared = Arc::new(Mutex::new(Shared {
        world_out: None,
        crowd_out: None,
        local: None,
        status: Status {
            mode: settings.mode,
            phase: Phase::Connecting,
            server: server.clone(),
            port: settings.port,
            home: (settings.mode == Mode::Host)
                .then(router::home_address)
                .flatten(),
            outside: if settings.mode == Mode::Host && settings.internet {
                Outside::Asking
            } else {
                Outside::Off
            },
            open_to_all: settings.password.is_empty(),
            story: match (settings.story, settings.mode, settings.saves.is_empty()) {
                (false, _, _) => StoryStatus::Off,
                (true, Mode::Host, true) => {
                    StoryStatus::NothingToShare("the game's saves were not found".into())
                }
                (true, _, true) => StoryStatus::Failed("the game's saves were not found here".into()),
                (true, Mode::Host, false) => StoryStatus::NothingToShare("looking at the saves...".into()),
                (true, _, false) => StoryStatus::Asking,
            },
            ..Status::default()
        },
        client: None,
    }));
    let saves = (settings.story && !settings.saves.is_empty()).then(|| std::path::PathBuf::from(&settings.saves));
    if settings.mode == Mode::Host
        && let Some(saves) = saves.clone()
    {
        // The story those who join get: the newest saves, packed again
        // whenever the game has saved.
        let (for_story, stop, held) = (Arc::clone(&shared), Arc::clone(&stop_flag), Arc::clone(&shared_story));
        let _ = std::thread::Builder::new()
            .name("online story".into())
            .spawn(move || keep_story(&for_story, &stop, &held, &saves));
    }
    if settings.mode == Mode::Host && settings.internet {
        // On a thread of its own, left to end by itself: asking the router
        // takes seconds, and it takes the port back when the session stops.
        let (for_router, stop, port) = (Arc::clone(&shared), Arc::clone(&stop_flag), settings.port);
        let _ = std::thread::Builder::new()
            .name("online router".into())
            .spawn(move || keep_open(&for_router, &stop, port));
    }
    let found = Arc::new(AtomicBool::new(false));
    let (for_thread, stop, found_flag) =
        (Arc::clone(&shared), Arc::clone(&stop_flag), Arc::clone(&found));
    let (name, password) = (settings.name.clone(), settings.password.clone());
    // Join: the host's story is asked for, to be kept beside these saves.
    let wanted_story = if settings.mode == Mode::Join { saves } else { None };
    let client = std::thread::Builder::new()
        .name("online client".into())
        .spawn(move || {
            // The address may be a name, and looking a name up can take
            // seconds: done here, never on the thread that asked (the
            // game's own, which draws). A name that is not found is asked
            // again every few seconds; the status says why meanwhile.
            loop {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                match client::Client::connect(&server, &name, &password) {
                    Ok(mut client) => {
                        if let Some(saves) = &wanted_story {
                            client.want_story(story::in_place(saves).map(|record| record.id));
                        }
                        let mut shared = lock(&for_thread);
                        shared.status.problem.clear();
                        shared.status.server = client.server().to_string();
                        shared.client = Some(client);
                        break;
                    }
                    Err(e) => {
                        lock(&for_thread).status.problem = format!("{server}: {e}");
                        for _ in 0..30 {
                            if stop.load(Ordering::Relaxed) {
                                return;
                            }
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            }
            found_flag.store(true, Ordering::Relaxed);
            // The story last kept ready, so that it is written once.
            let mut kept: Option<[u8; 16]> = None;
            while !stop.load(Ordering::Relaxed) {
                let mut arrived = None;
                {
                    let mut shared = lock(&for_thread);
                    let shared = &mut *shared;
                    if let Some(client) = shared.client.as_mut() {
                        client.turn(clock_ms(), shared.local.as_ref());
                        if let Some(world) = shared.world_out.take() {
                            client.tell_world(&world);
                        }
                        if let Some(people) = shared.crowd_out.take() {
                            client.tell_crowd(&people, clock_ms());
                        }
                        shared.status.phase = client.phase;
                        shared.status.me = client.id;
                        shared.status.ping_ms = client.ping_ms;
                        shared.status.members.clone_from(&client.roster);
                        if let Some(saves) = &wanted_story {
                            // Whose story it is: the host, the first in.
                            let from = client
                                .roster
                                .iter()
                                .min_by_key(|m| m.id)
                                .map_or_else(|| "the host".to_owned(), |m| m.name.clone());
                            match &client.story {
                                client::Fetch::Off => {}
                                client::Fetch::Asking => shared.status.story = StoryStatus::Asking,
                                client::Fetch::NoneShared => shared.status.story = StoryStatus::NoneShared,
                                client::Fetch::Same(id) => {
                                    let from = story::in_place(saves).map_or(from, |record| record.name);
                                    shared.status.story = StoryStatus::InPlace { id: *id, from };
                                }
                                client::Fetch::Getting { got, of } => {
                                    shared.status.story = StoryStatus::Getting { got: *got, of: *of };
                                }
                                client::Fetch::Ready(story) if kept != Some(story.id) => {
                                    arrived = Some((Arc::clone(story), from, saves.clone()));
                                }
                                client::Fetch::Ready(_) => {}
                            }
                        }
                    }
                }
                // Written with the session's lock let go: the game's own
                // thread asks the session things all the while.
                if let Some((story, from, saves)) = arrived {
                    kept = Some(story.id);
                    let result = story::keep_ready(&saves, &from, &story);
                    lock(&for_thread).status.story = match result {
                        Ok(()) => StoryStatus::Ready { id: story.id, from },
                        Err(e) => StoryStatus::Failed(format!("it could not be kept beside the saves: {e}")),
                    };
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            if let Some(client) = lock(&for_thread).client.as_mut() {
                client.bye();
            }
        })
        .map_err(|e| {
            stop_flag.store(true, Ordering::Relaxed);
            format!("no thread for the session: {e}")
        })?;
    *lock(&SESSION) = Some(Session {
        shared,
        stop: stop_flag,
        server: server_thread,
        client,
        found,
    });
    Ok(())
}

/// Ends the session, telling the server. Does not wait for a client that is
/// still looking its server's name up: that one ends by itself.
pub fn stop() {
    // Whatever is asked for next starts anew.
    *lock(&LAST) = None;
    let Some(session) = lock(&SESSION).take() else {
        return;
    };
    session.stop.store(true, Ordering::Relaxed);
    // The client first: its goodbye needs the server (if it is ours) alive.
    if session.found.load(Ordering::Relaxed) {
        let _ = session.client.join();
    }
    if let Some(server) = session.server {
        let _ = server.join();
    }
}

/// Whether a session runs (in whatever phase).
pub fn active() -> bool {
    lock(&SESSION).is_some()
}

/// The player's own state, from the game; sent on by the session.
pub fn set_local(state: PlayerState) {
    if let Some(session) = lock(&SESSION).as_ref() {
        lock(&session.shared).local = Some(state);
    }
}

/// What the session asks of the game about the world's clock and weather.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WorldPart {
    /// Nothing: no session, or the setting is off.
    None,
    /// Hosting: the game's own world is to be told ([`tell_world`]).
    Tell,
    /// Joined: the game is to be set to the host's world, if it is known
    /// and fresh.
    Follow(Option<WorldState>),
}

/// The host's world goes stale after this long without word of it.
const WORLD_FRESH_MS: f64 = 5_000.0;

/// What the game is to do about the world's clock and weather now.
pub fn world_part() -> WorldPart {
    let wanted = lock(&LAST).as_ref().map(|s| (s.mode, s.clock));
    let Some(session) = lock(&SESSION).as_ref().map(|s| Arc::clone(&s.shared)) else {
        return WorldPart::None;
    };
    match wanted {
        Some((Mode::Host, true)) => WorldPart::Tell,
        Some((Mode::Join, true)) => {
            let shared = lock(&session);
            let now = clock_ms();
            WorldPart::Follow(
                shared
                    .client
                    .as_ref()
                    .and_then(|c| c.world)
                    .filter(|(_, heard)| now - heard < WORLD_FRESH_MS)
                    .map(|(world, _)| world),
            )
        }
        _ => WorldPart::None,
    }
}

/// What the session asks of the game about the people of the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrowdPart {
    /// Nothing: no session, or the setting is off.
    None,
    /// Hosting: the people near the player are to be told ([`tell_crowd`]).
    Tell,
    /// Joined: this game's own people are to be turned off and the host's
    /// shown ([`crowd_views`]).
    Follow,
}

/// What the game is to do about the people of the world now.
pub fn crowd_part() -> CrowdPart {
    match lock(&LAST).as_ref().map(|s| (s.mode, s.crowd)) {
        Some((Mode::Host, true)) => CrowdPart::Tell,
        Some((Mode::Join, true)) => CrowdPart::Follow,
        _ => CrowdPart::None,
    }
}

/// Hosting: the people near the player as they are now, for the session
/// to tell.
pub fn tell_crowd(people: Vec<(u16, PlayerState)>) {
    if let Some(session) = lock(&SESSION).as_ref() {
        lock(&session.shared).crowd_out = Some(people);
    }
}

/// Joined: the host's people as the game is to show them now.
pub fn crowd_views() -> Vec<(u16, PlayerState)> {
    let Some(shared) = lock(&SESSION).as_ref().map(|s| Arc::clone(&s.shared)) else {
        return Vec::new();
    };
    let shared = lock(&shared);
    shared
        .client
        .as_ref()
        .map_or_else(Vec::new, |c| c.crowd_views(clock_ms()))
}

/// Whether the others are to be shown on the game's map.
pub fn map_wanted() -> bool {
    lock(&LAST).as_ref().is_some_and(|s| s.mode != Mode::Off && s.map)
}

/// Whether players can hurt each other, as this player has it set.
pub fn fight_wanted() -> bool {
    lock(&LAST).as_ref().is_some_and(|s| s.mode != Mode::Off && s.fight)
}

/// This game saw `amount` of damage done to the stand-in of player `to`.
pub fn add_hit(to: u8, amount: u16) {
    if let Some(session) = lock(&SESSION).as_ref()
        && let Some(client) = lock(&session.shared).client.as_mut()
    {
        client.hit(to, amount);
    }
}

/// This game saw `amount` of damage done to its stand-in for one of the
/// host's people (`number` among them; `check` their model in short).
pub fn add_crowd_hit(number: u16, check: u32, amount: u16) {
    if let Some(session) = lock(&SESSION).as_ref()
        && let Some(client) = lock(&session.shared).client.as_mut()
    {
        client.crowd_hit(number, check, amount);
    }
}

/// Hosting: the hits on this game's people that joined players' games saw
/// since last asked: (the player who dealt it, the one hit, the check, how
/// much).
pub fn take_crowd_hits() -> Vec<(u8, u16, u32, u16)> {
    let Some(session) = lock(&SESSION).as_ref().map(|s| Arc::clone(&s.shared)) else {
        return Vec::new();
    };
    let mut shared = lock(&session);
    shared.client.as_mut().map_or_else(Vec::new, client::Client::take_crowd_damage)
}

/// The damage other players' games dealt this player since last asked:
/// (who dealt it, how much).
pub fn take_hits() -> Vec<(String, u16)> {
    let Some(session) = lock(&SESSION).as_ref().map(|s| Arc::clone(&s.shared)) else {
        return Vec::new();
    };
    let mut shared = lock(&session);
    let Some(client) = shared.client.as_mut() else {
        return Vec::new();
    };
    let hits = client.take_damage();
    hits.into_iter()
        .map(|(from, amount)| {
            let name = client
                .roster
                .iter()
                .find(|m| m.id == from)
                .map_or_else(|| format!("Player {}", from + 1), |m| m.name.clone());
            (name, amount)
        })
        .collect()
}

/// Whether the game is to put its player beside the host at the start of
/// the session: joined (not hosting), and the setting is on.
pub fn beside_the_host() -> bool {
    lock(&LAST).as_ref().is_some_and(|s| s.mode == Mode::Join && s.beside)
}

/// Hosting: the game's world as it is now, for the session to tell.
pub fn tell_world(world: WorldState) {
    if let Some(session) = lock(&SESSION).as_ref() {
        lock(&session.shared).world_out = Some(world);
    }
}

/// The player has no state to send (not in the world).
pub fn clear_local() {
    if let Some(session) = lock(&SESSION).as_ref() {
        lock(&session.shared).local = None;
    }
}

/// The others as the game is to show them now.
pub fn views() -> Vec<View> {
    let Some(shared) = lock(&SESSION).as_ref().map(|s| Arc::clone(&s.shared)) else {
        return Vec::new();
    };
    let shared = lock(&shared);
    shared
        .client
        .as_ref()
        .map_or_else(Vec::new, |c| c.views(clock_ms()))
}

/// Where the session stands.
pub fn status() -> Status {
    let Some(shared) = lock(&SESSION).as_ref().map(|s| Arc::clone(&s.shared)) else {
        return Status {
            problem: lock(&PROBLEM).clone(),
            ..Status::default()
        };
    };
    let status = lock(&shared).status.clone();
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indicator_says_where_the_session_stands() {
        let member = |id, name: &str| Member {
            id,
            name: name.into(),
            test: false,
            via: Via::ThisPc,
        };
        let mut status = Status::default();
        // No session: nothing for the built-in version, the name from the app.
        assert_eq!(status.indicator(false), None);
        let quiet = status.indicator(true).expect("said");
        assert_eq!((quiet.mood, quiet.text.as_str()), (Mood::Quiet, "Co-op"));
        status.mode = Mode::Host;
        status.phase = Phase::Connecting;
        let working = status.indicator(false).expect("said");
        assert_eq!((working.mood, working.text.as_str()), (Mood::Working, "Co-op \u{b7} \u{2026}"));
        // In a session: how many players are in it, the host's game and a
        // joined one alike.
        status.phase = Phase::Joined;
        status.me = Some(0);
        status.members = vec![member(0, "Ann")];
        let alone = status.indicator(false).expect("said");
        assert_eq!((alone.mood, alone.text.as_str()), (Mood::Good, "Co-op \u{b7} 1"));
        status.members.push(member(1, "Bo"));
        assert_eq!(status.indicator(false).expect("said").text, "Co-op \u{b7} 2");
        assert_eq!(status.others(), ["Bo"]);
        status.mode = Mode::Join;
        assert_eq!(status.indicator(false).expect("said").text, "Co-op \u{b7} 2");
        status.phase = Phase::Lost;
        assert_eq!(status.indicator(false).expect("said").mood, Mood::Working);
        // Something wrong: a mark and the red dot; what it is, the app's
        // window says.
        status.problem = "port 47600 could not be opened".to_owned();
        let bad = status.indicator(false).expect("said");
        assert_eq!((bad.mood, bad.text.as_str()), (Mood::Bad, "Co-op \u{b7} !"));
    }

    #[test]
    fn the_indicator_is_on_unless_set_to_zero() {
        let with = |value: Option<&'static str>| {
            Settings::from(move |name| (name == "VICTORY_ONLINE_INDICATOR").then_some(value?.to_owned()))
        };
        assert!(with(None).indicator);
        assert!(with(Some("1")).indicator);
        assert!(!with(Some("0")).indicator);
    }

    #[test]
    fn settings_come_from_their_names() {
        let get = |name: &str| {
            Some(
                match name {
                    "VICTORY_ONLINE_SESSION" => "join",
                    "VICTORY_ONLINE_SERVER" => " 10.0.0.5:5000 ",
                    "VICTORY_ONLINE_NAME" => "Anna",
                    "VICTORY_ONLINE_KEY" => "pw",
                    _ => return None,
                }
                .to_owned(),
            )
        };
        assert_eq!(
            Settings::from(get),
            Settings {
                mode: Mode::Join,
                server: "10.0.0.5:5000".into(),
                port: proto::DEFAULT_PORT,
                name: "Anna".into(),
                password: "pw".into(),
                internet: false,
                test: false,
                indicator: true,
                clock: true,
                crowd: false,
                map: true,
                fight: true,
                beside: true,
                story: false,
                saves: String::new(),
            }
        );
        let testing = Settings::from(|n| (n == "VICTORY_ONLINE_TEST").then(|| "1".to_owned()));
        assert!(testing.test);
        let open = Settings::from(|n| (n == "VICTORY_ONLINE_INTERNET").then(|| "1".to_owned()));
        assert!(open.internet);
        assert_eq!(Settings::from(|_| None), Settings::default());
        let odd = Settings::from(|n| (n == "VICTORY_ONLINE_PORT").then(|| "0".to_owned()));
        assert_eq!(odd.port, proto::DEFAULT_PORT);
        // Any port number is taken as it is; one that is none is not.
        let any = Settings::from(|n| (n == "VICTORY_ONLINE_PORT").then(|| "25000".to_owned()));
        assert_eq!(any.port, 25_000);
        let none = Settings::from(|n| (n == "VICTORY_ONLINE_PORT").then(|| "70000".to_owned()));
        assert_eq!(none.port, proto::DEFAULT_PORT);
        let tagged = Settings::from(|n| (n == "VICTORY_GAMERTAG").then(|| "Anna".to_owned()));
        assert_eq!(tagged.name, "Anna");
    }

    #[test]
    fn a_session_that_cannot_start_says_why_and_one_that_ends_says_offline() {
        // One test for both: the session is this process's only one.
        let join_nowhere = Settings {
            mode: Mode::Join,
            ..Settings::default()
        };
        assert!(start(&join_nowhere).is_err());
        assert!(!active());
        assert_eq!(status().line(), "to join, set the host's address");
        // Hosting on a port of this machine: in, alone.
        let host = Settings {
            mode: Mode::Host,
            port: 47_699,
            name: "Anna".into(),
            ..Settings::default()
        };
        start(&host).expect("hosting starts");
        assert!(active());
        let until = Instant::now() + Duration::from_secs(5);
        while status().phase != Phase::Joined && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let now = status();
        assert_eq!(now.phase, Phase::Joined);
        assert_eq!(now.members.len(), 1);
        assert!(
            now.line().starts_with("hosting on port 47699, in session, 1 player"),
            "{}",
            now.line()
        );
        // Asked off: ended, and nothing is wrong.
        start(&Settings::default()).expect("off");
        assert!(!active());
        assert_eq!(status().line(), "offline");
        // A host name that may take long to look up (or is never found)
        // does not hold up the one who asks, nor the one who ends it.
        let asked = Instant::now();
        let named = Settings {
            mode: Mode::Join,
            server: "no-such-host.invalid".into(),
            ..Settings::default()
        };
        start(&named).expect("asking starts at once");
        assert!(active());
        start(&Settings::default()).expect("off");
        assert!(asked.elapsed() < Duration::from_millis(500), "{:?}", asked.elapsed());
        assert!(!active());
    }

    #[test]
    fn a_host_is_told_what_to_tell_the_friends() {
        let mut s = Status {
            mode: Mode::Host,
            port: proto::DEFAULT_PORT,
            home: Some("192.168.1.20".parse().unwrap()),
            ..Status::default()
        };
        assert_eq!(
            s.addresses(),
            "Friends join 192.168.1.20 at home; from outside: off (Open to the internet)"
        );
        s.outside = Outside::Open("203.0.113.7".parse().unwrap());
        s.port = 25_000;
        assert_eq!(
            s.addresses(),
            "Friends join 192.168.1.20, port 25000 at home; from outside: 203.0.113.7"
        );
        // Open to the internet without a password: said loudly.
        s.open_to_all = true;
        assert!(s.addresses().ends_with("203.0.113.7 - SET A PASSWORD"));
        s.outside = Outside::NotPublic("100.70.1.2".parse().unwrap());
        assert!(s.addresses().contains("not reachable"));
        // Nothing to tell when not hosting.
        s.mode = Mode::Join;
        assert_eq!(s.addresses(), "");
    }

    #[test]
    fn the_status_line_says_where_things_stand() {
        let mut s = Status::default();
        assert_eq!(s.line(), "offline");
        s.mode = Mode::Host;
        s.phase = Phase::Joined;
        s.members = vec![
            Member { id: 0, name: "a".into(), ..Member::default() },
            Member { id: 1, name: "b".into(), test: true, via: Via::Internet },
        ];
        s.me = Some(0);
        assert_eq!(s.who(), "a, b (test, from the internet)");
        s.ping_ms = Some(23);
        s.port = 25_000;
        assert_eq!(s.line(), "hosting on port 25000, in session, 2 players, 23 ms");
        s.problem = "port 47600 could not be opened".into();
        assert_eq!(s.line(), "port 47600 could not be opened");
    }
}
