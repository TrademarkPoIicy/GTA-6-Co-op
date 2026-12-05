//! The session server on its own: for a machine that does not run the game
//! (a home server, a rented one). The players join it as they would a
//! hosting player.
//!
//! ```text
//! xmem-online-server [--port N] [--key PASSWORD] [--players N] [--internet] [--check] [--no-test]
//! ```
//!
//! Test players (steered by keys, or repeating someone) are let in unless
//! `--no-test` says otherwise.
//!
//! `--internet` asks the home router (UPnP) to pass the port in from
//! outside, and says which address friends outside use. It is asked again
//! every five minutes while the server runs; a server ended with Ctrl+C
//! leaves the port to run out (twenty minutes to two hours, by the router).
//!
//! `--check` opens the port on the router, tries to join through the
//! router's outside address from here, says how that went, takes the port
//! back and ends. A join that works shows the way in from outside is open.
//! One that does not may only mean the router does not hand its own outside
//! address back in to the home network (many do not): then the real test is
//! a player outside (a laptop on a phone's hotspot, with the test player).
//!
//! The password can also be given as `XMEM_ONLINE_KEY`, which keeps it out of
//! the process list.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use victory_online::client::{Client, Phase};
use victory_online::{proto, router, server::Server};

/// How long the router is asked to keep the port open, and how often again
/// (a router may give less than asked: often enough that it never runs out).
const LEASE_S: u32 = 7200;
const RENEW: Duration = Duration::from_secs(300);

/// The router, this PC's address for it, and the router's outside address
/// after the port was opened; or why not.
fn open(port: u16) -> Result<(router::Gateway, std::net::IpAddr), String> {
    let gateway = router::find(Duration::from_secs(3))
        .ok_or("no router here opens ports for programs (UPnP is off, or there is none): forward the UDP port yourself")?;
    let here = gateway
        .address()
        .and_then(router::local_address)
        .or_else(router::home_address)
        .ok_or("this PC's address on the home network is not known")?;
    gateway.open(port, here, LEASE_S).map_err(|e| e.to_string())?;
    let outside = gateway
        .outside_address()
        .ok_or("the router opened the port but did not say its outside address")?;
    Ok((gateway, outside))
}

