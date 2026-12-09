//! T3.3 / V35 Seam Dispatcher + Telemetry + Opt-In Controls.
//!
//! Coordinates the native `list-wrapper` seam across all 16 engine wrappers
//! (`ADR 0056`, `docs/specs/draw-command-seam.md`, `V35`–`V40`).
//!
//! All controls are **opt-in (OFF by default)** so normal builds and `series-x.cmd`
//! incur zero overhead:
//! - `LARP_V35_DISPATCHER=1`: install the seam dispatcher on verified wrappers.
//!   `LARP_T33_SEAM_REC=1`: enable direct Compute + Graphics/Mesh fast-path recording (`V37`–`V40`)
//!   inside `gfx_dispatch`, `gfx_execute_indirect`, `gfx_execute_indirect_v3`,
//!   `gfx_dispatch_mesh`, `gfx_execute_indirect_v9`, and `gfx_execute_indirect_v10`
//!   (implies `V35` dispatcher and `V36` plain reader unless explicitly disabled with `=0`).
//! - `LARP_V36_PLAIN_READ=1|0`: use checked in-process `read_unaligned` loads (`1`)
//!   or `ReadProcessMemory` (`0`) inside `seam_read`.
//! - `LARP_V35_PROBE=1`: collect per-wrapper `rdtsc` cycle & fast/fallback telemetry.
//! - `LARP_V35_ALL_WRAPPERS=1`: attach thin owner-guarded dispatchers to all 6
//!   decompiled wrappers in addition to `gfx_dispatch`.

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use crate::seam_direct;
use crate::seam_read::{self, BarrierFlush, Direct, Refusal};

pub const SWITCH_DISPATCHER: &str = "LARP_V35_DISPATCHER";
pub const SWITCH_DIRECT_REC: &str = "LARP_T33_SEAM_REC";
pub const SWITCH_PLAIN_READ: &str = "LARP_V36_PLAIN_READ";
pub const SWITCH_PROBE: &str = "LARP_V35_PROBE";
pub const SWITCH_ALL_WRAPPERS: &str = "LARP_V35_ALL_WRAPPERS";

#[inline]
fn env_on(var: &str) -> bool {
    std::env::var_os(var).is_some_and(|v| {
        let s = v.to_string_lossy();
        let t = s.trim();
        !t.is_empty() && t != "0" && !t.eq_ignore_ascii_case("off") && !t.eq_ignore_ascii_case("false")
    })
}

#[inline]
fn env_explicit_off(var: &str) -> bool {
    std::env::var_os(var).is_some_and(|v| {
        let s = v.to_string_lossy();
        let t = s.trim();
        t == "0" || t.eq_ignore_ascii_case("off") || t.eq_ignore_ascii_case("false")
    })
}

/// Whether the direct fast-path seam recorder (`LARP_T33_SEAM_REC=1`) is requested.
pub fn direct_recording_requested() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| env_on(SWITCH_DIRECT_REC))
}

/// Whether any `V35` seam hook should be installed at startup.
pub fn dispatcher_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        !env_explicit_off(SWITCH_DISPATCHER)
            && (env_on(SWITCH_DISPATCHER)
                || direct_recording_requested()
                || env_on(SWITCH_PROBE))
    })
}

/// Whether all 6 decompiled wrappers should be hooked instead of `gfx_dispatch` alone.
pub fn all_wrappers_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        dispatcher_enabled() && (env_on(SWITCH_ALL_WRAPPERS) || env_on(SWITCH_PROBE))
    })
}

/// Whether `V36` plain checked in-process context reads are enabled (zero syscalls).
pub fn plain_read_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        if env_explicit_off(SWITCH_PLAIN_READ) {
            false
        } else {
            env_on(SWITCH_PLAIN_READ) || direct_recording_requested()
        }
    })
}

/// Whether per-wrapper `rdtsc` probe counters are enabled.
pub fn probe_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| env_on(SWITCH_PROBE))
}

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static BARRIER_FLUSH: AtomicUsize = AtomicUsize::new(0);
static DIRECT_ARMED: AtomicBool = AtomicBool::new(false);

