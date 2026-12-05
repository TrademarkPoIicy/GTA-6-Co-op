//! GTA 6 Co-op (SixM), the game side: a seat among the title's scripts.
//!
//! Story mode, shared: each player runs their own game, and this shows the
//! others in it. The title itself stays without a network: what travels
//! between the players is this code's own, to a session one of them hosts
//! (`victory-online`).
//!
//! Two ways in. The layer builds it in and calls [`install`] before the
//! title runs. The app (`sixm`) puts it into a game that is already running,
//! whatever layer runs it, and calls [`attach`], which changes the title's
//! code with every other thread stopped.
//!
//! What the title does (game_scarlett_master.exe 1.0.2.1, image offsets):
//!
//! - Its scripts reach the engine through command handlers ([`native`]),
//!   which are for the title's own script threads. This code's work has to
//!   run on such a thread, while the scripts run. It rides on two commands
//!   the scripts call all the time, "what time is it" (+0x3e85810) and "is
//!   this entity there" (+0x3c07510): their first instructions (5 and 6
//!   bytes, none of which depends on where it stands) become a jump to a
//!   stub near the image, which hands the call to [`ride`]; that runs the
//!   command from a copy of those instructions, lets it finish, and then, at
//!   most every [`PACE_US`] and never inside itself, does the work. The
//!   commands other tools ride on ("who is the player", "where is this
//!   entity") are left as they are, so those tools still attach.
//! - An entity is an object of the title's with its kind at +0x30 (2: a
//!   vehicle, 3: a person or animal); +0x2a6520 `(entity, id out, 2)` gives
//!   the 16-byte id the script commands take.
//!
//! The commands' names and cells are the community's (see [`native`]); the
//! ride was first built for the xmem mods app and seen working there.
#![cfg(windows)]

mod debug;
mod engine;
mod indicator;
pub(crate) mod native;
mod world;

pub use indicator::start as show_indicator;
pub use world::set_tune_file;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

use native::{Context, Entity, Handler, Native};

/// The commands the layer rides on, and how each begins: the whole
/// instructions that make room for the jump.
const RIDES: [(Native, &[u8]); 2] = [
    // push rsi ; sub rsp, 20h
    (Native::GetGameTimer, &[0x56, 0x48, 0x83, 0xec, 0x20]),
    // push rsi ; push rdi ; sub rsp, 38h
    (Native::DoesEntityExist, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x38]),
];
/// How many of a ridden command's first bytes are written (the jump and what
/// follows it up to a whole machine word).
const FIRST: usize = 8;
const _: () = {
    let mut i = 0;
    while i < RIDES.len() {
        assert!(RIDES[i].1.len() >= 5 && RIDES[i].1.len() <= FIRST);
        // One cache line holds the eight bytes at the command's place.
        assert!(native::NATIVES[RIDES[i].0 as usize].2 % 64 <= 64 - FIRST);
        i += 1;
    }
};
/// The work runs at most this often.
const PACE_US: u64 = 10_000;
/// The id of an entity, and how that function begins.
const ENTITY_ID: (usize, &[u8]) = (
    0x2a_6520,
    &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x38],
);

static BASE: AtomicUsize = AtomicUsize::new(0);
static SIZE: AtomicUsize = AtomicUsize::new(0);
/// Each ridden command as it was: the copy of its first instructions, which
/// jumps on into the rest.
static ORIGINALS: [AtomicUsize; RIDES.len()] = [const { AtomicUsize::new(0) }; RIDES.len()];
static BUSY: AtomicBool = AtomicBool::new(false);
static NEXT_US: AtomicU64 = AtomicU64::new(0);
static TICKS: AtomicU64 = AtomicU64::new(0);
static STARTED: OnceLock<Instant> = OnceLock::new();
static CAN_ID: AtomicBool = AtomicBool::new(false);

/// Whether this runs among the title's scripts (the hook is in and has been
/// called).
pub fn running() -> bool {
    TICKS.load(Ordering::Relaxed) != 0
}

