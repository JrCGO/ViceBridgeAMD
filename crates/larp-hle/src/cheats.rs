//! Separate F2 Cheats / Mod Menu ported from ReVIctory's retail-build cheats.
//!
//! Two tabs switched with Tab / PgUp / PgDn / LB / RB:
//!   1. Cheats (Player, Vehicle, World, Teleport, Reveal Map)
//!   2. Vehicles (Live catalog of all spawnable vehicles in the game)
//!
//! All cheats execute safely on the game's own task queue (`PHASE = 4`) via
//! `RUN_IN_PHASE` (`+0x2e5b80`), hooked at entry before the title runs.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use larp_gpu::overlay::{self, Band, Panel, Row, Span, Tone};

use crate::settings::menu::{BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PREV_PAGE, RIGHT, UP};

// ---------------------------------------------------------------------------
// Retail GTA VI Xbox Series build offsets (verified in ReVIctory 0.6.0)
// ---------------------------------------------------------------------------

pub const RETAIL_HASH: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// `+0x2e5b80(phase, closure)`: runs `closure` on the game's task queue `phase`.
pub const RUN_IN_PHASE: usize = 0x2e_5b80;
/// Original 5-byte prologue of `RUN_IN_PHASE` (`push r14; push rsi; push rdi; push rbx`).
pub const RUN_IN_PHASE_PROLOGUE: [u8; 5] = [0x41, 0x56, 0x56, 0x57, 0x53];

const PHASE: i32 = 4;
const COPY_U32: usize = 0x13b_41f0;
const NOTHING: usize = 0x4380;

const PLAYER_PED: usize = 0xab5_6e38;
const PLAYER_VEHICLE: usize = 0xab7_60c8;
const ENTITY_ID: usize = 0x9c;
const ENTITY_FROZEN_BYTE: usize = 0xe8;

// Health / Wanted / Repair
const HEAL_GUARD: usize = 0x4e3_fa30;
const REFILL_HEALTH: usize = 0x2b8_3c90;
const HEALTH_OF: usize = 0x1a5_96c0;
const SET_WANTED: usize = 0x236_7480;
const WANTED_UP: usize = 0x236_7300;
const WANTED_DOWN: usize = 0x236_7cb0;
const WANTED_OF: usize = 0x4f6_8b80;
const WANTED_LEVEL: usize = 0x5f2c;
const REPAIR_VEHICLE: usize = 0x1d1_b1c0;
const VEHICLE_PARTS: usize = 0x505_72a0;
const REPAIR_PART: usize = 0x3d2_e580;

// Weather & Clock
const NEXT_WEATHER: usize = 0x237_20a0;
const WEATHER_FROM: usize = 0xab4_6190;
const WEATHER_TO: usize = 0xab4_6194;
const ADVANCE_CLOCK: usize = 0x301_39e0;
const SET_CLOCK_EXACT: usize = 0x1ab_9b20;
const CLOCK_TIME: usize = 0xab5_cdd0;
const CLOCK_PAUSED: usize = 0x7f0_28ea;

// Time Scale
const TIME_SET_SCALE: usize = 0x3e9_57b0;
const TIME_SCALE_MODE: usize = 0xab7_78b0;
const TIME_SCALE_EFFECTIVE: usize = 0x6df_5b80;

// Infinite Ammo & Stamina
const PED_GET_EQUIPPED_WEAPON: usize = 0x0b1_9180;
const VEH_GET_WEAPON: usize = 0x0b1_9100;
const WEAPON_SET_AMMO_IN_CLIP: usize = 0x0df_a360;
const PED_WEAPON_MGR: usize = 0x50a_b0d0;
const ECS_SLOT46: usize = 0x4da_10f0;
const TASK_TREE_FIND: usize = 0x4f3_ea40;

// GPS Waypoint Teleport & Fog-of-War Reveal
const GPS_WAYPOINT_GET: usize = 0x0d8_a760;
const GPS_WAYPOINT_ACTIVE: usize = 0x0d8_a770;
const FOG_REVEAL_SRC: usize = 0x745_7cb1;
const FOG_REVEAL_DRAW: usize = 0x745_7cd0;

// Vehicle Catalog, Spawning & Seating
const MODEL_LOOKUP: usize = 0x0b_f810;
const NO_MODEL: u32 = 0x3f_ffff;
const SPAWN_POOL: usize = 0xabb_e8c8;
const VEHMETA_STORE: usize = 0xa92_2f30;
const METADATA_POOL_BASE: usize = 0xab8_3ec0;
const TEXT_GET_LOCALIZED: usize = 0x10f_bf80;
/// `+0x079_20b0(on_spawn, on_fail, desc, extra) -> i32`: vehicle factory spawn queue.
pub const VEHFACTORY_QUEUE_SPAWN: usize = 0x079_20b0;
/// `CVehiclePopulation` global generation disable flag (`FUN_14310a850`, `FUN_143106d20`):
/// - `base + 0xa21_0c78` (`u8`): `0` = normal vehicle population generation, `1` = disable all ambient/parked vehicle generation.
const VEHICLE_POP_DISABLE: usize = 0xa21_0c78;
const STREAMING_REQUEST_LOAD: usize = 0x3b2_5440;
const STREAMING_IS_LOADED: usize = 0x3b2_54c0;
const STREAMING_RELEASE_REQ: usize = 0x52d_56f0;
const SPAWN_DESC_INIT: usize = 0x528_5ab0;
const SPAWN_DESC_CLEANUP1: usize = 0x528_58d0;
const SPAWN_DESC_CLEANUP2: usize = 0x522_4170;
const GET_GROUND_Z: usize = 0x0fd_ba70;
const PLAYER_WORLD_POS: usize = 0x4f9_3c60;
const WARP_PED_INTO_VEHICLE: usize = 0x4c0_3280;
const ENTITY_DELETE_DEFERRED: usize = 0x09e_a7e0;
const RESOLVE_ENTITY_ID: usize = 0x4dd_0bd0;

// Weapon Catalog & Give Weapon
const WEAPONMETA_STORE: usize = 0xa92_2fc0;
const WEAPON_META_LOOKUP: usize = 0x008_1790;
const PED_GET_INVENTORY: usize = 0x04d_d470;
const GIVE_WEAPON_TO_INVENTORY: usize = 0x2ee_4c60;
const SET_CURRENT_PED_WEAPON: usize = 0x4aa_2e50;
const WEAPON_MAX_AMMO: usize = 0x149_e500;
const ITEM_DATABASE: usize = 0xabb_75a0;
const ITEMDB_ITEM_LOOKUP: usize = 0x0b1_ed80;
const NO_TRANSACTION: usize = 0xab3_cd80;
const GIVE_WEAPON_REASON: u32 = 0x0665_32dd;
const INVENTORY_AUTO_SLOT: u32 = 0xa121_2100;

// Live Tunable Manager (`DAT_14875b708` + `parStructure`)
const TUNABLE_MGR: usize = 0x875_b708;

// Character / Ped Model Swap (verified in Ghidra on retail game_scarlett_master.exe)
const MODEL_INFO_ARRAY: usize = 0x76d_5c98;
const MODEL_INFO_STRIDE: usize = 0x76d_5ca0;
const MODEL_INFO_BITMAP: usize = 0x76d_5cc0;
const MODEL_INFO_BUCKET_COUNT: usize = 0x76d_5cd4;
const MODEL_INFO_BUCKET_CNT_BASE: usize = 0x76d_5cdc;
const MODEL_INFO_BUCKET_HASH_BASE: usize = 0x76d_5ce0;
const MODEL_INFO_BUCKET_IDX_BASE: usize = 0x76d_5cf0;
const PLAYER_MGR_GET: usize = 0x550_6990;
const CHANGE_PLAYER_PED: usize = 0x284_a940;
const CREATE_PED_RAW: usize = 0x236_3a00;
const PED_VAR_INIT: usize = 0x5b5_6080;
const PED_VAR_EXTRA: usize = 0x5b5_6120;
const PED_VAR_APPLY: usize = 0x075_e940;
const PED_SCOPE_ENTER: usize = 0x5ba_fa20;
const PED_SCOPE_EXIT: usize = 0x5da_07d0;
const PED_SET_TYPE: usize = 0x0cd_d5b0;
const PED_ADD_WORLD: usize = 0x5cb_faf0;
const PED_GET_TASK_MGR: usize = 0x501_ee40;
const TUNABLE_GET_PAR_STRUCT: usize = 0x106_8db0;

const TICK_EVERY: Duration = Duration::from_millis(120);
const TICK_SENTINEL: u32 = 0xffff_fffe;

const FALLBACK_VEHICLES: [(u64, &str); 8] = [
    (0x1d27_91ce_e56c_976b, "Cheat Vehicle #7"),
    (0x3b9b_283a_5603_d341, "Cheat Vehicle #8"),
    (0x4e86_41a5_68ee_2d15, "Cheat Vehicle #9"),
    (0x71c4_65a1_4056_5342, "Cheat Vehicle #10"),
    (0xc39f_87f8_ecbd_a3fb, "Cheat Vehicle #11"),
    (0x76e8_a9ba_e0c0_7d92, "Cheat Vehicle #13"),
    (0x53b4_cee6_bf57_a0ac, "Cheat Vehicle #14"),
    (0x10d3_23d5_55ac_74db, "Cheat Vehicle #15"),
];

// ---------------------------------------------------------------------------
// Global state
// ---------------------------------------------------------------------------

static BASE: AtomicUsize = AtomicUsize::new(0);
static READY: AtomicBool = AtomicBool::new(false);

static GOD: AtomicBool = AtomicBool::new(false);
static GOD_REFILLS: AtomicU32 = AtomicU32::new(0);
static NEVER_WANTED: AtomicBool = AtomicBool::new(false);
static VEH_GOD: AtomicBool = AtomicBool::new(false);
static INF_AMMO: AtomicBool = AtomicBool::new(false);
static INF_STAMINA: AtomicBool = AtomicBool::new(false);
static FREEZE_TIME: AtomicBool = AtomicBool::new(false);
static REVEAL_MAP: AtomicBool = AtomicBool::new(false);
static WARP_IN_SPAWNED: AtomicBool = AtomicBool::new(true);
static EQUIP_GIVEN_WEAPON: AtomicBool = AtomicBool::new(true);
static STAMINA_PEAK: AtomicU32 = AtomicU32::new(0);
static TIME_SCALE_IDX: AtomicUsize = AtomicUsize::new(0);
static DENSITY_IDX: AtomicUsize = AtomicUsize::new(0);
static ORIG_TRAFFIC_MAX: AtomicU32 = AtomicU32::new(0);
static LAST_SPAWNED_VEH_ID: AtomicU32 = AtomicU32::new(0);

const DENSITY_LEVELS: [(u32, &str); 5] = [
    (100, "100% (Default)"),
    (50, "50% (Half)"),
    (30, "30% (Low)"),
    (10, "10% (Very Low)"),
    (0, "0% (None)"),
];

static LAST_TRAFFIC_LOG_MS: AtomicU64 = AtomicU64::new(0);

fn apply_traffic_density(base: usize) {
    let idx = DENSITY_IDX.load(Relaxed) % DENSITY_LEVELS.len();
    let (pct, label) = DENSITY_LEVELS[idx];

    // Ensure +0xa210c78 is NEVER left at 1 (causes parked vehicle flickering/LOD loss).
    if peek(base + VEHICLE_POP_DISABLE, 1).map(|v| v as u8) == Some(1) {
        unsafe { std::ptr::write_volatile((base + VEHICLE_POP_DISABLE) as *mut u8, 0u8) };
    }

    let now = millis_since_start();
    let last = LAST_TRAFFIC_LOG_MS.load(Relaxed);
    if now.saturating_sub(last) >= 5_000
        && LAST_TRAFFIC_LOG_MS.compare_exchange(last, now, Relaxed, Relaxed).is_ok()
    {
        let pool = peek(base + SPAWN_POOL, 8).unwrap_or(0) as usize;
        let (pool_cap, active_vehicles) = if pool != 0 {
            (
                peek(pool + 0x0c, 4).unwrap_or(0) as u32,
                peek(pool + 0x10, 4).unwrap_or(0) as u32,
            )
        } else {
            (0, 0)
        };
        tracing::info!(
            level = label,
            pct,
            active_vehicles,
            pool_cap,
            "cheats: traffic telemetry"
        );
    }
}
static SAVED_POS: OnceLock<Mutex<Option<[f32; 3]>>> = OnceLock::new();

#[derive(Clone, Debug)]
struct PedEntry {
    hash: u64,
    label: String,
}

static PEDS: OnceLock<Mutex<Vec<PedEntry>>> = OnceLock::new();
static PENDING_PED_STREAM: OnceLock<Mutex<Option<(u64, [u8; 64])>>> = OnceLock::new();

fn ped_list() -> &'static Mutex<Vec<PedEntry>> {
    PEDS.get_or_init(|| Mutex::new(Vec::new()))
}

fn pending_ped_stream() -> &'static Mutex<Option<(u64, [u8; 64])>> {
    PENDING_PED_STREAM.get_or_init(|| Mutex::new(None))
}

#[derive(Clone, Debug)]
struct WeaponEntry {
    hash: u32,
    label: String,
    category: String,
}

static WEAPONS: OnceLock<Mutex<Vec<WeaponEntry>>> = OnceLock::new();
static WEAPON_CATEGORIES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
/// Unlimited GTA5-style weapon arsenal: every weapon given via cheats is kept
/// here and can be hot-swapped at any time with PageUp/PageDown or Alt+1..9.
static ARSENAL: OnceLock<Mutex<(Vec<u32>, usize)>> = OnceLock::new();
static ARSENAL_HELD: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);

fn arsenal_add(hash: u32) {
    let lock = ARSENAL.get_or_init(|| Mutex::new((Vec::new(), 0)));
    if let Ok(mut guard) = lock.lock() {
        if let Some(pos) = guard.0.iter().position(|&h| h == hash) {
            guard.1 = pos;
        } else {
            guard.0.push(hash);
            guard.1 = guard.0.len() - 1;
        }
    }
}

fn poll_arsenal_hotkeys(pad_held: u32, pad_pressed: u32) {
    if !READY.load(Relaxed) {
        return;
    }
    let key_down = |vk: i32| -> bool {
        // SAFETY: Win32 key state query.
        unsafe { (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk) as u16) & 0x8000 != 0 }
    };
    let mut mask = 0u16;
    if key_down(0x21) { mask |= 1 << 0; } // VK_PRIOR (PageUp)
    if key_down(0x22) { mask |= 1 << 1; } // VK_NEXT  (PageDown)
    let alt = key_down(0x12); // VK_MENU (Alt)
    if alt {
        for d in 0..9 {
            if key_down(0x31 + d) {
                mask |= 1 << (2 + d);
            }
        }
    }
    let prev = ARSENAL_HELD.swap(mask, Relaxed);
    let mut pressed = mask & !prev;
    // Controller combo: hold LB/L1 (PREV_PAGE) + tap D-Pad Right / Left
    if pad_held & PREV_PAGE != 0 {
        if pad_pressed & RIGHT != 0 {
            pressed |= 1 << 0;
        } else if pad_pressed & LEFT != 0 {
            pressed |= 1 << 1;
        }
    }
    if pressed == 0 {
        return;
    }
    let Some(lock) = ARSENAL.get() else { return };
    let Ok(mut guard) = lock.lock() else { return };
    let len = guard.0.len();
    if len == 0 {
        return;
    }
    let next_idx = if pressed & (1 << 0) != 0 {
        (guard.1 + 1) % len
    } else if pressed & (1 << 1) != 0 {
        (guard.1 + len - 1) % len
    } else {
        let mut chosen = None;
        for d in 0..9 {
            if pressed & (1 << (2 + d)) != 0 && d < len {
                chosen = Some(d);
                break;
            }
        }
        let Some(idx) = chosen else { return };
        idx
    };
    guard.1 = next_idx;
    let hash = guard.0[next_idx];
    drop(guard);
    enqueue(Cheat::GiveWeapon { hash, equip: true });
}