/// Configures the mapped title image base & verified barrier flush routine.
///
/// # Safety
/// `image_base` must point to the mapped title image (`>= image_len` bytes).
pub unsafe fn arm(image_base: usize, image_len: usize) {
    IMAGE_BASE.store(image_base, Ordering::Release);
    if !direct_recording_requested() {
        return;
    }
    // SAFETY: caller guarantees `image_base..image_base + image_len` is mapped.
    match unsafe { BarrierFlush::find(image_base, image_len) } {
        Some(bf) => {
            BARRIER_FLUSH.store(bf.as_raw(), Ordering::Release);
            DIRECT_ARMED.store(true, Ordering::Release);
    tracing::info!(
        plain_read = plain_read_enabled(),
        "seam V35/T3.3: armed direct compute + mesh fast path (gfx_dispatch/ei/v3 + gfx_dispatch_mesh/v9/v10)"
    );
        }
        None => {
            DIRECT_ARMED.store(false, Ordering::Release);
            tracing::warn!(
                "seam V35/T3.3: barrier flush fingerprint mismatch; running passthrough only"
            );
        }
    }
}

/// Returns `true` when `T3.3` direct recording is requested AND verified armed.
#[inline]
pub fn recording_active() -> bool {
    DIRECT_ARMED.load(Ordering::Relaxed)
}

thread_local! {
    /// Single-owner re-entrancy token per thread (`ADR 0056`).
    static OWNER_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// RAII token claiming single seam ownership on the active recording thread.
pub struct OwnerToken {
    acquired: bool,
}

impl OwnerToken {
    #[inline(always)]
    pub fn try_enter() -> Self {
        let acquired = OWNER_ACTIVE.with(|flag| {
            if flag.get() {
                false
            } else {
                flag.set(true);
                true
            }
        });
        Self { acquired }
    }

    #[inline(always)]
    pub fn is_owner(&self) -> bool {
        self.acquired
    }
}

impl Drop for OwnerToken {
    #[inline(always)]
    fn drop(&mut self) {
        if self.acquired {
            OWNER_ACTIVE.with(|flag| flag.set(false));
        }
    }
}

/// All 16 wrapper slots tracked by [`Probe`] (order matches `larp_game::seam::WrapperId`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum ProbeWrapper {
    GfxDispatch = 0,
    GfxExecuteIndirectV2 = 1,
    GfxDraw = 2,
    GfxComputeDispatch = 3,
    GfxDrawIndexedAlt = 4,
    GfxExecuteIndirect = 5,
    GfxExecuteIndirectV3 = 6,
    GfxExecuteIndirectV4 = 7,
    GfxDrawIndexed = 8,
    GfxExecuteIndirectV5 = 9,
    GfxExecuteIndirectV6 = 10,
    GfxExecuteIndirectV7 = 11,
    GfxExecuteIndirectV8 = 12,
    GfxExecuteIndirectV9 = 13,
    GfxDispatchMesh = 14,
    GfxExecuteIndirectV10 = 15,
}

impl ProbeWrapper {
    pub const COUNT: usize = 16;

    pub const fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::GfxDispatch,
            1 => Self::GfxExecuteIndirectV2,
            2 => Self::GfxDraw,
            3 => Self::GfxComputeDispatch,
            4 => Self::GfxDrawIndexedAlt,
            5 => Self::GfxExecuteIndirect,
            6 => Self::GfxExecuteIndirectV3,
            7 => Self::GfxExecuteIndirectV4,
            8 => Self::GfxDrawIndexed,
            9 => Self::GfxExecuteIndirectV5,
            10 => Self::GfxExecuteIndirectV6,
            11 => Self::GfxExecuteIndirectV7,
            12 => Self::GfxExecuteIndirectV8,
            13 => Self::GfxExecuteIndirectV9,
            14 => Self::GfxDispatchMesh,
            _ => Self::GfxExecuteIndirectV10,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::GfxDispatch => "gfx_dispatch",
            Self::GfxExecuteIndirectV2 => "gfx_execute_indirect_v2",
            Self::GfxDraw => "gfx_draw",
            Self::GfxComputeDispatch => "gfx_compute_dispatch",
            Self::GfxDrawIndexedAlt => "gfx_draw_indexed_alt",
            Self::GfxExecuteIndirect => "gfx_execute_indirect",
            Self::GfxExecuteIndirectV3 => "gfx_execute_indirect_v3",
            Self::GfxExecuteIndirectV4 => "gfx_execute_indirect_v4",
            Self::GfxDrawIndexed => "gfx_draw_indexed",
            Self::GfxExecuteIndirectV5 => "gfx_execute_indirect_v5",
            Self::GfxExecuteIndirectV6 => "gfx_execute_indirect_v6",
            Self::GfxExecuteIndirectV7 => "gfx_execute_indirect_v7",
            Self::GfxExecuteIndirectV8 => "gfx_execute_indirect_v8",
            Self::GfxExecuteIndirectV9 => "gfx_execute_indirect_v9",
            Self::GfxDispatchMesh => "gfx_dispatch_mesh",
            Self::GfxExecuteIndirectV10 => "gfx_execute_indirect_v10",
        }
    }
}