extern "system" fn ride_0(context: *mut Context) {
    ride(0, context);
}

extern "system" fn ride_1(context: *mut Context) {
    ride(1, context);
}

/// A command the layer rides on, then the layer's work.
fn ride(which: usize, context: *mut Context) {
    // SAFETY: the command's own code (its first instructions from the copy,
    // then the rest), with the context the title's script gave.
    unsafe {
        let original: Handler = std::mem::transmute(ORIGINALS[which].load(Ordering::Relaxed));
        original(context);
    }
    // Not inside itself, and not on two script threads at once.
    if BUSY.swap(true, Ordering::Acquire) {
        return;
    }
    let now = STARTED.get_or_init(Instant::now).elapsed().as_micros() as u64;
    if now >= NEXT_US.load(Ordering::Relaxed) {
        NEXT_US.store(now + PACE_US, Ordering::Relaxed);
        // SAFETY: on a thread of the title's scripts, between two of their
        // commands. A panic must not cross into the title: it ends the
        // layer's work instead.
        if std::panic::catch_unwind(|| unsafe { tick(which) }).is_err() {
            NEXT_US.store(u64::MAX, Ordering::Relaxed);
            tracing::error!("online: stopped after an error of its own; the game goes on without it");
        }
    }
    BUSY.store(false, Ordering::Release);
}

/// The layer's work, on the title's script thread.
unsafe fn tick(which: usize) {
    let n = TICKS.fetch_add(1, Ordering::Relaxed) + 1;
    if n == 1 {
        // SAFETY: plain thread id query.
        let thread = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
        tracing::info!(
            thread,
            on = ?RIDES[which].0,
            "online: running, on the title's scripts"
        );
    }
    let (base, size) = (BASE.load(Ordering::Relaxed), SIZE.load(Ordering::Relaxed));
    // SAFETY: as this function's.
    unsafe {
        debug::service(base, size);
        world::tick();
    }
    // Whether the game's own HUD is up, for the indicator (which sits under
    // the game's clock and goes with it).
    let state = match engine::hud_up() {
        Some(true) => HUD_IS_UP,
        Some(false) => HUD_IS_DOWN,
        None => HUD_NOT_KNOWN,
    };
    HUD.store(state, Ordering::Relaxed);
    HUD_AT_US.store(STARTED.get_or_init(Instant::now).elapsed().as_micros() as u64, Ordering::Relaxed);
}

const HUD_NOT_KNOWN: u8 = 0;
const HUD_IS_DOWN: u8 = 1;
const HUD_IS_UP: u8 = 2;
/// The game's HUD as the title's scripts last saw it, and when.
static HUD: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(HUD_NOT_KNOWN);
static HUD_AT_US: AtomicU64 = AtomicU64::new(0);
/// The title's scripts have not run for this long: its HUD counts as down
/// (a loading screen, a menu over the game).
const HUD_STALE_US: u64 = 1_500_000;

/// Whether the game's own HUD is up (its clock is shown): the player
/// brought it up with the pad's down, some seconds ago at most. `None`
/// where that cannot be told for this title.
pub(crate) fn hud_up() -> Option<bool> {
    let now = STARTED.get_or_init(Instant::now).elapsed().as_micros() as u64;
    hud_seen(HUD.load(Ordering::Relaxed), now.saturating_sub(HUD_AT_US.load(Ordering::Relaxed)))
}

/// The same, from what was last seen and how long ago (in microseconds).
fn hud_seen(state: u8, ago_us: u64) -> Option<bool> {
    match state {
        HUD_NOT_KNOWN => None,
        state => Some(state == HUD_IS_UP && ago_us < HUD_STALE_US),
    }
}

/// Whether `len` bytes at `at` can be read.
pub(crate) fn readable(at: usize, len: usize) -> bool {
    allowed(at, len, false)
}

