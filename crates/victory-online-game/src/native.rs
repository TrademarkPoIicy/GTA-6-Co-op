//! The title's script commands, as xmem online calls them.
//!
//! A command handler takes one argument, `{args, results, argument count}`:
//! the arguments are cells of 8 bytes (an entity is two cells, a 16-byte id;
//! a vector is two cells, four floats; a number or a flag is one), and the
//! results are written to their own cells. A handler begins `cmp dword
//! [rcx+10h], 0 ; js`, and the branch taken for a negative count writes the
//! handler's own 64-bit id to the first argument cell. Nothing in the image
//! maps names to handlers, so a handler here is its image offset, and its id
//! is compared before anything calls it: a title whose bytes differ gets
//! none of this.
//!
//! Names, ids and argument cells: the GTA VI NativeDB of ScriptHook VI
//! (<https://github.com/modpapi/scripthook-vi>, CC BY 4.0), build 1.0.2.1.

use std::sync::atomic::{AtomicUsize, Ordering};

/// A 16-byte entity id; zero is no entity.
pub(crate) type Entity = [u64; 2];

/// The most cells one call passes.
const CELLS: usize = 24;

/// The argument cells of one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Args {
    cells: [u64; CELLS],
    len: usize,
}

impl Default for Args {
    fn default() -> Args {
        Args {
            cells: [0; CELLS],
            len: 0,
        }
    }
}

impl Args {
    pub(crate) fn new() -> Args {
        Args::default()
    }

    /// One cell as it is.
    pub(crate) fn cell(mut self, value: u64) -> Args {
        if self.len < CELLS {
            self.cells[self.len] = value;
            self.len += 1;
        }
        self
    }

    pub(crate) fn entity(self, e: Entity) -> Args {
        self.cell(e[0]).cell(e[1])
    }

    pub(crate) fn int(self, v: i32) -> Args {
        self.cell(u64::from(v as u32))
    }

    pub(crate) fn flag(self, v: bool) -> Args {
        self.cell(u64::from(v))
    }

    pub(crate) fn float(self, v: f32) -> Args {
        self.cell(u64::from(v.to_bits()))
    }

    /// A vector: x, y, z and an unused fourth float, in two cells.
    pub(crate) fn vector(self, v: [f32; 3]) -> Args {
        let pair = |a: f32, b: f32| u64::from(a.to_bits()) | u64::from(b.to_bits()) << 32;
        self.cell(pair(v[0], v[1])).cell(pair(v[2], 0.0))
    }

    pub(crate) fn cells(&self) -> &[u64] {
        &self.cells[..self.len]
    }
}

/// The vector in two result cells.
pub(crate) fn vector_of(cells: [u64; 4]) -> [f32; 3] {
    [
        f32::from_bits(cells[0] as u32),
        f32::from_bits((cells[0] >> 32) as u32),
        f32::from_bits(cells[1] as u32),
    ]
}

/// The float in the first result cell.
pub(crate) fn float_of(cells: [u64; 4]) -> f32 {
    f32::from_bits(cells[0] as u32)
}

/// The entity in the first two result cells, if it is one.
pub(crate) fn entity_of(cells: [u64; 4]) -> Option<Entity> {
    Some([cells[0], cells[1]]).filter(|e| *e != [0, 0])
}

#[repr(C)]
pub(crate) struct Context {
    args: *mut u64,
    results: *mut u64,
    args_len: i32,
    results_len: i32,
}

pub(crate) type Handler = unsafe extern "system" fn(*mut Context);

macro_rules! natives {
    ($($name:ident = $id:literal @ $rva:literal;)*) => {
        /// The title's script commands xmem online uses.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[repr(u8)]
        pub(crate) enum Native { $($name,)* }

        /// Each command's id and handler (image offset), in the order of [`Native`].
        pub(crate) const NATIVES: &[(Native, u64, usize)] = &[
            $((Native::$name, $id, $rva),)*
        ];
    };
}

