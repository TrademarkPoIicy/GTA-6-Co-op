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

/// The host's story reaches a player who asks for it, whole, in parts; a
/// newer save is another story and is fetched in its turn; a player who
/// has the story already is told so and fetches nothing.
#[test]
fn a_joining_player_fetches_the_hosts_story() {
    use std::sync::Arc;
    use victory_online::client::Fetch;
    use victory_online::story::{Container, Story};

    let story_of = |text: &[u8], size: usize| {
        let mut save = text.to_vec();
        // Bytes that are not all alike, as a save's are.
        save.extend((0..size).map(|i| (i * 31 % 251) as u8));
        Story::of(&[
            Container {
                folder: "SARC0015~f3ad35e1a05a7da0".into(),
                version: 662,
                files: vec![("0".into(), save), ("1".into(), vec![1; 296]), ("manifest".into(), b"SARC0015\n".to_vec())],
            },
            Container {
                folder: "Player~333dc56ddffd8ea0".into(),
                version: 108,
                files: vec![("0".into(), vec![2; 2012])],
            },
        ])
        .expect("a story")
    };
    let (mut server, addr) = server("pw", 16);
    let shared = victory_online::server::Shared::default();
    server.share(Arc::clone(&shared));
    let mut guest = Client::connect(&addr, "Guest", "pw").expect("guest");
    guest.want_story(None);
    let mut now = 1000.0;
    // Nothing shared yet: the guest is told so.
    assert!(run(&mut server, &mut [&mut guest], &mut now, |c| c[0].story == Fetch::NoneShared));

    // The host has a save of the size the game's are (about 380 KB).
    let first = story_of(b"the host's story", 377_296);
    *shared.lock().expect("lock") = Some(Arc::new(first.clone()));
    let mut fetched = None;
    for _ in 0..40 {
        if run(&mut server, &mut [&mut guest], &mut now, |c| matches!(c[0].story, Fetch::Ready(_))) {
            if let Fetch::Ready(story) = &guest.story {
                fetched = Some(Arc::clone(story));
            }
            break;
        }
    }
    let fetched = fetched.expect("the story arrived");
    assert_eq!(*fetched, first, "every byte as the host has it");
    assert_eq!(fetched.containers().expect("whole").len(), 2);

    // The host's game saves again: whoever asks from then on gets the
    // newer story (a player in the session asks again every few seconds).
    let second = story_of(b"the host played on", 380_000);
    *shared.lock().expect("lock") = Some(Arc::new(second.clone()));
    let mut later = Client::connect(&addr, "Later", "pw").expect("later");
    later.want_story(Some(first.id));
    let mut newer = false;
    for _ in 0..40 {
        if run(&mut server, &mut [&mut later], &mut now, |c| matches!(&c[0].story, Fetch::Ready(s) if s.id == second.id)) {
            newer = true;
            break;
        }
    }
    assert!(newer, "the newer story arrived");

    // A player who has it in place already fetches nothing.
    let mut again = Client::connect(&addr, "Again", "pw").expect("again");
    again.want_story(Some(second.id));
    assert!(run(&mut server, &mut [&mut again], &mut now, |c| c[0].story == Fetch::Same(second.id)));

    // Without the password there is no story (no session at all).
    let mut stranger = Client::connect(&addr, "Stranger", "other").expect("stranger");
    stranger.want_story(None);
    assert!(!run(&mut server, &mut [&mut stranger], &mut now, |c| c[0].story != Fetch::Asking));
    drop(guest);
}