/// Whether `len` bytes at `at` can be written.
pub(crate) fn writable(at: usize, len: usize) -> bool {
    allowed(at, len, true)
}

fn allowed(at: usize, len: usize, write: bool) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY,
        PAGE_GUARD, PAGE_NOACCESS, PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery,
    };
    let (mut at, end) = (at, at.saturating_add(len));
    if at < 0x1_0000 {
        return false;
    }
    while at < end {
        // SAFETY: a plain query about an address.
        let region = unsafe {
            let mut region: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            if VirtualQuery(at as _, &mut region, std::mem::size_of_val(&region)) == 0 {
                return false;
            }
            region
        };
        if region.State != MEM_COMMIT || region.Protect & (PAGE_NOACCESS | PAGE_GUARD) != 0 {
            return false;
        }
        let writes =
            PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
        if write && region.Protect & writes == 0 {
            return false;
        }
        at = region.BaseAddress as usize + region.RegionSize;
    }
    true
}

/// The id the script commands take for the entity at `entity`.
///
/// # Safety
/// `entity` is an entity of the title's; on a thread of the title's.
pub(crate) unsafe fn script_id(entity: usize) -> Option<Entity> {
    if !CAN_ID.load(Ordering::Relaxed) || entity < 0x1_0000 {
        return None;
    }
    let mut id: Entity = [0, 0];
    // SAFETY: the title's own function, begun as expected (checked at
    // install), with an entity of the title's.
    unsafe {
        let id_of: unsafe extern "system" fn(usize, *mut Entity, i32) =
            std::mem::transmute(BASE.load(Ordering::Relaxed) + ENTITY_ID.0);
        id_of(entity, &mut id, 2);
    }
    Some(id).filter(|id| *id != [0, 0])
}

/// Calls `function` the Windows way with eight arguments, the first four
/// given both as whole numbers and as floats (each in its two registers).
/// What comes back: `rax`, and the low half of `xmm0`.
///
/// # Safety
/// `function` is a function taking such arguments, callable here and now.
pub(crate) unsafe fn call_any(function: usize, args: &[u64; 8]) -> (u64, u64) {
    let rax: u64;
    let xmm0: f64;
    // SAFETY: the stack is aligned and given the four register homes and
    // four further arguments before the call, and put back after it; every
    // register the call may change is named.
    unsafe {
        std::arch::asm!(
            "mov r12, rsp",
            "and rsp, -16",
            "sub rsp, 0x40",
            "mov rax, [r10 + 0x20]",
            "mov [rsp + 0x20], rax",
            "mov rax, [r10 + 0x28]",
            "mov [rsp + 0x28], rax",
            "mov rax, [r10 + 0x30]",
            "mov [rsp + 0x30], rax",
            "mov rax, [r10 + 0x38]",
            "mov [rsp + 0x38], rax",
            "mov rcx, [r10]",
            "movq xmm0, rcx",
            "mov rdx, [r10 + 0x08]",
            "movq xmm1, rdx",
            "mov r8, [r10 + 0x10]",
            "movq xmm2, r8",
            "mov r9, [r10 + 0x18]",
            "movq xmm3, r9",
            "call r11",
            "mov rsp, r12",
            inout("r10") args.as_ptr() => _,
            inout("r11") function => _,
            out("r12") _,
            lateout("rax") rax,
            lateout("xmm0") xmm0,
            clobber_abi("system"),
        );
    }
    (rax, xmm0.to_bits())
}

