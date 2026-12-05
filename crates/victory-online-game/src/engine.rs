//! The title's own functions xmem online calls beside the script commands:
//! to make a person, to load a model, to ask for a vehicle, to list the
//! vehicles of the world. Each is an image offset of build 1.0.2.1 and is
//! called only if its first bytes are the known build's.
//!
//! - A person is made in three steps: +0x9ac2e0 fills the creation record
//!   (0x180 bytes) from a model number and a matrix, +0x3b6a750 makes the
//!   ped from it, +0xcb5900 puts it into the world. People of the title's
//!   "MetaPed" kind then have no clothes or body parts until an outfit is
//!   applied (+0x75e940 finds one by name, +0x75f0e0 picks one, +0x2797ae0
//!   loads and applies it); +0x3c28c50 makes the ped fully opaque. This is
//!   Menyoo DX12's recipe (<https://github.com/joeplenty/menyoo-dx12>,
//!   GPL-3.0-or-later), seen working there; the script command for making a
//!   person hands back a task of the script runtime instead, which only a
//!   script can hold.
//! - A model is named by a 64-bit key (an entity's model record is at +0x20,
//!   the key there at +0x60, the model's number at +0x5c). +0xbf810 gives
//!   the number for a key; +0x3b25440 asks for the model to be loaded and
//!   gives a token, +0x51e7ff0 says whether it is, +0x52d56f0 lets go.
//! - +0x4abe250 asks for a vehicle: `(request, three callback records,
//!   status out) -> request id`; status 5 is accepted. The vehicle appears
//!   some frames later, and nothing hands it back: it is found among the
//!   world's vehicles (the pool at +0xabbe8c8: records of 0x100 bytes, a
//!   slot in use when its word has all the mask's bits).
//! - +0x4f61e80 writes the number of the script that runs now. A script
//!   command that makes something for a script (a map blip) hands it to
//!   that script's own keeper of such things (+0xa54d90): another script
//!   does not know it, and it goes when its script ends.
//! - The script lock (+0xaad44e0, entered at +0x4b40, left at +0x4d9dab0)
//!   is held around each of these, as the script commands that do the same
//!   hold it.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use super::native::Entity;
use super::readable;

macro_rules! sites {
    ($($name:ident = $at:literal, [$($b:literal),* $(,)?];)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[repr(u8)]
        pub(crate) enum Site { $($name,)* }

        /// Each function's image offset and how it begins, in the order of [`Site`].
        const SITES: &[(Site, usize, &[u8])] = &[
            $((Site::$name, $at, &[$($b),*]),)*
        ];
    };
}