fn weapon_list() -> &'static Mutex<Vec<WeaponEntry>> {
    WEAPONS.get_or_init(|| Mutex::new(Vec::new()))
}

fn weapon_categories() -> &'static Mutex<Vec<String>> {
    WEAPON_CATEGORIES.get_or_init(|| Mutex::new(vec!["All".to_owned()]))
}

fn filtered_weapons(cat_idx: usize) -> (String, Vec<WeaponEntry>) {
    let cat = weapon_categories()
        .lock()
        .ok()
        .and_then(|c| c.get(cat_idx).cloned())
        .unwrap_or_else(|| "All".to_owned());
    let list = weapon_list().lock().map(|v| v.clone()).unwrap_or_default();
    if cat == "All" {
        (cat, list)
    } else {
        let filtered = list.into_iter().filter(|w| w.category == cat).collect();
        (cat, filtered)
    }
}

fn saved_pos() -> &'static Mutex<Option<[f32; 3]>> {
    SAVED_POS.get_or_init(|| Mutex::new(None))
}

static TICKING: AtomicBool = AtomicBool::new(false);
static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
static START_TIME: OnceLock<Instant> = OnceLock::new();

static NEXT_TICKET: AtomicU32 = AtomicU32::new(1);
static PENDING: OnceLock<Mutex<VecDeque<Cheat>>> = OnceLock::new();
static STASH: OnceLock<Mutex<HashMap<u32, Cheat>>> = OnceLock::new();

#[derive(Clone, Debug)]
struct VehicleEntry {
    hash: u64,
    label: String,
    category: String,
}

static VEHICLES: OnceLock<Mutex<Vec<VehicleEntry>>> = OnceLock::new();
static VEHICLE_CATEGORIES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn vehicle_list() -> &'static Mutex<Vec<VehicleEntry>> {
    VEHICLES.get_or_init(|| {
        Mutex::new(
            FALLBACK_VEHICLES
                .iter()
                .map(|&(hash, name)| VehicleEntry {
                    hash,
                    label: name.to_owned(),
                    category: "Other".to_owned(),
                })
                .collect(),
        )
    })
}

fn vehicle_categories() -> &'static Mutex<Vec<String>> {
    VEHICLE_CATEGORIES.get_or_init(|| Mutex::new(vec!["All".to_owned()]))
}

fn vehicle_class_by_id(class_id: u8) -> &'static str {
    const CLASS_NAMES: [&str; 23] = [
        "Compacts",
        "Sedans",
        "SUVs",
        "Coupes",
        "Muscle",
        "Sports Classics",
        "Sports",
        "Super",
        "Motorcycles",
        "Off-Road",
        "Industrial",
        "Utility",
        "Vans",
        "Cycles",
        "Boats",
        "Helicopters",
        "Planes",
        "Service",
        "Emergency",
        "Military",
        "Commercial",
        "Trains",
        "Open Wheel",
    ];
    CLASS_NAMES.get(usize::from(class_id)).copied().unwrap_or("Other")
}

fn filtered_vehicles(cat_idx: usize) -> (String, Vec<VehicleEntry>) {
    let cat = vehicle_categories()
        .lock()
        .ok()
        .and_then(|c| c.get(cat_idx).cloned())
        .unwrap_or_else(|| "All".to_owned());
    let list = vehicle_list().lock().map(|v| v.clone()).unwrap_or_default();
    if cat == "All" {
        (cat, list)
    } else {
        let filtered = list.into_iter().filter(|v| v.category == cat).collect();
        (cat, filtered)
    }
}

const TIME_SCALES: [(f32, &str); 4] = [
    (1.0, "1.00x (Normal)"),
    (0.5, "0.50x (Slow)"),
    (0.25, "0.25x (Very Slow)"),
    (1.5, "1.50x (Fast)"),
];

#[derive(Clone, Copy, Debug)]
enum Cheat {
    Heal,
    GodMode(bool),
    ClearWanted,
    NeverWanted(bool),
    WantedUp,
    WantedDown,
    InfiniteAmmo(bool),
    InfiniteStamina(bool),
    TeleportWaypoint,
    RepairVehicle,
    VehicleGodMode(bool),
    FlipVehicle,
    DeleteVehicle,
    WarpIntoLastVehicle,
    NextWeather,
    SetTime(u8, u8),
    FreezeTime(bool),
    SetTimeScale(f32),
    RevealMap(bool),
    RefreshVehicles,
    SpawnVehicle { hash: u64, warp_in: bool },
    RefreshWeapons,
    GiveWeapon { hash: u32, equip: bool },
    RefreshPeds,
    SwapPed { hash: u64 },
    SavePosition,
    TeleportSaved,
    TeleportOffset { fwd: f32, up: f32, to_ground: bool },
    DumpPopulationTunables,
}

/// Called once at startup when the retail image is loaded and `+0x2e5b80` is hooked.
pub fn start(base: usize) {
    BASE.store(base, Relaxed);
    READY.store(true, Relaxed);
    let _ = START_TIME.get_or_init(Instant::now);
    sync_ticking();
    tracing::info!(base = format_args!("{base:#x}"), "cheats: F2 mod menu ready");
}

fn millis_since_start() -> u64 {
    START_TIME.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn sync_ticking() {
    let any = GOD.load(Relaxed)
        || NEVER_WANTED.load(Relaxed)
        || VEH_GOD.load(Relaxed)
        || INF_AMMO.load(Relaxed)
        || INF_STAMINA.load(Relaxed)
        || DENSITY_IDX.load(Relaxed) != 0;
    TICKING.store(any, Relaxed);
}

fn enqueue(cheat: Cheat) {
    if !READY.load(Relaxed) {
        set_status("Mod menu unavailable on this build.");
        return;
    }
    let q = PENDING.get_or_init(|| Mutex::new(VecDeque::new()));
    if let Ok(mut g) = q.lock() {
        g.push_back(cheat);
    }
}

fn stash_cheat(cheat: Cheat) -> u32 {
    let mut ticket = NEXT_TICKET.fetch_add(1, Relaxed);
    if ticket == 0 || ticket >= TICK_SENTINEL {
        NEXT_TICKET.store(1, Relaxed);
        ticket = 1;
    }
    let map = STASH.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut g) = map.lock() {
        g.insert(ticket, cheat);
    }
    ticket
}

fn take_stashed(ticket: u32) -> Option<Cheat> {
    STASH.get()?.lock().ok()?.remove(&ticket)
}

/// Safe memory read via `ReadProcessMemory` on the current process.
fn read_bytes(at: usize, n: usize) -> Option<Vec<u8>> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at < 0x10000 || n == 0 {
        return None;
    }
    let mut out = vec![0u8; n];
    let mut done = 0usize;
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, out.as_mut_ptr().cast(), n, &mut done) };
    (ok != 0 && done == n).then_some(out)
}

fn peek(at: usize, size: usize) -> Option<u64> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at < 0x10000 || size == 0 || size > 8 {
        return None;
    }
    let mut buf = [0u8; 8];
    let mut done = 0usize;
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, buf.as_mut_ptr().cast(), size, &mut done) };
    if ok == 0 || done != size {
        return None;
    }
    Some(u64::from_le_bytes(buf))
}

fn read_cstr(ptr: usize, max_len: usize) -> Option<String> {
    if ptr < 0x10000 {
        return None;
    }
    let mut buf = Vec::with_capacity(max_len.min(128));
    let mut off = 0usize;
    while off < max_len {
        let chunk = (max_len - off).min(32);
        let Some(bytes) = read_bytes(ptr + off, chunk) else {
            if off == 0 {
                return None;
            }
            break;
        };
        if let Some(nul) = bytes.iter().position(|&b| b == 0) {
            buf.extend_from_slice(&bytes[..nul]);
            break;
        }
        buf.extend_from_slice(&bytes);
        off += chunk;
    }
    if buf.is_empty() {
        return None;
    }
    let s = String::from_utf8_lossy(&buf).trim().to_owned();
    if s.is_empty() || s.eq_ignore_ascii_case("NULL") {
        None
    } else {
        Some(s)
    }
}

fn localized_string(base: usize, hash: u32) -> Option<String> {
    if hash == 0 {
        return None;
    }
    type GetText = unsafe extern "system" fn(u32, u32) -> usize;
    let ptr = unsafe { game::<GetText>(base, TEXT_GET_LOCALIZED)(hash, 0) };
    let raw = read_cstr(ptr, 128)?;
    let cleaned: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("NULL") {
        None
    } else {
        Some(cleaned)
    }
}

// ---------------------------------------------------------------------------
// Game task-queue hook (`+0x2e5b80`)
// ---------------------------------------------------------------------------

#[repr(C)]
struct Closure {
    data: *const u8,
    invoke: usize,
    manage: usize,
    finish: usize,
}

type Entity = unsafe extern "system" fn(usize);
type EntityToComponent = unsafe extern "system" fn(u32) -> usize;

unsafe fn game<T: Copy>(base: usize, at: usize) -> T {
    unsafe { std::mem::transmute_copy::<usize, T>(&(base + at)) }
}

fn hand_to_game(base: usize, ticket: u32) {
    let closure = Closure {
        data: (&ticket as *const u32).cast(),
        invoke: run as *const () as usize,
        manage: base + COPY_U32,
        finish: base + NOTHING,
    };
    type RunInPhase = unsafe extern "system" fn(i32, *const Closure);
    unsafe {
        game::<RunInPhase>(base, RUN_IN_PHASE)(PHASE, &closure);
    }
}

/// Called from the `+0x2e5b80` entry hook (guarded against re-entry by the caller).
pub fn queue_point() {
    if !READY.load(Relaxed) {
        return;
    }
    let base = BASE.load(Relaxed);
    if base == 0 {
        return;
    }

    let next = PENDING
        .get()
        .and_then(|q| q.try_lock().ok().and_then(|mut g| g.pop_front()));
    if let Some(cheat) = next {
        let ticket = stash_cheat(cheat);
        hand_to_game(base, ticket);
        return;
    }

    if TICKING.load(Relaxed) {
        let now = millis_since_start();
        let last = LAST_TICK_MS.load(Relaxed);
        if now.saturating_sub(last) >= TICK_EVERY.as_millis() as u64
            && LAST_TICK_MS.compare_exchange(last, now, Relaxed, Relaxed).is_ok()
        {
            hand_to_game(base, TICK_SENTINEL);
        }
    }
}

extern "system" fn run(ticket: *const u32) {
    let ticket = unsafe { ticket.read() };
    let base = BASE.load(Relaxed);
    if ticket == TICK_SENTINEL {
        let _ = std::panic::catch_unwind(|| periodic_tick(base));
        return;
    }
    let Some(cheat) = take_stashed(ticket) else { return };
    let res = std::panic::catch_unwind(|| apply(base, cheat))
        .unwrap_or_else(|_| Err("Internal panic while applying cheat.".to_owned()));
    match res {
        Ok(msg) => {
            tracing::info!(?cheat, msg = %msg, "cheats: applied");
            set_status(&msg);
        }
        Err(err) => {
            tracing::info!(?cheat, err = %err, "cheats: refused");
            set_status(&err);
        }
    }
    if let Ok(g) = menu_state().lock()
        && g.open
    {
        show(&g);
    }
}

// ---------------------------------------------------------------------------
// Cheat implementations
// ---------------------------------------------------------------------------

fn wanted_level(base: usize, ped: usize) -> Option<i32> {
    let id = peek(ped + ENTITY_ID, 4)? as u32;
    let component = unsafe { game::<EntityToComponent>(base, WANTED_OF)(id) };
    (component != 0).then(|| peek(component + WANTED_LEVEL, 4).map(|v| v as i32)).flatten()
}

fn health(base: usize, ped: usize) -> Option<(f32, f32)> {
    type HealthOf = unsafe extern "system" fn(usize, u8) -> usize;
    let component = unsafe { game::<HealthOf>(base, HEALTH_OF)(ped, 0) };
    if component == 0 {
        return None;
    }
    let f = |at: usize| peek(component + at, 4).map(|v| f32::from_bits(v as u32));
    Some((f(0x40)?, f(0x38)?))
}

fn repair_vehicle_ptr(base: usize, vehicle: usize) -> Result<usize, String> {
    unsafe { game::<Entity>(base, REPAIR_VEHICLE)(vehicle) };
    let id = peek(vehicle + ENTITY_ID, 4).ok_or("Vehicle unreadable.")? as u32;
    let parts = unsafe { game::<EntityToComponent>(base, VEHICLE_PARTS)(id) };
    let count = if parts == 0 { 0 } else { peek(parts + 0xc4, 4).unwrap_or(0) as usize };
    let list = if count == 0 { 0 } else { peek(parts + 0xc8, 8).unwrap_or(0) as usize };
    if list != 0 {
        for i in 0..count {
            unsafe { game::<Entity>(base, REPAIR_PART)(list + i * 0x14) };
        }
    }
    Ok(if list != 0 { count } else { 0 })
}

fn decode_obfuscated_inf_ammo(key: u8, val: u8) -> bool {
    let c = key.rotate_left(1);
    let shift = u32::from((c & 3) + 5);
    let b = (val ^ c).rotate_left(4).rotate_left(shift);
    ((!b) & 1) != 0
}

fn encode_obfuscated_inf_ammo(key: u8, on: bool) -> u8 {
    let c = key.rotate_left(1);
    let shift = u32::from((c & 3) + 5);
    let target_b = if on { 0x00u8 } else { 0xffu8 };
    target_b.rotate_right(shift).rotate_right(4) ^ c
}

fn set_ped_infinite_ammo(base: usize, ped: usize, on: bool) -> bool {
    let Some(id) = peek(ped + ENTITY_ID, 4) else { return false };
    let mgr = unsafe { game::<EntityToComponent>(base, PED_WEAPON_MGR)(id as u32) };
    if mgr == 0 {
        return false;
    }
    let Some(clip_byte) = peek(mgr + 0x44e, 1).map(|v| v as u8) else { return false };
    let Some(ammo_val) = peek(mgr + 0x44c, 1).map(|v| v as u8) else { return false };
    let Some(ammo_key) = peek(mgr + 0x44d, 1).map(|v| v as u8) else { return false };

    let want_clip = if on { clip_byte | 1 } else { clip_byte & !1 };
    if want_clip != clip_byte {
        unsafe { std::ptr::write_volatile((mgr + 0x44e) as *mut u8, want_clip) };
    }
    if decode_obfuscated_inf_ammo(ammo_key, ammo_val) != on {
        let encoded = encode_obfuscated_inf_ammo(ammo_key, on);
        unsafe { std::ptr::write_volatile((mgr + 0x44c) as *mut u8, encoded) };
    }
    true
}

