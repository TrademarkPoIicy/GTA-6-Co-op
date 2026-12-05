//! A second player for trying xmem online with one game: it joins a session
//! and repeats what the first other player does, a few metres to their side
//! and a moment later. In the game the layer then shows a stand-in that
//! walks when the player walks and drives when the player drives.
//!
//! ```text
//! cargo run -p victory-online --example shadow -- <server[:port]> [--key PASSWORD]
//!     [--name NAME] [--keys] [--side METRES] [--delay MS] [--circle RADIUS] [--at X,Y,Z]
//! ```
//!
//! Started with nothing after its name (opened by a click), it asks for the
//! host's address, the port, the session password and a name, and is then
//! steered from the keyboard (`--keys`). The address, port and name are kept
//! in `xmem-online-test.txt` beside it for the next time; the password is
//! not.
//!
//! With `--keys` it is steered from the keyboard instead, for a PC that
//! cannot run the game: W A S D (or the arrow keys) walk it north, west,
//! south and east while held, with Shift they run, 1 2 3 set the pace for
//! good (walk, run, sprint), Space stops, Q ends. It starts beside the first
//! other player, as the same character.
//!
//! With `--circle` it walks a circle of that radius instead, at a walk:
//! around where the player was first seen (as the same character), or around
//! `--at` without waiting for anyone (with no character: for trying the
//! network alone).

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use victory_online::client::{Client, Phase};
use victory_online::{Gait, PlayerState};

#[cfg(windows)]
unsafe extern "C" {
    /// The C runtime's "a key, as it is pressed".
    fn _getch() -> i32;
}

/// The keys as they are pressed, without waiting for Enter.
fn keys() -> Receiver<u8> {
    let (send, keys) = channel();
    #[cfg(windows)]
    std::thread::spawn(move || {
        loop {
            // SAFETY: the C runtime's own function; it waits for a key.
            let key = unsafe { _getch() };
            // An arrow key comes as a mark and a code: as W A S D.
            let key = if key == 0 || key == 0xe0 {
                // SAFETY: as above.
                match unsafe { _getch() } {
                    72 => b'w',
                    80 => b's',
                    75 => b'a',
                    77 => b'd',
                    _ => continue,
                }
            } else {
                key as u8
            };
            if send.send(key).is_err() {
                return;
            }
        }
    });
    #[cfg(unix)]
    {
        use std::io::Read;
        // The terminal hands keys over one by one, unechoed, Ctrl+C too.
        let _ = std::process::Command::new("stty")
            .args(["-icanon", "-echo", "-isig", "min", "1", "time", "0"])
            .status();
        std::thread::spawn(move || {
            let mut stdin = std::io::stdin().lock();
            let mut byte = [0u8; 1];
            let mut escape = 0;
            while stdin.read_exact(&mut byte).is_ok() {
                // An arrow key comes as Esc [ A..D: as W A S D.
                let key = match (escape, byte[0]) {
                    (0, 0x1b) => {
                        escape = 1;
                        continue;
                    }
                    (1, b'[') => {
                        escape = 2;
                        continue;
                    }
                    (2, b'A') => b'w',
                    (2, b'B') => b's',
                    (2, b'D') => b'a',
                    (2, b'C') => b'd',
                    (_, key) => key,
                };
                escape = 0;
                if send.send(key).is_err() {
                    return;
                }
            }
        });
    }
    keys
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
    fn GetForegroundWindow() -> isize;
    fn GetClassNameW(window: isize, name: *mut u16, len: i32) -> i32;
}

/// Windows: which of W A S D (or the arrow keys) are down right now, as a
/// way, and whether Shift is; `None` with none of them down, or while the
/// window in front is not a console or terminal (keys typed elsewhere are
/// not this program's). Reading the keys' state does not depend on what
/// kind of console the program was started in, and tells a key let go at
/// once.
#[cfg(windows)]
fn keys_down() -> Option<([f32; 2], bool)> {
    // SAFETY: plain questions to the system about the keyboard and the
    // window in front; the name buffer is this function's.
    unsafe {
        let mut class = [0u16; 64];
        let len = GetClassNameW(GetForegroundWindow(), class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..len.clamp(0, 64) as usize]);
        // The classic console window, Windows Terminal, and (in case the
        // name cannot be read) anything unnamed.
        if !(class.is_empty() || class == "ConsoleWindowClass" || class.starts_with("CASCADIA")) {
            return None;
        }
        let down = |key: i32| GetAsyncKeyState(key) as u16 & 0x8000 != 0;
        let mut way = [0.0f32; 2];
        if down(0x57) || down(0x26) {
            way[1] += 1.0;
        }
        if down(0x53) || down(0x28) {
            way[1] -= 1.0;
        }
        if down(0x41) || down(0x25) {
            way[0] -= 1.0;
        }
        if down(0x44) || down(0x27) {
            way[0] += 1.0;
        }
        let length = way[0].hypot(way[1]);
        (length > 0.0).then(|| ([way[0] / length, way[1] / length], down(0x10)))
    }
}