natives! {
    GetGameTimer = 0x582c_0998_b098_1713 @ 0x3e8_5810;
    DoesEntityExist = 0xd1f0_e988_2bd4_2914 @ 0x3c0_7510;
    PlayerPedId = 0x6471_f11f_f69d_8a77 @ 0x450_4480;
    GetEntityCoords = 0x6c66_0bb2_5792_a0f9 @ 0x3c0_9d00;
    GetEntityHeading = 0x91d0_aaf8_3dcf_226a @ 0x3c0_9ed0;
    GetEntityRotation = 0x3cd3_4b70_1f63_5079 @ 0x3c0_a7b0;
    GetEntitySpeed = 0x5acc_207e_0494_5aef @ 0x3c0_a900;
    GetEntitySpeedVector = 0x95be_623a_0d24_f67e @ 0x3c0_a880;
    GetEntityModel = 0x6def_2c9a_2589_560c @ 0x3c0_a460;
    GetEntityHealth = 0x158c_3f08_7dc9_7878 @ 0x3c0_9f50;
    IsEntityDead = 0x18af_b445_82a4_e077 @ 0x3c0_ddb0;
    IsEntityInAir = 0xb68d_ff49_7791_c813 @ 0x3c0_ded0;
    SetEntityCoordsNoOffset = 0x53e2_5c7a_dc65_ccae @ 0x3c1_36d0;
    SetEntityHeading = 0xba3b_9ae4_30d4_63f9 @ 0x3c1_3b80;
    SetEntityRotation = 0x0121_bbe1_6337_ceb2 @ 0x3c1_4d00;
    SetEntityVelocity = 0x9169_2e90_e366_4484 @ 0x3c1_4f10;
    SetEntityInvincible = 0x3bd9_0347_5a3c_78c9 @ 0x3c1_4370;
    SetEntityAsMissionEntity = 0xf7d1_a791_23e6_3d77 @ 0x3c1_2f00;
    SetEntityNoCollisionEntity = 0x7ddc_3c72_1fc8_40f9 @ 0x3c1_4850;
    FreezeEntityPosition = 0x294e_68ab_8261_0485 @ 0x3c0_8a00;
    GetVehiclePedIsUsing = 0xe5d1_5782_9f6b_52fe @ 0x4bf_5050;
    IsPedOnFoot = 0x4c80_a64d_fe01_1982 @ 0x4bd_1280;
    IsPedWalking = 0xd464_f8e5_21b3_e7b4 @ 0x44c_09c0;
    IsPedRunning = 0xe890_d75d_3ad7_9003 @ 0x44c_1430;
    IsPedSprinting = 0xd3f0_3e97_a81b_a832 @ 0x44c_14b0;
    IsPedJumping = 0xff5f_4068_3125_43a6 @ 0x4bd_0ea0;
    IsPedFalling = 0x0e3b_205c_046d_5efd @ 0x4bd_0500;
    IsPedSwimming = 0xed6a_4b3d_621c_d89c @ 0x4bd_1ab0;
    IsPedRagdoll = 0xa7e3_a4aa_b81b_1688 @ 0x4bd_1410;
    SetBlockingOfNonTemporaryEvents = 0x9268_240b_6075_56b2 @ 0x4bd_5cb0;
    SetPedKeepTask = 0xf043_fd10_68e2_c789 @ 0x4bd_95e0;
    SetPedCanRagdoll = 0xa95a_b1d5_4ed7_c88f @ 0x4bd_83b0;
    SetPedDesiredHeading = 0xd557_018f_55a5_8131 @ 0x4bd_89b0;
    SetPedDesiredMoveBlendRatio = 0x8e96_ed3a_e167_d537 @ 0x44c_3900;
    ClearPedTasks = 0xe950_0d32_1e10_c3ed @ 0x44b_d630;
    ClearPedTasksImmediately = 0x834c_df67_555c_b075 @ 0x44b_d5c0;
    TaskGoStraightToCoord = 0xb0e1_9074_2894_a84b @ 0x44c_5be0;
    TaskStandStill = 0x126c_e6a6_6e64_1ec1 @ 0x44c_84e0;
    TaskJump = 0xfb1f_984e_f51b_f79e @ 0x44c_6ef0;
    SetPedIntoVehicle = 0x61e3_f9c2_08a4_f29d @ 0x4bf_8ea0;
    GetPedInVehicleSeat = 0x8f49_ac99_44bf_22dd @ 0x4a8_5110;
    IsPedInAnyVehicle = 0xe2da_35f4_6685_4298 @ 0x4bf_5e90;
    TaskLeaveVehicle = 0x5b6f_41fd_2c24_319e @ 0x44c_74a0;
    SetVehicleEngineOn = 0x3465_d187_49b3_05eb @ 0x4a9_3160;
    SetVehicleForwardSpeed = 0x60ed_0918_0606_d50b @ 0x4a9_33c0;
    RequestModel = 0x9db9_03cf_05d7_01c5 @ 0x446_1060;
    HasModelLoaded = 0x622a_2e49_ed7c_4747 @ 0x446_95e0;
    SetModelAsNoLongerNeeded = 0xd742_b065_b526_9106 @ 0x446_0770;
    IsModelValid = 0xf848_f103_c6d3_7271 @ 0x445_f9b0;
    GetClockHours = 0x3d4e_6e66_37d3_0df7 @ 0x3cd_0e10;
    GetClockMinutes = 0x47dc_2440_b1e9_ddce @ 0x3cd_0e60;
    SetClockTime = 0x04d2_1127_c5ad_3a60 @ 0x3cd_69a0;
    SetPedDensityMultiplierThisFrame = 0x20e1_0293_d13a_dd21 @ 0x4bd_8960;
    SetScenarioPedDensityMultiplierThisFrame = 0x5e3f_c767_85aa_9ebc @ 0x4bd_b5e0;
    SetAmbientPedDensityMultiplierThisFrame = 0x1df5_91da_54f2_aac0 @ 0x4bd_bd40;
    SetVehicleDensityMultiplierThisFrame = 0x03d8_4ecc_9f9c_8b14 @ 0x4a9_2990;
    SetRandomVehicleDensityMultiplierThisFrame = 0x6f1e_15f3_e06e_2bbb @ 0x4a9_0fd0;
    SetParkedVehicleDensityMultiplierThisFrame = 0xc729_e2b5_0120_5689 @ 0x4a9_08c0;
    BlipAddForCoords = 0x0969_2ffd_aab2_62ac @ 0x44b_bfe0;
    SetBlipCoords = 0x1dc2_b631_b009_8b0a @ 0x44c_28c0;
    RemoveBlip = 0xb855_5ab5_0d3c_3625 @ 0x44c_2080;
    DoesBlipExist = 0xbf7f_4c4e_327d_05e8 @ 0x44b_db20;
    SetEntityHealth = 0x7420_54ea_53d8_9812 @ 0x3c1_3be0;
    HasEntityBeenDamagedByEntity = 0xeebc_5379_8491_8413 @ 0x3c0_d1a0;
    ClearEntityLastDamageEntity = 0xb231_02f0_44e6_5382 @ 0x3c0_63a0;
    HasCollisionLoadedAroundEntity = 0xad46_30a3_414e_9ff6 @ 0x3c0_ce60;
    GetGroundZAndNormalFor3dCoord = 0x9ce6_1954_d5d6_3565 @ 0x3e8_5910;
    GetClockSeconds = 0x9d4a_0f7f_49ef_e541 @ 0x3cd_0f00;
    GetCurrWeatherState = 0xcbd0_eb0d_f539_864d @ 0x3e8_89d0;
    SetCurrWeatherState = 0x5e21_92a2_05c1_c357 @ 0x3e9_2010;
    GetScreenCoordFromWorldCoord = 0x3374_f139_34af_2850 @ 0x3c0_c570;
}