fn refill_weapon_ptr(base: usize, weapon: usize) -> bool {
    if weapon == 0 {
        return false;
    }
    let Some(flags) = peek(weapon + 0x11cb, 1) else { return false };
    if flags & 2 != 0 {
        let Some(clip_size_raw) = peek(weapon + 0x11a0, 4) else { return false };
        let clip_size = clip_size_raw as u32 as i32;
        if clip_size <= 0 || clip_size > 10_000 {
            return false;
        }
        let Some(slot_count) = peek(weapon + 0x330, 2) else { return false };
        let Some(slot_idx) = peek(weapon + 0x338, 4) else { return false };
        let Some(slots_ptr) = peek(weapon + 0x328, 8) else { return false };
        let slots_ptr = slots_ptr as usize;
        if slots_ptr == 0 || (slot_idx as u32) >= (slot_count as u32) {
            return false;
        }
        let slot = slots_ptr + (slot_idx as u32 as usize) * 0x14;
        let Some(cur_clip) = peek(slot + 0x0c, 4).map(|v| v as u32 as i32) else { return false };
        let Some(cur_total) = peek(slot + 0x10, 4).map(|v| v as u32 as i32) else { return false };

        let mut changed = false;
        let min_reserve = clip_size.saturating_mul(4).max(clip_size);
        if cur_total < min_reserve {
            unsafe { std::ptr::write_volatile((slot + 0x10) as *mut i32, min_reserve) };
            changed = true;
        }
        if cur_clip < clip_size {
            type SetClip = unsafe extern "system" fn(usize, i32, u32);
            unsafe { game::<SetClip>(base, WEAPON_SET_AMMO_IN_CLIP)(weapon, clip_size, u32::MAX) };
            changed = true;
        }
        changed
    } else {
        let Some(cur) = peek(weapon + 0x31a, 2).map(|v| v as u16 as i16) else { return false };
        if (0..10).contains(&cur) {
            unsafe { std::ptr::write_volatile((weapon + 0x31a) as *mut i16, 25) };
            true
        } else {
            false
        }
    }
}

fn refill_ammo_once(base: usize, ped: usize) -> bool {
    type GetEquipped = unsafe extern "system" fn(usize) -> usize;
    let weapon_obj = unsafe { game::<GetEquipped>(base, PED_GET_EQUIPPED_WEAPON)(ped) };
    if weapon_obj == 0 {
        return false;
    }
    let primary = peek(weapon_obj + 0x78, 8).unwrap_or(0) as usize;
    let mut filled = refill_weapon_ptr(base, primary);

    if let Some(ped_id) = peek(ped + ENTITY_ID, 4) {
        type GetVehWeapon = unsafe extern "system" fn(u32, usize, *mut usize, *mut usize) -> u8;
        let mut winfo: usize = 0;
        let mut veh_weapon: usize = 0;
        let has_veh = unsafe { game::<GetVehWeapon>(base, VEH_GET_WEAPON)(ped_id as u32, weapon_obj, &mut winfo, &mut veh_weapon) };
        if has_veh != 0 && veh_weapon != 0 && veh_weapon != primary {
            filled |= refill_weapon_ptr(base, veh_weapon);
        }
    }
    filled
}

fn refill_stamina_once(base: usize, ped: usize) -> Option<(f32, f32)> {
    let id = peek(ped + ENTITY_ID, 4)? as u32;
    let comp46 = unsafe { game::<EntityToComponent>(base, ECS_SLOT46)(id) };
    if comp46 == 0 {
        return None;
    }
    let task_tree = peek(comp46 + 0x650, 8)? as usize;
    if task_tree == 0 {
        return None;
    }
    type TaskTreeFind = unsafe extern "system" fn(usize, u64) -> usize;
    let motion_task = unsafe { game::<TaskTreeFind>(base, TASK_TREE_FIND)(task_tree, 0x84) };
    if motion_task == 0 {
        return None;
    }
    let cur = f32::from_bits(peek(motion_task + 0x378, 4)? as u32);
    if !cur.is_finite() {
        return None;
    }
    let mut peak = f32::from_bits(STAMINA_PEAK.load(Relaxed));
    if cur > 0.0 && cur <= 10_000.0 && cur > peak {
        STAMINA_PEAK.store(cur.to_bits(), Relaxed);
        peak = cur;
    }
    let target = if peak > 1.5 {
        peak.max(100.0)
    } else if peak > 0.0 {
        peak.max(1.0)
    } else {
        100.0
    };
    if cur < target {
        unsafe { std::ptr::write_volatile((motion_task + 0x378) as *mut f32, target) };
    }
    Some((cur, target))
}

fn teleport_to_waypoint(base: usize, ped: usize) -> Result<String, String> {
    type GpsGet = unsafe extern "system" fn() -> usize;
    type GpsActive = unsafe extern "system" fn(usize) -> u8;
    let gps = unsafe { game::<GpsGet>(base, GPS_WAYPOINT_GET)() };
    if gps == 0 || unsafe { game::<GpsActive>(base, GPS_WAYPOINT_ACTIVE)(gps) } == 0 {
        return Err("No waypoint set on map.".to_owned());
    }
    let wx = peek(gps + 0x14, 4).map(|v| f32::from_bits(v as u32)).ok_or("Waypoint X unreadable.")?;
    let wy = peek(gps + 0x18, 4).map(|v| f32::from_bits(v as u32)).ok_or("Waypoint Y unreadable.")?;
    if !wx.is_finite() || !wy.is_finite() {
        return Err("Invalid waypoint coordinates.".to_owned());
    }

    let vehicle = peek(base + PLAYER_VEHICLE, 8).unwrap_or(0) as usize;
    let (target, in_vehicle) = if vehicle != 0 { (vehicle, true) } else { (ped, false) };

    type GroundZ = unsafe extern "system" fn(f32, f32) -> f32;
    let gz = unsafe { game::<GroundZ>(base, GET_GROUND_Z)(wx, wy) };
    let target_z = if gz.is_finite() && gz > -190.0 {
        gz + if in_vehicle { 1.2 } else { 1.5 }
    } else {
        80.0
    };

    let vtable = peek(target, 8).filter(|&v| v != 0).ok_or("Entity vtable unreadable.")? as usize;
    let set_matrix_fn = peek(vtable + 0x170, 8).filter(|&f| f != 0).ok_or("SetMatrix missing.")? as usize;

    let mut fwd_x = peek(target + 0x50, 4).map_or(0.0, |v| f32::from_bits(v as u32));
    let mut fwd_y = peek(target + 0x54, 4).map_or(1.0, |v| f32::from_bits(v as u32));
    let len = (fwd_x * fwd_x + fwd_y * fwd_y).sqrt();
    if len > 1e-4 {
        fwd_x /= len;
        fwd_y /= len;
    } else {
        fwd_x = 0.0;
        fwd_y = 1.0;
    }

    let sec_x = (wx / 32.0).trunc().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
    let sec_y = (wy / 32.0).trunc().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
    let loc_x = wx - f32::from(sec_x) * 32.0;
    let loc_y = wy - f32::from(sec_y) * 32.0;
    let w_bits = u32::from(sec_x as u16) | (u32::from(sec_y as u16) << 16);

    #[repr(C, align(16))]
    struct Mat4([u8; 64]);
    let mut m = Mat4([0u8; 64]);
    let put_f32 = |buf: &mut [u8], off: usize, v: f32| buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    put_f32(&mut m.0, 0x00, fwd_y);
    put_f32(&mut m.0, 0x04, -fwd_x);
    put_f32(&mut m.0, 0x10, fwd_x);
    put_f32(&mut m.0, 0x14, fwd_y);
    put_f32(&mut m.0, 0x28, 1.0);
    put_f32(&mut m.0, 0x30, loc_x);
    put_f32(&mut m.0, 0x34, loc_y);
    put_f32(&mut m.0, 0x38, target_z);
    m.0[0x3c..0x40].copy_from_slice(&w_bits.to_le_bytes());

    type SetMatrix = unsafe extern "system" fn(usize, *const Mat4, u8, u8, u8);
    unsafe { std::mem::transmute::<usize, SetMatrix>(set_matrix_fn)(target, &m, 1, 1, 0) };
    if let Some(flags) = peek(target + ENTITY_FROZEN_BYTE, 1)
        && flags & 1 != 0
    {
        unsafe { std::ptr::write_volatile((target + ENTITY_FROZEN_BYTE) as *mut u8, (flags as u8) & !1) };
    }
    Ok(format!("Teleported to waypoint ({wx:.0}, {wy:.0})."))
}

fn teleport_to_xyz(base: usize, ped: usize, tx: f32, ty: f32, tz: f32) -> Result<String, String> {
    let vehicle = peek(base + PLAYER_VEHICLE, 8).unwrap_or(0) as usize;
    let (target, in_vehicle) = if vehicle != 0 { (vehicle, true) } else { (ped, false) };

    let vtable = peek(target, 8).filter(|&v| v != 0).ok_or("Entity vtable unreadable.")? as usize;
    let set_matrix_fn = peek(vtable + 0x170, 8).filter(|&f| f != 0).ok_or("SetMatrix missing.")? as usize;

    let mut fwd_x = peek(target + 0x50, 4).map_or(0.0, |v| f32::from_bits(v as u32));
    let mut fwd_y = peek(target + 0x54, 4).map_or(1.0, |v| f32::from_bits(v as u32));
    let len = (fwd_x * fwd_x + fwd_y * fwd_y).sqrt();
    if len > 1e-4 {
        fwd_x /= len;
        fwd_y /= len;
    } else {
        fwd_x = 0.0;
        fwd_y = 1.0;
    }

    let sec_x = (tx / 32.0).trunc().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
    let sec_y = (ty / 32.0).trunc().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
    let loc_x = tx - f32::from(sec_x) * 32.0;
    let loc_y = ty - f32::from(sec_y) * 32.0;
    let w_bits = u32::from(sec_x as u16) | (u32::from(sec_y as u16) << 16);

    #[repr(C, align(16))]
    struct Mat4([u8; 64]);
    let mut m = Mat4([0u8; 64]);
    let put_f32 = |buf: &mut [u8], off: usize, v: f32| buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    put_f32(&mut m.0, 0x00, fwd_y);
    put_f32(&mut m.0, 0x04, -fwd_x);
    put_f32(&mut m.0, 0x10, fwd_x);
    put_f32(&mut m.0, 0x14, fwd_y);
    put_f32(&mut m.0, 0x28, 1.0);
    put_f32(&mut m.0, 0x30, loc_x);
    put_f32(&mut m.0, 0x34, loc_y);
    put_f32(&mut m.0, 0x38, tz);
    m.0[0x3c..0x40].copy_from_slice(&w_bits.to_le_bytes());

    type SetMatrix = unsafe extern "system" fn(usize, *const Mat4, u8, u8, u8);
    unsafe { std::mem::transmute::<usize, SetMatrix>(set_matrix_fn)(target, &m, 1, 1, 0) };
    if let Some(flags) = peek(target + ENTITY_FROZEN_BYTE, 1)
        && flags & 1 != 0
    {
        unsafe { std::ptr::write_volatile((target + ENTITY_FROZEN_BYTE) as *mut u8, (flags as u8) & !1) };
    }
    Ok(format!(
        "Teleported {} to ({tx:.0}, {ty:.0}, z={tz:.1}).",
        if in_vehicle { "vehicle" } else { "player" }
    ))
}

fn save_current_position(base: usize) -> Result<String, String> {
    let mut pos = [0.0f32; 4];
    type GetPos = unsafe extern "system" fn(*mut [f32; 4]);
    unsafe { game::<GetPos>(base, PLAYER_WORLD_POS)(&mut pos) };
    if !pos[0].is_finite() || !pos[1].is_finite() || !pos[2].is_finite() {
        return Err("Player position unreadable.".to_owned());
    }
    if let Ok(mut g) = saved_pos().lock() {
        *g = Some([pos[0], pos[1], pos[2]]);
    }
    Ok(format!("Saved position ({:.0}, {:.0}, z={:.1}).", pos[0], pos[1], pos[2]))
}

fn teleport_to_saved(base: usize, ped: usize) -> Result<String, String> {
    let Some([x, y, z]) = saved_pos().lock().ok().and_then(|g| *g) else {
        return Err("No saved position yet.".to_owned());
    };
    teleport_to_xyz(base, ped, x, y, z)
}

fn teleport_offset(base: usize, ped: usize, fwd: f32, up: f32, to_ground: bool) -> Result<String, String> {
    let mut pos = [0.0f32; 4];
    type GetPos = unsafe extern "system" fn(*mut [f32; 4]);
    unsafe { game::<GetPos>(base, PLAYER_WORLD_POS)(&mut pos) };

    let mut fwd_x = peek(ped + 0x50, 4).map_or(0.0, |v| f32::from_bits(v as u32));
    let mut fwd_y = peek(ped + 0x54, 4).map_or(1.0, |v| f32::from_bits(v as u32));
    let len = (fwd_x * fwd_x + fwd_y * fwd_y).sqrt();
    if len > 1e-4 {
        fwd_x /= len;
        fwd_y /= len;
    } else {
        fwd_x = 0.0;
        fwd_y = 1.0;
    }

    let tx = pos[0] + fwd_x * fwd;
    let ty = pos[1] + fwd_y * fwd;
    let tz = if to_ground {
        type GroundZ = unsafe extern "system" fn(f32, f32) -> f32;
        let gz = unsafe { game::<GroundZ>(base, GET_GROUND_Z)(tx, ty) };
        if gz.is_finite() && gz > -190.0 { gz + 1.2 } else { pos[2] }
    } else {
        pos[2] + up
    };
    teleport_to_xyz(base, ped, tx, ty, tz)
}

// ---------------------------------------------------------------------------
// Weapon Catalog & Give Weapon
// ---------------------------------------------------------------------------

#[repr(C, align(16))]
struct WeaponGiveRequest {
    bytes: [u8; 0x90],
}

impl WeaponGiveRequest {
    fn new(weapon_hash: u32, ammo_count: i32, equip: bool, to_storage: bool) -> Self {
        let mut req = Self { bytes: [0u8; 0x90] };
        if to_storage {
            req.bytes[0x81] = 1;
        } else {
            req.bytes[0x28] = 1;
            let equip_mode: u32 = if equip { 1 } else { 2 };
            req.bytes[0x2c..0x30].copy_from_slice(&equip_mode.to_le_bytes());
        }
        req.bytes[0x64..0x68].copy_from_slice(&weapon_hash.to_le_bytes());
        req.bytes[0x70..0x74].copy_from_slice(&GIVE_WEAPON_REASON.to_le_bytes());
        req.bytes[0x74..0x78].copy_from_slice(&ammo_count.to_le_bytes());
        req.bytes[0x78..0x7c].copy_from_slice(&INVENTORY_AUTO_SLOT.to_le_bytes());
        req.bytes[0x7c..0x80].copy_from_slice(&2u32.to_le_bytes());
        req
    }
}

fn weapon_entry_ammo_info(entry: usize) -> (u32, i32) {
    let weapon_info = peek(entry + 0x28, 8).unwrap_or(0) as usize;
    if weapon_info == 0 {
        return (0, 0);
    }
    let inner = peek(weapon_info + 0x10, 8).unwrap_or(0) as usize;
    let default_clip = if inner != 0 {
        (peek(inner + 0x2f0, 4).unwrap_or(0) as u32 as i32).clamp(0, 500)
    } else {
        0
    };
    let ammo_count = peek(weapon_info + 0x118, 2).unwrap_or(0) as u16;
    let ammo_arr = peek(weapon_info + 0x110, 8).unwrap_or(0) as usize;
    let ammo_hash = if ammo_count > 0 && ammo_arr != 0 {
        let first = peek(ammo_arr, 8).unwrap_or(0) as usize;
        let meta = if first != 0 { peek(first + 0x28, 8).unwrap_or(0) as usize } else { 0 };
        if meta != 0 { peek(meta + 0x20, 4).unwrap_or(0) as u32 } else { 0 }
    } else {
        0
    };
    (ammo_hash, default_clip)
}