sites! {
    PedParams = 0x9a_c2e0, [0x56, 0x57, 0x48, 0x83, 0xec, 0x38, 0xc5, 0xf8, 0x29, 0x74, 0x24, 0x20];
    CreatePed = 0x3b6_a750, [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x80, 0x79, 0x08, 0x22];
    AddToWorld = 0xcb_5900, [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38];
    RandomVariation = 0x128_ac60, [0x56, 0x53, 0x48, 0x83, 0xec, 0x58, 0x44, 0x89, 0xc3, 0x41, 0x89, 0xd0];
    ResetAlpha = 0x3c2_8c50, [0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x85, 0xc9, 0x74, 0x4f];
    Destroy = 0x9e_a7e0, [0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0x8b, 0x89, 0x9c, 0x00, 0x00, 0x00];
    ModelId = 0xb_f810, [0x56, 0x57, 0x55, 0x53, 0x48, 0x85, 0xc9, 0x74, 0x4b];
    RequestModel = 0x3b2_5440, [0x56, 0x48, 0x83, 0xec, 0x60, 0x89, 0x54, 0x24, 0x48, 0x48, 0x89, 0xce];
    ModelLoaded = 0x51e_7ff0, [0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0xe8];
    ReleaseModel = 0x52d_56f0, [0x56, 0x48, 0x83, 0xec, 0x20, 0x0f, 0xb7, 0x01, 0xa9, 0xff, 0x3f, 0x00, 0x00];
    ClearTasks = 0x44f_7690, [0x56, 0x57, 0x48, 0x81, 0xec, 0xb8, 0x00, 0x00, 0x00, 0x48, 0x85, 0xc9];
    MetaPedData = 0xfe_83b0, [0x89, 0xc8, 0x25, 0x00, 0x00, 0x3e, 0x00, 0x3d, 0x00, 0x00, 0x06, 0x00];
    MetaPedComp = 0x50a_16e0, [0x89, 0xc8, 0x25, 0x00, 0x00, 0x3e, 0x00, 0x3d, 0x00, 0x00, 0x06, 0x00];
    LookupOutfit = 0x75_e940, [0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0xb8];
    PickOutfit = 0x75_f0e0, [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xce, 0x89, 0xd1, 0x4c, 0x89, 0xc7];
    ApplyOutfit = 0x279_7ae0, [0x56, 0x57, 0x48, 0x81, 0xec, 0x98, 0x00, 0x00, 0x00, 0x4d, 0x89, 0xca, 0x45, 0x89, 0xc3];
    VehicleRequest = 0x4ab_e250, [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0x68, 0x08, 0x00, 0x00];
    ResolvePed = 0x526_e340, [0x56, 0x48, 0x83, 0xec, 0x20, 0xe8];
    ScriptNow = 0x4f6_1e80, [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x8d, 0x7c, 0x24, 0x2c];
    LockEnter = 0x4b40, [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x8b, 0x69, 0x1c];
    LockLeave = 0x4d9_dab0, [0x48, 0x8b, 0x01, 0xff, 0x49, 0x10, 0x75, 0x2a];
    // Not a function's beginning: the instruction that takes the table of
    // the interface's states from where `UI_STATES` says it is.
    UiStates = 0x1cb_fa4a, [0x48, 0x8b, 0x15, 0x3f, 0xe1, 0x81, 0x05, 0x44, 0x8d, 0x40, 0x01];
}

/// The script lock, and the pool of the world's vehicles.
const SCRIPT_LOCK: usize = 0xaad_44e0;
const VEHICLE_POOL: usize = 0xabb_e8c8;
/// The pool of the world's people (as Menyoo DX12's offsets have it; laid
/// out as the vehicles' is).
const PED_POOL: usize = 0xabb_6918;
const KIND_PED: u8 = 3;
/// In an entity: its kind, its model's record, its number among the entities.
const ENTITY_KIND: usize = 0x30;
const ENTITY_MODEL: usize = 0x20;
const ENTITY_NUMBER: usize = 0x9c;
/// In a model's record: its number and its key.
const MODEL_NUMBER: usize = 0x5c;
const MODEL_KEY: usize = 0x60;
const KIND_VEHICLE: u8 = 2;
/// A model number that is none.
const NO_MODEL: u32 = 0x3f_ffff;

/// The title's table of the states of its interface: where its entries are
/// kept and how many there are. An entry is a state's name (a hash) and, in
/// the next four bytes, whether it is on. (`Site::UiStates` is the title's
/// own instruction that reads the table there.)
const UI_STATES: usize = 0x74d_db90;
const UI_STATES_COUNT: usize = 0x74d_db98;
/// The state that is on while the game's HUD is brought up: its clock, its
/// bars and the money, for some eleven seconds after the pad's down, or
/// until the pad's down again. Found by reading a running game's memory
/// with the HUD up and down (tools/online/dev/memdiff.py), 5 December 2026.
const HUD_UP: u32 = 0xa229_9e97;

static BASE: AtomicUsize = AtomicUsize::new(0);
static SIZE: AtomicUsize = AtomicUsize::new(0);
/// The sites found, a bit each.
static FOUND: AtomicU32 = AtomicU32::new(0);
const _: () = assert!(SITES.len() <= 32);