static HANDLERS: [AtomicUsize; 96] = [const { AtomicUsize::new(0) }; 96];
const _: () = assert!(NATIVES.len() <= HANDLERS.len());

/// Whether `code`, a function's first bytes, is the script command handler
/// with `id`: it compares the argument count with zero at its start, and
/// the branch for a negative one writes `id` to the first argument cell.
pub(crate) fn is_handler(code: &[u8], id: u64) -> bool {
    let head = &code[..code.len().min(0x28)];
    let Some(cmp) = head.windows(4).position(|w| w == [0x83, 0x79, 0x10, 0x00]) else {
        return false;
    };
    // `js` next, before or after the copy of the argument's register.
    let mut at = cmp + 4;
    let mov = |at: usize| {
        matches!(code.get(at), Some(0x48 | 0x49 | 0x4c)) && code.get(at + 1) == Some(&0x89)
    };
    if mov(at) {
        at += 3;
    }
    let target = match (code.get(at), code.get(at + 1)) {
        (Some(0x78), Some(rel)) => (at + 2).checked_add_signed(isize::from(*rel as i8)),
        (Some(0x0f), Some(0x88)) => code.get(at + 2..at + 6).and_then(|rel| {
            let rel = i32::from_le_bytes(rel.try_into().expect("4 bytes"));
            (at + 6).checked_add_signed(rel as isize)
        }),
        _ => None,
    };
    let Some(target) = target else { return false };
    // movabs rcx, id ; mov [rax], rcx, right after the load of the cells.
    let mut write = vec![0x48, 0xb9];
    write.extend(id.to_le_bytes());
    write.extend([0x48, 0x89, 0x08]);
    code.get(target..(target + 24).min(code.len()))
        .is_some_and(|block| block.windows(write.len()).any(|w| w == write))
}