fn is_grantable_ammo_item(base: usize, ammo_hash: u32) -> bool {
    if ammo_hash == 0 {
        return false;
    }
    let item_db = peek(base + ITEM_DATABASE, 8).unwrap_or(0) as usize;
    if item_db == 0 {
        return false;
    }
    type ItemLookup = unsafe extern "system" fn(usize, u32) -> usize;
    let item = unsafe { game::<ItemLookup>(base, ITEMDB_ITEM_LOOKUP)(item_db, ammo_hash) };
    item != 0 && peek(item + 0x18, 1).is_some_and(|flags| (flags & 1) == 0)
}

fn refresh_weapon_catalog(base: usize) -> Result<String, String> {
    let mut localized: Vec<WeaponEntry> = Vec::new();
    let mut fallback: Vec<WeaponEntry> = Vec::new();
    let store = peek(base + WEAPONMETA_STORE, 8).unwrap_or(0) as usize;
    let pool_base = peek(base + METADATA_POOL_BASE, 8).unwrap_or(0) as usize;
    let item_db = peek(base + ITEM_DATABASE, 8).unwrap_or(0) as usize;

    if store != 0 && pool_base != 0 && item_db != 0 {
        let store_count = (peek(store + 0x14, 4).unwrap_or(0) as usize).min(4096);
        let offsets_ptr = peek(store + 0x18, 8).unwrap_or(0) as usize;
        if store_count > 0 && offsets_ptr != 0
            && let Some(raw_offsets) = read_bytes(offsets_ptr, store_count * 4)
        {
            type ItemLookup = unsafe extern "system" fn(usize, u32) -> usize;
            let mut seen = HashSet::with_capacity(store_count);
            for chunk in raw_offsets.chunks_exact(4) {
                let off = u32::from_le_bytes(chunk.try_into().unwrap_or_default()) as usize;
                if off == 0 {
                    continue;
                }
                let entry = pool_base.wrapping_add(off);
                let Some(header) = read_bytes(entry, 0x30) else { continue };
                if header[0x19] != 1 {
                    continue;
                }
                let hash = u32::from_le_bytes(header[0x20..0x24].try_into().unwrap_or_default());
                let weapon_info = u64::from_le_bytes(header[0x28..0x30].try_into().unwrap_or_default()) as usize;
                if hash == 0 || weapon_info == 0 || !seen.insert(hash) {
                    continue;
                }
                let item = unsafe { game::<ItemLookup>(base, ITEMDB_ITEM_LOOKUP)(item_db, hash) };
                if item == 0 {
                    continue;
                }
                let (ammo_hash, _) = weapon_entry_ammo_info(entry);
                let has_ammo = ammo_hash != 0;
                let inner = peek(weapon_info + 0x10, 8).unwrap_or(0) as usize;
                let equip_slot = if inner != 0 {
                    peek(inner + 0x30, 4).unwrap_or(0) as u32 as i32
                } else {
                    0
                };
                let category = match equip_slot {
                    1 => "Sidearms",
                    2 => "Longarms",
                    3 => if has_ammo { "Throwables" } else { "Melee" },
                    _ => if has_ammo { "Firearms" } else { "Other" },
                }
                .to_owned();

                if let Some(name) = localized_string(base, hash) {
                    localized.push(WeaponEntry { hash, label: name, category });
                } else if fallback.len() < 256 {
                    fallback.push(WeaponEntry {
                        hash,
                        label: format!("{category} #{:03} ({hash:#010x})", fallback.len() + 1),
                        category,
                    });
                }
            }
        }
    }

    let mut out = if !localized.is_empty() { localized } else { fallback };
    out.sort_by(|a, b| a.label.to_ascii_lowercase().cmp(&b.label.to_ascii_lowercase()));

    let mut cats: Vec<String> = out.iter().map(|w| w.category.clone()).collect();
    cats.sort();
    cats.dedup();
    cats.insert(0, "All".to_owned());
    let cat_count = cats.len().saturating_sub(1);
    if let Ok(mut c) = weapon_categories().lock() {
        *c = cats;
    }
    let count = out.len();
    if let Ok(mut g) = weapon_list().lock() {
        *g = out;
    }
    Ok(format!("Loaded {count} weapons in {cat_count} categories."))
}

fn dump_population_tunables(base: usize) -> Result<String, String> {
    let mgr = peek(base + TUNABLE_MGR, 8).unwrap_or(0) as usize;
    if mgr == 0 {
        return Err("Tunable Manager not initialized yet.".to_owned());
    }
    let groups_ptr = peek(mgr, 8).unwrap_or(0) as usize;
    let groups_count = (peek(mgr + 8, 2).unwrap_or(0) as u16).min(2048);
    if groups_ptr == 0 || groups_count == 0 {
        return Err("No tunable groups registered yet.".to_owned());
    }

    type GetParStruct = unsafe extern "system" fn(usize) -> usize;
    let mut group_names: Vec<String> = Vec::with_capacity(groups_count as usize);
    let mut matched_groups = 0usize;
    let mut matched_fields = 0usize;

    for gi in 0..groups_count {
        let group_ptr = peek(groups_ptr + gi as usize * 8, 8).unwrap_or(0) as usize;
        if group_ptr == 0 {
            continue;
        }
        let name_ptr = peek(group_ptr + 8, 8).unwrap_or(0) as usize;
        let name = read_cstr(name_ptr, 128).unwrap_or_else(|| format!("Group#{gi}"));
        let items_ptr = peek(group_ptr + 0x10, 8).unwrap_or(0) as usize;
        let items_count = (peek(group_ptr + 0x18, 2).unwrap_or(0) as u16).min(512);
        group_names.push(format!("{name}({items_count})"));

        let low = name.to_ascii_lowercase();
        let interesting = ["pop", "traf", "veh", "ped", "crowd", "amb", "scen", "budget", "spawn", "dens"]
            .iter()
            .any(|k| low.contains(k));
        if !interesting || items_ptr == 0 {
            continue;
        }
        matched_groups += 1;
        for oi in 0..items_count {
            let obj = peek(items_ptr + oi as usize * 8, 8).unwrap_or(0) as usize;
            if obj == 0 {
                continue;
            }
            let obj_hash = peek(obj + 8, 4).unwrap_or(0) as u32;
            let root_struct = unsafe { game::<GetParStruct>(base, TUNABLE_GET_PAR_STRUCT)(obj) };
            if root_struct == 0 {
                continue;
            }
            let root_size = peek(root_struct + 0x70, 4).unwrap_or(0) as u32;
            if root_size == 0 || root_size > 0x10_0000 {
                continue;
            }
            let mut cur_struct = root_struct;
            let mut seen_offsets: HashSet<u32> = HashSet::new();
            let mut field_summary: Vec<String> = Vec::new();
            for _ in 0..8 {
                if cur_struct == 0 {
                    break;
                }
                let members_ptr = peek(cur_struct + 0x20, 8).unwrap_or(0) as usize;
                let members_count = (peek(cur_struct + 0x28, 2).unwrap_or(0) as u16).min(512);
                if members_ptr != 0 {
                    for mi in 0..members_count {
                        let member = peek(members_ptr + mi as usize * 8, 8).unwrap_or(0) as usize;
                        if member == 0 {
                            continue;
                        }
                        let data = peek(member + 8, 8).unwrap_or(0) as usize;
                        if data == 0 {
                            continue;
                        }
                        let off_u64 = peek(data + 0x10, 8).unwrap_or(u64::MAX);
                        if off_u64 >= u64::from(root_size) {
                            continue;
                        }
                        let off = off_u64 as u32;
                        if !seen_offsets.insert(off) {
                            continue;
                        }
                        let name_hash = peek(data + 0x18, 4).unwrap_or(0) as u32;
                        let mtype = peek(data + 0x1c, 1).unwrap_or(0xff) as u8;
                        let val_str = match mtype {
                            0 => peek(obj + off as usize, 1).map(|v| format!("bool={}", v != 0)),
                            5 | 6 => peek(obj + off as usize, 4).map(|v| format!("i32={}", v as u32 as i32)),
                            7 => peek(obj + off as usize, 4).map(|v| format!("f32={:.3}", f32::from_bits(v as u32))),
                            _ => None,
                        };
                        if let Some(vs) = val_str {
                            matched_fields += 1;
                            if field_summary.len() < 40 {
                                field_summary.push(format!("+{off:#x}(h={name_hash:#010x},{vs})"));
                            }
                        }
                    }
                }
                cur_struct = peek(cur_struct + 8, 8).unwrap_or(0) as usize;
            }
            tracing::info!(
                group = %name,
                oi,
                obj_hash = format_args!("{obj_hash:#010x}"),
                fields = %field_summary.join(" "),
                "tunable_scan: population candidate"
            );
        }
    }

    for chunk in group_names.chunks(25) {
        tracing::info!(groups = %chunk.join(", "), "tunable_scan: group list");
    }
    Ok(format!("Logged {groups_count} tunable groups ({matched_groups} pop candidates, {matched_fields} fields)."))
}

fn give_weapon(base: usize, ped: usize, hash: u32, equip: bool) -> Result<String, String> {
    if hash == 0 {
        return Err("Select a weapon first.".to_owned());
    }
    let ped_id = peek(ped + ENTITY_ID, 4).ok_or("Player ped id unreadable.")? as u32;
    let ped_inv = unsafe { game::<EntityToComponent>(base, PED_GET_INVENTORY)(ped_id) };
    if ped_inv == 0 {
        return Err("Player inventory not ready.".to_owned());
    }
    let weapon_inv = ped_inv + 0x190;

    type MetaLookup = unsafe extern "system" fn(u32) -> usize;
    let meta_entry = unsafe { game::<MetaLookup>(base, WEAPON_META_LOOKUP)(hash) };
    if meta_entry == 0 {
        return Err(format!("Weapon {hash:#010x} not registered."));
    }

    let (ammo_hash, default_clip) = weapon_entry_ammo_info(meta_entry);
    let ammo_count: i32 = if is_grantable_ammo_item(base, ammo_hash) {
        let weapon_mgr = unsafe { game::<EntityToComponent>(base, PED_WEAPON_MGR)(ped_id) };
        let max_ammo = if weapon_mgr != 0 {
            type MaxAmmo = unsafe extern "system" fn(usize, u32, usize) -> u32;
            unsafe { game::<MaxAmmo>(base, WEAPON_MAX_AMMO)(weapon_mgr, ammo_hash, 0) }
        } else {
            0
        };
        if max_ammo > 0 && max_ammo <= 9999 {
            max_ammo as i32
        } else if default_clip > 0 {
            default_clip.saturating_mul(4).clamp(1, 250)
        } else {
            25
        }
    } else {
        0
    };

    let refused_id = peek(base + NO_TRANSACTION, 4).map(|v| v as u32).unwrap_or(0);
    type GiveWeaponFn = unsafe extern "system" fn(usize, *mut u32, *mut WeaponGiveRequest, *const [u8; 0x68]);
    let zero_cb = [0u8; 0x68];

    let mut req = WeaponGiveRequest::new(hash, ammo_count, equip, false);
    let mut tx_id = refused_id;
    unsafe { game::<GiveWeaponFn>(base, GIVE_WEAPON_TO_INVENTORY)(weapon_inv, &mut tx_id, &mut req, &zero_cb) };

    if tx_id == refused_id {
        let mut req_store = WeaponGiveRequest::new(hash, ammo_count, false, true);
        unsafe { game::<GiveWeaponFn>(base, GIVE_WEAPON_TO_INVENTORY)(weapon_inv, &mut tx_id, &mut req_store, &zero_cb) };
    }

    if equip {
        type SetCurrentWeapon = unsafe extern "system" fn(usize, u32, u8, u32, u8, u8, i32);
        unsafe { game::<SetCurrentWeapon>(base, SET_CURRENT_PED_WEAPON)(ped, hash, 1, 0, 0, 1, 0) };
    }

    if tx_id == refused_id {
        return Err("Game refused weapon (inventory full or restricted).".to_owned());
    }
    arsenal_add(hash);
    Ok(if ammo_count > 0 {
        format!("Gave weapon ({ammo_count} ammo).")
    } else {
        "Gave weapon.".to_owned()
    })
}

// ---------------------------------------------------------------------------
// Vehicle Spawner & Utilities
// ---------------------------------------------------------------------------

fn spawn_pool_free(base: usize) -> Option<i64> {
    let pool = peek(base + SPAWN_POOL, 8)? as usize;
    Some(peek(pool + 0xc, 4)? as u32 as i64 - peek(pool + 0x10, 4)? as u32 as i64)
}

#[repr(C, align(16))]
struct VehicleSpawnDesc {
    bytes: [u8; 0x740],
}