/// Elsewhere the terminal's key presses are all there is.
#[cfg(not(windows))]
fn keys_down() -> Option<([f32; 2], bool)> {
    None
}

/// Gives the terminal back as it was.
fn restore_terminal() {
    #[cfg(unix)]
    let _ = std::process::Command::new("stty").arg("sane").status();
}

/// A player steered by the keyboard.
struct Steered {
    at: [f32; 3],
    /// The way of the key last held, and when it was last seen: a held key
    /// repeats, and one let go stops repeating.
    way: [f32; 2],
    seen: f64,
    running: bool,
    /// The pace set for good: 1 walk, 2 run, 3 sprint.
    pace: u8,
    heading: f32,
    /// The keys' real state has been seen (Windows): a key let go stops at
    /// once, with no wait for a repeat that will not come.
    exact: bool,
    /// What was last said of the movement, to say changes only.
    said: String,
}

impl Steered {
    /// A key press at `now` (ms); `false` to end.
    fn key(&mut self, key: u8, now: f64) -> bool {
        let way = match key.to_ascii_lowercase() {
            b'w' => [0.0, 1.0],
            b's' => [0.0, -1.0],
            b'a' => [-1.0, 0.0],
            b'd' => [1.0, 0.0],
            b'1' | b'2' | b'3' => {
                self.pace = key - b'0';
                return true;
            }
            b' ' => {
                self.seen = f64::MIN;
                return true;
            }
            // Q, Ctrl+C, Ctrl+D.
            b'q' | 3 | 4 => return false,
            _ => return true,
        };
        self.way = way;
        self.running = key.is_ascii_uppercase();
        self.seen = now;
        true
    }

    /// The state `dt` seconds on, at `now`, on the ground at `ground`.
    fn step(&mut self, now: f64, dt: f32, ground: f32, like: &PlayerState) -> PlayerState {
        // A held key repeats within this; a little over the wait before the
        // first repeat. With the keys' real state, a moment is enough.
        let held = now - self.seen < if self.exact { 120.0 } else { 700.0 };
        let pace = if self.running { self.pace.max(2) } else { self.pace };
        let (speed, gait) = match (held, pace) {
            (false, _) => (0.0, Gait::Still),
            (true, 3) => (7.0, Gait::Sprint),
            (true, 2) => (4.2, Gait::Run),
            (true, _) => (1.75, Gait::Walk),
        };
        self.at = [
            self.at[0] + self.way[0] * speed * dt,
            self.at[1] + self.way[1] * speed * dt,
            ground,
        ];
        if held {
            // The title's count: 0 is north, counter-clockwise.
            self.heading = (-self.way[0]).atan2(self.way[1]).rem_euclid(std::f32::consts::TAU);
        }
        // Said when it changes, so that whoever steers sees the keys taken.
        let doing = if held {
            let to = match (self.way[0].round() as i32, self.way[1].round() as i32) {
                (0, 1) => "north",
                (0, -1) => "south",
                (1, 0) => "east",
                (-1, 0) => "west",
                (1, 1) => "north-east",
                (-1, 1) => "north-west",
                (1, -1) => "south-east",
                _ => "south-west",
            };
            format!("{} {to}", match gait {
                Gait::Sprint => "sprinting",
                Gait::Run => "running",
                _ => "walking",
            })
        } else {
            "standing".to_owned()
        };
        if doing != self.said {
            println!("  {doing}\r");
            self.said = doing;
        }
        PlayerState {
            position: self.at,
            velocity: [self.way[0] * speed, self.way[1] * speed, 0.0],
            heading: self.heading,
            gait,
            flags: 0,
            ..*like
        }
    }
}

/// Where the answers of the last time are kept: beside the program.
fn remembered() -> Option<std::path::PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join("xmem-online-test.txt"))
}

/// Asks `what`, offering `last` (taken with Enter).
fn ask(what: &str, last: &str) -> String {
    use std::io::Write;
    if last.is_empty() {
        print!("{what}: ");
    } else {
        print!("{what} [{last}]: ");
    }
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    let line = line.trim();
    if line.is_empty() { last.to_owned() } else { line.to_owned() }
}