struct WrapperStats {
    calls: AtomicU64,
    direct_hits: AtomicU64,
    fallbacks: AtomicU64,
    nested_skips: AtomicU64,
    cycles_direct: AtomicU64,
    cycles_fallback: AtomicU64,
}

impl WrapperStats {
    const fn new() -> Self {
        Self {
            calls: AtomicU64::new(0),
            direct_hits: AtomicU64::new(0),
            fallbacks: AtomicU64::new(0),
            nested_skips: AtomicU64::new(0),
            cycles_direct: AtomicU64::new(0),
            cycles_fallback: AtomicU64::new(0),
        }
    }
}

static PROBE_STATS: [WrapperStats; ProbeWrapper::COUNT] =
    [const { WrapperStats::new() }; ProbeWrapper::COUNT];
static PROBE_EMITTED_CALLS: AtomicU64 = AtomicU64::new(0);
const REFUSAL_BUCKETS: usize = 19;
static PROBE_REFUSALS: [AtomicU64; REFUSAL_BUCKETS] = [const { AtomicU64::new(0) }; REFUSAL_BUCKETS];
const REFUSAL_LABELS: [&str; REFUSAL_BUCKETS] = [
    "DirtyClean",
    "Callback",
    "ProgramKind",
    "ShapeSrv",
    "ShapeUav",
    "ShapeOverride",
    "ShapeNoTables",
    "ShapeConstOverflow",
    "NullView",
    "InlineData",
    "TooManyViews",
    "PipelineMaking",
    "PipelineOdd",
    "ListClosed",
    "IndirectArgs",
    "IndirectSplit",
    "GfxStateDirty",
    "PipelineMismatch",
    "Other",
];

#[inline]
fn record_refusal_bucket(r: Refusal) {
    let idx = match r {
        Refusal::DirtyClean => 0,
        Refusal::Callback => 1,
        Refusal::ProgramKind => 2,
        Refusal::ShapeSrv => 3,
        Refusal::ShapeUav => 4,
        Refusal::ShapeOverride => 5,
        Refusal::ShapeNoTables => 6,
        Refusal::ShapeConstOverflow => 7,
        Refusal::NullView => 8,
        Refusal::InlineData => 9,
        Refusal::TooManyViews => 10,
        Refusal::PipelineMaking => 11,
        Refusal::PipelineOdd(why) => {
            static SEEN_ODD: std::sync::Mutex<Option<Vec<&'static str>>> =
                std::sync::Mutex::new(None);
            if let Ok(mut g) = SEEN_ODD.try_lock() {
                let list = g.get_or_insert_with(Vec::new);
                if list.len() < 16 && !list.contains(&why) {
                    list.push(why);
                    tracing::info!(reason = why, "seam V35 probe PipelineOdd reason seen");
                }
            }
            12
        }
        Refusal::ListClosed => 13,
        Refusal::IndirectArgs => 14,
        Refusal::IndirectSplit => 15,
        Refusal::GfxStateDirty => 16,
        Refusal::PipelineMismatch => 17,
        _ => {
            let _ = r.name();
            18
        }
    };
    PROBE_REFUSALS[idx].fetch_add(1, Ordering::Relaxed);
}

#[inline(always)]
pub fn read_tsc() -> u64 {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: `rdtsc` is unprivileged and supported on all x86-64 CPUs.
    unsafe {
        std::arch::x86_64::_rdtsc()
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        0
    }
}