/// Finds each function in the image of `size` bytes at `base`: the names of
/// those that do not begin as known.
///
/// # Safety
/// The image is mapped.
pub(crate) unsafe fn resolve(base: usize, size: usize) -> Vec<String> {
    let mut found = 0u32;
    let mut missing = Vec::new();
    for (i, (site, at, head)) in SITES.iter().enumerate() {
        let ok = at + head.len() <= size && {
            // SAFETY: inside the mapped image (checked above).
            let code = unsafe { std::slice::from_raw_parts((base + at) as *const u8, head.len()) };
            code == *head
        };
        if ok {
            found |= 1 << i;
        } else {
            missing.push(format!("{site:?}"));
        }
    }
    BASE.store(base, Ordering::Relaxed);
    SIZE.store(size, Ordering::Relaxed);
    FOUND.store(found, Ordering::Relaxed);
    missing
}

fn has(site: Site) -> bool {
    FOUND.load(Ordering::Relaxed) & (1 << site as u8) != 0
}

fn all(sites: &[Site]) -> bool {
    sites.iter().all(|s| has(*s))
}

/// The function at `site`, as `T` (a function pointer type).
///
/// # Safety
/// `T` is the type of the title's function at `site`, which was found.
unsafe fn at<T>(site: Site) -> T {
    let addr = BASE.load(Ordering::Relaxed) + SITES[site as usize].1;
    // SAFETY: as this function's.
    unsafe { std::mem::transmute_copy(&addr) }
}

/// Whether people can be made in this build.
pub(crate) fn can_people() -> bool {
    all(&[
        Site::PedParams,
        Site::CreatePed,
        Site::AddToWorld,
        Site::ResetAlpha,
        Site::Destroy,
        Site::ModelId,
        Site::RequestModel,
        Site::ModelLoaded,
        Site::ReleaseModel,
        Site::LockEnter,
        Site::LockLeave,
    ])
}

/// The script whose command the layer rides on now, by its number: what a
/// script command makes for a script (a map blip) is that script's, known
/// only to it and gone with it. `None` if it cannot be told.
///
/// # Safety
/// On a thread of the title's scripts.
pub(crate) unsafe fn script_now() -> Option<u32> {
    if !has(Site::ScriptNow) {
        return None;
    }
    let mut number = 0u32;
    // SAFETY: the title's own function for it (+0x4f61e80 writes the
    // number of the script that runs to where it is told).
    unsafe { at::<unsafe extern "system" fn(*mut u32)>(Site::ScriptNow)(&raw mut number) };
    (number != 0).then_some(number)
}

/// Whether vehicles can be asked for in this build.
pub(crate) fn can_vehicles() -> bool {
    all(&[Site::VehicleRequest, Site::Destroy, Site::LockEnter, Site::LockLeave])
        && VEHICLE_POOL + 8 <= SIZE.load(Ordering::Relaxed)
}

/// Runs `work` holding the script lock.
///
/// # Safety
/// On a thread of the title's scripts; the lock's two functions were found.
unsafe fn locked<R>(work: impl FnOnce() -> R) -> R {
    type Lock = unsafe extern "system" fn(usize);
    let lock = BASE.load(Ordering::Relaxed) + SCRIPT_LOCK;
    // SAFETY: the title's own lock, taken and given back as its script
    // commands do, on a thread of its scripts.
    unsafe {
        at::<Lock>(Site::LockEnter)(lock);
        let out = work();
        at::<Lock>(Site::LockLeave)(lock);
        out
    }
}

/// Whether the state `name` is on, in the title's table of its interface's
/// states; `None` if the table has no such state.
fn state_in(table: &[[u32; 2]], name: u32) -> Option<bool> {
    table.iter().find(|entry| entry[0] == name).map(|entry| entry[1] != 0)
}

