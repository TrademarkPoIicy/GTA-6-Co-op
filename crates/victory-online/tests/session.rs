//! A server and players over this machine's own network.

use std::time::Duration;

use victory_online::client::{Client, Phase};
use victory_online::proto::{Gait, PlayerState, Refusal};
use victory_online::server::Server;

/// Turns the server and the clients until `done`, for at most two seconds
/// of their clock (which this test runs itself, 5 ms a turn).
fn run(server: &mut Server, clients: &mut [&mut Client], now: &mut f64, mut done: impl FnMut(&[&mut Client]) -> bool) -> bool {
    for _ in 0..400 {
        for c in clients.iter_mut() {
            c.turn(*now, None);
        }
        for _ in 0..8 {
            server.turn(Duration::from_millis(1)).expect("server turn");
        }
        *now += 5.0;
        if done(clients) {
            return true;
        }
    }
    false
}

fn server(password: &str, players: usize) -> (Server, String) {
    let server = Server::bind("127.0.0.1:0", password, players).expect("bind");
    let addr = server.local_addr().expect("addr").to_string();
    (server, addr)
}

#[test]
fn two_players_see_each_other() {
    let (mut server, addr) = server("pw", 16);
    let mut a = Client::connect(&addr, "Anna", "pw").expect("a");
    let mut b = Client::connect(&addr, "Mo", "pw").expect("b");
    let mut now = 1000.0;
    assert!(
        run(&mut server, &mut [&mut a, &mut b], &mut now, |c| c
            .iter()
            .all(|c| c.phase == Phase::Joined && c.roster.len() == 2)),
        "both joined and know of each other"
    );
    assert_ne!(a.id, b.id);
    let names: Vec<&str> = a.roster.iter().map(|m| m.name.as_str()).collect();
    assert!(names.contains(&"Anna") && names.contains(&"Mo"), "{names:?}");

    // A runs east at 4 m/s; B is to see them, a moment late, where they were.
    for step in 0..60u32 {
        let state = PlayerState {
            position: [10.0 + 0.02 * step as f32 * 4.0, 20.0, 5.0],
            velocity: [4.0, 0.0, 0.0],
            heading: 270.0,
            gait: Gait::Run,
            health: 200,
            model: 0x6b13_b6b4_3f95_9856,
            ..PlayerState::default()
        };
        // 20 ms a step: the client sends every 50 ms.
        a.turn(now, Some(&state));
        for _ in 0..4 {
            server.turn(Duration::from_millis(1)).expect("server turn");
        }
        b.turn(now, None);
        now += 20.0;
    }
    let views = b.views(now);
    assert_eq!(views.len(), 1);
    let seen = &views[0];
    assert_eq!(seen.name, "Anna");
    assert_eq!(Some(seen.id), a.id);
    assert_eq!(seen.state.gait, Gait::Run);
    assert_eq!(seen.state.model, 0x6b13_b6b4_3f95_9856);
    // A was last at step 59 (x = 14.72); B shows about 100 ms earlier.
    let x = seen.state.position[0];
    assert!((14.0..14.72).contains(&x), "seen at x = {x}");
    // A does not see themself.
    assert!(a.views(now).is_empty());

    // A leaves: B's roster shrinks, and A is shown no more.
    a.bye();
    assert!(
        run(&mut server, &mut [&mut b], &mut now, |c| c[0].roster.len() == 1),
        "the roster shrank"
    );
    assert!(b.views(now).is_empty());
}

#[test]
fn a_test_player_gets_in_only_while_the_host_lets_them() {
    let (mut server, addr) = server("pw", 16);
    let mut keys = Client::connect_as(&addr, "Keys", "pw", true).expect("keys");
    let mut now = 0.0;
    assert!(run(&mut server, &mut [&mut keys], &mut now, |c| c[0].phase
        == Phase::Refused(Refusal::TestOff)));
    assert!(server.members().is_empty());
    // The switch on: the same kind of player is let in, and listed as what
    // it is and where it comes from.
    server.allow_test_players(true);
    let mut keys = Client::connect_as(&addr, "Keys", "pw", true).expect("keys");
    let mut game = Client::connect(&addr, "Anna", "pw").expect("game");
    assert!(run(&mut server, &mut [&mut keys, &mut game], &mut now, |c| c
        .iter()
        .all(|c| c.phase == Phase::Joined && c.roster.len() == 2)));
    let listed = |name: &str| game.roster.iter().find(|m| m.name == name).cloned().expect("listed");
    assert!(listed("Keys").test && !listed("Anna").test);
    assert_eq!(listed("Keys").via, victory_online::Via::ThisPc);
}

#[test]
fn the_wrong_password_gets_no_answer() {
    let (mut server, addr) = server("right", 16);
    let mut c = Client::connect(&addr, "Eve", "wrong").expect("c");
    let mut now = 0.0;
    assert!(!run(&mut server, &mut [&mut c], &mut now, |c| c[0].phase != Phase::Connecting));
    assert!(server.members().is_empty());
}

#[test]
fn a_full_session_turns_the_next_player_away() {
    let (mut server, addr) = server("", 1);
    let mut a = Client::connect(&addr, "a", "").expect("a");
    let mut b = Client::connect(&addr, "b", "").expect("b");
    let mut now = 0.0;
    assert!(run(&mut server, &mut [&mut a], &mut now, |c| c[0].phase == Phase::Joined));
    assert!(run(&mut server, &mut [&mut b], &mut now, |c| c[0].phase
        == Phase::Refused(Refusal::Full)));
    assert_eq!(server.members().len(), 1);
}

#[test]
fn two_players_of_one_name_are_told_apart() {
    let (mut server, addr) = server("", 16);
    let mut a = Client::connect(&addr, "Player", "").expect("a");
    let mut b = Client::connect(&addr, "Player", "").expect("b");
    let mut now = 0.0;
    assert!(run(&mut server, &mut [&mut a, &mut b], &mut now, |c| c
        .iter()
        .all(|c| c.roster.len() == 2)));
    let mut names: Vec<String> = server.members().into_iter().map(|m| m.name).collect();
    names.sort();
    assert_eq!(names, ["Player", "Player (2)"]);
}

#[test]
fn what_is_not_of_the_session_is_ignored() {
    // Someone without the password sends what looks like a first packet:
    // the server neither answers nor takes them in.
    let (mut server, addr) = server("pw", 16);
    let mut a = Client::connect(&addr, "Anna", "pw").expect("a");
    let mut now = 0.0;
    assert!(run(&mut server, &mut [&mut a], &mut now, |c| c[0].phase == Phase::Joined));
    assert_eq!(server.members().len(), 1);
    let eve = std::net::UdpSocket::bind("127.0.0.1:0").expect("eve");
    // Not a packet of this session at all.
    eve.send_to(&[b'X', 1, 1, 0xfe, 0, 0, 0, 0, 1, 0, 0, 0, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9], &addr)
        .expect("send");
    for _ in 0..20 {
        server.turn(Duration::from_millis(1)).expect("server turn");
    }
    assert_eq!(server.members().len(), 1);
}

#[test]
fn a_player_whose_game_closed_is_dropped_after_a_while() {
    let (mut server, addr) = server("", 16);
    let mut a = Client::connect(&addr, "a", "").expect("a");
    let mut now = 0.0;
    assert!(run(&mut server, &mut [&mut a], &mut now, |c| c[0].phase == Phase::Joined));
    drop(a);
    // The server's own clock decides: wait its 8 s out.
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !server.members().is_empty() && std::time::Instant::now() < until {
        server.turn(Duration::from_millis(100)).expect("server turn");
    }
    assert!(server.members().is_empty());
}