/// Opened without anything said: asks what is needed to reach a host. The
/// server (`address:port`), the password and the name.
fn asked() -> (String, String, String) {
    let last = remembered()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .unwrap_or_default();
    let was = |name: &str| {
        last.lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix('='))
            .unwrap_or_default()
            .to_owned()
    };
    println!("xmem online test player: a second player in the host's game, steered from this keyboard.");
    println!("The host needs xmem online hosting with \"Test players\" on (F1, Online).\n");
    let mut address = String::new();
    while address.is_empty() {
        address = ask("Host address", &was("address"));
    }
    let or = |last: String, otherwise: &str| if last.is_empty() { otherwise.to_owned() } else { last };
    let port = ask("Port", &or(was("port"), "47600"));
    let password = ask("Session password (Enter if none)", "");
    let name = ask("Your name", &or(was("name"), "Tester"));
    if let Some(file) = remembered() {
        let _ = std::fs::write(file, format!("address={address}\nport={port}\nname={name}\n"));
    }
    println!();
    // An address that names its own port keeps it.
    let server = if address.contains(':') { address } else { format!("{address}:{port}") };
    (server, password, name)
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let opened_bare = args.peek().is_none();
    let (bare_server, bare_key, bare_name) = if opened_bare { asked() } else { Default::default() };
    let first = if opened_bare { Some(bare_server) } else { args.next() };
    let Some(server) = first else {
        eprintln!("usage: shadow <server[:port]> [--key PW] [--name NAME] [--keys] [--side M] [--delay MS] [--circle R] [--at X,Y,Z]");
        std::process::exit(2);
    };
    let (mut key, mut name, mut side, mut delay, mut circle) =
        (String::new(), "Shadow".to_owned(), 3.0f32, 1000.0f64, None::<f32>);
    let mut centre: Option<PlayerState> = None;
    let mut by_keys = false;
    if opened_bare {
        (key, name, by_keys) = (bare_key, bare_name, true);
    }
    while let Some(arg) = args.next() {
        if arg == "--keys" {
            by_keys = true;
            continue;
        }
        let value = args.next().unwrap_or_default();
        match arg.as_str() {
            "--key" => key = value,
            "--name" => name = value,
            "--side" => side = value.parse().unwrap_or(side),
            "--delay" => delay = value.parse().unwrap_or(delay),
            "--circle" => circle = value.parse().ok(),
            "--at" => {
                let at: Vec<f32> = value.split(',').filter_map(|c| c.parse().ok()).collect();
                if let [x, y, z] = at[..] {
                    centre = Some(PlayerState {
                        position: [x, y, z],
                        ..PlayerState::default()
                    });
                }
            }
            other => {
                eprintln!("unknown: {other}");
                std::process::exit(2);
            }
        }
    }
    let mut client = match Client::connect_as(&server, &name, &key, true) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{server}: {e}");
            if opened_bare {
                ask("Press Enter to close", "");
            }
            std::process::exit(1);
        }
    };
    println!("asking {} in as {name}...", client.server());
    let pressed = by_keys.then(|| {
        println!("W A S D or the arrow keys: walk north, west, south, east while held; with Shift: run;\r");
        println!("1 2 3: walk, run, sprint for good; Space: stop; Q: end.\r");
        println!("Keep this window in front while you steer; it says what it is doing as keys are taken.\r");
        keys()
    });
    let mut steered: Option<Steered> = None;
    let mut stepped = 0.0f64;
    let start = Instant::now();
    let mut phase = Phase::Off;
    let mut world_said = None;
    let mut seen: VecDeque<(f64, PlayerState)> = VecDeque::new();
    let mut said = Instant::now();
    loop {
        let now = start.elapsed().as_secs_f64() * 1000.0;
        // The first other player, as they were `delay` ms ago.
        if let Some(view) = client.views(now).into_iter().next() {
            if centre.is_none() {
                println!("{} is at {:?}\r", view.name, view.state.position);
                centre = Some(view.state);
            }
            seen.push_back((now, view.state));
        }
        while seen.len() > 1 && seen[1].0 <= now - delay {
            seen.pop_front();
        }
        // The keyboard's player: beside the first other player at first,
        // then where the keys take it, on that player's ground.
        if by_keys && steered.is_none()
            && let Some(c) = centre
        {
            steered = Some(Steered {
                at: [c.position[0] + 2.0, c.position[1], c.position[2]],
                way: [0.0, 1.0],
                seen: f64::MIN,
                running: false,
                pace: 1,
                heading: c.heading,
                exact: false,
                said: "standing".to_owned(),
            });
            stepped = now;
            println!("in the world beside them: steer with the keys\r");
        }
        let mut ended = false;
        if let (Some(pressed), Some(player)) = (&pressed, steered.as_mut()) {
            // The keys' real state, where the system tells it.
            if let Some((way, running)) = keys_down() {
                (player.way, player.running, player.seen, player.exact) = (way, running, now, true);
            }
            while let Ok(key) = pressed.try_recv() {
                // With the real state known, the letters' presses add
                // nothing but a late stop.
                let steers = matches!(key.to_ascii_lowercase(), b'w' | b'a' | b's' | b'd');
                if !(player.exact && steers) {
                    ended |= !player.key(key, now);
                }
            }
        } else if let Some(pressed) = &pressed {
            // Not in the world yet: only the key that ends is heard.
            while let Ok(key) = pressed.try_recv() {
                ended |= matches!(key.to_ascii_lowercase(), b'q' | 3 | 4);
            }
        }
        if ended {
            client.bye();
            restore_terminal();
            println!("ended");
            if opened_bare {
                ask("Press Enter to close", "");
            }
            return;
        }
        let mine = match (circle, centre) {
            _ if by_keys => steered.as_mut().and_then(|player| {
                let like = centre?;
                // Their ground now, if they are still seen.
                let ground = seen.back().map_or(player.at[2], |(_, s)| s.position[2]);
                let dt = ((now - stepped) / 1000.0) as f32;
                stepped = now;
                Some(player.step(now, dt, ground, &like))
            }),
            (Some(radius), Some(c)) => {
                // Once round in 2 pi r / 1.5 seconds: a walk.
                let angle = (now / 1000.0) as f32 * 1.5 / radius.max(0.5);
                let (sin, cos) = angle.sin_cos();
                Some(PlayerState {
                    position: [c.position[0] + radius * cos, c.position[1] + radius * sin, c.position[2]],
                    velocity: [-1.5 * sin, 1.5 * cos, 0.0],
                    // Facing along the circle: a quarter turn on from the
                    // spoke, in the title's count (0 is north).
                    heading: angle.rem_euclid(std::f32::consts::TAU),
                    gait: Gait::Walk,
                    flags: 0,
                    ..c
                })
            }
            (None, _) => seen.front().filter(|(t, _)| *t <= now - delay).map(|(_, s)| {
                let mut s = *s;
                let shift = |at: [f32; 3], heading: f32| {
                    let (sin, cos) = heading.sin_cos();
                    [at[0] + cos * side, at[1] + sin * side, at[2]]
                };
                s.position = shift(s.position, s.heading);
                s.vehicle.position = shift(s.vehicle.position, s.vehicle.rotation[2]);
                s
            }),
            _ => None,
        };
        client.turn(now, mine.as_ref());
        if client.phase != phase {
            phase = client.phase;
            println!("{phase:?}{}\r", client.id.map_or(String::new(), |id| format!(", as player {}", id + 1)));
        }
        // The host's world, said when its minute or its weather changes.
        if let Some((world, _)) = client.world {
            let now = (world.hour, world.minute, world.weather, world.weather_next);
            if world_said != Some(now) {
                world_said = Some(now);
                println!(
                    "the host's world: clock {:02}:{:02}, weather {:08x} to {:08x} at {:.2}\r",
                    world.hour, world.minute, world.weather, world.weather_next, world.weather_mix
                );
            }
        }
        if said.elapsed() >= Duration::from_secs(5) {
            said = Instant::now();
            let names: Vec<&str> = client.roster.iter().map(|m| m.name.as_str()).collect();
            // The host's people, if the host tells them.
            let crowd = client.crowd_views(now);
            if !crowd.is_empty() {
                println!("the host's people: {} near the host, the first at {:.1?}\r", crowd.len(), crowd[0].1.position);
            }
            // Where the first of the others is, as this player sees them.
            if let Some(view) = client.views(now).first() {
                println!("{} is at {:.1?}\r", view.name, view.state.position);
            }
            match &mine {
                Some(s) => println!(
                    "in session with {names:?}; sending {:?} at {:.1?}{}\r",
                    s.gait,
                    s.position,
                    if s.has(victory_online::flag::IN_VEHICLE) { ", in a vehicle" } else { "" }
                ),
                None if phase == Phase::Joined => {
                    println!("in session with {names:?}; waiting for another player to be in the world\r")
                }
                None if phase == Phase::Refused(victory_online::proto::Refusal::TestOff) => println!(
                    "turned away: the host does not let test players in. In the host's game: F1, Online, Test players: 1\r"
                ),
                None => println!("not in: {phase:?} (the address, the port or the password?)\r"),
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