#[inline]
pub fn record_probe_passthrough(wrapper: ProbeWrapper, cycles: u64, nested: bool) {
    let s = &PROBE_STATS[wrapper as usize];
    s.calls.fetch_add(1, Ordering::Relaxed);
    if nested {
        s.nested_skips.fetch_add(1, Ordering::Relaxed);
    } else {
        s.fallbacks.fetch_add(1, Ordering::Relaxed);
    }
    s.cycles_fallback.fetch_add(cycles, Ordering::Relaxed);
    maybe_log_probe();
}

#[inline]
fn record_probe_compute(wrapper: ProbeWrapper, hit: bool, cycles: u64, nested: bool) {
    let s = &PROBE_STATS[wrapper as usize];
    s.calls.fetch_add(1, Ordering::Relaxed);
    if nested {
        s.nested_skips.fetch_add(1, Ordering::Relaxed);
        s.cycles_fallback.fetch_add(cycles, Ordering::Relaxed);
    } else if hit {
        s.direct_hits.fetch_add(1, Ordering::Relaxed);
        s.cycles_direct.fetch_add(cycles, Ordering::Relaxed);
    } else {
        s.fallbacks.fetch_add(1, Ordering::Relaxed);
        s.cycles_fallback.fetch_add(cycles, Ordering::Relaxed);
    }
    maybe_log_probe();
}

fn maybe_log_probe() {
    let n = PROBE_EMITTED_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    if !n.is_multiple_of(50_000) {
        return;
    }
    for (idx, stats) in PROBE_STATS.iter().enumerate() {
        let calls = stats.calls.swap(0, Ordering::Relaxed);
        if calls == 0 {
            continue;
        }
        let hits = stats.direct_hits.swap(0, Ordering::Relaxed);
        let falls = stats.fallbacks.swap(0, Ordering::Relaxed);
        let nested = stats.nested_skips.swap(0, Ordering::Relaxed);
        let cyc_d = stats.cycles_direct.swap(0, Ordering::Relaxed);
        let cyc_f = stats.cycles_fallback.swap(0, Ordering::Relaxed);
        let avg_d = if hits > 0 { cyc_d / hits } else { 0 };
        let avg_f = if falls > 0 { cyc_f / falls } else { 0 };
        let name = ProbeWrapper::from_index(idx).label();
        tracing::info!(
            wrapper = name,
            calls,
            direct_hits = hits,
            fallbacks = falls,
            nested,
            avg_cyc_direct = avg_d,
            avg_cyc_fallback = avg_f,
            "seam V35 probe window"
        );
    }
    let mut reasons = String::new();
    for (idx, bucket) in PROBE_REFUSALS.iter().enumerate() {
        let count = bucket.swap(0, Ordering::Relaxed);
        if count > 0 {
            if !reasons.is_empty() {
                reasons.push_str(", ");
            }
            use std::fmt::Write;
            let _ = write!(&mut reasons, "{}={count}", REFUSAL_LABELS[idx]);
        }
    }
    if !reasons.is_empty() {
        tracing::info!(refusals = %reasons, "seam V35 probe refusal breakdown");
    }
}

fn resolve_checked_indirect_cpu_addr(res_ptr: u64, byte_off: u64) -> Result<u64, Refusal> {
    let (cpu_base, width) = crate::resource::checked_buffer_bytes(res_ptr)
        .ok_or(Refusal::IndirectArgs)?;
    if byte_off.checked_add(12).is_none_or(|end| end > width) {
        return Err(Refusal::IndirectArgs);
    }
    cpu_base.checked_add(byte_off).ok_or(Refusal::IndirectArgs)
}

fn flush_queued_barriers(ctx: u64, plain: bool) -> Result<(), Refusal> {
    let barriers = seam_read::queued_barriers(ctx, plain).ok_or(Refusal::BarrierCountRead)?;
    if barriers != 0 {
        let flush_addr = BARRIER_FLUSH.load(Ordering::Acquire);
        if flush_addr == 0 {
            return Err(Refusal::NoBarrierFlush);
        }
        // SAFETY: `flush_addr` was validated by `BarrierFlush::find` and `ctx` belongs
        // to the calling recording thread.
        unsafe { BarrierFlush::from_raw(flush_addr).flush(ctx) };
    }
    Ok(())
}

