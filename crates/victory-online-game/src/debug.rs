//! A test port for the people working on xmem online: lines sent to it are
//! run on the title's script thread, so a step can be tried in the running
//! game before it is written into the layer. Off unless
//! `VICTORY_ONLINE_DEBUG=<port>` is set; it listens on this machine only
//! (127.0.0.1) and takes one connection at a time.
//!
//! Numbers are hexadecimal; `+n` is an offset in the title's image.
//!
//! | Line | Does | Answers |
//! |---|---|---|
//! | `base` | | the image's address and size |
//! | `native <handler> [cells..]` | calls a script command handler | its four result cells |
//! | `call <function> [args..]` | calls a function the Windows way; an argument is a number, or `f:<decimal>` for a float | `rax` and `xmm0` |
//! | `alloc <bytes>` | a zeroed block, 16-byte aligned, never freed | its address |
//! | `read <address> <bytes>` | | the bytes |
//! | `write <address> <bytes as hex>` | | `ok` |
//! | `id <entity address>` | | the entity's 16-byte script id |
//!
//! A wrong call stops the game: this is a tool, not a feature.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

struct Job {
    line: String,
    answer: Sender<String>,
}

static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());

/// Listens on `port` of this machine and queues what is sent for [`service`].
pub(super) fn start(port: u16) {
    let listen = move || {
        let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!(port, error = %e, "online: the test port could not be opened");
                return;
            }
        };
        tracing::info!(port, "online: test port open on 127.0.0.1 (VICTORY_ONLINE_DEBUG)");
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let Ok(mut out) = stream.try_clone() else {
                continue;
            };
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                let (answer, wait) = channel();
                JOBS.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(Job { line, answer });
                let text = wait
                    .recv_timeout(Duration::from_secs(20))
                    .unwrap_or_else(|_| "error: not run, the game's scripts are not running".into());
                if writeln!(out, "{text}").is_err() {
                    break;
                }
            }
        }
    };
    if let Err(e) = std::thread::Builder::new()
        .name("online test port".into())
        .spawn(listen)
    {
        tracing::warn!(error = %e, "online: no thread for the test port");
    }
}

/// Runs what the port was sent.
///
/// # Safety
/// On a thread of the title's scripts, between two of their commands; the
/// image of `size` bytes is at `base`.
pub(super) unsafe fn service(base: usize, size: usize) {
    let jobs = match JOBS.try_lock() {
        Ok(mut jobs) if !jobs.is_empty() => std::mem::take(&mut *jobs),
        _ => return,
    };
    for job in jobs {
        // SAFETY: as this function's; what the line asks for is its sender's
        // to answer for.
        let text = unsafe { run(&job.line, base, size) }.unwrap_or_else(|e| format!("error: {e}"));
        let _ = job.answer.send(text);
    }
}

fn number(token: &str, base: usize) -> Result<u64, String> {
    let (text, add) = match token.strip_prefix('+') {
        Some(rest) => (rest, base as u64),
        None => (token, 0),
    };
    let text = text.trim_start_matches("0x").replace('_', "");
    u64::from_str_radix(&text, 16)
        .map(|v| v.wrapping_add(add))
        .map_err(|_| format!("not a number: {token}"))
}

unsafe fn run(line: &str, base: usize, size: usize) -> Result<String, String> {
    let mut tokens = line.split_whitespace();
    let Some(verb) = tokens.next() else {
        return Ok(String::new());
    };
    let rest: Vec<&str> = tokens.collect();
    let arg = |i: usize| -> Result<u64, String> {
        number(rest.get(i).ok_or("too few arguments")?, base)
    };
    match verb {
        "base" => Ok(format!("{base:x} {size:x}")),
        "native" => {
            let handler = arg(0)? as usize;
            if !(base..base + size).contains(&handler) {
                return Err("the handler is not in the image".into());
            }
            let cells = rest[1..]
                .iter()
                .map(|t| number(t, base))
                .collect::<Result<Vec<_>, _>>()?;
            // SAFETY: the sender's call, on the script thread.
            let r = unsafe { super::native::call_at(handler, &cells) };
            Ok(format!("{:x} {:x} {:x} {:x}", r[0], r[1], r[2], r[3]))
        }
        "call" => {
            let function = arg(0)? as usize;
            let mut args = [0u64; 8];
            if rest.len() > 9 {
                return Err("at most 8 arguments".into());
            }
            for (slot, token) in args.iter_mut().zip(&rest[1..]) {
                *slot = match token.strip_prefix("f:") {
                    Some(float) => u64::from(
                        float
                            .parse::<f32>()
                            .map_err(|_| format!("not a float: {token}"))?
                            .to_bits(),
                    ),
                    None => number(token, base)?,
                };
            }
            // SAFETY: the sender's call, on the script thread.
            let (rax, xmm0) = unsafe { super::call_any(function, &args) };
            Ok(format!("{rax:x} {xmm0:x}"))
        }
        "alloc" => {
            let bytes = arg(0)? as usize;
            if bytes == 0 || bytes > 1 << 20 {
                return Err("1 to 100000 bytes".into());
            }
            let block: &'static mut [u128] = vec![0u128; bytes.div_ceil(16)].leak();
            Ok(format!("{:x}", block.as_ptr() as usize))
        }
        "read" => {
            let (at, len) = (arg(0)? as usize, arg(1)? as usize);
            if len > 1 << 16 || !super::readable(at, len) {
                return Err("not readable".into());
            }
            // SAFETY: checked readable above.
            let bytes = unsafe { std::slice::from_raw_parts(at as *const u8, len) };
            Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
        }
        "write" => {
            let at = arg(0)? as usize;
            let hex = rest.get(1).ok_or("too few arguments")?;
            if hex.len() % 2 != 0 {
                return Err("an odd number of hex digits".into());
            }
            let bytes = (0..hex.len() / 2)
                .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16))
                .collect::<Result<Vec<u8>, _>>()
                .map_err(|_| "not hex".to_owned())?;
            if !super::writable(at, bytes.len()) {
                return Err("not writable".into());
            }
            // SAFETY: checked writable above.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) };
            Ok("ok".into())
        }
        "id" => {
            let entity = arg(0)? as usize;
            if !super::readable(entity, 0x100) {
                return Err("not readable".into());
            }
            // SAFETY: an entity of the title's, by the sender's word.
            let id = unsafe { super::script_id(entity) }.ok_or("no id")?;
            Ok(format!("{:x} {:x}", id[0], id[1]))
        }
        _ => Err(format!("unknown: {verb}")),
    }
}