/// Writes ride `index`'s two pieces into `page` (64 bytes each ride): the
/// stub the command's start will jump to (`mov rax, ride ; jmp rax`), and at
/// +16 the command as it was (its first instructions `head`, then a jump
/// into the rest), which becomes the ride's original.
///
/// # Safety
/// `page` is writable and within a 32-bit jump of `handler`, whose first
/// instructions are `head`.
unsafe fn prepare(index: usize, handler: *const u8, head: &[u8], page: *mut u8) {
    let rides: [extern "system" fn(*mut Context); RIDES.len()] = [ride_0, ride_1];
    // SAFETY: inside the page, as this function's.
    unsafe {
        let stub = page.add(index * 64);
        let mut code = vec![0x48, 0xb8];
        code.extend((rides[index] as *const () as usize).to_le_bytes());
        code.extend([0xff, 0xe0]);
        std::ptr::copy_nonoverlapping(code.as_ptr(), stub, code.len());
        let copy = stub.add(16);
        let mut code = head.to_vec();
        let back = (handler as isize + head.len() as isize) - (copy as isize + head.len() as isize + 5);
        code.push(0xe9);
        code.extend((back as i32).to_le_bytes());
        std::ptr::copy_nonoverlapping(code.as_ptr(), copy, code.len());
        ORIGINALS[index].store(copy as usize, Ordering::Release);
    }
}

/// Makes the command at `handler` start with a jump to ride `index`'s stub
/// in `page`; what is left of its first `head_len` bytes becomes `nop`s.
/// `false` if its code would not become writable.
///
/// # Safety
/// [`prepare`] was called for `index` with this handler and page, the page
/// is executable now, and no thread is in the handler's first bytes.
unsafe fn divert(index: usize, handler: *mut u8, head_len: usize, page: *mut u8) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: the handler's own first bytes, made writable for the change.
    unsafe {
        let mut old = 0;
        if VirtualProtect(handler as _, FIRST, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return false;
        }
        let stub = page.add(index * 64) as isize;
        let rel = (stub - (handler as isize + 5)) as i32;
        // The new first bytes: the jump, `nop`s over what is left of the
        // instructions it takes the place of, then the bytes after them as
        // they are. Written in one store: where the eight bytes lie in one
        // cache line, as both commands' do in the title, a thread arriving
        // just then (one started after the others were stopped) finds the
        // old start or the new one, never half of each.
        let mut first = [0u8; FIRST];
        std::ptr::copy_nonoverlapping(handler, first.as_mut_ptr(), FIRST);
        first[0] = 0xe9;
        first[1..5].copy_from_slice(&rel.to_le_bytes());
        first[5..head_len].fill(0x90);
        std::ptr::write_unaligned(handler as *mut u64, u64::from_le_bytes(first));
        VirtualProtect(handler as _, FIRST, old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), handler as _, FIRST);
    }
    true
}

/// One writable page within a 32-bit jump of the image of `size` bytes at
/// `base`. Never freed: the title's code jumps into it for good.
fn near(base: usize, size: usize) -> Option<*mut u8> {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
    const GRANULE: usize = 0x1_0000;
    if size >= 1 << 30 {
        return None;
    }
    let above = (base + size).next_multiple_of(GRANULE);
    for k in 0..(1usize << 14) {
        for hint in [base.checked_sub((k + 1) * GRANULE), Some(above + k * GRANULE)] {
            let Some(hint) = hint else { continue };
            // SAFETY: a fresh allocation at a free address, or null.
            let page = unsafe { VirtualAlloc(hint as _, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
            if !page.is_null() {
                return Some(page.cast());
            }
        }
    }
    None
}

/// Runs `change` with every other thread of the process stopped and none of
/// them inside `ranges` (start, length). `change` must not allocate: a
/// stopped thread may hold the heap's lock. `false` if the threads could not
/// be listed or would not leave the ranges.
unsafe fn with_others_stopped(ranges: &[(usize, usize)], change: impl FnOnce()) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, GetThreadContext};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread, Sleep, SuspendThread,
        THREAD_GET_CONTEXT, THREAD_SUSPEND_RESUME,
    };
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);
    const CONTEXT_CONTROL: u32 = 0x0010_0001;
    // SAFETY: plain thread listing and control of our own process.
    unsafe {
        let (process, me) = (GetCurrentProcessId(), GetCurrentThreadId());
        let mut ids = Vec::new();
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(snapshot, &mut entry);
        while more != 0 {
            if entry.th32OwnerProcessID == process && entry.th32ThreadID != me {
                ids.push(entry.th32ThreadID);
            }
            more = Thread32Next(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        let mut context: Box<Aligned> = Box::new(std::mem::zeroed());
        let mut stopped: Vec<HANDLE> = Vec::with_capacity(ids.len());
        for _ in 0..200 {
            let mut inside = false;
            for id in &ids {
                let thread = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT, 0, *id);
                if thread.is_null() {
                    continue;
                }
                if SuspendThread(thread) == u32::MAX {
                    CloseHandle(thread);
                    continue;
                }
                stopped.push(thread);
                context.0.ContextFlags = CONTEXT_CONTROL;
                if GetThreadContext(thread, &mut context.0) != 0 {
                    let at = context.0.Rip as usize;
                    inside |= ranges.iter().any(|(start, len)| (*start..start + len).contains(&at));
                }
            }
            if !inside {
                change();
                for thread in stopped.drain(..) {
                    ResumeThread(thread);
                    CloseHandle(thread);
                }
                return true;
            }
            for thread in stopped.drain(..) {
                ResumeThread(thread);
                CloseHandle(thread);
            }
            Sleep(1);
        }
        false
    }
}