fn main() {
    let mut port = proto::DEFAULT_PORT;
    let mut key = std::env::var("XMEM_ONLINE_KEY").unwrap_or_default();
    let mut players = proto::MAX_PLAYERS;
    let (mut internet, mut check, mut test_players) = (false, false, true);
    // A world this server tells by itself, for trying a joined game alone.
    let mut world: Option<proto::WorldState> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = |what: &str| {
            args.next().unwrap_or_else(|| {
                eprintln!("{arg} needs {what}");
                std::process::exit(2);
            })
        };
        match arg.as_str() {
            "--port" => port = value("a port").parse().unwrap_or(port),
            "--key" => key = value("a password"),
            "--players" => players = value("a number").parse().unwrap_or(players),
            "--internet" => internet = true,
            "--check" => check = true,
            "--no-test" => test_players = false,
            // --clock HH:MM[:SS]: the clock every joined game is set to.
            "--clock" => {
                let text = value("a time, HH:MM");
                let mut parts = text.split(':').map(|p| p.parse::<u8>().ok());
                let (hour, minute, second) = (
                    parts.next().flatten().filter(|h| *h < 24),
                    parts.next().flatten().filter(|m| *m < 60),
                    parts.next().flatten().filter(|s| *s < 60).unwrap_or(0),
                );
                let (Some(hour), Some(minute)) = (hour, minute) else {
                    eprintln!("--clock needs a time as HH:MM");
                    std::process::exit(2);
                };
                world = Some(proto::WorldState {
                    hour,
                    minute,
                    second,
                    ..world.unwrap_or_default()
                });
            }
            // --weather TYPE[,NEXT[,MIX]]: the weather with it, the types by
            // their hashes in hex (as a host's game tells them), the mix
            // from 0 to 1.
            "--weather" => {
                let text = value("a weather type's hash in hex");
                let mut parts = text.split(',');
                let hash = |p: Option<&str>| p.and_then(|p| u32::from_str_radix(p.trim_start_matches("0x"), 16).ok());
                let Some(weather) = hash(parts.next()) else {
                    eprintln!("--weather needs a weather type's hash in hex");
                    std::process::exit(2);
                };
                let next = hash(parts.next()).unwrap_or(weather);
                let mix = parts.next().and_then(|p| p.parse::<f32>().ok()).unwrap_or(0.0).clamp(0.0, 1.0);
                world = Some(proto::WorldState {
                    weather,
                    weather_next: next,
                    weather_mix: mix,
                    ..world.unwrap_or_default()
                });
            }
            _ => {
                eprintln!(
                    "usage: xmem-online-server [--port N] [--key PASSWORD] [--players N] [--internet] [--check] [--no-test] [--clock HH:MM] [--weather HASH[,HASH,MIX]]"
                );
                std::process::exit(2);
            }
        }
    }
    let mut server = match Server::bind(("0.0.0.0", port), &key, players) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("port {port} could not be opened: {e}");
            if check {
                eprintln!("(is a game hosting on it? close it, or check another port with --port)");
            }
            std::process::exit(1);
        }
    };
    server.log_to(|line| println!("{line}"));
    server.allow_test_players(test_players);
    if let Some(world) = world {
        println!(
            "telling every joined game this world: clock {:02}:{:02}:{:02}, weather {:08x} to {:08x} at {:.2}",
            world.hour, world.minute, world.second, world.weather, world.weather_next, world.weather_mix
        );
        server.tell_world(Some(world));
    }
    println!(
        "xmem online session server on UDP port {port}, up to {} players, {}",
        players.clamp(1, proto::MAX_PLAYERS),
        if key.is_empty() {
            "no password (anyone who can reach this port can join)"
        } else {
            "with a password"
        }
    );
    if let Some(home) = router::home_address() {
        println!("friends on the home network join {home}");
    }
    if check {
        let stop = Arc::new(AtomicBool::new(false));
        let serving = Arc::clone(&stop);
        let thread = std::thread::spawn(move || server.run(&serving));
        let code = match open(port) {
            Err(why) => {
                println!("NOT OPEN: {why}");
                1
            }
            Ok((gateway, outside)) => {
                println!("the router passes UDP port {port} in to this PC; its outside address is {outside}");
                let code = if !router::is_public(outside) {
                    println!(
                        "NOT REACHABLE: that address is not a public one (another router, or the provider, is in front)"
                    );
                    1
                } else {
                    // In through the outside address, as a friend would come.
                    let joined = Client::connect(&format!("{outside}:{port}"), "check", &key)
                        .map(|mut client| {
                            let start = Instant::now();
                            while client.phase != Phase::Joined && start.elapsed() < Duration::from_secs(5) {
                                client.turn(start.elapsed().as_secs_f64() * 1000.0, None);
                                std::thread::sleep(Duration::from_millis(10));
                            }
                            let joined = client.phase == Phase::Joined;
                            client.bye();
                            joined
                        })
                        .unwrap_or(false);
                    if joined {
                        println!("OPEN: a join through {outside} got in. Friends outside use that address.");
                        0
                    } else {
                        println!(
                            "NO ANSWER through {outside} from inside this network. The port is open on the router; \
                             many routers just do not hand their own outside address back in. \
                             Try from outside: a laptop on a phone's hotspot, with the test player."
                        );
                        2
                    }
                };
                match gateway.close(port) {
                    Ok(()) => println!("the port is taken back on the router"),
                    Err(e) => println!("the router did not take the port back ({e}); it runs out in two hours"),
                }
                code
            }
        };
        stop.store(true, Ordering::Relaxed);
        let _ = thread.join();
        std::process::exit(code);
    }
    if internet {
        std::thread::spawn(move || {
            let mut said = false;
            loop {
                match open(port) {
                    Ok((_, outside)) if router::is_public(outside) => {
                        if !said {
                            println!("friends outside join {outside} (the router passes UDP port {port} in)");
                        }
                        said = true;
                    }
                    Ok((_, outside)) => println!(
                        "not reachable from outside: the router's own address, {outside}, is not a public one"
                    ),
                    Err(why) => {
                        println!("not open to the internet: {why}");
                        return;
                    }
                }
                std::thread::sleep(RENEW);
            }
        });
    }
    server.run(&AtomicBool::new(false));
}