/// Whether the game's own HUD is brought up now (its clock is shown).
/// `None` where that cannot be told: another build of the title, or a table
/// that is not as expected.
pub(crate) fn hud_up() -> Option<bool> {
    if !has(Site::UiStates) {
        return None;
    }
    let (base, size) = (BASE.load(Ordering::Relaxed), SIZE.load(Ordering::Relaxed));
    if UI_STATES_COUNT + 2 > size {
        return None;
    }
    let entries = read::<usize>(base + UI_STATES)?;
    let count = usize::from(read::<u16>(base + UI_STATES_COUNT)?);
    if count == 0 || count > 4096 || entries % 4 != 0 || !readable(entries, count * 8) {
        return None;
    }
    // SAFETY: checked readable and aligned; plain numbers, only read.
    let table = unsafe { std::slice::from_raw_parts(entries as *const [u32; 2], count) };
    state_in(table, HUD_UP)
}

fn read<T: Copy>(at: usize) -> Option<T> {
    // SAFETY: checked readable; `T` is plain data.
    readable(at, std::mem::size_of::<T>()).then(|| unsafe { std::ptr::read_unaligned(at as *const T) })
}

/// The person behind an entity id.
///
/// # Safety
/// On a thread of the title's scripts.
pub(crate) unsafe fn ped_of(id: Entity) -> Option<usize> {
    if !has(Site::ResolvePed) || id == [0, 0] {
        return None;
    }
    // SAFETY: the title's own lookup, with an id of its own.
    let ped = unsafe { at::<unsafe extern "system" fn(*const Entity) -> usize>(Site::ResolvePed)(&id) };
    (ped > 0x1_0000 && readable(ped, 0x100)).then_some(ped)
}

/// The key of an entity's model.
pub(crate) fn model_key(entity: usize) -> Option<u64> {
    let model: usize = read(entity + ENTITY_MODEL)?;
    read::<u64>(model + MODEL_KEY).filter(|k| *k != 0)
}

/// The outfit a person wears, by the title's name for it (0: none, or not
/// to be told).
///
/// # Safety
/// `ped` is a person of the title's; on a thread of the title's scripts.
pub(crate) unsafe fn outfit_of(ped: usize) -> u32 {
    if !has(Site::MetaPedComp) {
        return 0;
    }
    let outfit = || -> Option<u32> {
        let number: u32 = read(ped + ENTITY_NUMBER)?;
        // SAFETY: the title's own lookup by an entity's number.
        let comp = unsafe { at::<unsafe extern "system" fn(u32) -> usize>(Site::MetaPedComp)(number) };
        if comp < 0x1_0000 {
            return None;
        }
        let layers: u32 = read(comp + 0x154)?;
        let stack: usize = read(comp + 0x158)?;
        if layers == 0 {
            return None;
        }
        let first: usize = read(stack)?;
        // Kind 3 is no named outfit.
        if read::<u8>(first + 0x3e8)? & 0x0f == 3 {
            return None;
        }
        read(first + 0x3e0)
    };
    outfit().unwrap_or(0)
}

/// The number of the model with `key`, if the title has it.
///
/// # Safety
/// On a thread of the title's scripts.
pub(crate) unsafe fn model_number(key: u64) -> Option<u32> {
    if !has(Site::ModelId) || key == 0 {
        return None;
    }
    let mut number = NO_MODEL;
    // SAFETY: the title's own lookup; the second try is its own "any
    // kind" way.
    unsafe {
        let find = at::<unsafe extern "system" fn(u64, *mut u32, u32)>(Site::ModelId);
        find(key, &mut number, 0);
        if number & NO_MODEL == NO_MODEL {
            find(key, &mut number, 1);
        }
    }
    (number & NO_MODEL != NO_MODEL).then_some(number)
}

/// A model being held in memory for the layer.
#[derive(Debug, Default)]
pub(crate) struct ModelHold(u32);