/// What [`install`] and [`attach`] found of the title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    /// The script commands found, of those used.
    pub commands: usize,
    pub of: usize,
    /// Whether people and vehicles can be made in this build.
    pub people: bool,
    pub vehicles: bool,
}

/// Whether an image of `size` bytes is the title build this knows: its two
/// ridden commands are where they are known to be, each carrying its own
/// id, whether or not they are ridden on already. `read(offset, length)`
/// gives the image's bytes: its own memory, or another process's.
pub fn title_by(size: usize, read: &dyn Fn(usize, usize) -> Option<Vec<u8>>) -> bool {
    RIDES.iter().all(|(n, head)| {
        let (_, id, at) = native::NATIVES[*n as usize];
        at + 0x400 <= size
            && read(at, 0x400).is_some_and(|mut code| {
                // Ridden on already, it begins with a jump: the rest, which
                // carries its id, is as it was.
                if code.first() == Some(&0xe9) && code.len() >= head.len() {
                    code[..head.len()].copy_from_slice(head);
                }
                code.starts_with(head) && native::is_handler(&code, id)
            })
    })
}

/// [`title_by`] for an image mapped in this process at `base`.
///
/// # Safety
/// The image of `size` bytes at `base` is mapped.
pub unsafe fn is_title(base: usize, size: usize) -> bool {
    title_by(size, &|at, len| {
        // SAFETY: inside the mapped image (`title_by` asks within `size`).
        (at + len <= size).then(|| unsafe { std::slice::from_raw_parts((base + at) as *const u8, len) }.to_vec())
    })
}