/// The host's world reaches everyone else in the session: from the host's
/// own game through the server, or from a server told to tell one itself.
#[test]
fn the_hosts_clock_and_weather_reach_the_others() {
    use victory_online::proto::WorldState;

    let noon = WorldState {
        hour: 12,
        minute: 30,
        second: 15,
        weather: 0x97aa_0a79,
        weather_next: 0x36a8_3d84,
        weather_mix: 0.5,
    };
    let (mut server, addr) = server("pw", 16);
    let mut host = Client::connect(&addr, "Host", "pw").expect("host");
    let mut guest = Client::connect(&addr, "Guest", "pw").expect("guest");
    let mut now = 1000.0;
    assert!(run(&mut server, &mut [&mut host, &mut guest], &mut now, |c| c
        .iter()
        .all(|c| c.phase == Phase::Joined)));
    assert!(guest.world.is_none());
    host.tell_world(&noon);
    assert!(run(&mut server, &mut [&mut host, &mut guest], &mut now, |c| c[1].world.is_some()));
    assert_eq!(guest.world.expect("told").0, noon);
    assert!(host.world.is_none(), "not told back to the one who told it");

    // A server that tells a world of its own tells everyone, and takes no
    // other.
    let night = WorldState { hour: 3, minute: 0, second: 0, ..noon };
    let (mut alone, addr) = server_with(|s| s.tell_world(Some(night)));
    let mut a = Client::connect(&addr, "A", "pw").expect("a");
    let mut b = Client::connect(&addr, "B", "pw").expect("b");
    let mut told = false;
    for _ in 0..4 {
        a.tell_world(&noon);
        if run(&mut alone, &mut [&mut a, &mut b], &mut now, |c| c.iter().all(|c| c.world.is_some())) {
            told = true;
            break;
        }
    }
    assert!(told, "the server's own world reached both");
    assert_eq!((a.world.expect("told").0, b.world.expect("told").0), (night, night));
}

fn server_with(set: impl FnOnce(&mut Server)) -> (Server, String) {
    let (mut server, addr) = server("pw", 16);
    set(&mut server);
    (server, addr)
}

/// A hit one player's game deals reaches the player hit, once, however
/// often it is sent on the way; and nobody else.
#[test]
fn a_hit_reaches_the_player_hit_once() {
    let (mut server, addr) = server("pw", 16);
    let mut a = Client::connect(&addr, "A", "pw").expect("a");
    let mut b = Client::connect(&addr, "B", "pw").expect("b");
    let mut c = Client::connect(&addr, "C", "pw").expect("c");
    let mut now = 1000.0;
    assert!(run(&mut server, &mut [&mut a, &mut b, &mut c], &mut now, |c| c
        .iter()
        .all(|c| c.phase == Phase::Joined && c.roster.len() == 3)));
    let (a_id, b_id) = (a.id.expect("a in"), b.id.expect("b in"));
    a.hit(b_id, 34);
    a.hit(b_id, 20);
    // Long enough for every sending of both hits.
    let mut taken = Vec::new();
    for _ in 0..3 {
        run(&mut server, &mut [&mut a, &mut b, &mut c], &mut now, |_| false);
        taken.extend(b.take_damage());
    }
    taken.sort();
    assert_eq!(taken, [(a_id, 20), (a_id, 34)], "each hit once, from the one who dealt it");
    assert!(c.take_damage().is_empty() && a.take_damage().is_empty(), "and nobody else is hit");
    // A hit on oneself, or on nobody, goes nowhere.
    a.hit(a_id, 50);
    a.hit(15, 50);
    run(&mut server, &mut [&mut a, &mut b, &mut c], &mut now, |_| false);
    assert!(a.take_damage().is_empty() && b.take_damage().is_empty() && c.take_damage().is_empty());
}