fn try_direct_seam_cmd(
    ctx: u64,
    groups: [u32; 3],
    indirect_arg_addr: Option<u64>,
    compute: bool,
    plain: bool,
) -> Result<(), Refusal> {
    let base = IMAGE_BASE.load(Ordering::Acquire);
    let direct: Direct = if compute {
        seam_read::read_direct(ctx, base, groups, plain)?
    } else {
        seam_read::read_direct_gfx(ctx, base, groups, plain)?
    };
    flush_queued_barriers(ctx, plain)?;
    let res = match (compute, indirect_arg_addr) {
        (true, Some(addr)) => seam_direct::execute_indirect_compute(&direct, addr),
        (true, None) => seam_direct::dispatch(&direct),
        (false, Some(addr)) => seam_direct::execute_indirect_mesh(&direct, addr),
        (false, None) => seam_direct::dispatch_mesh(&direct),
    };
    seam_direct::checked(res)?;
    // SAFETY: `ctx` is owned by the calling thread and `direct` succeeded onto HostList.
    unsafe {
        if compute {
            seam_read::sync_context_after_direct(ctx, &direct);
        } else {
            seam_read::sync_context_after_gfx_direct(ctx, &direct);
        }
    }
    Ok(())
}

#[inline]
fn run_seam_wrapper(
    wrapper: ProbeWrapper,
    try_fast: impl FnOnce(bool) -> Result<(), Refusal>,
    fallback: impl FnOnce() -> u64,
) -> u64 {
    let probe = probe_enabled();
    let t0 = if probe { read_tsc() } else { 0 };

    let token = OwnerToken::try_enter();
    if !token.is_owner() {
        let r = fallback();
        if probe {
            record_probe_compute(wrapper, false, read_tsc().wrapping_sub(t0), true);
        }
        return r;
    }

    if recording_active() {
        let plain = plain_read_enabled();
        let res = catch_unwind(AssertUnwindSafe(|| try_fast(plain)))
            .unwrap_or(Err(Refusal::RecordFailed("panicked")));
        match res {
            Ok(()) => {
                if probe {
                    record_probe_compute(wrapper, true, read_tsc().wrapping_sub(t0), false);
                }
                return 0;
            }
            Err(why) => {
                if probe {
                    record_refusal_bucket(why);
                }
            }
        }
    }

    let r = fallback();
    if probe {
        record_probe_compute(wrapper, false, read_tsc().wrapping_sub(t0), false);
    }
    r
}

/// Core dispatcher invoked by the `gfx_dispatch(ctx, x, y, z)` trampoline detour.
#[inline]
pub fn handle_gfx_dispatch(
    ctx: u64,
    x: u64,
    y: u64,
    z: u64,
    original: unsafe extern "system" fn(u64, u64, u64, u64) -> u64,
) -> u64 {
    run_seam_wrapper(
        ProbeWrapper::GfxDispatch,
        |plain| {
            try_direct_seam_cmd(ctx, [x as u32, y as u32, z as u32], None, true, plain)
        },
        // SAFETY: original ABI & ownership preserved by caller.
        || unsafe { original(ctx, x, y, z) },
    )
}

/// Dispatcher invoked by the `gfx_execute_indirect(ctx, bufobj, offset)` trampoline detour.
#[inline]
pub fn handle_gfx_execute_indirect(
    ctx: u64,
    bufobj: u64,
    offset: u64,
    original: unsafe extern "system" fn(u64, u64, u64) -> u64,
) -> u64 {
    run_seam_wrapper(
        ProbeWrapper::GfxExecuteIndirect,
        |plain| {
            let (res_ptr, byte_off) = seam_read::read_indirect_bufobj(bufobj, offset as u32, plain)?;
            let arg_addr = resolve_checked_indirect_cpu_addr(res_ptr, byte_off)?;
            try_direct_seam_cmd(ctx, [1, 1, 1], Some(arg_addr), true, plain)
        },
        // SAFETY: original ABI & ownership preserved by caller.
        || unsafe { original(ctx, bufobj, offset) },
    )
}