/// Seats this among the title's scripts. `running`: the title runs already,
/// and its code is changed with every other thread stopped.
unsafe fn seat(base: usize, size: usize, running: bool) -> Result<Found, String> {
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, VirtualProtect};
    // SAFETY (whole body): inside the mapped image (each offset is checked
    // against `size`).
    unsafe {
        let bytes = |at: usize, len: usize| {
            (at.checked_add(len).is_some_and(|end| end <= size))
                .then(|| std::slice::from_raw_parts((base + at) as *const u8, len))
        };
        let place = |n: Native| native::NATIVES[n as usize].2;
        if RIDES.iter().any(|(n, _)| bytes(place(*n), 1) == Some(&[0xe9][..])) {
            return Err("this game already has online in it (built into its layer, or attached before)".into());
        }
        let (found, missing) = native::resolve(base, size);
        let known = RIDES
            .iter()
            .all(|(n, head)| native::has(*n) && bytes(place(*n), head.len()) == Some(*head));
        if !known {
            return Err(format!(
                "this is not the game build it knows (1.0.2.1): {found} of {} commands found",
                native::NATIVES.len()
            ));
        }
        if !missing.is_empty() {
            tracing::warn!(?missing, "online: commands this build lacks");
        }
        let missing = engine::resolve(base, size);
        if !missing.is_empty() {
            tracing::warn!(?missing, "online: functions of the title that do not begin as known");
        }
        CAN_ID.store(
            bytes(ENTITY_ID.0, ENTITY_ID.1.len()) == Some(ENTITY_ID.1),
            Ordering::Relaxed,
        );
        let page = near(base, size).ok_or("no free page near the game's image")?;
        for (i, (n, head)) in RIDES.iter().enumerate() {
            prepare(i, (base + place(*n)) as *const u8, head, page);
        }
        let mut old = 0;
        VirtualProtect(page as _, 4096, PAGE_EXECUTE_READ, &mut old);
        BASE.store(base, Ordering::Relaxed);
        SIZE.store(size, Ordering::Relaxed);
        let divert_all = || {
            let mut all = true;
            for (i, (n, head)) in RIDES.iter().enumerate() {
                all &= divert(i, (base + place(*n)) as *mut u8, head.len(), page);
            }
            all
        };
        let diverted = if running {
            // No thread may be in the bytes that change.
            let ranges: Vec<(usize, usize)> = RIDES
                .iter()
                .map(|(n, head)| (base + place(*n), head.len()))
                .collect();
            let mut all = false;
            with_others_stopped(&ranges, || all = divert_all()) && all
        } else {
            divert_all()
        };
        if !diverted {
            return Err("the game's code would not take the change".into());
        }
        let what = Found {
            commands: found,
            of: native::NATIVES.len(),
            people: engine::can_people(),
            vehicles: engine::can_vehicles(),
        };
        tracing::info!(?what, running, "online: seated among the title's scripts");
        Ok(what)
    }
}

/// Seats this among the title's scripts before the title runs.
///
/// # Safety
/// The image of `size` bytes at `base` stays mapped and nothing of it runs yet.
pub unsafe fn install(base: usize, size: usize) -> Result<Found, String> {
    // SAFETY: as this function's.
    unsafe { seat(base, size, false) }
}

/// Seats this among the scripts of a title that is running.
///
/// # Safety
/// The image of `size` bytes at `base` stays mapped.
pub unsafe fn attach(base: usize, size: usize) -> Result<Found, String> {
    // SAFETY: as this function's.
    unsafe { seat(base, size, true) }
}

