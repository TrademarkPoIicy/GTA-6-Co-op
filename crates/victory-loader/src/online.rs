//! xmem online: the layer's seat among the title's scripts.
//!
//! Story mode, shared: each player runs their own game, and the layer shows
//! the others in it. The title itself stays without a network (see
//! `victory-hle`'s `net`): what travels between the players is the layer's
//! own, to a session server one of them hosts (`victory-online`).
//!
//! Off unless `VICTORY_ONLINE=1`: without it nothing of the title is touched.
//!
//! What the title does (game_scarlett_master.exe 1.0.2.1, image offsets):
//!
//! - Its scripts reach the engine through command handlers ([`native`]),
//!   which are for the title's own script threads. The layer's work has to
//!   run on such a thread, while the scripts run. It rides on two commands
//!   the scripts call all the time, "what time is it" (+0x3e85810) and "is
//!   this entity there" (+0x3c07510): their first instructions (5 and 6
//!   bytes, none of which depends on where it stands) become a jump to a
//!   stub near the image, which hands the call to [`ride`]; that runs the
//!   command from a copy of those instructions, lets it finish, and then, at
//!   most every [`PACE_US`] and never inside itself, does the layer's work.
//!   The commands other tools ride on ("who is the player", "where is this
//!   entity") are left as they are, so those tools still attach.
//! - An entity is an object of the title's with its kind at +0x30 (2: a
//!   vehicle, 3: a person or animal); +0x2a6520 `(entity, id out, 2)` gives
//!   the 16-byte id the script commands take.
//!
//! The commands' names and cells are the community's (see [`native`]); the
//! ride was first built for the xmem mods app and seen working there.

mod debug;
mod engine;
pub(crate) mod native;
mod world;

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
/// The layer's work runs at most this often.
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

/// Whether xmem online is asked for (`VICTORY_ONLINE=1`).
pub fn asked() -> bool {
    std::env::var("VICTORY_ONLINE").is_ok_and(|v| v.trim() == "1")
}

/// Whether the layer runs among the title's scripts (the hook is in and has
/// been called).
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
        if VirtualProtect(handler as _, head_len, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return false;
        }
        let stub = page.add(index * 64) as isize;
        let rel = (stub - (handler as isize + 5)) as i32;
        *handler = 0xe9;
        std::ptr::write_unaligned(handler.add(1) as *mut i32, rel);
        for k in 5..head_len {
            *handler.add(k) = 0x90;
        }
        VirtualProtect(handler as _, head_len, old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), handler as _, head_len);
    }
    true
}

/// Puts the layer among the title's scripts, if xmem online is asked for and
/// the title is the build it knows.
///
/// # Safety
/// The image of `size` bytes at `base` stays mapped and nothing of it runs yet.
pub unsafe fn install(base: usize, size: usize) {
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, VirtualProtect};
    if !asked() {
        return;
    }
    // SAFETY (whole body): inside the mapped image (each offset is checked
    // against `size`); nothing of it runs yet.
    unsafe {
        let (found, missing) = native::resolve(base, size);
        let bytes = |at: usize, len: usize| {
            (at.checked_add(len).is_some_and(|end| end <= size))
                .then(|| std::slice::from_raw_parts((base + at) as *const u8, len))
        };
        let place = |n: Native| native::NATIVES[n as usize].2;
        let known = RIDES
            .iter()
            .all(|(n, head)| native::has(*n) && bytes(place(*n), head.len()) == Some(*head));
        if !known {
            tracing::warn!(
                found,
                of = native::NATIVES.len(),
                "online: off, this is not the game build it knows (1.0.2.1)"
            );
            return;
        }
        if !missing.is_empty() {
            tracing::warn!(?missing, "online: commands this build lacks");
        }
        let missing = engine::resolve(base, size);
        if !missing.is_empty() {
            tracing::warn!(?missing, "online: functions of the title that do not begin as known");
        }
        tracing::info!(
            people = engine::can_people(),
            vehicles = engine::can_vehicles(),
            "online: what the layer can make in this build"
        );
        CAN_ID.store(
            bytes(ENTITY_ID.0, ENTITY_ID.1.len()) == Some(ENTITY_ID.1),
            Ordering::Relaxed,
        );
        let page = match crate::tls::near(base, size) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(error = %e, "online: off, no page near the image");
                return;
            }
        };
        for (i, (n, head)) in RIDES.iter().enumerate() {
            prepare(i, (base + place(*n)) as *const u8, head, page);
        }
        let mut old = 0;
        VirtualProtect(page as _, 4096, PAGE_EXECUTE_READ, &mut old);
        BASE.store(base, Ordering::Relaxed);
        SIZE.store(size, Ordering::Relaxed);
        for (i, (n, head)) in RIDES.iter().enumerate() {
            if !divert(i, (base + place(*n)) as *mut u8, head.len(), page) {
                tracing::warn!(command = ?n, "online: not riding, its code would not become writable");
            }
        }
        tracing::info!(
            found,
            of = native::NATIVES.len(),
            "online: installed, the layer rides on the title's scripts"
        );
    }
    // The session the settings ask for starts with the game; the menu can
    // start another.
    let settings = victory_online::Settings::from_env();
    if settings.mode != victory_online::Mode::Off
        && let Err(why) = victory_online::start(&settings)
    {
        victory_core::menu::needs_attention("VICTORY_ONLINE_SESSION", &why);
    }
    if let Some(port) = std::env::var("VICTORY_ONLINE_DEBUG")
        .ok()
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|p| *p != 0)
    {
        debug::start(port);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                let page = crate::tls::near(handler as usize, 4096).expect("a page near");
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
