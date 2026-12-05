//! The story's moves by hand, without the app and without a game running:
//! what the app does to the saves once a game is closed, as a small program
//! of its own (for looking, for putting one's own saves back when no game
//! and no app are at hand, and for trying the handover alone).
//!
//!   story where <data folder>            the saves folder under a layer's data folder
//!   story status <saves folder>          whose story is in place, what is ready
//!   story ready <saves folder> <from saves folder> <name>
//!                                        keeps the story of another saves folder ready
//!                                        here, as if fetched from the player <name>
//!   story place <saves folder>           puts the story kept ready in place
//!                                        (the own saves are copied and set aside)
//!   story back <saves folder>            puts the own saves back
//!   story after <the app's folder>       does what is due now that no game runs: puts
//!                                        in place a story the player asked the app for,
//!                                        or puts the own saves back after a game was
//!                                        run in someone's story (the app's launcher
//!                                        runs this by itself)
//!
//! `<saves folder>` is the folder the save containers are in (`.../saves/
//! <user>/<service>`), as `story where` prints it. Only while the game is
//! closed: a running game would save one story over the other.

use std::path::Path;
use std::process::ExitCode;

use victory_online::story;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        ["where", data] => match story::provider_under(Path::new(data)) {
            Some(provider) => {
                println!("{}", provider.display());
                Ok(())
            }
            None => Err("no saves under that folder".to_owned()),
        },
        ["status", provider] => {
            let provider = Path::new(provider);
            match story::in_place(provider) {
                Some(record) => println!(
                    "in place: {}'s story ({}), since {}; the own saves are set aside",
                    record.name,
                    story::hex(&record.id),
                    record.when
                ),
                None => println!("in place: the player's own saves"),
            }
            match story::ready(provider) {
                Some((record, story)) => println!(
                    "ready: {}'s story ({}, {} KB), fetched {}",
                    record.name,
                    story::hex(&story.id),
                    story.bytes.len().div_ceil(1024),
                    record.when
                ),
                None => println!("ready: none"),
            }
            match story::Story::pack(provider) {
                Ok(Some(story)) => println!(
                    "here now: {} containers, {} KB ({})",
                    story.containers().map_or(0, |c| c.len()),
                    story.bytes.len().div_ceil(1024),
                    story::hex(&story.id)
                ),
                Ok(None) => println!("here now: no save"),
                Err(e) => println!("here now: not readable: {e}"),
            }
            Ok(())
        }
        ["ready", provider, from, name] => match story::Story::pack(Path::new(from)) {
            Ok(Some(packed)) => story::keep_ready(Path::new(provider), name, &packed)
                .map(|()| println!("ready: {name}'s story ({} KB)", packed.bytes.len().div_ceil(1024)))
                .map_err(|e| e.to_string()),
            Ok(None) => Err("no save in the folder to take the story from".to_owned()),
            Err(e) => Err(e.to_string()),
        },
        ["place", provider] => story::put_in_place(Path::new(provider))
            .map(|record| println!("in place: {}'s story; the own saves are set aside", record.name))
            .map_err(|e| e.to_string()),
        // What the app's launcher runs once the game has closed (and when
        // started with no game): what is due is done, and said.
        ["after", app] => match story::after_game(Path::new(app)) {
            Ok(after) => {
                let line = after.line();
                if !line.is_empty() {
                    println!("{line}");
                }
                Ok(())
            }
            Err(e) => Err(format!(
                "The saves could not be changed: {e}. Your own saves are safe: in place, or set aside in the folder 6m beside the game's saves."
            )),
        },
        ["back", provider] => story::put_back(Path::new(provider))
            .map(|record| println!("the own saves are back; {}'s story is kept under 6m/stories", record.name))
            .map_err(|e| e.to_string()),
        _ => {
            eprintln!("usage: story where <data folder> | status <saves> | ready <saves> <from saves> <name> | place <saves> | back <saves> | after <the app's folder>");
            return ExitCode::from(2);
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