impl ModelHold {
    /// Asks for the model with `number` to be loaded.
    ///
    /// # Safety
    /// On a thread of the title's scripts; people can be made.
    pub(crate) unsafe fn ask(number: u32) -> ModelHold {
        let mut token = 0u32;
        // SAFETY: the title's own request, which writes its token.
        unsafe {
            at::<unsafe extern "system" fn(*mut u32, u32) -> *mut u32>(Site::RequestModel)(
                &mut token, number,
            );
        }
        ModelHold(token)
    }

    /// Whether the model is in memory.
    ///
    /// # Safety
    /// As [`ModelHold::ask`].
    pub(crate) unsafe fn loaded(&self) -> bool {
        // SAFETY: the title's own check of a token it gave.
        unsafe { at::<unsafe extern "system" fn(*const u32) -> u8>(Site::ModelLoaded)(&self.0) != 0 }
    }

    /// Lets the model go.
    ///
    /// # Safety
    /// As [`ModelHold::ask`].
    pub(crate) unsafe fn release(&mut self) {
        if self.0 & 0x3fff != 0 {
            // SAFETY: the title's own release of a token it gave.
            unsafe { at::<unsafe extern "system" fn(*mut u32)>(Site::ReleaseModel)(&mut self.0) };
        }
        self.0 = 0;
    }
}

#[repr(C, align(16))]
struct Matrix([f32; 16]);

#[repr(C, align(16))]
struct PedRecord([u8; 0x180]);

#[repr(C)]
#[derive(Default)]
struct OutfitHandle {
    outfit: u32,
    kind: u32,
    flags: u32,
}

#[repr(C, align(16))]
#[derive(Default)]
struct Zeroes([u64; 4]);

/// The matrix of something standing upright at `at`, facing `heading`
/// (radians, the title's: 0 is north, counter-clockwise).
fn upright(at: [f32; 3], heading: f32) -> [f32; 16] {
    let (sin, cos) = heading.sin_cos();
    [
        cos, sin, 0.0, 0.0, // right
        -sin, cos, 0.0, 0.0, // forward
        0.0, 0.0, 1.0, 0.0, // up
        at[0], at[1], at[2], 0.0,
    ]
}

/// Makes a person of the model with `number` at `at`, dressed in `outfit`
/// (0, or one the model does not have: one of its own), in the world and
/// doing nothing.
///
/// # Safety
/// On a thread of the title's scripts; people can be made; the model is in
/// memory.
pub(crate) unsafe fn make_person(number: u32, at_: [f32; 3], heading: f32, outfit: u32) -> Option<usize> {
    let matrix = Matrix(upright(at_, heading));
    let mut record = PedRecord([0; 0x180]);
    // SAFETY (whole body): the title's own functions, each begun as known
    // (checked by `can_people` and `has`), called as the recipe in this
    // file's notes calls them, under the script lock.
    unsafe {
        locked(|| {
            at::<unsafe extern "system" fn(*mut PedRecord, *const u32, *const Matrix) -> *mut u8>(
                Site::PedParams,
            )(&mut record, &number, &matrix);
            // The kind of ped and of its making that a script's ped has.
            record.0[0x00..0x02].copy_from_slice(&1u16.to_le_bytes());
            record.0[0x04..0x08].copy_from_slice(&7u32.to_le_bytes());
            record.0[0x08..0x0a].copy_from_slice(&6u16.to_le_bytes());
            record.0[0x60] = 0;
            record.0[0x64] = 1;
            record.0[0x69] = 1;
            let ped = at::<unsafe extern "system" fn(*mut PedRecord) -> usize>(Site::CreatePed)(&mut record);
            if ped < 0x1_0000 {
                return None;
            }
            if has(Site::RandomVariation) {
                at::<unsafe extern "system" fn(usize, u32, u32)>(Site::RandomVariation)(ped, 0, 0);
            }
            at::<unsafe extern "system" fn(usize, u32, u32, u32, u64, u8)>(Site::AddToWorld)(
                ped, 0, 0, 0, 0, 0,
            );
            dress(ped, outfit);
            at::<unsafe extern "system" fn(usize)>(Site::ResetAlpha)(ped);
            if has(Site::ClearTasks) {
                at::<unsafe extern "system" fn(usize)>(Site::ClearTasks)(ped);
            }
            Some(ped)
        })
    }
}