impl VehicleSpawnDesc {
    fn write_u8(&mut self, off: usize, v: u8) {
        self.bytes[off] = v;
    }
    fn write_u16(&mut self, off: usize, v: u16) {
        self.bytes[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
    fn write_u32(&mut self, off: usize, v: u32) {
        self.bytes[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn write_u64(&mut self, off: usize, v: u64) {
        self.bytes[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }
    fn write_f32(&mut self, off: usize, v: f32) {
        self.bytes[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }
}

extern "system" fn on_vehicle_spawned(capture: *const u32, _req_id: i32, vehicle: usize) {
    let _ = std::panic::catch_unwind(|| {
        if vehicle == 0 {
            return;
        }
        let base = BASE.load(Relaxed);
        let warp_in = !capture.is_null() && unsafe { *capture } != 0;
        if let Some(id) = peek(vehicle + ENTITY_ID, 4) {
            LAST_SPAWNED_VEH_ID.store(id as u32, Relaxed);
        }
        if let Some(flags) = peek(vehicle + ENTITY_FROZEN_BYTE, 1)
            && flags & 1 != 0
        {
            unsafe { std::ptr::write_volatile((vehicle + ENTITY_FROZEN_BYTE) as *mut u8, (flags as u8) & !1) };
        }
        if warp_in && base != 0 {
            let ped = peek(base + PLAYER_PED, 8).unwrap_or(0) as usize;
            if ped != 0 {
                type WarpSeat = unsafe extern "system" fn(usize, usize, u8, i32);
                unsafe { game::<WarpSeat>(base, WARP_PED_INTO_VEHICLE)(ped, vehicle, 0, 0) };
                set_status("Spawned vehicle and seated in driver seat.");
                if let Ok(g) = menu_state().lock()
                    && g.open
                {
                    show(&g);
                }
                return;
            }
        }
        set_status("Spawned vehicle on ground in front of you.");
        if let Ok(g) = menu_state().lock()
            && g.open
        {
            show(&g);
        }
    });
}

extern "system" fn on_vehicle_spawn_failed(_capture: *const u32) {
    let _ = std::panic::catch_unwind(|| {
        set_status("Vehicle spawn cancelled (try again in open space).");
        if let Ok(g) = menu_state().lock()
            && g.open
        {
            show(&g);
        }
    });
}

fn spawn_vehicle_by_hash(base: usize, ped: usize, hash: u64, warp_in: bool) -> Result<String, String> {
    if hash == 0 {
        return Err("Select a vehicle first.".to_owned());
    }
    type Lookup = unsafe extern "system" fn(u64, *mut u32, u8) -> usize;
    let mut index = NO_MODEL;
    let info = unsafe { game::<Lookup>(base, MODEL_LOOKUP)(hash, &mut index, 0) };
    let model_idx = index & NO_MODEL;
    if model_idx == NO_MODEL || info == 0 {
        return Err(format!("Model {hash:#x} not registered."));
    }
    if spawn_pool_free(base).is_some_and(|free| free <= 4) {
        return Err("Vehicle pool is full.".to_owned());
    }

    let mut stream_req = [0u8; 16];
    type ReqLoad = unsafe extern "system" fn(*mut u8, u32);
    type IsLoaded = unsafe extern "system" fn(*const u8) -> u8;
    type ReleaseReq = unsafe extern "system" fn(*mut u8);
    unsafe { game::<ReqLoad>(base, STREAMING_REQUEST_LOAD)(stream_req.as_mut_ptr(), model_idx) };
    let loaded = unsafe { game::<IsLoaded>(base, STREAMING_IS_LOADED)(stream_req.as_ptr()) } != 0;
    if !loaded {
        unsafe { game::<ReleaseReq>(base, STREAMING_RELEASE_REQ)(stream_req.as_mut_ptr()) };
        return Err("Model streaming in — press Enter again in a moment.".to_owned());
    }

    let mut player_pos = [0.0f32; 4];
    type GetPos = unsafe extern "system" fn(*mut [f32; 4]);
    unsafe { game::<GetPos>(base, PLAYER_WORLD_POS)(&mut player_pos) };

    let mut fwd_x = peek(ped + 0x50, 4).map_or(0.0, |v| f32::from_bits(v as u32));
    let mut fwd_y = peek(ped + 0x54, 4).map_or(1.0, |v| f32::from_bits(v as u32));
    let len = (fwd_x * fwd_x + fwd_y * fwd_y).sqrt();
    if len > 1e-4 {
        fwd_x /= len;
        fwd_y /= len;
    } else {
        fwd_x = 0.0;
        fwd_y = 1.0;
    }
    let right_x = fwd_y;
    let right_y = -fwd_x;

    let dist = if warp_in { 4.0 } else { 6.5 };
    let spawn_x = player_pos[0] + fwd_x * dist;
    let spawn_y = player_pos[1] + fwd_y * dist;

    type GroundZ = unsafe extern "system" fn(f32, f32) -> f32;
    let ground_z = unsafe { game::<GroundZ>(base, GET_GROUND_Z)(spawn_x, spawn_y) };
    let bbox_min_z = peek(info + 0x38, 4)
        .map(|v| f32::from_bits(v as u32))
        .filter(|z| z.is_finite() && (-5.0..=0.5).contains(z))
        .unwrap_or(-0.75);
    let spawn_z = if ground_z.is_finite() && (ground_z - player_pos[2]).abs() < 25.0 {
        ground_z - bbox_min_z + 0.12
    } else {
        player_pos[2] - bbox_min_z + 0.25
    };

    let mut desc = VehicleSpawnDesc { bytes: [0u8; 0x740] };
    type DescInit = unsafe extern "system" fn(*mut u8);
    type DescClean1 = unsafe extern "system" fn(*mut u8);
    type DescClean2 = unsafe extern "system" fn(u64);
    type QueueSpawn = unsafe extern "system" fn(*const Closure, *const Closure, *mut u8, *const [u64; 4]) -> i32;

    unsafe { game::<DescInit>(base, SPAWN_DESC_INIT)(desc.bytes.as_mut_ptr()) };
    desc.write_u16(0x730, 0x10);
    desc.write_u32(0x630, model_idx);
    desc.write_u64(0x634, 0x0000_0007_0000_0005);
    desc.write_f32(0x650, right_x);
    desc.write_f32(0x654, right_y);
    desc.write_f32(0x658, 0.0);
    desc.write_f32(0x65c, 0.0);
    desc.write_f32(0x660, fwd_x);
    desc.write_f32(0x664, fwd_y);
    desc.write_f32(0x668, 0.0);
    desc.write_f32(0x66c, 0.0);
    desc.write_f32(0x670, 0.0);
    desc.write_f32(0x674, 0.0);
    desc.write_f32(0x678, 1.0);
    desc.write_f32(0x67c, 0.0);
    desc.write_f32(0x680, spawn_x);
    desc.write_f32(0x684, spawn_y);
    desc.write_f32(0x688, spawn_z);
    desc.write_f32(0x68c, 0.0);
    desc.write_u8(0x691, 1);
    desc.write_u8(0x695, 1);
    desc.write_u8(0x696, 1);
    desc.write_u8(0x6c6, 1);
    desc.write_u8(0x6e0, 6);

    let warp_capture: u32 = u32::from(warp_in);
    let fail_capture: u32 = 0;
    let on_spawn = Closure {
        data: (&warp_capture as *const u32).cast(),
        invoke: on_vehicle_spawned as *const () as usize,
        manage: base + COPY_U32,
        finish: base + NOTHING,
    };
    let on_fail = Closure {
        data: (&fail_capture as *const u32).cast(),
        invoke: on_vehicle_spawn_failed as *const () as usize,
        manage: base + COPY_U32,
        finish: base + NOTHING,
    };
    let zero_extra = [0u64; 4];

    let req_id = unsafe { game::<QueueSpawn>(base, VEHFACTORY_QUEUE_SPAWN)(&on_spawn, &on_fail, desc.bytes.as_mut_ptr(), &zero_extra) };

    desc.write_u64(0x350, 0x16);
    unsafe { game::<DescClean1>(base, SPAWN_DESC_CLEANUP1)(desc.bytes.as_mut_ptr().add(0x280)) };
    desc.write_u64(0x158, 0x10);
    let sub_obj = u64::from_le_bytes(desc.bytes[0x130..0x138].try_into().unwrap_or_default());
    unsafe { game::<DescClean2>(base, SPAWN_DESC_CLEANUP2)(sub_obj) };
    unsafe { game::<ReleaseReq>(base, STREAMING_RELEASE_REQ)(stream_req.as_mut_ptr()) };

    if req_id == -1 {
        return Err("Vehicle factory refused spawn (try open space).".to_owned());
    }
    Ok(if warp_in {
        "Spawning vehicle and seating you inside...".to_owned()
    } else {
        "Spawning vehicle in front of you...".to_owned()
    })
}

fn flip_vehicle(base: usize) -> Result<String, String> {
    let vehicle = peek(base + PLAYER_VEHICLE, 8).unwrap_or(0) as usize;
    if vehicle == 0 {
        return Err("You are not in a vehicle.".to_owned());
    }
    let vtable = peek(vehicle, 8).filter(|&v| v != 0).ok_or("Vehicle vtable unreadable.")? as usize;
    let set_matrix_fn = peek(vtable + 0x170, 8).filter(|&f| f != 0).ok_or("SetMatrix missing.")? as usize;
    let raw_pos = read_bytes(vehicle + 0x70, 16).ok_or("Vehicle position unreadable.")?;

    let mut fwd_x = peek(vehicle + 0x50, 4).map_or(0.0, |v| f32::from_bits(v as u32));
    let mut fwd_y = peek(vehicle + 0x54, 4).map_or(1.0, |v| f32::from_bits(v as u32));
    let len = (fwd_x * fwd_x + fwd_y * fwd_y).sqrt();
    if len > 1e-4 {
        fwd_x /= len;
        fwd_y /= len;
    } else {
        fwd_x = 0.0;
        fwd_y = 1.0;
    }

    #[repr(C, align(16))]
    struct Mat4([u8; 64]);
    let mut m = Mat4([0u8; 64]);
    let put_f32 = |buf: &mut [u8], off: usize, v: f32| buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    put_f32(&mut m.0, 0x00, fwd_y);
    put_f32(&mut m.0, 0x04, -fwd_x);
    put_f32(&mut m.0, 0x10, fwd_x);
    put_f32(&mut m.0, 0x14, fwd_y);
    put_f32(&mut m.0, 0x28, 1.0);
    m.0[0x30..0x40].copy_from_slice(&raw_pos);
    let cur_z = f32::from_le_bytes(raw_pos[8..12].try_into().unwrap_or_default());
    put_f32(&mut m.0, 0x38, cur_z + 0.6);

    type SetMatrix = unsafe extern "system" fn(usize, *const Mat4, u8, u8, u8);
    unsafe { std::mem::transmute::<usize, SetMatrix>(set_matrix_fn)(vehicle, &m, 1, 1, 0) };
    if let Some(flags) = peek(vehicle + ENTITY_FROZEN_BYTE, 1)
        && flags & 1 != 0
    {
        unsafe { std::ptr::write_volatile((vehicle + ENTITY_FROZEN_BYTE) as *mut u8, (flags as u8) & !1) };
    }
    Ok("Flipped vehicle upright.".to_owned())
}

fn delete_vehicle(base: usize) -> Result<String, String> {
    let mut vehicle = peek(base + PLAYER_VEHICLE, 8).unwrap_or(0) as usize;
    let mut label = "current vehicle";
    if vehicle == 0 {
        let last_id = LAST_SPAWNED_VEH_ID.load(Relaxed);
        if last_id != 0 {
            vehicle = unsafe { game::<EntityToComponent>(base, RESOLVE_ENTITY_ID)(last_id) };
            label = "last spawned vehicle";
        }
    }
    if vehicle == 0 {
        return Err("No vehicle to delete.".to_owned());
    }
    type DelEntity = unsafe extern "system" fn(usize, u8);
    unsafe { game::<DelEntity>(base, ENTITY_DELETE_DEFERRED)(vehicle, 0) };
    if label == "last spawned vehicle" {
        LAST_SPAWNED_VEH_ID.store(0, Relaxed);
    }
    Ok(format!("Deleted {label}."))
}

fn warp_into_last_vehicle(base: usize, ped: usize) -> Result<String, String> {
    let last_id = LAST_SPAWNED_VEH_ID.load(Relaxed);
    if last_id == 0 {
        return Err("No spawned vehicle yet.".to_owned());
    }
    let vehicle = unsafe { game::<EntityToComponent>(base, RESOLVE_ENTITY_ID)(last_id) };
    if vehicle == 0 {
        LAST_SPAWNED_VEH_ID.store(0, Relaxed);
        return Err("Last spawned vehicle no longer exists.".to_owned());
    }
    type WarpSeat = unsafe extern "system" fn(usize, usize, u8, i32);
    unsafe { game::<WarpSeat>(base, WARP_PED_INTO_VEHICLE)(ped, vehicle, 0, 0) };
    Ok("Seated in last spawned vehicle.".to_owned())
}

fn refresh_vehicle_catalog(base: usize) -> Result<String, String> {
    let mut localized: Vec<VehicleEntry> = Vec::new();
    let mut fallback: Vec<VehicleEntry> = Vec::new();
    let store = peek(base + VEHMETA_STORE, 8).unwrap_or(0) as usize;
    let pool_base = peek(base + METADATA_POOL_BASE, 8).unwrap_or(0) as usize;

    if store != 0 && pool_base != 0 {
        let store_count = (peek(store + 0x14, 4).unwrap_or(0) as usize).min(8192);
        let offsets_ptr = peek(store + 0x18, 8).unwrap_or(0) as usize;
        if store_count > 0 && offsets_ptr != 0
            && let Some(raw_offsets) = read_bytes(offsets_ptr, store_count * 4)
        {
            type Lookup = unsafe extern "system" fn(u64, *mut u32, u8) -> usize;
            let mut seen = HashSet::with_capacity(store_count);
            for chunk in raw_offsets.chunks_exact(4) {
                let off = u32::from_le_bytes(chunk.try_into().unwrap_or_default()) as usize;
                if off == 0 {
                    continue;
                }
                let entry = pool_base.wrapping_add(off);
                let Some(header) = read_bytes(entry, 0x48) else { continue };
                if header[0x19] != 1 {
                    continue;
                }
                let model_hash = u64::from_le_bytes(header[0x20..0x28].try_into().unwrap_or_default());
                if model_hash == 0 || !seen.insert(model_hash) {
                    continue;
                }
                let mut idx = NO_MODEL;
                let info = unsafe { game::<Lookup>(base, MODEL_LOOKUP)(model_hash, &mut idx, 0) };
                if (idx & NO_MODEL) == NO_MODEL || info == 0 {
                    continue;
                }

                let class_id = peek(info + 0x3da, 1).map_or(0xff, |b| (b as u8) & 0x1f);
                let category = vehicle_class_by_id(class_id).to_owned();

                let info_name_hash = peek(info + 0x118, 4).unwrap_or(0) as u32;
                let info_name = localized_string(base, info_name_hash);

                let meta = u64::from_le_bytes(header[0x10..0x18].try_into().unwrap_or_default()) as usize;
                let (meta_disp, meta_make, meta_b4) = if meta != 0 {
                    (
                        localized_string(base, peek(meta + 0x18, 4).unwrap_or(0) as u32),
                        localized_string(base, peek(meta + 0x1c, 4).unwrap_or(0) as u32),
                        localized_string(base, peek(meta + 0xb4, 4).unwrap_or(0) as u32),
                    )
                } else {
                    (None, None, None)
                };

                let name = info_name
                    .clone()
                    .or_else(|| meta_b4.clone())
                    .or(meta_disp)
                    .or_else(|| localized_string(base, model_hash as u32))
                    .unwrap_or_default();

                if !name.is_empty() {
                    let label = match meta_make {
                        Some(make) if !make.is_empty() && !name.to_ascii_lowercase().contains(&make.to_ascii_lowercase()) => {
                            format!("{make} {name}")
                        }
                        _ => name,
                    };
                    localized.push(VehicleEntry { hash: model_hash, label, category });
                } else {
                    let label = match meta_make {
                        Some(make) if !make.is_empty() => format!("{make} ({model_hash:#010x})"),
                        _ => format!("Vehicle #{:03} ({model_hash:#010x})", fallback.len() + 1),
                    };
                    fallback.push(VehicleEntry { hash: model_hash, label, category });
                }
            }
        }
    }

    localized.sort_by(|a, b| a.label.to_ascii_lowercase().cmp(&b.label.to_ascii_lowercase()));
    let mut all = localized;
    all.extend(fallback);
    if all.is_empty() {
        for &(hash, name) in &FALLBACK_VEHICLES {
            all.push(VehicleEntry {
                hash,
                label: name.to_owned(),
                category: "Other".to_owned(),
            });
        }
    }
    let mut cats: Vec<String> = all.iter().map(|v| v.category.clone()).collect();
    cats.sort();
    cats.dedup();
    cats.insert(0, "All".to_owned());
    let cat_count = cats.len().saturating_sub(1);
    if let Ok(mut c) = vehicle_categories().lock() {
        *c = cats;
    }
    let count = all.len();
    if let Ok(mut g) = vehicle_list().lock() {
        *g = all;
    }
    Ok(format!("Loaded {count} vehicles in {cat_count} categories."))
}

fn periodic_tick(base: usize) {
    let ped = peek(base + PLAYER_PED, 8).unwrap_or(0) as usize;

    if GOD.load(Relaxed) && ped != 0
        && let Some(id) = peek(ped + ENTITY_ID, 4)
    {
        type Guard = unsafe extern "system" fn(u32) -> u8;
        if unsafe { game::<Guard>(base, HEAL_GUARD)(id as u32) } & 1 == 0
            && let Some((was, most)) = health(base, ped)
            && was < most
        {
            unsafe { game::<Entity>(base, REFILL_HEALTH)(ped) };
            GOD_REFILLS.fetch_add(1, Relaxed);
        }
    }

    if NEVER_WANTED.load(Relaxed) && ped != 0 && wanted_level(base, ped).is_some_and(|w| w > 0) {
        type SetWanted = unsafe extern "system" fn(usize, i32, u8, u8, u8);
        unsafe { game::<SetWanted>(base, SET_WANTED)(ped, 0, 1, 1, 1) };
    }

    if VEH_GOD.load(Relaxed) {
        let vehicle = peek(base + PLAYER_VEHICLE, 8).unwrap_or(0) as usize;
        if vehicle != 0 {
            let _ = repair_vehicle_ptr(base, vehicle);
        }
    }

    if INF_AMMO.load(Relaxed) && ped != 0 {
        let _ = set_ped_infinite_ammo(base, ped, true);
        let _ = refill_ammo_once(base, ped);
    }

    if INF_STAMINA.load(Relaxed) && ped != 0 {
        let _ = refill_stamina_once(base, ped);
    }

    if DENSITY_IDX.load(Relaxed) != 0 || ORIG_TRAFFIC_MAX.load(Relaxed) != 0 {
        apply_traffic_density(base);
    }
}

fn apply(base: usize, cheat: Cheat) -> Result<String, String> {
    let ped = peek(base + PLAYER_PED, 8).unwrap_or(0) as usize;
    let needs_ped = !matches!(
        cheat,
        Cheat::NextWeather
            | Cheat::SetTime(_, _)
            | Cheat::FreezeTime(_)
            | Cheat::SetTimeScale(_)
            | Cheat::RevealMap(_)
            | Cheat::RefreshVehicles
            | Cheat::RefreshWeapons
            | Cheat::RefreshPeds
            | Cheat::DumpPopulationTunables
            | Cheat::GodMode(false)
            | Cheat::NeverWanted(false)
            | Cheat::VehicleGodMode(false)
            | Cheat::InfiniteAmmo(false)
            | Cheat::InfiniteStamina(false)
    );
    if ped == 0 && needs_ped {
        return Err("No player in the world yet.".to_owned());
    }

    match cheat {
        Cheat::Heal => {
            let id = peek(ped + ENTITY_ID, 4).ok_or("Player unreadable.")? as u32;
            type Guard = unsafe extern "system" fn(u32) -> u8;
            if unsafe { game::<Guard>(base, HEAL_GUARD)(id) } & 1 != 0 {
                return Err("Cannot heal right now.".to_owned());
            }
            let before = health(base, ped);
            unsafe { game::<Entity>(base, REFILL_HEALTH)(ped) };
            Ok(match (before, health(base, ped)) {
                (Some((was, _)), Some((now, most))) => format!("Health {was:.0} -> {now:.0} (max {most:.0})."),
                _ => "Refilled health.".to_owned(),
            })
        }
        Cheat::GodMode(on) => {
            GOD.store(on, Relaxed);
            sync_ticking();
            if !on {
                return Ok(format!("God mode OFF ({} refills).", GOD_REFILLS.load(Relaxed)));
            }
            GOD_REFILLS.store(0, Relaxed);
            Ok("God mode ON.".to_owned())
        }
        Cheat::ClearWanted => {
            let before = wanted_level(base, ped);
            type SetWanted = unsafe extern "system" fn(usize, i32, u8, u8, u8);
            unsafe { game::<SetWanted>(base, SET_WANTED)(ped, 0, 1, 1, 1) };
            Ok(match (before, wanted_level(base, ped)) {
                (Some(was), Some(now)) => format!("Wanted {was} -> {now}."),
                _ => "Cleared wanted level.".to_owned(),
            })
        }
        Cheat::NeverWanted(on) => {
            NEVER_WANTED.store(on, Relaxed);
            sync_ticking();
            if on && ped != 0 {
                type SetWanted = unsafe extern "system" fn(usize, i32, u8, u8, u8);
                unsafe { game::<SetWanted>(base, SET_WANTED)(ped, 0, 1, 1, 1) };
            }
            Ok(if on { "Never wanted ON.".to_owned() } else { "Never wanted OFF.".to_owned() })
        }
        Cheat::WantedUp => {
            let before = wanted_level(base, ped);
            unsafe { game::<Entity>(base, WANTED_UP)(ped) };
            Ok(match (before, wanted_level(base, ped)) {
                (Some(was), Some(now)) => format!("Wanted {was} -> {now}."),
                _ => "Wanted +1.".to_owned(),
            })
        }
        Cheat::WantedDown => {
            let before = wanted_level(base, ped);
            unsafe { game::<Entity>(base, WANTED_DOWN)(ped) };
            Ok(match (before, wanted_level(base, ped)) {
                (Some(was), Some(now)) => format!("Wanted {was} -> {now}."),
                _ => "Wanted -1.".to_owned(),
            })
        }
        Cheat::InfiniteAmmo(on) => {
            INF_AMMO.store(on, Relaxed);
            sync_ticking();
            if ped != 0 {
                let _ = set_ped_infinite_ammo(base, ped, on);
                if on {
                    let _ = refill_ammo_once(base, ped);
                }
            }
            Ok(if on { "Infinite ammo ON.".to_owned() } else { "Infinite ammo OFF.".to_owned() })
        }
        Cheat::InfiniteStamina(on) => {
            INF_STAMINA.store(on, Relaxed);
            sync_ticking();
            if on && ped != 0 {
                let _ = refill_stamina_once(base, ped);
            }
            Ok(if on { "Infinite stamina ON.".to_owned() } else { "Infinite stamina OFF.".to_owned() })
        }
        Cheat::TeleportWaypoint => teleport_to_waypoint(base, ped),
        Cheat::RepairVehicle => {
            let vehicle = peek(base + PLAYER_VEHICLE, 8).unwrap_or(0) as usize;
            if vehicle == 0 {
                return Err("No current vehicle.".to_owned());
            }
            let parts = repair_vehicle_ptr(base, vehicle)?;
            Ok(format!("Repaired vehicle ({parts} parts)."))
        }
        Cheat::VehicleGodMode(on) => {
            VEH_GOD.store(on, Relaxed);
            sync_ticking();
            if on {
                let vehicle = peek(base + PLAYER_VEHICLE, 8).unwrap_or(0) as usize;
                if vehicle != 0 {
                    let _ = repair_vehicle_ptr(base, vehicle);
                }
            }
            Ok(if on { "Vehicle god mode ON.".to_owned() } else { "Vehicle god mode OFF.".to_owned() })
        }
        Cheat::FlipVehicle => flip_vehicle(base),
        Cheat::DeleteVehicle => delete_vehicle(base),
        Cheat::WarpIntoLastVehicle => warp_into_last_vehicle(base, ped),
        Cheat::NextWeather => {
            let types = || Some((peek(base + WEATHER_FROM, 4)? as u32, peek(base + WEATHER_TO, 4)? as u32));
            let before = types();
            type Step = unsafe extern "system" fn();
            unsafe { game::<Step>(base, NEXT_WEATHER)() };
            Ok(match (before, types()) {
                (Some(was), Some(now)) => format!("Weather {}/{} -> {}/{}.", was.0, was.1, now.0, now.1),
                _ => "Cycled to next weather.".to_owned(),
            })
        }
        Cheat::SetTime(hour, minute) => {
            let h = u32::from(hour % 24);
            let m = u32::from(minute % 60);
            let clock = || Some((peek(base + CLOCK_TIME, 4)? as u32, peek(base + CLOCK_TIME + 4, 4)? as u32));
            let before = clock();
            type SetClock = unsafe extern "system" fn(u32, u32, u32);
            let target = if minute == 0 { ADVANCE_CLOCK } else { SET_CLOCK_EXACT };
            unsafe { game::<SetClock>(base, target)(h, m, 0) };
            Ok(match (before, clock()) {
                (Some(was), Some(now)) => format!("Clock {:02}:{:02} -> {:02}:{:02}.", was.0, was.1, now.0, now.1),
                _ => format!("Clock set to {h:02}:{m:02}."),
            })
        }
        Cheat::FreezeTime(on) => {
            if peek(base + CLOCK_PAUSED, 1).is_none() {
                return Err("Clock pause byte unreadable.".to_owned());
            }
            unsafe { std::ptr::write_volatile((base + CLOCK_PAUSED) as *mut u8, u8::from(on)) };
            FREEZE_TIME.store(on, Relaxed);
            Ok(if on { "Time frozen.".to_owned() } else { "Time resumed.".to_owned() })
        }
        Cheat::SetTimeScale(raw) => {
            let scale = raw.clamp(0.1, 3.0);
            if peek(base + TIME_SCALE_MODE, 4).is_none() {
                return Err("Time scale global unreadable.".to_owned());
            }
            let mode: u32 = if scale > 1.0 { 1 } else { 0 };
            unsafe { std::ptr::write_volatile((base + TIME_SCALE_MODE) as *mut u32, mode) };
            type SetScale = unsafe extern "system" fn(f32);
            unsafe { game::<SetScale>(base, TIME_SET_SCALE)(scale) };
            let effective = peek(base + TIME_SCALE_EFFECTIVE, 4)
                .map(|v| f32::from_bits(v as u32))
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(scale);
            Ok(format!("Time scale set to {effective:.2}x."))
        }
        Cheat::RevealMap(on) => {
            if peek(base + FOG_REVEAL_SRC, 1).is_none() || peek(base + FOG_REVEAL_DRAW, 1).is_none() {
                return Err("Map fog flags unreadable.".to_owned());
            }
            let val = u8::from(on);
            unsafe {
                std::ptr::write_volatile((base + FOG_REVEAL_SRC) as *mut u8, val);
                std::ptr::write_volatile((base + FOG_REVEAL_DRAW) as *mut u8, val);
            }
            REVEAL_MAP.store(on, Relaxed);
            Ok(if on { "Full map revealed.".to_owned() } else { "Map fog restored.".to_owned() })
        }
        Cheat::RefreshVehicles => refresh_vehicle_catalog(base),
        Cheat::SpawnVehicle { hash, warp_in } => spawn_vehicle_by_hash(base, ped, hash, warp_in),
        Cheat::RefreshWeapons => refresh_weapon_catalog(base),
        Cheat::GiveWeapon { hash, equip } => give_weapon(base, ped, hash, equip),
        Cheat::RefreshPeds => refresh_ped_catalog(base),
        Cheat::SwapPed { hash } => swap_player_model_by_hash(base, ped, hash),
        Cheat::SavePosition => save_current_position(base),
        Cheat::TeleportSaved => teleport_to_saved(base, ped),
        Cheat::TeleportOffset { fwd, up, to_ground } => teleport_offset(base, ped, fwd, up, to_ground),
        Cheat::DumpPopulationTunables => dump_population_tunables(base),
    }
}

fn refresh_ped_catalog(base: usize) -> Result<String, String> {
    let bucket_count = peek(base + MODEL_INFO_BUCKET_COUNT, 4).unwrap_or(0) as usize;
    let array_ptr = peek(base + MODEL_INFO_ARRAY, 8).unwrap_or(0) as usize;
    let stride = peek(base + MODEL_INFO_STRIDE, 4).unwrap_or(0) as usize;
    let bitmap_ptr = peek(base + MODEL_INFO_BITMAP, 8).unwrap_or(0) as usize;

    if bucket_count == 0 || array_ptr == 0 || stride == 0 || bitmap_ptr == 0 {
        return Err("ModelInfo store not initialized yet.".to_owned());
    }

    let mut entries: Vec<PedEntry> = Vec::new();
    let mut seen = HashSet::new();
    let max_buckets = bucket_count.min(4096);

    for b in 0..max_buckets {
        let off = b * 0x58;
        let cnt = peek(base + MODEL_INFO_BUCKET_CNT_BASE + off, 4).unwrap_or(0) as usize;
        if cnt == 0 || cnt > 65536 {
            continue;
        }
        let hashes_ptr = peek(base + MODEL_INFO_BUCKET_HASH_BASE + off, 8).unwrap_or(0) as usize;
        let idxs_ptr = peek(base + MODEL_INFO_BUCKET_IDX_BASE + off, 8).unwrap_or(0) as usize;
        if hashes_ptr == 0 || idxs_ptr == 0 {
            continue;
        }
        let Some(raw_hashes) = read_bytes(hashes_ptr, cnt * 8) else { continue };
        let Some(raw_idxs) = read_bytes(idxs_ptr, cnt * 4) else { continue };

        for i in 0..cnt {
            let model_hash = u64::from_le_bytes(
                raw_hashes[i * 8..(i + 1) * 8].try_into().unwrap_or_default(),
            );
            if model_hash == 0 || !seen.insert(model_hash) {
                continue;
            }
            let raw_idx = u32::from_le_bytes(
                raw_idxs[i * 4..(i + 1) * 4].try_into().unwrap_or_default(),
            );
            let idx = (raw_idx & NO_MODEL) as usize;
            if idx == NO_MODEL as usize {
                continue;
            }
            let bmp = peek(bitmap_ptr + (idx >> 3), 1).unwrap_or(0) as u8;
            if ((bmp >> (idx & 7)) & 1) == 0 {
                continue;
            }
            let info = peek(array_ptr + idx * stride, 8).unwrap_or(0) as usize;
            if info == 0 {
                continue;
            }
            // CBaseModelInfo + 0x99 (& 7): 5 = Vehicle, 6 = Ped (verified in Ghidra)
            let mi_type = peek(info + 0x99, 1).map_or(0, |v| (v as u8) & 7);
            if mi_type != 6 {
                continue;
            }

            let loc = localized_string(base, model_hash as u32).filter(|s| !s.is_empty());
            let label = match loc {
                Some(name) => format!("{name} ({:08X})", model_hash as u32),
                None => format!("Ped_{:08X}", model_hash as u32),
            };
            entries.push(PedEntry { hash: model_hash, label });
        }
    }

    entries.sort_by(|a, b| a.label.cmp(&b.label));
    let count = entries.len();
    if let Ok(mut g) = ped_list().lock() {
        *g = entries;
    }
    Ok(format!("Loaded {count} ped models from CModelInfo."))
}

fn swap_player_model_by_hash(base: usize, ped: usize, model_hash: u64) -> Result<String, String> {
    if ped == 0 {
        return Err("Player ped not active.".to_owned());
    }

    type Lookup = unsafe extern "system" fn(u64, *mut u32, u8) -> usize;
    let mut model_idx = NO_MODEL;
    let info = unsafe { game::<Lookup>(base, MODEL_LOOKUP)(model_hash, &mut model_idx, 0) };
    if (model_idx & NO_MODEL) == NO_MODEL || info == 0 {
        return Err(format!("Ped model {model_hash:#x} not found."));
    }
    let mi_type = peek(info + 0x99, 1).map_or(0, |b| (b as u8) & 7);
    if mi_type != 6 {
        return Err(format!("Model {model_hash:#x} is not a ped (type {mi_type})."));
    }

    type ReqLoad = unsafe extern "system" fn(*mut [u8; 64], u32);
    type IsLoaded = unsafe extern "system" fn(*const [u8; 64]) -> u8;
    type ReleaseReq = unsafe extern "system" fn(*mut [u8; 64]);

    let mut req = {
        let mut slot = pending_ped_stream().lock().unwrap_or_else(|e| e.into_inner());
        if let Some((prev_hash, mut prev_req)) = slot.take() {
            if prev_hash == model_hash {
                prev_req
            } else {
                unsafe { game::<ReleaseReq>(base, STREAMING_RELEASE_REQ)(&mut prev_req) };
                let mut fresh = [0u8; 64];
                unsafe { game::<ReqLoad>(base, STREAMING_REQUEST_LOAD)(&mut fresh, model_idx) };
                fresh
            }
        } else {
            let mut fresh = [0u8; 64];
            unsafe { game::<ReqLoad>(base, STREAMING_REQUEST_LOAD)(&mut fresh, model_idx) };
            fresh
        }
    };

    let loaded = unsafe { game::<IsLoaded>(base, STREAMING_IS_LOADED)(&req) };
    if loaded == 0 {
        // Keep streaming request alive so the engine actually loads the model!
        if let Ok(mut slot) = pending_ped_stream().lock() {
            *slot = Some((model_hash, req));
        }
        return Ok("Streaming ped model... press Enter again in 1s.".to_owned());
    }

    // Current player world position
    type GetWorldPos = unsafe extern "system" fn(*mut [f32; 4]);
    let mut pos = [0.0f32; 4];
    unsafe { game::<GetWorldPos>(base, PLAYER_WORLD_POS)(&mut pos) };

    // Ped variation + scope setup (from FUN_1426738d0 CreatePlayer)
    type VarInit = unsafe extern "system" fn(*mut [u32; 4], u32, u32);
    type VarExtra = unsafe extern "system" fn(u32, u32) -> *const u32;
    type VarApply = unsafe extern "system" fn(*mut [u32; 4], u32, u32);
    type ScopeEnter = unsafe extern "system" fn(*mut [u8; 64], u32, *const [u32; 4], u32);
    type ScopeExit = unsafe extern "system" fn(*mut [u8; 64]);
    type CreatePed = unsafe extern "system" fn(*const u8, u32, *const [f32; 16], *const [u32; 4]) -> usize;
    type AddWorld = unsafe extern "system" fn(usize, *const [f32; 4]);
    type PlayerMgrGet = unsafe extern "system" fn() -> usize;
    type ChangePlayerPed = unsafe extern "system" fn(usize, usize, u32, u32, u8) -> u8;

    let mut var_info = [0u32; 4];
    let mut scope = [0u8; 64];
    let matrix: [f32; 16] = [
        1.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        pos[0], pos[1], pos[2], 1.0,
    ];
    let ped_type_arg: u8 = 2; // Player-compatible ped archetype (from CreatePlayer 0x1426738d0)

    let new_ped = unsafe {
        game::<VarInit>(base, PED_VAR_INIT)(&mut var_info, model_idx, 0);
        let extra_ptr = game::<VarExtra>(base, PED_VAR_EXTRA)(model_idx, 0);
        if !extra_ptr.is_null() {
            let mut tmp = [0u32; 4];
            game::<VarApply>(base, PED_VAR_APPLY)(&mut tmp, model_idx, *extra_ptr);
            var_info[0] = tmp[0];
            var_info[1] = tmp[1];
            var_info[2] = tmp[2];
        }
        game::<ScopeEnter>(base, PED_SCOPE_ENTER)(&mut scope, model_idx, &var_info, 1);
        let created = game::<CreatePed>(base, CREATE_PED_RAW)(
            &ped_type_arg,
            model_idx,
            &matrix,
            &var_info,
        );
        if created != 0 {
            game::<AddWorld>(base, PED_ADD_WORLD)(created, &pos);
            let ent_id = peek(created + ENTITY_ID, 4).unwrap_or(0) as u32;
            // Initialize ped intelligence/task ECS slot (exact sequence from FUN_1426738d0 CreatePlayer)
            type GetSlot46 = unsafe extern "system" fn(u32) -> usize;
            type GetTaskMgr = unsafe extern "system" fn(usize) -> usize;
            let slot46 = game::<GetSlot46>(base, ECS_SLOT46)(ent_id);
            if slot46 != 0 {
                let task_mgr = game::<GetTaskMgr>(base, PED_GET_TASK_MGR)(slot46);
                if task_mgr != 0 {
                    let vtbl = peek(task_mgr, 8).unwrap_or(0) as usize;
                    if vtbl != 0 {
                        let fn458 = peek(vtbl + 0x458, 8).unwrap_or(0) as usize;
                        if fn458 != 0 {
                            let f: unsafe extern "system" fn(usize, u32) -> usize =
                                std::mem::transmute(fn458);
                            let task = f(task_mgr, 0);
                            let tree = peek(slot46 + 0x650, 8).unwrap_or(0) as usize;
                            if tree != 0 {
                                let tv = peek(tree, 8).unwrap_or(0) as usize;
                                let fn40 = peek(tv + 0x40, 8).unwrap_or(0) as usize;
                                if fn40 != 0 {
                                    let f40: unsafe extern "system" fn(usize, usize, u32) =
                                        std::mem::transmute(fn40);
                                    f40(tree, task, 5);
                                }
                            }
                        }
                    }
                }
                let sub640 = slot46 + 0x640;
                let sv = peek(sub640, 8).unwrap_or(0) as usize;
                let fn28 = peek(sv + 0x28, 8).unwrap_or(0) as usize;
                if fn28 != 0 {
                    let f28: unsafe extern "system" fn(usize) = std::mem::transmute(fn28);
                    f28(sub640);
                }
            }
            let mgr = game::<PlayerMgrGet>(base, PLAYER_MGR_GET)();
            tracing::info!(
                model_hash = format_args!("{model_hash:#x}"),
                new_ped = format_args!("{created:#x}"),
                ent_id = format_args!("{ent_id:#x}"),
                slot46 = format_args!("{slot46:#x}"),
                mgr = format_args!("{mgr:#x}"),
                "cheats: calling ChangePlayerPed"
            );
            // bKeepScriptedTasks=0, bClearDamage=0, bDeleteOldPed=0 (keep old ped as NPC — safer)
            let ok = game::<ChangePlayerPed>(base, CHANGE_PLAYER_PED)(mgr, created, 0, 0, 0);
            tracing::info!(ok, "cheats: ChangePlayerPed returned");
        }
        game::<ScopeExit>(base, PED_SCOPE_EXIT)(&mut scope);
        game::<ReleaseReq>(base, STREAMING_RELEASE_REQ)(&mut req);
        created
    };

    if new_ped == 0 {
        return Err(format!("Failed to create ped for {model_hash:#x}."));
    }
    Ok(format!("Swapped player model to {:08X}!", model_hash as u32))
}

// ---------------------------------------------------------------------------
// Separate F2 Mod Menu UI (2 tabs: Cheats | Vehicles)
// ---------------------------------------------------------------------------

const COLUMNS: u16 = 72;
const VISIBLE: usize = 15;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 44;
const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(85);

struct MenuItem {
    group: &'static str,
    label: &'static str,
    kind: ItemKind,
}

enum ItemKind {
    Action(Cheat),
    Toggle(&'static AtomicBool, fn(bool) -> Cheat),
    TimeScale,
    TrafficDensity,
}

const ITEMS: &[MenuItem] = &[
    MenuItem { group: "Player", label: "Heal (Refill Health)", kind: ItemKind::Action(Cheat::Heal) },
    MenuItem { group: "Player", label: "God Mode", kind: ItemKind::Toggle(&GOD, Cheat::GodMode) },
    MenuItem { group: "Player", label: "Clear Wanted", kind: ItemKind::Action(Cheat::ClearWanted) },
    MenuItem { group: "Player", label: "Never Wanted", kind: ItemKind::Toggle(&NEVER_WANTED, Cheat::NeverWanted) },
    MenuItem { group: "Player", label: "Wanted Level +1", kind: ItemKind::Action(Cheat::WantedUp) },
    MenuItem { group: "Player", label: "Wanted Level -1", kind: ItemKind::Action(Cheat::WantedDown) },
    MenuItem { group: "Player", label: "Infinite Ammo", kind: ItemKind::Toggle(&INF_AMMO, Cheat::InfiniteAmmo) },
    MenuItem { group: "Player", label: "Infinite Stamina", kind: ItemKind::Toggle(&INF_STAMINA, Cheat::InfiniteStamina) },
    MenuItem { group: "Player", label: "Teleport to Waypoint", kind: ItemKind::Action(Cheat::TeleportWaypoint) },
    MenuItem { group: "Vehicle", label: "Repair Vehicle", kind: ItemKind::Action(Cheat::RepairVehicle) },
    MenuItem { group: "Vehicle", label: "Vehicle God Mode", kind: ItemKind::Toggle(&VEH_GOD, Cheat::VehicleGodMode) },
    MenuItem { group: "Vehicle", label: "Flip Vehicle Upright", kind: ItemKind::Action(Cheat::FlipVehicle) },
    MenuItem { group: "Vehicle", label: "Delete Vehicle", kind: ItemKind::Action(Cheat::DeleteVehicle) },
    MenuItem { group: "Vehicle", label: "Warp Into Last Spawned", kind: ItemKind::Action(Cheat::WarpIntoLastVehicle) },
    MenuItem { group: "World", label: "Next Weather", kind: ItemKind::Action(Cheat::NextWeather) },
    MenuItem { group: "World", label: "Set Time 12:00 (Noon)", kind: ItemKind::Action(Cheat::SetTime(12, 0)) },
    MenuItem { group: "World", label: "Set Time 00:00 (Midnight)", kind: ItemKind::Action(Cheat::SetTime(0, 0)) },
    MenuItem { group: "World", label: "Freeze Time", kind: ItemKind::Toggle(&FREEZE_TIME, Cheat::FreezeTime) },
    MenuItem { group: "World", label: "Time Scale", kind: ItemKind::TimeScale },
    MenuItem { group: "World", label: "Reveal Full Map", kind: ItemKind::Toggle(&REVEAL_MAP, Cheat::RevealMap) },
    MenuItem { group: "World", label: "Traffic Density", kind: ItemKind::TrafficDensity },
];

struct MenuState {
    open: bool,
    page: usize, // 0 = Cheats, 1 = Vehicles, 2 = Weapons, 3 = Teleport, 4 = Peds
    veh_cat: usize,
    weap_cat: usize,
    cursor: [usize; 5],
    top: [usize; 5],
    held: u32,
    repeat: Option<(u32, Instant)>,
    swallow: bool,
    catalogs_loaded: bool,
    status: String,
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            open: false,
            page: 0,
            veh_cat: 0,
            weap_cat: 0,
            cursor: [0; 5],
            top: [0; 5],
            held: 0,
            repeat: None,
            swallow: false,
            catalogs_loaded: false,
            status: "Ready. Tab/PgDn/LB/RB switches tabs.".to_owned(),
        }
    }
}

const TELEPORT_ITEMS: &[(&str, Cheat)] = &[
    ("Teleport to GPS Waypoint", Cheat::TeleportWaypoint),
    ("Save Current Position", Cheat::SavePosition),
    ("Teleport to Saved Position", Cheat::TeleportSaved),
    ("Teleport Forward +15m", Cheat::TeleportOffset { fwd: 15.0, up: 0.0, to_ground: true }),
    ("Teleport Forward +50m", Cheat::TeleportOffset { fwd: 50.0, up: 0.0, to_ground: true }),
    ("Teleport Up +20m", Cheat::TeleportOffset { fwd: 0.0, up: 20.0, to_ground: false }),
    ("Teleport Up +150m (Sky)", Cheat::TeleportOffset { fwd: 0.0, up: 150.0, to_ground: false }),
    ("Teleport to Ground", Cheat::TeleportOffset { fwd: 0.0, up: 0.0, to_ground: true }),
];

static MENU: OnceLock<Mutex<MenuState>> = OnceLock::new();

fn menu_state() -> &'static Mutex<MenuState> {
    MENU.get_or_init(|| Mutex::new(MenuState::default()))
}

fn set_status(msg: &str) {
    if let Ok(mut g) = menu_state().lock() {
        g.status = msg.to_owned();
    }
}

pub fn is_open() -> bool {
    menu_state().lock().map(|g| g.open).unwrap_or(false)
}

pub fn close() {
    if let Ok(mut g) = menu_state().lock()
        && g.open
    {
        g.open = false;
        g.repeat = None;
        g.swallow = true;
        overlay::hide();
    }
}

fn page_len(page: usize, veh_cat: usize, weap_cat: usize) -> usize {
    match page {
        0 => ITEMS.len(),
        1 => 3 + filtered_vehicles(veh_cat).1.len(),
        2 => 3 + filtered_weapons(weap_cat).1.len(),
        3 => TELEPORT_ITEMS.len(),
        _ => 1 + ped_list().lock().map(|v| v.len()).unwrap_or(0),
    }
}

/// Processes F2 / navigation input for the Cheats Mod Menu.
/// Returns `true` when input should be swallowed from the title.
pub fn input(held: u32, toggle_bit: u32, anything: bool) -> bool {
    let Ok(mut g) = menu_state().lock() else {
        return false;
    };
    let pressed = held & !g.held;
    g.held = held;

    if pressed & toggle_bit != 0 {
        if g.open {
            g.open = false;
            g.repeat = None;
            g.swallow = true;
            overlay::hide();
        } else {
            crate::settings::close();
            g.open = true;
            g.swallow = false;
            if !g.catalogs_loaded && READY.load(Relaxed) {
                g.catalogs_loaded = true;
                enqueue(Cheat::RefreshVehicles);
                enqueue(Cheat::RefreshWeapons);
                enqueue(Cheat::RefreshPeds);
            }
            show(&g);
        }
        return true;
    }

    if !g.open {
        poll_arsenal_hotkeys(held, pressed);
        if g.swallow && anything {
            return true;
        }
        g.swallow = false;
        return false;
    }

    if pressed & BACK != 0 {
        g.open = false;
        g.repeat = None;
        g.swallow = true;
        overlay::hide();
        return true;
    }

    let mut dirty = false;

    if pressed & NEXT_PAGE != 0 {
        g.page = (g.page + 1) % 5;
        dirty = true;
    } else if pressed & PREV_PAGE != 0 {
        g.page = (g.page + 4) % 5;
        dirty = true;
    }

    let now = Instant::now();
    let dir = held & DIRECTIONS;
    let mut fire = pressed & DIRECTIONS;
    if dir == 0 {
        g.repeat = None;
    } else if pressed & DIRECTIONS != 0 {
        g.repeat = Some((dir, now + REPEAT_AFTER));
    } else if let Some((was, at)) = g.repeat {
        if was != dir {
            g.repeat = Some((dir, now + REPEAT_AFTER));
        } else if now >= at {
            fire |= dir;
            g.repeat = Some((dir, now + REPEAT_EVERY));
        }
    }

    let p = g.page;
    let veh_cat_len = vehicle_categories().lock().map(|c| c.len()).unwrap_or(1).max(1);
    if g.veh_cat >= veh_cat_len {
        g.veh_cat = 0;
    }
    let weap_cat_len = weapon_categories().lock().map(|c| c.len()).unwrap_or(1).max(1);
    if g.weap_cat >= weap_cat_len {
        g.weap_cat = 0;
    }
    let len = page_len(p, g.veh_cat, g.weap_cat).max(1);
    if g.cursor[p] >= len {
        g.cursor[p] = len - 1;
    }

    if fire & UP != 0 {
        g.cursor[p] = if g.cursor[p] == 0 { len - 1 } else { g.cursor[p] - 1 };
        dirty = true;
    } else if fire & DOWN != 0 {
        g.cursor[p] = (g.cursor[p] + 1) % len;
        dirty = true;
    } else if p == 1 && g.cursor[1] == 0 && (fire & (LEFT | RIGHT) != 0) {
        g.veh_cat = if fire & LEFT != 0 {
            (g.veh_cat + veh_cat_len - 1) % veh_cat_len
        } else {
            (g.veh_cat + 1) % veh_cat_len
        };
        g.top[1] = 0;
        dirty = true;
    } else if p == 2 && g.cursor[2] == 0 && (fire & (LEFT | RIGHT) != 0) {
        g.weap_cat = if fire & LEFT != 0 {
            (g.weap_cat + weap_cat_len - 1) % weap_cat_len
        } else {
            (g.weap_cat + 1) % weap_cat_len
        };
        g.top[2] = 0;
        dirty = true;
    } else if (p == 1 || p == 2 || p == 4) && g.cursor[p] > 0 && (fire & LEFT != 0) {
        g.cursor[p] = g.cursor[p].saturating_sub(10);
        dirty = true;
    } else if (p == 1 || p == 2 || p == 4) && g.cursor[p] > 0 && (fire & RIGHT != 0) {
        g.cursor[p] = (g.cursor[p] + 10).min(len - 1);
        dirty = true;
    }

    if g.cursor[p] < g.top[p] {
        g.top[p] = g.cursor[p];
    } else if g.cursor[p] >= g.top[p] + VISIBLE {
        g.top[p] = g.cursor[p] + 1 - VISIBLE;
    }

    match p {
        0 => {
            let item = &ITEMS[g.cursor[0]];
            if pressed & CONFIRM != 0 || (fire & (LEFT | RIGHT) != 0 && !matches!(item.kind, ItemKind::Action(_))) {
                match item.kind {
                    ItemKind::Action(cheat) => {
                        g.status = format!("Running {}...", item.label);
                        enqueue(cheat);
                    }
                    ItemKind::Toggle(flag, make) => {
                        let next = !flag.load(Relaxed);
                        g.status = format!("Setting {} -> {}...", item.label, if next { "ON" } else { "OFF" });
                        enqueue(make(next));
                    }
                    ItemKind::TimeScale => {
                        let cur = TIME_SCALE_IDX.load(Relaxed);
                        let next = if fire & LEFT != 0 {
                            (cur + TIME_SCALES.len() - 1) % TIME_SCALES.len()
                        } else {
                            (cur + 1) % TIME_SCALES.len()
                        };
                        TIME_SCALE_IDX.store(next, Relaxed);
                        let (val, label) = TIME_SCALES[next];
                        g.status = format!("Setting Time Scale -> {label}...");
                        enqueue(Cheat::SetTimeScale(val));
                    }
                    ItemKind::TrafficDensity => {
                        let cur = DENSITY_IDX.load(Relaxed);
                        let next = if fire & LEFT != 0 {
                            (cur + DENSITY_LEVELS.len() - 1) % DENSITY_LEVELS.len()
                        } else {
                            (cur + 1) % DENSITY_LEVELS.len()
                        };
                        DENSITY_IDX.store(next, Relaxed);
                        sync_ticking();
                        let (pct, label) = DENSITY_LEVELS[next];
                        tracing::info!(idx = next, pct, level = label, "cheats: traffic density selected");
                        g.status = format!("Traffic Density set to {label}.");
                    }
                }
                dirty = true;
            }
        }
        1 if pressed & CONFIRM != 0 => {
            match g.cursor[1] {
                0 => {
                    g.veh_cat = (g.veh_cat + 1) % veh_cat_len;
                    g.top[1] = 0;
                }
                1 => {
                    let next = !WARP_IN_SPAWNED.load(Relaxed);
                    WARP_IN_SPAWNED.store(next, Relaxed);
                    g.status = if next {
                        "Will seat you inside spawned vehicles.".to_owned()
                    } else {
                        "Will spawn vehicles in front of you.".to_owned()
                    };
                }
                2 => {
                    g.status = "Refreshing vehicle catalog...".to_owned();
                    enqueue(Cheat::RefreshVehicles);
                }
                idx => {
                    let (_, list) = filtered_vehicles(g.veh_cat);
                    if let Some(veh) = list.get(idx - 3) {
                        let warp_in = WARP_IN_SPAWNED.load(Relaxed);
                        g.status = format!("Spawning {}...", veh.label);
                        enqueue(Cheat::SpawnVehicle { hash: veh.hash, warp_in });
                    }
                }
            }
            dirty = true;
        }
        2 if pressed & CONFIRM != 0 => {
            match g.cursor[2] {
                0 => {
                    g.weap_cat = (g.weap_cat + 1) % weap_cat_len;
                    g.top[2] = 0;
                }
                1 => {
                    let next = !EQUIP_GIVEN_WEAPON.load(Relaxed);
                    EQUIP_GIVEN_WEAPON.store(next, Relaxed);
                    g.status = if next {
                        "Will equip given weapons in hand.".to_owned()
                    } else {
                        "Will add given weapons to inventory.".to_owned()
                    };
                }
                2 => {
                    g.status = "Refreshing weapon catalog...".to_owned();
                    enqueue(Cheat::RefreshWeapons);
                }
                idx => {
                    let (_, list) = filtered_weapons(g.weap_cat);
                    if let Some(w) = list.get(idx - 3) {
                        let equip = EQUIP_GIVEN_WEAPON.load(Relaxed);
                        g.status = format!("Giving {}...", w.label);
                        enqueue(Cheat::GiveWeapon { hash: w.hash, equip });
                    }
                }
            }
            dirty = true;
        }
        3 if pressed & CONFIRM != 0 => {
            if let Some(&(label, cheat)) = TELEPORT_ITEMS.get(g.cursor[3]) {
                g.status = format!("Running {label}...");
                enqueue(cheat);
                dirty = true;
            }
        }
        4 if pressed & CONFIRM != 0 => {
            if g.cursor[4] == 0 {
                g.status = "Scanning ped models...".to_owned();
                enqueue(Cheat::RefreshPeds);
                dirty = true;
            } else {
                let entry = ped_list().lock().ok().and_then(|v| v.get(g.cursor[4] - 1).cloned());
                if let Some(ped_entry) = entry {
                    g.status = format!("Swapping to {}...", ped_entry.label);
                    enqueue(Cheat::SwapPed { hash: ped_entry.hash });
                    dirty = true;
                }
            }
        }
        _ => {}
    }

    if dirty {
        show(&g);
    }
    true
}

fn show(g: &MenuState) {
    let mut rows = Vec::new();
    let p = g.page;

    let tabs = [
        (0, 12, if p == 0 { "[1:Cheats]" } else { " 1:Cheats " }),
        (1, 23, if p == 1 { "[2:Veh]" } else { " 2:Veh " }),
        (2, 32, if p == 2 { "[3:Weap]" } else { " 3:Weap " }),
        (3, 42, if p == 3 { "[4:TP]" } else { " 4:TP " }),
        (4, 50, if p == 4 { "[5:Peds]" } else { " 5:Peds " }),
    ];

    let mut title_spans = vec![Span { column: 2, text: "MOD [F2]".to_owned(), tone: Tone::Heading }];
    for (idx, col, text) in tabs {
        title_spans.push(Span {
            column: col,
            text: text.to_owned(),
            tone: if p == idx { Tone::Now } else { Tone::Dim },
        });
    }
    rows.push(Row { band: Band::Title, spans: title_spans });
    rows.push(Row { band: Band::Rule, spans: Vec::new() });

    match p {
        0 => {
            let end = (g.top[0] + VISIBLE).min(ITEMS.len());
            for (idx, item) in ITEMS.iter().enumerate().take(end).skip(g.top[0]) {
                let selected = idx == g.cursor[0];
                let value = match item.kind {
                    ItemKind::Action(_) => "[RUN]".to_owned(),
                    ItemKind::Toggle(flag, _) => if flag.load(Relaxed) { "[ON]".to_owned() } else { "[OFF]".to_owned() },
                    ItemKind::TimeScale => TIME_SCALES[TIME_SCALE_IDX.load(Relaxed)].1.to_owned(),
                    ItemKind::TrafficDensity => DENSITY_LEVELS[DENSITY_IDX.load(Relaxed)].1.to_owned(),
                };
                let val_tone = match item.kind {
                    ItemKind::Toggle(flag, _) if flag.load(Relaxed) => Tone::Now,
                    ItemKind::TimeScale if TIME_SCALE_IDX.load(Relaxed) != 0 => Tone::Now,
                    ItemKind::TrafficDensity if DENSITY_IDX.load(Relaxed) != 0 => Tone::Now,
                    _ => if selected { Tone::Value } else { Tone::Dim },
                };
                rows.push(Row {
                    band: if selected { Band::Selected } else { Band::Plain },
                    spans: vec![
                        Span {
                            column: LABEL_AT,
                            text: format!("[{}] {}", item.group, item.label),
                            tone: if selected { Tone::Heading } else { Tone::Text },
                        },
                        Span { column: VALUE_AT, text: value, tone: val_tone },
                    ],
                });
            }
        }
        1 => {
            let (cat_name, list) = filtered_vehicles(g.veh_cat);
            let total = 3 + list.len();
            let end = (g.top[1] + VISIBLE).min(total);
            for idx in g.top[1]..end {
                let selected = idx == g.cursor[1];
                let (label, value, val_tone) = match idx {
                    0 => (
                        "Category (Left/Right to filter)".to_owned(),
                        format!("< {} ({}) >", cat_name, list.len()),
                        Tone::Now,
                    ),
                    1 => {
                        let on = WARP_IN_SPAWNED.load(Relaxed);
                        (
                            "Seat Inside Spawned Vehicle".to_owned(),
                            if on { "[ON]".to_owned() } else { "[OFF]".to_owned() },
                            if on { Tone::Now } else { Tone::Dim },
                        )
                    }
                    2 => (
                        "Refresh Vehicle List".to_owned(),
                        "[SCAN]".to_owned(),
                        if selected { Tone::Value } else { Tone::Dim },
                    ),
                    i => {
                        let veh = &list[i - 3];
                        let raw = if cat_name == "All" {
                            format!("[{}] {}", veh.category, veh.label)
                        } else {
                            veh.label.clone()
                        };
                        let name = if raw.len() > 38 { format!("{}...", &raw[..35]) } else { raw };
                        (
                            format!("{:03}. {name}", i - 2),
                            "[SPAWN]".to_owned(),
                            if selected { Tone::Now } else { Tone::Dim },
                        )
                    }
                };
                rows.push(Row {
                    band: if selected { Band::Selected } else { Band::Plain },
                    spans: vec![
                        Span { column: LABEL_AT, text: label, tone: if selected { Tone::Heading } else { Tone::Text } },
                        Span { column: VALUE_AT, text: value, tone: val_tone },
                    ],
                });
            }
        }
        2 => {
            let (cat_name, list) = filtered_weapons(g.weap_cat);
            let total = 3 + list.len();
            let end = (g.top[2] + VISIBLE).min(total);
            for idx in g.top[2]..end {
                let selected = idx == g.cursor[2];
                let (label, value, val_tone) = match idx {
                    0 => (
                        "Category (Left/Right to filter)".to_owned(),
                        format!("< {} ({}) >", cat_name, list.len()),
                        Tone::Now,
                    ),
                    1 => {
                        let on = EQUIP_GIVEN_WEAPON.load(Relaxed);
                        (
                            "Equip Weapon in Hand".to_owned(),
                            if on { "[ON]".to_owned() } else { "[OFF]".to_owned() },
                            if on { Tone::Now } else { Tone::Dim },
                        )
                    }
                    2 => (
                        "Refresh Weapon List".to_owned(),
                        "[SCAN]".to_owned(),
                        if selected { Tone::Value } else { Tone::Dim },
                    ),
                    i => {
                        let w = &list[i - 3];
                        let raw = if cat_name == "All" {
                            format!("[{}] {}", w.category, w.label)
                        } else {
                            w.label.clone()
                        };
                        let name = if raw.len() > 38 { format!("{}...", &raw[..35]) } else { raw };
                        (
                            format!("{:03}. {name}", i - 2),
                            "[GIVE]".to_owned(),
                            if selected { Tone::Now } else { Tone::Dim },
                        )
                    }
                };
                rows.push(Row {
                    band: if selected { Band::Selected } else { Band::Plain },
                    spans: vec![
                        Span { column: LABEL_AT, text: label, tone: if selected { Tone::Heading } else { Tone::Text } },
                        Span { column: VALUE_AT, text: value, tone: val_tone },
                    ],
                });
            }
        }
        3 => {
            let saved = saved_pos().lock().ok().and_then(|s| *s);
            for (idx, &(label, _)) in TELEPORT_ITEMS.iter().enumerate() {
                let selected = idx == g.cursor[3];
                let value = if idx == 2 {
                    match saved {
                        Some([x, y, _]) => format!("({x:.0}, {y:.0})"),
                        None => "[NONE]".to_owned(),
                    }
                } else {
                    "[GO]".to_owned()
                };
                rows.push(Row {
                    band: if selected { Band::Selected } else { Band::Plain },
                    spans: vec![
                        Span {
                            column: LABEL_AT,
                            text: label.to_owned(),
                            tone: if selected { Tone::Heading } else { Tone::Text },
                        },
                        Span {
                            column: VALUE_AT,
                            text: value,
                            tone: if selected { Tone::Now } else { Tone::Dim },
                        },
                    ],
                });
            }
        }
        _ => {
            let list = ped_list().lock().map(|v| v.clone()).unwrap_or_default();
            let total = 1 + list.len();
            let end = (g.top[4] + VISIBLE).min(total);
            for idx in g.top[4]..end {
                let selected = idx == g.cursor[4];
                let (label, value, val_tone) = if idx == 0 {
                    (
                        format!("Refresh Ped Models ({} loaded)", list.len()),
                        "[SCAN]".to_owned(),
                        if selected { Tone::Value } else { Tone::Dim },
                    )
                } else {
                    let ped_entry = &list[idx - 1];
                    let name = if ped_entry.label.len() > 38 {
                        format!("{}...", &ped_entry.label[..35])
                    } else {
                        ped_entry.label.clone()
                    };
                    (
                        format!("{:03}. {name}", idx),
                        "[SWAP]".to_owned(),
                        if selected { Tone::Now } else { Tone::Dim },
                    )
                };
                rows.push(Row {
                    band: if selected { Band::Selected } else { Band::Plain },
                    spans: vec![
                        Span { column: LABEL_AT, text: label, tone: if selected { Tone::Heading } else { Tone::Text } },
                        Span { column: VALUE_AT, text: value, tone: val_tone },
                    ],
                });
            }
        }
    }

    rows.push(Row { band: Band::Rule, spans: Vec::new() });
    rows.push(Row {
        band: Band::Plain,
        spans: vec![Span {
            column: 2,
            text: format!("Status: {}", g.status),
            tone: Tone::Now,
        }],
    });
    let hint = if p == 1 || p == 2 {
        "Up/Down: Move | Left/Right: Filter/+-10 | Enter/A: Apply | Tab/LB/RB: Tabs"
    } else {
        "Up/Down: Move | Enter/A: Apply | Tab/PgUp/PgDn/LB/RB: Tabs | F2/Esc: Close"
    };
    rows.push(Row {
        band: Band::Plain,
        spans: vec![Span { column: 2, text: hint.to_owned(), tone: Tone::Dim }],
    });

    overlay::show(Panel { columns: COLUMNS, rows });
}
