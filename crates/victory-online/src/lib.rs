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

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub use client::{Phase, View};
pub use proto::{Gait, Member, PlayerState, VehicleState, Via, flag};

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

struct Shared {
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
    let result = begin(settings);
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
    let server = match settings.mode {
        Mode::Host => {
            let mut server =
                server::Server::bind(("0.0.0.0", settings.port), &settings.password, proto::MAX_PLAYERS)
                    .map_err(|e| format!("port {} could not be opened: {e}", settings.port))?;
            server.log_to(|line| eprintln!("VIctory: online: {line}"));
            server.allow_test_players(settings.test);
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
            ..Status::default()
        },
        client: None,
    }));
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
                    Ok(client) => {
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
            while !stop.load(Ordering::Relaxed) {
                {
                    let mut shared = lock(&for_thread);
                    let shared = &mut *shared;
                    if let Some(client) = shared.client.as_mut() {
                        client.turn(clock_ms(), shared.local.as_ref());
                        shared.status.phase = client.phase;
                        shared.status.me = client.id;
                        shared.status.ping_ms = client.ping_ms;
                        shared.status.members.clone_from(&client.roster);
                    }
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
    fn settings_come_from_their_names() {
        let get = |name: &str| {
            Some(
                match name {
                    "VICTORY_ONLINE_SESSION" => "join",
                    "VICTORY_ONLINE_SERVER" => " 10.0.0.5:5000 ",
                    "VICTORY_ONLINE_NAME" => "Jess",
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
                name: "Jess".into(),
                password: "pw".into(),
                internet: false,
                test: false,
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
        let tagged = Settings::from(|n| (n == "VICTORY_GAMERTAG").then(|| "Jess".to_owned()));
        assert_eq!(tagged.name, "Jess");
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
            name: "Jess".into(),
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
