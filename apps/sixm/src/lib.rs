//! GTA 6 Co-op (the app, SixM), the part that lives in the game: loaded into the
//! running game by the app (`sixm`), on whatever layer runs the game. It
//! finds the title's image, checks that it is the build it knows, seats the
//! game side among the title's scripts (`victory-online-game`), and then
//! does what the app asks through two small files beside it:
//!
//! - `sixm-session.txt`, written by the app: the session to be in, as
//!   `NAME=value` lines (`VICTORY_ONLINE_SESSION=host|join|off`, `_SERVER`,
//!   `_PORT`, `_NAME`, `_KEY`, `_INTERNET`, `_TEST`, `_INDICATOR`, `_CLOCK`,
//!   `_MAP`, `_FIGHT`, `_BESIDE`, `_CROWD`, `_STORY`, `_SAVES`). Read again
//!   whenever it changes.
//! - `sixm-status.txt`, written here once a second: whether it is attached,
//!   where the session stands, who is in it, what to tell friends, where
//!   the game's saves are and where the story stands (shared by a host,
//!   fetched and kept ready for a player who joined; see
//!   `victory_online::story`). The saves themselves are only read here; it
//!   is the app that puts a fetched story in place, once the game is closed.
//!
//! `sixm.log` beside them says what it found. Nothing of the game or of its
//! layer is changed on disk, and a game that is not the known build is left
//! alone.
#![cfg(windows)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use victory_online::Settings;

static MODULE: AtomicUsize = AtomicUsize::new(0);

/// The names of the files the app and this part talk through.
pub const SESSION_FILE: &str = "sixm-session.txt";
pub const STATUS_FILE: &str = "sixm-status.txt";
pub const LOG_FILE: &str = "sixm.log";
pub const TUNE_FILE: &str = "sixm-tune.txt";

/// The folder this part's file is in.
fn folder() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
    let mut name = [0u16; 1024];
    // SAFETY: room for the name; our own module.
    let len = unsafe {
        GetModuleFileNameW(MODULE.load(Ordering::Relaxed) as _, name.as_mut_ptr(), name.len() as u32)
    } as usize;
    let path = PathBuf::from(std::ffi::OsString::from_wide(&name[..len]));
    path.parent().map(Into::into)
}

/// The title's image in this process: the loaded module that is the build
/// the game side knows.
fn title_image() -> Option<(usize, usize)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE,
    };
    // SAFETY: plain module listing of our own process; each module's bytes
    // are read inside its size.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: MODULEENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
        let mut found = None;
        let mut more = Module32FirstW(snapshot, &mut entry);
        while more != 0 {
            let (base, size) = (entry.modBaseAddr as usize, entry.modBaseSize as usize);
            if victory_online_game::is_title(base, size) {
                found = Some((base, size));
                break;
            }
            more = Module32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        found
    }
}

/// The folder the game's save containers are in, as the layer keeps them:
/// under its data folder (`VICTORY_DATA_DIR`, or the layer's usual place),
/// the provider folder saved to last. `None` before the first save.
fn saves_folder() -> Option<PathBuf> {
    let data = std::env::var_os("VICTORY_DATA_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("victory").join("data")))?;
    victory_online::story::provider_under(&data)
}

/// The `NAME=value` lines of `text`.
fn lines(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

/// Writes `text` to `file` by way of a file beside it, so that a reader
/// never sees half of it.
fn write_whole(file: &std::path::Path, text: &str) {
    let aside = file.with_extension("new");
    if std::fs::write(&aside, text).is_ok() {
        let _ = std::fs::rename(&aside, file);
    }
}

fn run() {
    let Some(folder) = folder() else { return };
    // What it finds and does, in a file beside it.
    if let Ok(log) = std::fs::File::create(folder.join(LOG_FILE)) {
        let _ = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(log))
            .try_init();
    }
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "SixM: loaded into the game");
    let status = folder.join(STATUS_FILE);
    let attached = match title_image() {
        None => Err("no game of the known build (1.0.2.1) in this program".to_owned()),
        // SAFETY: the title's image, found loaded; it stays for the process.
        Some((base, size)) => unsafe { victory_online_game::attach(base, size) },
    };
    let found = match attached {
        Ok(found) => found,
        Err(why) => {
            tracing::warn!(%why, "SixM: not attached");
            write_whole(&status, &format!("attached=no\nproblem={why}\n"));
            return;
        }
    };
    victory_online_game::set_tune_file(folder.join(TUNE_FILE));
    // The sign in the game that the app is there, with a session or without.
    victory_online_game::show_indicator(true);
    let session = folder.join(SESSION_FILE);
    let (mut asked, mut stamp) = (Settings::default(), None);
    let mut saves = saves_folder().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    loop {
        // The session the app asks for, whenever its file changes.
        let now = std::fs::metadata(&session).and_then(|m| m.modified()).ok();
        if now != stamp {
            stamp = now;
            let text = std::fs::read_to_string(&session).unwrap_or_default();
            let named = lines(&text);
            // Where the saves are is this side's to know (the app may
            // name another place).
            saves = saves_folder().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            let wanted = Settings::from(|name| {
                named
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, v)| v.clone())
                    .or_else(|| (name == "VICTORY_ONLINE_SAVES" && !saves.is_empty()).then(|| saves.clone()))
            });
            saves.clone_from(&wanted.saves);
            if wanted != asked {
                tracing::info!(mode = ?wanted.mode, server = %wanted.server, port = wanted.port, story = wanted.story, "SixM: the app asks for a session");
                if let Err(why) = victory_online::start(&wanted) {
                    tracing::warn!(%why, "SixM: the session did not start");
                }
                asked = wanted;
            }
        }
        let now = victory_online::status();
        let (story_id, story_from) = match &now.story {
            victory_online::StoryStatus::Sharing { id, .. } => (victory_online::story::hex(id), String::new()),
            victory_online::StoryStatus::Ready { id, from } | victory_online::StoryStatus::InPlace { id, from } => {
                (victory_online::story::hex(id), from.clone())
            }
            _ => (String::new(), String::new()),
        };
        write_whole(
            &status,
            &format!(
                "attached=yes\ncommands={} of {}\npeople={}\nvehicles={}\nin_the_world={}\nstate={}\nwho={}\naddresses={}\nsaves={}\nstory={}\nstory_line={}\nstory_id={}\nstory_from={}\n",
                found.commands,
                found.of,
                found.people,
                found.vehicles,
                victory_online_game::running(),
                now.line(),
                now.who(),
                now.addresses(),
                saves,
                now.story.word(),
                now.story.line(),
                story_id,
                story_from,
            ),
        );
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Called by Windows when this part is loaded into the game.
///
/// # Safety
/// As Windows calls it.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(module: usize, reason: u32, _: usize) -> i32 {
    const DLL_PROCESS_ATTACH: u32 = 1;
    if reason == DLL_PROCESS_ATTACH {
        MODULE.store(module, Ordering::Relaxed);
        // The work starts on a thread of its own once the loader is done.
        std::thread::spawn(run);
    }
    1
}