/// The people of the host's world reach the others, each under their
/// number, and are shown where they were told to be; one not told of any
/// more goes.
#[test]
fn the_hosts_people_reach_the_others() {
    let (mut server, addr) = server("pw", 16);
    let mut host = Client::connect(&addr, "Host", "pw").expect("host");
    let mut guest = Client::connect(&addr, "Guest", "pw").expect("guest");
    let mut now = 1000.0;
    assert!(run(&mut server, &mut [&mut host, &mut guest], &mut now, |c| c
        .iter()
        .all(|c| c.phase == Phase::Joined)));
    let person = |x: f32| PlayerState {
        position: [x, 20.0, 5.0],
        gait: Gait::Walk,
        health: 200,
        model: 0x6b13_b6b4_3f95_9856,
        ..PlayerState::default()
    };
    // Twenty-three people, told a few times as a game does: more than one
    // message takes.
    let people: Vec<(u16, PlayerState)> = (0..23u16).map(|n| (n + 100, person(f32::from(n)))).collect();
    let mut seen = Vec::new();
    for _ in 0..30 {
        host.tell_crowd(&people, now);
        run(&mut server, &mut [&mut host, &mut guest], &mut now, |_| true);
        now += 60.0;
        seen = guest.crowd_views(now);
        if seen.len() == people.len() {
            break;
        }
    }
    seen.sort_by_key(|(number, _)| *number);
    assert_eq!(seen.len(), 23, "every one of them");
    assert_eq!(seen[0].0, 100);
    assert_eq!(seen[22].1.position, [22.0, 20.0, 5.0]);
    assert!(host.crowd_views(now).is_empty(), "not told back to the one who told them");
    // No longer told of: they go.
    for _ in 0..40 {
        run(&mut server, &mut [&mut host, &mut guest], &mut now, |_| true);
        now += 100.0;
    }
    assert!(guest.crowd_views(now).is_empty());
}

/// A state that carries the time it was read at reaches the others with
/// that time, once: told again while there is no newer reading, it keeps
/// the player there without counting as a new place in time.
#[test]
fn a_reading_keeps_its_own_time_and_is_one_reading_however_often_told() {
    let (mut server, addr) = server("pw", 16);
    let mut a = Client::connect(&addr, "A", "pw").expect("a");
    let mut b = Client::connect(&addr, "B", "pw").expect("b");
    let mut now = 1000.0;
    assert!(run(&mut server, &mut [&mut a, &mut b], &mut now, |c| c.iter().all(|c| c.phase == Phase::Joined)));
    // A's game read this at 5000 of A's clock; it is told for a second
    // (the game is paused: no newer reading).
    let read = PlayerState {
        time: 5000,
        position: [10.0, 20.0, 5.0],
        health: 200,
        model: 0x6b13_b6b4_3f95_9856,
        ..PlayerState::default()
    };
    for _ in 0..200 {
        a.turn(now, Some(&read));
        b.turn(now, None);
        for _ in 0..4 {
            server.turn(Duration::from_millis(1)).expect("server turn");
        }
        now += 5.0;
    }
    let seen = b.views(now);
    assert_eq!(seen.len(), 1, "A is there, though nothing new was read for a second");
    assert_eq!(seen[0].state.position, [10.0, 20.0, 5.0]);
    assert_eq!(seen[0].state.time, 5000, "with the time it was read at");
    // A newer reading, 33 ms on and half a metre on: B has them between
    // the two, by the readings' own times.
    let next = PlayerState { time: 5033, position: [10.5, 20.0, 5.0], ..read };
    for _ in 0..40 {
        a.turn(now, Some(&next));
        b.turn(now, None);
        for _ in 0..4 {
            server.turn(Duration::from_millis(1)).expect("server turn");
        }
        now += 5.0;
    }
    let seen = b.views(now);
    assert_eq!(seen[0].state.position, [10.5, 20.0, 5.0]);
    assert_eq!(seen[0].state.time, 5033);
}

/// A hit a joined player's game deals to one of the host's people reaches
/// the host's game, once, naming who dealt it.
#[test]
fn a_hit_on_one_of_the_hosts_people_reaches_the_host() {
    let (mut server, addr) = server("pw", 16);
    let mut host = Client::connect(&addr, "Host", "pw").expect("host");
    let mut guest = Client::connect(&addr, "Guest", "pw").expect("guest");
    let mut now = 1000.0;
    assert!(run(&mut server, &mut [&mut host, &mut guest], &mut now, |c| c
        .iter()
        .all(|c| c.phase == Phase::Joined)));
    let guest_id = guest.id.expect("in");
    guest.crowd_hit(311, 0x3f95_9856, 120);
    let mut taken = Vec::new();
    for _ in 0..3 {
        run(&mut server, &mut [&mut host, &mut guest], &mut now, |_| false);
        taken.extend(host.take_crowd_damage());
    }
    assert_eq!(taken, [(guest_id, 311, 0x3f95_9856, 120)]);
    assert!(guest.take_crowd_damage().is_empty());
}