/// Opens the test port (see `debug.rs`) on this machine's `port`.
pub fn open_test_port(port: u16) {
    debug::start(port);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_hud_counts_as_down_once_its_scripts_stop() {
        // Not known for this title: nothing is said of it.
        assert_eq!(hud_seen(HUD_NOT_KNOWN, 0), None);
        assert_eq!(hud_seen(HUD_IS_UP, 10_000), Some(true));
        assert_eq!(hud_seen(HUD_IS_DOWN, 10_000), Some(false));
        // Up when last seen, but the title's scripts have not run since.
        assert_eq!(hud_seen(HUD_IS_UP, HUD_STALE_US), Some(false));
    }

    extern "system" fn sum(a: u64, b: u64, c: u64, d: u64, e: u64, f: u64, g: u64, h: u64) -> u64 {
        a + 2 * b + 3 * c + 4 * d + 5 * e + 6 * f + 7 * g + 8 * h
    }

    extern "system" fn mixed(a: u64, x: f32, b: u64, y: f32) -> f32 {
        a as f32 + x + b as f32 * y
    }

    #[test]
    fn a_call_passes_whole_numbers_and_floats_in_their_registers() {
        let args = [1, 2, 3, 4, 5, 6, 7, 8];
        // SAFETY: a function of this file taking eight whole numbers.
        let (rax, _) = unsafe { call_any(sum as *const () as usize, &args) };
        assert_eq!(rax, 1 + 4 + 9 + 16 + 25 + 36 + 49 + 64);
        let args = [
            10,
            u64::from(0.5f32.to_bits()),
            3,
            u64::from(2.0f32.to_bits()),
            0,
            0,
            0,
            0,
        ];
        // SAFETY: a function of this file taking these four.
        let (_, xmm0) = unsafe { call_any(mixed as *const () as usize, &args) };
        assert_eq!(f32::from_bits(xmm0 as u32), 16.5);
    }

    #[test]
    fn memory_is_checked_before_it_is_touched() {
        let block = [0u8; 64];
        assert!(readable(block.as_ptr() as usize, 64));
        assert!(writable(block.as_ptr() as usize, 64));
        assert!(!readable(0, 8));
        assert!(!readable(0x1000, 8));
        assert!(readable(sum as *const () as usize, 8));
        assert!(!writable(sum as *const () as usize, 8));
    }
    /// A command as the title has them, in memory of its own: it takes the
    /// script context and writes 42 to the first result cell.
    #[test]
    fn a_ridden_command_still_answers_and_the_layer_runs_after_it() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, VirtualAlloc,
            VirtualProtect,
        };
        for (index, (_, head)) in RIDES.iter().enumerate() {
            let mut code = head.to_vec();
            // cmp dword [rcx+10h], 0 ; mov rsi, rcx ; mov rax, [rsi+8] ;
            // mov qword [rax], 42
            code.extend([0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xce, 0x48, 0x8b, 0x46, 0x08]);
            code.extend([0x48, 0xc7, 0x00, 0x2a, 0x00, 0x00, 0x00]);
            // What the first instructions took is given back: add rsp, N ;
            // (pop rdi ;) pop rsi ; ret
            let room = *head.last().expect("a head");
            code.extend([0x48, 0x83, 0xc4, room]);
            if head.len() == 6 {
                code.push(0x5f);
            }
            code.extend([0x5e, 0xc3]);
            // SAFETY: fresh memory of this test's, filled with the code
            // above and called as the title calls a command.
            unsafe {
                let handler =
                    VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE)
                        as *mut u8;
                assert!(!handler.is_null());
                std::ptr::copy_nonoverlapping(code.as_ptr(), handler, code.len());
                let call = |handler: *mut u8| {
                    let mut args = [0u64; 4];
                    let mut results = [0u64; 4];
                    let mut context = (args.as_mut_ptr(), results.as_mut_ptr(), 0i32, 4i32);
                    let f: unsafe extern "system" fn(*mut (*mut u64, *mut u64, i32, i32)) =
                        std::mem::transmute(handler);
                    f(&mut context);
                    results[0]
                };
                assert_eq!(call(handler), 42, "the stand-in itself");
                let page = near(handler as usize, 4096).expect("a page near");
                prepare(index, handler, head, page);
                let mut old = 0;
                VirtualProtect(page as _, 4096, PAGE_EXECUTE_READ, &mut old);
                assert!(divert(index, handler, head.len(), page));
                assert_eq!(*handler, 0xe9);
                // Past the pace of whatever ran before.
                std::thread::sleep(std::time::Duration::from_micros(PACE_US + 2_000));
                let before = TICKS.load(Ordering::Relaxed);
                assert_eq!(call(handler), 42, "ridden");
                // The layer's work ran after the command (no session: it
                // found nothing to do), and runs again once its pace allows.
                assert_eq!(TICKS.load(Ordering::Relaxed), before + 1);
                assert_eq!(call(handler), 42);
                assert_eq!(TICKS.load(Ordering::Relaxed), before + 1, "paced");
                std::thread::sleep(std::time::Duration::from_micros(PACE_US + 2_000));
                assert_eq!(call(handler), 42);
                assert_eq!(TICKS.load(Ordering::Relaxed), before + 2);
            }
        }
    }
}