/// Gives a person of the "MetaPed" kind an outfit: `outfit` if their model
/// has it, else one of the model's own. Without one such a person has no
/// body to draw.
unsafe fn dress(ped: usize, outfit: u32) {
    if !all(&[Site::MetaPedData, Site::PickOutfit, Site::ApplyOutfit]) {
        return;
    }
    let (Some(entity), Some(model)) = (
        read::<u32>(ped + ENTITY_NUMBER),
        read::<usize>(ped + ENTITY_MODEL),
    ) else {
        return;
    };
    let Some(number) = read::<u32>(model + MODEL_NUMBER) else {
        return;
    };
    // SAFETY: the title's own functions, each begun as known, with a ped
    // the title just made.
    unsafe {
        if at::<unsafe extern "system" fn(u32) -> usize>(Site::MetaPedData)(entity) < 0x1_0000 {
            return;
        }
        let mut handle = OutfitHandle::default();
        if outfit != 0 && has(Site::LookupOutfit) {
            at::<unsafe extern "system" fn(*mut OutfitHandle, u32, u32) -> *mut OutfitHandle>(
                Site::LookupOutfit,
            )(&mut handle, number, outfit);
        }
        if handle.outfit == 0 {
            at::<unsafe extern "system" fn(*mut OutfitHandle, u32, *const u8) -> *mut OutfitHandle>(
                Site::PickOutfit,
            )(&mut handle, number, std::ptr::null());
        }
        if handle.outfit == 0 {
            return;
        }
        let mut token = [0u32; 4];
        let none = Zeroes::default();
        at::<unsafe extern "system" fn(*mut [u32; 4], usize, u8, *const OutfitHandle, u8, *const Zeroes)>(
            Site::ApplyOutfit,
        )(&mut token, ped, 2, &handle, 0, &none);
    }
}

/// Takes an entity the layer made out of the world.
///
/// # Safety
/// `entity` is an entity of the title's that is still there; on a thread of
/// the title's scripts.
pub(crate) unsafe fn destroy(entity: usize) {
    if !has(Site::Destroy) || !readable(entity, 0x100) {
        return;
    }
    // SAFETY: the title's own function for it, under the script lock.
    unsafe { locked(|| at::<unsafe extern "system" fn(usize, u8)>(Site::Destroy)(entity, 0)) };
}

/// The title's request for a vehicle, as +0x4abe250 reads it.
#[repr(C, align(16))]
struct VehicleAsk {
    model: u64,
    random_type: u32,
    _pad0: u32,
    variant: usize,
    config: u32,
    /// -1, as the title's own callers leave it.
    slot: i32,
    position: [f32; 4],
    /// Radians.
    heading: f32,
    placement: f32,
    options: [u8; 0x18],
    lift: f32,
    /// 3.0 on the title's plain path.
    spacing: f32,
    _pad1: [u8; 8],
    parts_capacity: u32,
    parts_count: u32,
    parts: *const u32,
    parts_inline: [u32; 9],
    _pad2: [u8; 12],
    rotation: [f32; 4],
    script: u32,
    /// -1, as the title's own callers leave it.
    source: i32,
    adjust: f32,
    _pad3: u32,
}

