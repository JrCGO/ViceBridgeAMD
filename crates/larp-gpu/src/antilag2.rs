//! AMD Anti-Lag 2 (`LARP_V23_ANTILAG2=1`, off by default; moesuito-dev/porto#631).
//!
//! Latency reduction on AMD GPUs (counterpart to NVIDIA Reflex):
//! - `before_input()` (called from `reflex::tick_begin`): calls `Update(nullptr)`
//!   immediately before the title's game tick reads input, once per real frame.
//! - `end_of_frame()` (called from `reflex::present_begin`): sends `StateV2` with
//!   `END_OF_FRAME` (`MarkEndOfFrameRendering`) when the frame's rendering is
//!   submitted.
//!
//! **Critical safety rule (V28 restriction):** Never calls `SetFrameGenFrameType`
//! under manual frame generation (FSR FG manual or XeSS FG). Whenever
//! `dlssfg::generated_each() != 0 || xefg::presents()`, Anti-Lag 2 yields
//! (`MODE_OFF` once) and resumes (`MODE_ON`) when frame generation stops.
//!
//! Mutual exclusion: if upstream `LARP_ANTILAG2` / `crate::antilag::wanted()` is
//! active, V23 stays off so only one Anti-Lag 2 context exists per device.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

use windows::core::{GUID, HRESULT, Interface};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

/// The switch (`LARP_V23_ANTILAG2=1`, off by default).
pub const SWITCH: &str = "LARP_V23_ANTILAG2";
/// Upstream Anti-Lag 2 switch (`crate::antilag`).
pub const UPSTREAM_SWITCH: &str = "LARP_ANTILAG2";

/// `IAmdExtAntiLagApi`.
const ANTI_LAG: GUID = GUID::from_u128(0x44085fbe_e839_40c5_bf38_0ebc5ab4d0a6);

/// `APIData_v1` (32 bytes).
#[repr(C)]
struct StateV1 {
    size: u32,
    version: u32,
    /// 1: on, 2: off.
    mode: u32,
    control: *const u8,
    control_length: u32,
    max_fps: u32,
}
const _: () = assert!(size_of::<StateV1>() == 32);

/// `APIData_v2` (176 bytes).
#[repr(C)]
struct StateV2 {
    size: u32,
    version: u32,
    flags: u32,
    frame: u64,
    reserved: [u64; 19],
}
const _: () = assert!(size_of::<StateV2>() == 176);

/// `APIData_v2::Flags::signalEndOfFrameIdx` (`MarkEndOfFrameRendering`).
const END_OF_FRAME: u32 = 1 << 5;

const MODE_ON: u32 = 1;
const MODE_OFF: u32 = 2;

type Create = unsafe extern "C" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
type UpdateState = unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT;
type Release = unsafe extern "system" fn(*mut c_void) -> u32;

struct AntiLag {
    api: *mut c_void,
}

// SAFETY: invoked serially at `before_input()` / `end_of_frame()` per AMD Anti-Lag 2 SDK rules.
unsafe impl Send for AntiLag {}
// SAFETY: as for `Send`.
unsafe impl Sync for AntiLag {}

impl AntiLag {
    fn update(&self, state: *mut c_void) -> HRESULT {
        // SAFETY: entry 3 of `IAmdExtAntiLagApi` (`UpdateAntiLagState`).
        unsafe {
            let entry = *(*(self.api as *const *const *const c_void)).add(3);
            std::mem::transmute::<*const c_void, UpdateState>(entry)(self.api, state)
        }
    }
}

impl Drop for AntiLag {
    fn drop(&mut self) {
        // SAFETY: entry 2 of `IUnknown` (`Release`).
        unsafe {
            let entry = *(*(self.api as *const *const *const c_void)).add(2);
            std::mem::transmute::<*const c_void, Release>(entry)(self.api);
        }
    }
}

static DELAYS: AtomicU64 = AtomicU64::new(0);
static YIELDED: AtomicBool = AtomicBool::new(false);
static GIVEN_ON: AtomicBool = AtomicBool::new(true);

const TRIES: u32 = 600;
static TRIED: AtomicU32 = AtomicU32::new(0);

fn on(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim() == "1")
}

fn upstream_on(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        let v = v.trim();
        v == "1" || v.eq_ignore_ascii_case("on")
    })
}

fn runs(ours: bool, theirs: bool, theirs_live: bool) -> bool {
    ours && !theirs && !theirs_live
}

fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let ours = on(std::env::var(SWITCH).ok().as_deref());
        let theirs = upstream_on(std::env::var(UPSTREAM_SWITCH).ok().as_deref());
        if ours && theirs {
            tracing::warn!(
                "Anti-Lag 2 ({SWITCH}): off, because {UPSTREAM_SWITCH} is on too; one Anti-Lag 2 context per device"
            );
        }
        runs(ours, theirs, false)
    })
}

fn wanted() -> bool {
    if !asked() {
        return false;
    }
    let theirs = crate::antilag::wanted();
    if YIELDED.swap(theirs, Relaxed) != theirs {
        if theirs {
            GIVEN_ON.store(false, Relaxed);
            tracing::warn!(
                "Anti-Lag 2 ({SWITCH}): off, because upstream Anti-Lag 2 is on (settings.ini, {UPSTREAM_SWITCH} or F10); one Anti-Lag 2 context per device"
            );
        } else {
            tracing::info!(
                "Anti-Lag 2 ({SWITCH}): upstream Anti-Lag 2 is off; on again at the next tick"
            );
        }
    }
    runs(true, false, theirs)
}

