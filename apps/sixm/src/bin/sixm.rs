//! GTA 6 Co-op, the app (its files are called SixM): started after the game, on whatever layer
//! runs it. It finds the running game, puts the game side into it
//! (`sixm_hook.dll`, beside it), asks whether to host or to join and what is
//! needed for that, and then says where the session stands until Enter ends
//! it.
//!
//! It works on a game that is the build the game side knows (1.0.2.1),
//! running in a program of the VIctory family: the title's code is found by
//! what it is, not by the program's name (`--into <program name or process
//! id>` names the process instead). On Linux the app is run inside the
//! game's own Wine (`SixM.sh` does that).
//!
//! The app and the part in the game talk through two small files beside
//! them (`sixm-session.txt`, `sixm-status.txt`); `sixm.txt` keeps the answers of
//! the last time, but for the password.

#[cfg(not(windows))]
fn main() {
    eprintln!("{} is a Windows program: on Linux, SixM.sh runs it inside the running game's Wine.", victory_online::NAME);
    std::process::exit(1);
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    app::run()
}

#[cfg(windows)]
mod app {
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, PROCESSENTRY32W,
        Process32FirstW, Process32NextW, TH32CS_SNAPMODULE, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx};
    use windows_sys::Win32::System::Threading::{
        CreateRemoteThread, GetCurrentProcessId, GetExitCodeThread, OpenProcess,
        PROCESS_CREATE_THREAD, PROCESS_QUERY_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_VM_OPERATION,
        PROCESS_VM_READ, PROCESS_VM_WRITE, WaitForSingleObject,
    };

    use victory_online::story;

    const HOOK: &str = "sixm_hook.dll";
    /// The copy the game loads, so the file can be replaced by a newer one
    /// while a game still has the old one.
    const LOADED: &str = "sixm_hook.loaded.dll";
    const SESSION_FILE: &str = "sixm-session.txt";
    const STATUS_FILE: &str = "sixm-status.txt";
    const ANSWERS_FILE: &str = "sixm.txt";
    /// The title's image is larger than this: smaller modules are not read.
    const TITLE_AT_LEAST: usize = 0x460_0000;

    fn name_of(wide: &[u16]) -> String {
        let len = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
        String::from_utf16_lossy(&wide[..len])
    }

    /// Every running process but this one: (id, program name).
    fn processes() -> Vec<(u32, String)> {
        let mut out = Vec::new();
        // SAFETY: plain process listing.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snapshot, &mut entry);
            while more != 0 {
                if entry.th32ProcessID != GetCurrentProcessId() && entry.th32ProcessID != 0 {
                    out.push((entry.th32ProcessID, name_of(&entry.szExeFile)));
                }
                more = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
        }
        out
    }

    /// The modules of a process: (name, base, size). Empty if it may not be
    /// looked into.
    fn modules(process: u32) -> Vec<(String, usize, usize)> {
        let mut out = Vec::new();
        // SAFETY: plain module listing.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, process);
            if snapshot == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut entry: MODULEENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
            let mut more = Module32FirstW(snapshot, &mut entry);
            while more != 0 {
                out.push((
                    name_of(&entry.szModule),
                    entry.modBaseAddr as usize,
                    entry.modBaseSize as usize,
                ));
                more = Module32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
        }
        out
    }

    /// Whether the process holds the title: one of its large modules is the
    /// build the game side knows.
    fn holds_title(process: u32, modules: &[(String, usize, usize)]) -> bool {
        // SAFETY: reads of another process's memory through a handle opened
        // for reading only; a read that fails gives nothing.
        unsafe {
            let handle: HANDLE = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, process);
            if handle.is_null() {
                return false;
            }
            let found = modules.iter().any(|(_, base, size)| {
                *size >= TITLE_AT_LEAST
                    && victory_online_game::title_by(*size, &|at, len| {
                        let mut bytes = vec![0u8; len];
                        let mut got = 0usize;
                        (ReadProcessMemory(handle, (base + at) as _, bytes.as_mut_ptr().cast(), len, &mut got) != 0
                            && got == len)
                            .then_some(bytes)
                    })
            });
            CloseHandle(handle);
            found
        }
    }

    /// The running game: (process id, program name, whether the game side
    /// is in it already).
    fn find_game() -> Option<(u32, String, bool)> {
        processes().into_iter().find_map(|(id, name)| {
            let modules = modules(id);
            holds_title(id, &modules).then(|| {
                let loaded = modules.iter().any(|(m, _, _)| m.eq_ignore_ascii_case(LOADED));
                (id, name, loaded)
            })
        })
    }

    /// Has the process load the library at `path`.
    fn load_into(process: u32, path: &Path) -> Result<(), &'static str> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let bytes = wide.len() * 2;
        // SAFETY: memory of the other process that we allocate and fill, and
        // a thread in it that runs Windows' own LoadLibraryW on that path;
        // the function is at the same address in every process.
        unsafe {
            let access = PROCESS_CREATE_THREAD
                | PROCESS_QUERY_INFORMATION
                | PROCESS_VM_OPERATION
                | PROCESS_VM_WRITE
                | PROCESS_VM_READ;
            let handle: HANDLE = OpenProcess(access, 0, process);
            if handle.is_null() {
                return Err("the game's process could not be opened (is it run by another user, or as administrator?)");
            }
            let done = (|| {
                let there = VirtualAllocEx(handle, std::ptr::null(), bytes, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
                if there.is_null() {
                    return Err("no memory in the game's process");
                }
                if WriteProcessMemory(handle, there, wide.as_ptr().cast(), bytes, std::ptr::null_mut()) == 0 {
                    return Err("the game's memory could not be written");
                }
                let kernel: Vec<u16> = "kernel32.dll\0".encode_utf16().collect();
                let Some(load) = GetProcAddress(GetModuleHandleW(kernel.as_ptr()), c"LoadLibraryW".as_ptr().cast())
                else {
                    return Err("LoadLibraryW was not found");
                };
                let thread = CreateRemoteThread(
                    handle,
                    std::ptr::null(),
                    0,
                    Some(std::mem::transmute::<
                        unsafe extern "system" fn() -> isize,
                        unsafe extern "system" fn(*mut core::ffi::c_void) -> u32,
                    >(load)),
                    there,
                    0,
                    std::ptr::null_mut(),
                );
                if thread.is_null() {
                    return Err("no thread could be started in the game");
                }
                WaitForSingleObject(thread, 15_000);
                let mut code = 0;
                GetExitCodeThread(thread, &mut code);
                CloseHandle(thread);
                if code == 0 {
                    return Err("the game could not load the app's file (sixm_hook.loaded.dll)");
                }
                Ok(())
            })();
            CloseHandle(handle);
            done
        }
    }

    /// Asks `what`, offering `last` (taken with Enter).
    fn ask(what: &str, last: &str) -> String {
        if last.is_empty() {
            print!("{what}: ");
        } else {
            print!("{what} [{last}]: ");
        }
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        // Nobody there to answer (the input is closed): nothing is done.
        if std::io::stdin().read_line(&mut line).unwrap_or(0) == 0 {
            println!();
            std::process::exit(4);
        }
        let line = line.trim();
        if line.is_empty() { last.to_owned() } else { line.to_owned() }
    }

    /// Asks a yes-or-no question, offering `last`.
    fn yes(what: &str, last: bool) -> bool {
        let answer = ask(&format!("{what} (y/n)"), if last { "y" } else { "n" });
        answer.to_ascii_lowercase().starts_with('y')
    }

    /// The value of `name` in `NAME=value` lines.
    fn value<'a>(lines: &'a str, name: &str) -> &'a str {
        lines
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix('='))
            .unwrap_or_default()
            .trim()
    }

    /// `line` without the time an answer takes (", 6 ms").
    fn steady(line: &str) -> String {
        let mut out = String::new();
        let mut rest = line;
        while let Some(at) = rest.find(", ") {
            let after = &rest[at + 2..];
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 && after[digits..].starts_with(" ms") {
                out.push_str(&rest[..at]);
                rest = &after[digits + 3..];
            } else {
                out.push_str(&rest[..at + 2]);
                rest = after;
            }
        }
        out + rest
    }

    /// Writes `text` to `file` by way of a file beside it.
    fn write_whole(file: &Path, text: &str) {
        let aside = file.with_extension("new");
        if std::fs::write(&aside, text).is_ok() {
            let _ = std::fs::rename(&aside, file);
        }
    }

    /// Asks what session to be in: the session file's text. `None`: the
    /// player asks for their own story back instead (offered when someone
    /// else's is in place: `placed`).
    fn ask_session(folder: &Path, placed: Option<&story::Record>) -> Option<String> {
        let answers = folder.join(ANSWERS_FILE);
        let last = std::fs::read_to_string(&answers).unwrap_or_default();
        let or = |name: &str, otherwise: &str| {
            let was = value(&last, name);
            if was.is_empty() { otherwise.to_owned() } else { was.to_owned() }
        };
        let question = if placed.is_some() {
            "Host a session, join one, or just get your own story back? (h/j/o)"
        } else {
            "Host a session, or join one? (h/j)"
        };
        let hosting = loop {
            match ask(question, &or("mode", "j")).to_ascii_lowercase().chars().next() {
                Some('h') => break true,
                Some('j') => break false,
                Some('o') if placed.is_some() => return None,
                _ => {}
            }
        };
        // What is kept for the next time (never the password): the old
        // answers, with this time's over them.
        let mut kept: Vec<(String, String)> = last
            .lines()
            .filter_map(|l| l.split_once('='))
            .map(|(n, v)| (n.to_owned(), v.to_owned()))
            .collect();
        let mut keep = |name: &str, answer: &str| {
            kept.retain(|(n, _)| n != name);
            kept.push((name.to_owned(), answer.to_owned()));
        };
        let mut session = String::new();
        keep("mode", if hosting { "h" } else { "j" });
        if hosting {
            session.push_str("VICTORY_ONLINE_SESSION=host\n");
            let outside = yes(
                "Let friends outside your home network in (asks your router to open the port)",
                or("internet", "n") == "y",
            );
            // Test players (steered by keys, with no game) are let in only
            // if `test=y` is written into the kept answers (sixm.txt): a
            // switch for trying things out, not a question.
            let tests = or("test", "n") == "y";
            let shares = yes(
                "Share your story with those who join (they get a copy of your newest save)",
                or("share", "y") == "y",
            );
            session.push_str(&format!(
                "VICTORY_ONLINE_INTERNET={}\nVICTORY_ONLINE_TEST={}\nVICTORY_ONLINE_STORY={}\n",
                u8::from(outside),
                u8::from(tests),
                u8::from(shares)
            ));
            keep("internet", if outside { "y" } else { "n" });
            keep("test", if tests { "y" } else { "n" });
            keep("share", if shares { "y" } else { "n" });
        } else {
            session.push_str("VICTORY_ONLINE_SESSION=join\n");
            let mut address = String::new();
            while address.is_empty() {
                address = ask("Host address", &or("address", ""));
            }
            session.push_str(&format!("VICTORY_ONLINE_SERVER={address}\n"));
            keep("address", &address);
            let story = yes(
                "Play in the host's story (their save, money, weapons; your own saves are set aside and kept)",
                or("story", "y") == "y",
            );
            session.push_str(&format!("VICTORY_ONLINE_STORY={}\n", u8::from(story)));
            keep("story", if story { "y" } else { "n" });
        }
        // One set of people for everyone: both the host and those who join
        // say yes for it to be.
        let crowd = yes(
            if hosting {
                "Show the people near you to those who join, in place of their own (new, heavy)"
            } else {
                "See the host's people in place of your own (new, heavy; the host must have said yes too)"
            },
            or("crowd", "n") == "y",
        );
        session.push_str(&format!("VICTORY_ONLINE_CROWD={}\n", u8::from(crowd)));
        keep("crowd", if crowd { "y" } else { "n" });
        let port = ask("Port", &or("port", "47600"));
        let password = ask("Session password (Enter if none)", "");
        let name = ask("Your name", &or("name", "Player"));
        session.push_str(&format!(
            "VICTORY_ONLINE_PORT={port}\nVICTORY_ONLINE_NAME={name}\nVICTORY_ONLINE_KEY={password}\n"
        ));
        // Where the game's saves are, if the player wrote it into the kept
        // answers (`saves_folder=`) because they are not where layers
        // usually keep them.
        let named = or("saves_folder", "");
        if !named.is_empty() {
            session.push_str(&format!("VICTORY_ONLINE_SAVES={named}\n"));
        }
        // The others on the map, and fighting between players: on unless
        // `map=n` / `fight=n` is written into the kept answers (sixm.txt).
        session.push_str(&format!(
            "VICTORY_ONLINE_MAP={}\nVICTORY_ONLINE_FIGHT={}\n",
            u8::from(or("map", "y") != "n"),
            u8::from(or("fight", "y") != "n")
        ));
        // Joined, the player starts beside the host: unless `beside=n` is
        // written into the kept answers (sixm.txt).
        session.push_str(&format!(
            "VICTORY_ONLINE_BESIDE={}\n",
            u8::from(or("beside", "y") != "n")
        ));
        // The host's clock and weather for everyone: on unless `clock=n`
        // is written into the kept answers (sixm.txt).
        session.push_str(&format!(
            "VICTORY_ONLINE_CLOCK={}\n",
            u8::from(or("clock", "y") != "n")
        ));
        // The sign under the game's clock: there unless `indicator=n` is
        // written into the kept answers (sixm.txt).
        session.push_str(&format!(
            "VICTORY_ONLINE_INDICATOR={}\n",
            u8::from(or("indicator", "y") != "n")
        ));
        keep("port", &port);
        keep("name", &name);
        let text: String = kept.iter().map(|(n, v)| format!("{n}={v}\n")).collect();
        let _ = std::fs::write(answers, text);
        Some(session)
    }

    fn wait_enter(text: &str) {
        ask(text, "");
    }

    /// Keeps `name=value` among the kept answers.
    fn remember(folder: &Path, name: &str, answer: &str) {
        let file = folder.join(ANSWERS_FILE);
        let last = std::fs::read_to_string(&file).unwrap_or_default();
        let mut text: String = last
            .lines()
            .filter(|l| l.split_once('=').is_none_or(|(n, _)| n != name))
            .map(|l| format!("{l}\n"))
            .collect();
        text.push_str(&format!("{name}={answer}\n"));
        let _ = std::fs::write(file, text);
    }

    /// The game's saves folder as the part in the game last told it, if it
    /// is still there.
    fn known_saves(folder: &Path) -> Option<PathBuf> {
        let last = std::fs::read_to_string(folder.join(ANSWERS_FILE)).unwrap_or_default();
        let saves = value(&last, "saves");
        (!saves.is_empty() && Path::new(saves).is_dir()).then(|| PathBuf::from(saves))
    }

    /// A handle that tells when the process ends; null if it may not be had.
    fn watch(process: u32) -> HANDLE {
        // SAFETY: a handle for waiting only.
        unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, process) }
    }

    /// Whether the process `watched` has ended.
    fn ended(watched: HANDLE) -> bool {
        // SAFETY: a wait of no time on a handle of ours.
        !watched.is_null() && unsafe { WaitForSingleObject(watched, 0) } == 0
    }

    /// What the player types from here on, line by line, without holding
    /// the program up.
    fn typed_lines() -> std::sync::mpsc::Receiver<String> {
        let (send, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            loop {
                let mut line = String::new();
                if std::io::stdin().read_line(&mut line).unwrap_or(0) == 0 || send.send(line).is_err() {
                    return;
                }
            }
        });
        lines
    }

    /// What the watcher did, said in a small file beside the app (and by
    /// the launcher on Linux).
    const RESULT_FILE: &str = "sixm-after-result.txt";

    /// Has the saves looked after once the game `process` has closed, with
    /// nothing more asked of the player: a copy of this program is started
    /// that outlives this window (`--watch`). On Linux the launcher (SixM.sh)
    /// does that itself, outside Wine, and says so (`SIXM_NATIVE_WATCH`).
    fn arm_watcher(process: u32) {
        use std::os::windows::process::CommandExt;
        if std::env::var_os("SIXM_NATIVE_WATCH").is_some() {
            return;
        }
        let Ok(this) = std::env::current_exe() else { return };
        // No window, and not ended with this one.
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        let _ = std::process::Command::new(this)
            .args(["--watch", &process.to_string()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
            .spawn();
    }

    /// The watcher (`--watch <process>`): waits for the game to close, then
    /// does what is due to the saves (a story asked for is put in place; the
    /// player's own saves are put back after a game in someone's story),
    /// and tells the player in a small window.
    fn watch_mode(folder: &Path, process: u32) -> ExitCode {
        use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
        use windows_sys::Win32::System::Threading::CreateMutexW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW};
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        // One watcher for a game: a second one leaves it to the first.
        let name = wide(&format!("SixM-watch-{process}"));
        // SAFETY: a named mutex held for this program's life.
        let already = unsafe {
            let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS
        };
        if already {
            return ExitCode::SUCCESS;
        }
        let watched = watch(process);
        loop {
            let gone = if watched.is_null() {
                !processes().iter().any(|(id, _)| *id == process)
            } else {
                ended(watched)
            };
            if gone {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        // What the game was writing as it closed is on the disk.
        std::thread::sleep(Duration::from_millis(1500));
        let said = match story::after_game(folder) {
            Ok(after) => after.line(),
            Err(e) => format!(
                "The saves could not be changed: {e}. Your own saves are safe: in place, or set aside in the folder 6m beside the game's saves."
            ),
        };
        let _ = std::fs::write(folder.join(RESULT_FILE), format!("{said}\n"));
        if !said.is_empty() && std::env::var_os("SIXM_QUIET").is_none() {
            let (text, title) = (wide(&said), wide(victory_online::NAME));
            // SAFETY: a plain message window.
            unsafe {
                MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND);
            }
        }
        ExitCode::SUCCESS
    }

    /// What the watcher said it did, once it has (it writes it within a few
    /// seconds of the game's end); empty if it said nothing.
    fn watcher_said(folder: &Path, since: std::time::SystemTime) -> String {
        let file = folder.join(RESULT_FILE);
        for _ in 0..40 {
            let fresh = std::fs::metadata(&file).and_then(|m| m.modified()).is_ok_and(|at| at >= since);
            if fresh {
                return std::fs::read_to_string(&file).unwrap_or_default().trim().to_owned();
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        String::new()
    }

    pub fn run() -> ExitCode {
        let Some(folder) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_owned)) else {
            eprintln!("where this program is could not be told");
            return ExitCode::FAILURE;
        };
        // Answers kept under the project's earlier name stay known.
        story::carry_over(&folder);
        // `--watch <process>`: the watcher this program starts for a game.
        if let Some(process) = std::env::args()
            .skip_while(|a| a != "--watch")
            .nth(1)
            .and_then(|p| p.parse::<u32>().ok())
        {
            return watch_mode(&folder, process);
        }
        println!("{} {}", victory_online::NAME, env!("CARGO_PKG_VERSION"));
        println!("Story mode with friends: start your game, load into the world, then this.\n");
        let started_at = std::time::SystemTime::now();
        let hook: PathBuf = folder.join(HOOK);
        if !hook.is_file() {
            eprintln!("{HOOK} is missing beside this program: get both files again");
            wait_enter("Press Enter to close");
            return ExitCode::FAILURE;
        }
        // `--into <program name or process id>` names the game's process
        // instead of looking for it (for a game the search misses).
        let named = std::env::args().skip_while(|a| a != "--into").nth(1);
        print!("looking for the running game... ");
        let _ = std::io::stdout().flush();
        let game = match &named {
            None => find_game(),
            Some(named) => processes()
                .into_iter()
                .find(|(id, name)| name.eq_ignore_ascii_case(named) || id.to_string() == *named)
                .map(|(id, name)| {
                    let loaded = modules(id).iter().any(|(m, _, _)| m.eq_ignore_ascii_case(LOADED));
                    (id, name, loaded)
                }),
        };
        // Whose story is in place of the player's own saves, if one is.
        let saves = known_saves(&folder);
        let placed = saves.as_deref().and_then(story::in_place);
        let Some((process, program, loaded)) = game else {
            println!("not found.");
            // No game runs: what is due to the saves is done now, unasked
            // (the player's own saves back after a game in someone's story).
            match story::after_game(&folder) {
                Ok(after) if !after.line().is_empty() => println!("\n{}\n", after.line()),
                Ok(_) => {}
                Err(e) => println!("\nThe saves could not be changed: {e}. Your own saves are safe: in place, or set aside in the folder 6m beside the game's saves.\n"),
            }
            println!("Start the game (build 1.0.2.1, on a VIctory layer) and load into the world, then start this again.");
            println!("If the game is running as administrator, this must be too.");
            wait_enter("Press Enter to close");
            return ExitCode::from(2);
        };
        println!("found: {program} (process {process}).");
        let watched = watch(process);
        if let (Some(saves), Some(placed)) = (&saves, &placed) {
            // A game runs with someone's story in place: from here on the
            // player's own saves return by themselves when it is closed.
            let _ = story::mark_played(saves);
            arm_watcher(process);
            println!(
                "You are in {}'s story. Your own saves are set aside, safe, and come back by themselves",
                placed.name
            );
            println!("when you close the game: nothing to do.");
        }
        let (session, status) = (folder.join(SESSION_FILE), folder.join(STATUS_FILE));
        let Some(text) = ask_session(&folder, placed.as_ref()) else {
            // Their own story back: it is the closing of the game that does it.
            println!();
            println!("Close your game: your own saves are back in place the moment it is closed.");
            if std::env::var_os("SIXM_NATIVE_WATCH").is_none() {
                while !ended(watched) {
                    std::thread::sleep(Duration::from_millis(500));
                }
                println!("{}", watcher_said(&folder, started_at));
                wait_enter("Press Enter to close");
            }
            return ExitCode::SUCCESS;
        };
        println!();
        if !loaded {
            // A status from another run says nothing about this one.
            let _ = std::fs::remove_file(&status);
            write_whole(&session, &text);
            let copy = folder.join(LOADED);
            if let Err(e) = std::fs::copy(&hook, &copy) {
                eprintln!("{LOADED} could not be written beside this program: {e}");
                wait_enter("Press Enter to close");
                return ExitCode::FAILURE;
            }
            if let Err(why) = load_into(process, &copy) {
                eprintln!("{} could not be put into the game: {why}", victory_online::NAME);
                wait_enter("Press Enter to close");
                return ExitCode::FAILURE;
            }
        } else {
            println!("{} is in this game already: only the session changes.", victory_online::NAME);
            write_whole(&session, &text);
        }
        // What the part in the game says, as it changes.
        let started = Instant::now();
        let mut said = String::new();
        let typed = typed_lines();
        // The story: what was last said of it, the one last offered, and
        // whether the player asked to move into it.
        let (mut story_said, mut offered, mut moving) = (String::new(), String::new(), false);
        let mut saves_told = saves.is_some();
        println!("In the game, bring the HUD up (the pad's down): the small tag under the clock shows it is on, a green dot and the number of players.");
        println!("Press Enter to leave the session and close.\n");
        loop {
            let now = std::fs::read_to_string(&status).unwrap_or_default();
            // Where the game's saves are, for the next time too.
            let saves_now = value(&now, "saves");
            if !saves_told && !saves_now.is_empty() {
                remember(&folder, "saves", saves_now);
                saves_told = true;
            }
            // The story: said as it changes; a fetched one is offered.
            let (word, from, id) = (value(&now, "story"), value(&now, "story_from"), value(&now, "story_id"));
            let line = value(&now, "story_line");
            if !line.is_empty() && word != story_said {
                println!("{line}");
                story_said = word.to_owned();
            }
            if word == "ready" && id != offered && !saves_now.is_empty() {
                offered = id.to_owned();
                println!();
                if placed.as_ref().is_some_and(|p| p.name == from) {
                    println!("{from} has a newer save than the one you are in.");
                    println!("  To move to it: type s and press Enter, then close your game.");
                } else {
                    println!("To play in {from}'s story: type s and press Enter, then close your game.");
                }
                println!("  Once the game is closed, it is put in place of your saves: yours are copied");
                println!("  to a backup and set aside, and nothing is deleted. They come back by themselves");
                println!("  when you close the game after playing in it. To stay in your own story, do nothing.");
                println!();
            }
            if ended(watched) {
                println!("The game was closed.");
                // What was due to the saves is done by the watcher (on Linux
                // by the launcher, which says it itself).
                if (moving || placed.is_some()) && std::env::var_os("SIXM_NATIVE_WATCH").is_none() {
                    let said = watcher_said(&folder, started_at);
                    if !said.is_empty() {
                        println!("{said}");
                    }
                }
                let _ = typed.recv_timeout(Duration::from_secs(3600));
                return ExitCode::SUCCESS;
            }
            if now.is_empty() && started.elapsed() > Duration::from_secs(15) && said.is_empty() {
                println!("the game has not answered: look at sixm.log beside this program.");
                said = "-".into();
            }
            if value(&now, "attached") == "no" {
                println!("not attached: {}", value(&now, "problem"));
                println!("Press Enter to close");
                let _ = typed.recv_timeout(Duration::from_secs(3600));
                return ExitCode::from(3);
            }
            if value(&now, "attached") == "yes" {
                let line = format!(
                    "{}{}{}",
                    value(&now, "state"),
                    match value(&now, "who") {
                        "" => String::new(),
                        who => format!(": {who}"),
                    },
                    match value(&now, "addresses") {
                        "" => String::new(),
                        addresses => format!("\n  {addresses}"),
                    }
                );
                // Said again when something of it changes other than the
                // time an answer takes, which changes all the while.
                if steady(&line) != steady(&said) {
                    if said.is_empty() || said == "-" {
                        println!(
                            "attached: {} commands found; it can make people: {}, vehicles: {}{}",
                            value(&now, "commands"),
                            value(&now, "people"),
                            value(&now, "vehicles"),
                            if value(&now, "in_the_world") == "true" { "" } else { " (waiting for the game to be in the world)" }
                        );
                    }
                    println!("{line}");
                    said = line;
                }
            }
            match typed.recv_timeout(Duration::from_millis(500)) {
                // s: into the host's story, once the game is closed.
                Ok(line) if line.trim().eq_ignore_ascii_case("s") && word == "ready" && !saves_now.is_empty() => {
                    // Asked of the watcher: done once the game has closed.
                    if story::ask_place(&folder, saves_now).is_ok() {
                        moving = true;
                        arm_watcher(process);
                        println!("Close your game now (save first, if you want to keep where you are in your own story).");
                        println!("The rest is done by itself once the game is closed. Enter calls it off and leaves.");
                    } else {
                        println!("That could not be noted beside this program: nothing was changed.");
                    }
                }
                Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    if moving {
                        story::ask_nothing(&folder);
                        println!("called off: your saves stay as they are.");
                    }
                    break;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
        // The indicator's setting stays as the session had it.
        let sign = text.lines().find(|l| l.starts_with("VICTORY_ONLINE_INDICATOR=")).unwrap_or_default();
        write_whole(&session, &format!("VICTORY_ONLINE_SESSION=off\n{sign}\n"));
        println!("left the session. {} stays in the game, doing nothing, until the game closes.", victory_online::NAME);
        if let Some(placed) = &placed {
            println!(
                "You are still in {}'s story until you close the game; your own saves come back by themselves then.",
                placed.name
            );
        }
        std::thread::sleep(Duration::from_millis(800));
        ExitCode::SUCCESS
    }
}