const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<VehicleAsk>() == 0xc0);
    assert!(offset_of!(VehicleAsk, slot) == 0x1c);
    assert!(offset_of!(VehicleAsk, position) == 0x20);
    assert!(offset_of!(VehicleAsk, heading) == 0x30);
    assert!(offset_of!(VehicleAsk, options) == 0x38);
    assert!(offset_of!(VehicleAsk, lift) == 0x50);
    assert!(offset_of!(VehicleAsk, parts_capacity) == 0x60);
    assert!(offset_of!(VehicleAsk, parts) == 0x68);
    assert!(offset_of!(VehicleAsk, parts_inline) == 0x70);
    assert!(offset_of!(VehicleAsk, rotation) == 0xa0);
    assert!(offset_of!(VehicleAsk, script) == 0xb0);
    assert!(offset_of!(VehicleAsk, adjust) == 0xb8);
    assert!(size_of::<PedRecord>() == 0x180);
    assert!(size_of::<OutfitHandle>() == 12);
};

/// Asks the title for a vehicle of `model` at `at`, facing `heading`
/// (radians). Whether it took the request (its status 5); the vehicle comes
/// some frames later.
///
/// # Safety
/// On a thread of the title's scripts; vehicles can be asked for; the model
/// is in memory.
pub(crate) unsafe fn ask_vehicle(model: u64, at_: [f32; 3], heading: f32) -> bool {
    let mut options = [0u8; 0x18];
    // +0x3a and +0x45, the two the title's plain path sets.
    options[2] = 1;
    options[0xd] = 1;
    let mut ask = VehicleAsk {
        model,
        random_type: 0,
        _pad0: 0,
        variant: 0,
        config: 0,
        slot: -1,
        position: [at_[0], at_[1], at_[2], 0.0],
        heading,
        placement: 0.0,
        options,
        lift: 0.0,
        spacing: 3.0,
        _pad1: [0; 8],
        parts_capacity: 9,
        parts_count: 0,
        parts: std::ptr::null(),
        parts_inline: [0; 9],
        _pad2: [0; 12],
        rotation: [0.0; 4],
        script: 0,
        source: -1,
        adjust: 0.0,
        _pad3: 0,
    };
    ask.parts = ask.parts_inline.as_ptr();
    let callbacks = [0u8; 0x60];
    let mut status = 0i32;
    // SAFETY: the title's own request, begun as known, called as its own
    // callers do, under the script lock; the callbacks are empty.
    unsafe {
        locked(|| {
            at::<unsafe extern "system" fn(*const VehicleAsk, *const [u8; 0x60], *mut i32) -> u32>(
                Site::VehicleRequest,
            )(&ask, &callbacks, &mut status)
        });
    }
    status == 5
}

#[repr(C)]
struct Pool {
    storage: usize,
    stride: u32,
    capacity: u32,
    used: u32,
    _reserved: u32,
    _pages: usize,
    _free: u64,
    slots: usize,
    mask: u32,
}
const _: () = assert!(std::mem::offset_of!(Pool, slots) == 0x28);

/// Every vehicle of the world.
///
/// # Safety
/// On a thread of the title's scripts.
pub(crate) unsafe fn each_vehicle(mut each: impl FnMut(usize)) {
    // SAFETY: as this function's.
    unsafe { each_vehicle_at(|_, record| each(record)) }
}

/// Every vehicle of the world: (its place in the pool, its record).
///
/// # Safety
/// On a thread of the title's scripts.
pub(crate) unsafe fn each_vehicle_at(mut each: impl FnMut(u16, usize)) {
    let (base, size) = (BASE.load(Ordering::Relaxed), SIZE.load(Ordering::Relaxed));
    if VEHICLE_POOL + 8 > size {
        return;
    }
    let Some(pool) = read::<usize>(base + VEHICLE_POOL) else {
        return;
    };
    if !readable(pool, std::mem::size_of::<Pool>()) {
        return;
    }
    // SAFETY: the title's pool, read as its own code reads it and only if
    // it looks as expected; records in use are whole.
    unsafe {
        let pool = &*(pool as *const Pool);
        let sane = pool.storage != 0
            && pool.slots != 0
            && pool.stride == 0x100
            && (1..=16_384).contains(&pool.capacity)
            && pool.mask == 0x1_ffff;
        if !sane {
            return;
        }
        for i in 0..pool.capacity as usize {
            let state = *((pool.slots + 4 * i) as *const u32);
            if state & pool.mask != pool.mask {
                continue;
            }
            let record = pool.storage + i * pool.stride as usize;
            if *((record + ENTITY_KIND) as *const u8) == KIND_VEHICLE {
                each(i as u16, record);
            }
        }
    }
}