fn fg_active() -> bool {
    crate::dlssfg::generated_each() != 0 || crate::xefg::presents()
}

fn tick(given_on: bool, fg: bool) -> (Option<u32>, bool) {
    match (given_on, fg) {
        (true, true) => (Some(MODE_OFF), false),
        (false, true) => (None, false),
        (false, false) => (Some(MODE_ON), true),
        (true, false) => (None, true),
    }
}

fn mode(anti_lag: &AntiLag, mode: u32) -> HRESULT {
    let mut state = StateV1 {
        size: 32,
        version: 1,
        mode,
        control: std::ptr::null(),
        control_length: 0,
        max_fps: 0,
    };
    anti_lag.update((&raw mut state).cast())
}

fn signal_end_of_frame(anti_lag: &AntiLag) -> HRESULT {
    let mut state = StateV2 {
        size: 176,
        version: 2,
        flags: END_OF_FRAME,
        frame: 0,
        reserved: [0; 19],
    };
    anti_lag.update((&raw mut state).cast())
}

fn make(device: *mut c_void) -> Option<AntiLag> {
    let name: Vec<u16> = "amdxc64.dll".encode_utf16().chain([0]).collect();
    // SAFETY: queries already-loaded AMD user-mode driver DLL.
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        return None;
    }
    // SAFETY: resolves documented AMD extension factory export.
    let create = unsafe { GetProcAddress(module, c"AmdExtD3DCreateInterface".as_ptr().cast()) }?;
    // SAFETY: matches AMD extension factory signature.
    let create: Create = unsafe { std::mem::transmute(create) };
    let mut api = std::ptr::null_mut();
    // SAFETY: host device + IID_ANTI_LAG + stack out pointer.
    let made = unsafe { create(device, &ANTI_LAG, &mut api) };
    if made.is_err() || api.is_null() {
        return None;
    }
    let anti_lag = AntiLag { api };
    for m in [MODE_OFF, MODE_ON] {
        if mode(&anti_lag, m).is_err() {
            return None;
        }
    }
    Some(anti_lag)
}

fn anti_lag() -> Option<&'static AntiLag> {
    if !wanted() {
        return None;
    }
    static MADE: OnceLock<Option<AntiLag>> = OnceLock::new();
    static MAKING: Mutex<()> = Mutex::new(());
    if let Some(made) = MADE.get() {
        return made.as_ref();
    }
    let host = crate::host::host()?;
    let _one = MAKING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(made) = MADE.get() {
        return made.as_ref();
    }
    if !host.is_amd() {
        tracing::warn!("Anti-Lag 2 ({SWITCH}): the host card is not AMD's; nothing is done");
        let _ = MADE.set(None);
        return None;
    }
    match make(host.device.as_raw()) {
        Some(anti_lag) => {
            tracing::info!("Anti-Lag 2 ({SWITCH}): on, through the AMD driver (V23)");
            let _ = MADE.set(Some(anti_lag));
            MADE.get()?.as_ref()
        }
        None => {
            if TRIED.fetch_add(1, Relaxed) + 1 >= TRIES {
                tracing::warn!(
                    "Anti-Lag 2 ({SWITCH}): the driver has no Anti-Lag 2 after {TRIES} tries; nothing is done"
                );
                let _ = MADE.set(None);
            }
            None
        }
    }
}

/// Called from `reflex::tick_begin()` immediately before the game tick reads input.
#[inline]
pub(crate) fn before_input() {
    let Some(anti_lag) = anti_lag() else { return };
    let (change, delay) = tick(GIVEN_ON.load(Relaxed), fg_active());
    if let Some(m) = change {
        let _ = mode(anti_lag, m);
        GIVEN_ON.store(m == MODE_ON, Relaxed);
        if m == MODE_OFF {
            tracing::info!("Anti-Lag 2 ({SWITCH}): off while frame generation runs");
        } else {
            tracing::info!("Anti-Lag 2 ({SWITCH}): on again, frame generation stopped");
        }
    }
    if delay {
        let _zone = larp_tracy::zone!("Anti-Lag 2: Update(nullptr)");
        if anti_lag.update(std::ptr::null_mut()).is_ok()
            && DELAYS.fetch_add(1, Relaxed) + 1 == 600
        {
            tracing::info!("Anti-Lag 2 ({SWITCH}): 600 Update(nullptr) delays asked of the driver");
        }
    }
}

/// Called from `reflex::present_begin()` when the frame's rendering is submitted.
#[inline]
pub(crate) fn end_of_frame() {
    let Some(anti_lag) = anti_lag() else { return };
    if GIVEN_ON.load(Relaxed) {
        let _ = signal_end_of_frame(anti_lag);
    }
}

#[cfg(test)]
mod tests {
    use super::{MODE_OFF, MODE_ON, runs, tick};

    #[test]
    fn v23_yields_to_upstream_and_frame_generation() {
        assert!(!runs(false, false, false));
        assert!(!runs(true, true, false));
        assert!(!runs(true, false, true));
        assert!(runs(true, false, false));

        assert_eq!(tick(true, false), (None, true));
        assert_eq!(tick(true, true), (Some(MODE_OFF), false));
        assert_eq!(tick(false, true), (None, false));
        assert_eq!(tick(false, false), (Some(MODE_ON), true));
    }
}