/// Finds each command of [`NATIVES`] in the image of `size` bytes at `base`:
/// (found, the names of those that are not there).
///
/// # Safety
/// The image is mapped.
pub(crate) unsafe fn resolve(base: usize, size: usize) -> (usize, Vec<String>) {
    let mut found = 0;
    let mut missing = Vec::new();
    for (i, (native, id, at)) in NATIVES.iter().enumerate() {
        let ok = *at != 0 && at + 0x400 <= size && {
            // SAFETY: inside the mapped image (checked above).
            let code = unsafe { std::slice::from_raw_parts((base + at) as *const u8, 0x400) };
            is_handler(code, *id)
        };
        if ok {
            HANDLERS[i].store(base + at, Ordering::Relaxed);
            found += 1;
        } else {
            HANDLERS[i].store(0, Ordering::Relaxed);
            missing.push(format!("{native:?}"));
        }
    }
    (found, missing)
}

pub(crate) fn has(native: Native) -> bool {
    HANDLERS[native as usize].load(Ordering::Relaxed) != 0
}

/// Calls the handler at `handler` with `cells`.
///
/// # Safety
/// `handler` is a command handler of the title; on a thread of the title's
/// scripts, between two of their commands.
pub(crate) unsafe fn call_at(handler: usize, cells: &[u64]) -> [u64; 4] {
    let mut args = [0u64; CELLS];
    let len = cells.len().min(CELLS);
    args[..len].copy_from_slice(&cells[..len]);
    let mut results = [0u64; 4];
    let mut context = Context {
        args: args.as_mut_ptr(),
        results: results.as_mut_ptr(),
        args_len: len as i32,
        results_len: results.len() as i32,
    };
    // SAFETY: as this function's.
    unsafe {
        let handler: Handler = std::mem::transmute(handler);
        handler(&mut context);
    }
    results
}

/// Calls a script command; `None` if this build lacks it.
///
/// # Safety
/// On a thread of the title's scripts, between two of their commands; `args`
/// are the cells the handler reads.
pub(crate) unsafe fn call(native: Native, args: Args) -> Option<[u64; 4]> {
    let handler = HANDLERS[native as usize].load(Ordering::Relaxed);
    if handler == 0 {
        return None;
    }
    // SAFETY: a verified handler of the title; the rest as this function's.
    Some(unsafe { call_at(handler, args.cells()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handler_is_known_by_the_id_it_writes() {
        // GET_GAME_TIMER as the title has it: push rsi ; sub rsp, 20h ; cmp
        // dword [rcx+10h], 0 ; mov rsi, rcx ; js +14h ; ... ; mov rax, [rsi] ;
        // movabs rcx, id ; mov [rax], rcx.
        let id = 0x582c_0998_b098_1713_u64;
        let mut code = vec![
            0x56, 0x48, 0x83, 0xec, 0x20, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xce, 0x78, 0x14,
        ];
        code.resize(0x22, 0x90);
        code.extend([0x48, 0x8b, 0x06, 0x48, 0xb9]);
        code.extend(id.to_le_bytes());
        code.extend([0x48, 0x89, 0x08, 0xeb, 0xda]);
        assert!(is_handler(&code, id));
        assert!(!is_handler(&code, id + 1));
        assert!(!is_handler(&[0x90; 64], id));
    }

    #[test]
    fn cells_are_laid_out_as_the_handlers_read_them() {
        let args = Args::new()
            .entity([7, 9])
            .vector([1.0, 2.0, 3.0])
            .flag(true)
            .int(-1)
            .float(0.5);
        let c = args.cells();
        assert_eq!(c.len(), 7);
        assert_eq!((c[0], c[1]), (7, 9));
        assert_eq!(vector_of([c[2], c[3], 0, 0]), [1.0, 2.0, 3.0]);
        assert_eq!(c[4], 1);
        assert_eq!(c[5], 0xffff_ffff);
        assert_eq!(float_of([c[6], 0, 0, 0]), 0.5);
    }

    #[test]
    fn every_command_has_its_own_place() {
        for (i, (native, id, at)) in NATIVES.iter().enumerate() {
            assert_eq!(*native as usize, i);
            if *at == 0 {
                continue;
            }
            assert!(
                NATIVES[..i].iter().all(|(_, other, place)| other != id && place != at),
                "{native:?} is listed twice"
            );
        }
    }
}