/// Every person of the world: (their place in the pool, their record).
///
/// # Safety
/// On a thread of the title's scripts.
pub(crate) unsafe fn each_person(mut each: impl FnMut(u16, usize)) {
    let (base, size) = (BASE.load(Ordering::Relaxed), SIZE.load(Ordering::Relaxed));
    if PED_POOL + 8 > size {
        return;
    }
    let Some(pool) = read::<usize>(base + PED_POOL) else {
        return;
    };
    if !readable(pool, std::mem::size_of::<Pool>()) {
        return;
    }
    // SAFETY: the title's pool, read as its own code reads it and only if
    // it looks as a pool of entities does; each record is looked at only
    // if its memory is there.
    unsafe {
        let pool = &*(pool as *const Pool);
        let stride = pool.stride as usize;
        let sane = pool.storage != 0
            && pool.slots != 0
            && (0x100..=0x8000).contains(&stride)
            && stride % 16 == 0
            && (1..=4096).contains(&pool.capacity)
            && pool.mask != 0;
        if !sane || !readable(pool.slots, 4 * pool.capacity as usize) {
            return;
        }
        for i in 0..pool.capacity as usize {
            let state = *((pool.slots + 4 * i) as *const u32);
            if state & pool.mask != pool.mask {
                continue;
            }
            let record = pool.storage + i * stride;
            if readable(record, 0x100) && *((record + ENTITY_KIND) as *const u8) == KIND_PED {
                each(i as u16, record);
            }
        }
    }
}

/// The person at `number` in the pool of the world's people, if one is
/// there now.
///
/// # Safety
/// On a thread of the title's scripts.
pub(crate) unsafe fn person_at(number: u16) -> Option<usize> {
    let mut found = None;
    // SAFETY: as this function's.
    unsafe {
        each_person(|n, record| {
            if n == number {
                found = Some(record);
            }
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upright_matrix_faces_its_heading() {
        // North: right is +x, forward +y.
        let m = upright([1.0, 2.0, 3.0], 0.0);
        assert_eq!(&m[0..3], &[1.0, 0.0, 0.0]);
        assert_eq!(&m[4..7], &[-0.0, 1.0, 0.0]);
        assert_eq!(&m[12..15], &[1.0, 2.0, 3.0]);
        // A quarter turn, counter-clockwise from north: west.
        let m = upright([0.0; 3], std::f32::consts::FRAC_PI_2);
        assert!((m[4] + 1.0).abs() < 1e-6 && m[5].abs() < 1e-6, "{:?}", &m[4..7]);
    }

    #[test]
    fn a_state_of_the_interface_is_found_by_its_name() {
        let table = [[0x3e48_d700, 1], [HUD_UP, 0], [0xdb43_7ac6, 1]];
        assert_eq!(state_in(&table, HUD_UP), Some(false));
        let up = [[0x3e48_d700, 0], [HUD_UP, 1]];
        assert_eq!(state_in(&up, HUD_UP), Some(true));
        assert_eq!(state_in(&table[..1], HUD_UP), None);
    }

    #[test]
    fn every_site_is_listed_once_and_in_order() {
        for (i, (site, at, head)) in SITES.iter().enumerate() {
            assert_eq!(*site as usize, i);
            assert!(head.len() >= 5, "{site:?}");
            assert!(
                SITES[..i].iter().all(|(_, place, _)| place != at),
                "{site:?} is listed twice"
            );
        }
    }
}