/// Dispatcher invoked by `gfx_execute_indirect_v3(ctx, gpu_ptr, lo)`.
#[inline]
pub fn handle_gfx_execute_indirect_v3(
    ctx: u64,
    gpu_ptr: u64,
    lo: u64,
    original: unsafe extern "system" fn(u64, u64, u64) -> u64,
) -> u64 {
    let base = IMAGE_BASE.load(Ordering::Acquire);
    run_seam_wrapper(
        ProbeWrapper::GfxExecuteIndirectV3,
        |plain| {
            let (res_ptr, byte_off) = seam_read::read_indirect_ring(base, gpu_ptr, lo as u32, plain)?;
            let arg_addr = resolve_checked_indirect_cpu_addr(res_ptr, byte_off)?;
            try_direct_seam_cmd(ctx, [1, 1, 1], Some(arg_addr), true, plain)
        },
        // SAFETY: original ABI & ownership preserved by caller.
        || unsafe { original(ctx, gpu_ptr, lo) },
    )
}

/// Dispatcher invoked by `gfx_dispatch_mesh(ctx, x)`.
#[inline]
pub fn handle_gfx_dispatch_mesh(
    ctx: u64,
    x: u64,
    original: unsafe extern "system" fn(u64, u64) -> u64,
) -> u64 {
    run_seam_wrapper(
        ProbeWrapper::GfxDispatchMesh,
        |plain| try_direct_seam_cmd(ctx, [x as u32, 1, 1], None, false, plain),
        // SAFETY: original ABI & ownership preserved by caller.
        || unsafe { original(ctx, x) },
    )
}

/// Dispatcher invoked by `gfx_execute_indirect_v9(ctx, bufobj, offset)` (`DISPATCH_MESH`).
#[inline]
pub fn handle_gfx_execute_indirect_v9(
    ctx: u64,
    bufobj: u64,
    offset: u64,
    original: unsafe extern "system" fn(u64, u64, u64) -> u64,
) -> u64 {
    run_seam_wrapper(
        ProbeWrapper::GfxExecuteIndirectV9,
        |plain| {
            let (res_ptr, byte_off) = seam_read::read_indirect_bufobj(bufobj, offset as u32, plain)?;
            let arg_addr = resolve_checked_indirect_cpu_addr(res_ptr, byte_off)?;
            try_direct_seam_cmd(ctx, [1, 1, 1], Some(arg_addr), false, plain)
        },
        // SAFETY: original ABI & ownership preserved by caller.
        || unsafe { original(ctx, bufobj, offset) },
    )
}

/// Dispatcher invoked by `gfx_execute_indirect_v10(ctx, gpu_ptr)` (`DISPATCH_MESH`).
#[inline]
pub fn handle_gfx_execute_indirect_v10(
    ctx: u64,
    gpu_ptr: u64,
    original: unsafe extern "system" fn(u64, u64) -> u64,
) -> u64 {
    let base = IMAGE_BASE.load(Ordering::Acquire);
    run_seam_wrapper(
        ProbeWrapper::GfxExecuteIndirectV10,
        |plain| {
            let (res_ptr, byte_off) = seam_read::read_indirect_ring(base, gpu_ptr, 0, plain)?;
            let arg_addr = resolve_checked_indirect_cpu_addr(res_ptr, byte_off)?;
            try_direct_seam_cmd(ctx, [1, 1, 1], Some(arg_addr), false, plain)
        },
        // SAFETY: original ABI & ownership preserved by caller.
        || unsafe { original(ctx, gpu_ptr) },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_token_prevents_reentrant_ownership() {
        let first = OwnerToken::try_enter();
        assert!(first.is_owner());
        {
            let nested = OwnerToken::try_enter();
            assert!(!nested.is_owner());
        }
        // Still held by `first`.
        let still_nested = OwnerToken::try_enter();
        assert!(!still_nested.is_owner());
        drop(first);
        // Released cleanly on Drop.
        let second = OwnerToken::try_enter();
        assert!(second.is_owner());
    }

    #[test]
    fn default_switches_are_opt_in_off() {
        assert!(!dispatcher_enabled());
        assert!(!direct_recording_requested());
        assert!(!recording_active());
    }
}
