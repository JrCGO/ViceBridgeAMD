//! T3.3 / V35 seam dispatcher hook installation in the title image.
//!
//! Opt-in only (`LARP_V35_DISPATCHER=1`, `LARP_T33_SEAM_REC=1`, or
//! `LARP_V35_PROBE=1`). When all switches are off, `install` returns at once
//! without reading or patching title memory.

use std::sync::atomic::{AtomicUsize, Ordering};

use larp_game::seam::{WrapperId, wrappers};
use larp_hle::seam::{
    self, OwnerToken, ProbeWrapper, all_wrappers_enabled, dispatcher_enabled,
    handle_gfx_dispatch, handle_gfx_dispatch_mesh, handle_gfx_execute_indirect,
    handle_gfx_execute_indirect_v3, handle_gfx_execute_indirect_v9,
    handle_gfx_execute_indirect_v10, probe_enabled, read_tsc, record_probe_passthrough,
};

static ORIG_PTRS: [AtomicUsize; WrapperId::COUNT] =
    [const { AtomicUsize::new(0) }; WrapperId::COUNT];

extern "system" fn hook_gfx_dispatch(ctx: u64, x: u64, y: u64, z: u64) -> u64 {
    // SAFETY: `ORIG_PTRS[0]` is written by `larp_loader::detour` before the patch lands.
    let orig: unsafe extern "system" fn(u64, u64, u64, u64) -> u64 = unsafe {
        std::mem::transmute(ORIG_PTRS[WrapperId::GfxDispatch.as_index()].load(Ordering::Acquire))
    };
    handle_gfx_dispatch(ctx, x, y, z, orig)
}

extern "system" fn hook_gfx_execute_indirect(ctx: u64, bufobj: u64, off: u64) -> u64 {
    let orig: unsafe extern "system" fn(u64, u64, u64) -> u64 = unsafe {
        std::mem::transmute(
            ORIG_PTRS[WrapperId::GfxExecuteIndirect.as_index()].load(Ordering::Acquire),
        )
    };
    handle_gfx_execute_indirect(ctx, bufobj, off, orig)
}

extern "system" fn hook_gfx_execute_indirect_v3(ctx: u64, gpu_ptr: u64, lo: u64) -> u64 {
    let orig: unsafe extern "system" fn(u64, u64, u64) -> u64 = unsafe {
        std::mem::transmute(
            ORIG_PTRS[WrapperId::GfxExecuteIndirectV3.as_index()].load(Ordering::Acquire),
        )
    };
    handle_gfx_execute_indirect_v3(ctx, gpu_ptr, lo, orig)
}

extern "system" fn hook_gfx_dispatch_mesh(ctx: u64, x: u64) -> u64 {
    let orig: unsafe extern "system" fn(u64, u64) -> u64 = unsafe {
        std::mem::transmute(ORIG_PTRS[WrapperId::GfxDispatchMesh.as_index()].load(Ordering::Acquire))
    };
    handle_gfx_dispatch_mesh(ctx, x, orig)
}

extern "system" fn hook_gfx_execute_indirect_v9(ctx: u64, bufobj: u64, off: u64) -> u64 {
    let orig: unsafe extern "system" fn(u64, u64, u64) -> u64 = unsafe {
        std::mem::transmute(
            ORIG_PTRS[WrapperId::GfxExecuteIndirectV9.as_index()].load(Ordering::Acquire),
        )
    };
    handle_gfx_execute_indirect_v9(ctx, bufobj, off, orig)
}

extern "system" fn hook_gfx_execute_indirect_v10(ctx: u64, gpu_ptr: u64) -> u64 {
    let orig: unsafe extern "system" fn(u64, u64) -> u64 = unsafe {
        std::mem::transmute(
            ORIG_PTRS[WrapperId::GfxExecuteIndirectV10.as_index()].load(Ordering::Acquire),
        )
    };
    handle_gfx_execute_indirect_v10(ctx, gpu_ptr, orig)
}

extern "system" fn hook_pass_2<const IDX: usize>(a: u64, b: u64) -> u64 {
    let orig: unsafe extern "system" fn(u64, u64) -> u64 =
        unsafe { std::mem::transmute(ORIG_PTRS[IDX].load(Ordering::Acquire)) };
    let probe = probe_enabled();
    let t0 = if probe { read_tsc() } else { 0 };
    let token = OwnerToken::try_enter();
    // SAFETY: 2-argument ABI verified in Ghidra for `v4`/`v6`/`v8`/`gfx_dispatch_mesh`/`v10`.
    let r = unsafe { orig(a, b) };
    if probe {
        record_probe_passthrough(
            ProbeWrapper::from_index(IDX),
            read_tsc().wrapping_sub(t0),
            !token.is_owner(),
        );
    }
    r
}

extern "system" fn hook_pass_3<const IDX: usize>(a: u64, b: u64, c: u64) -> u64 {
    let orig: unsafe extern "system" fn(u64, u64, u64) -> u64 =
        unsafe { std::mem::transmute(ORIG_PTRS[IDX].load(Ordering::Acquire)) };
    let probe = probe_enabled();
    let t0 = if probe { read_tsc() } else { 0 };
    let token = OwnerToken::try_enter();
    // SAFETY: 3-argument ABI verified in Ghidra for `v2`/`v5`/`v7`/`v9`.
    let r = unsafe { orig(a, b, c) };
    if probe {
        record_probe_passthrough(
            ProbeWrapper::from_index(IDX),
            read_tsc().wrapping_sub(t0),
            !token.is_owner(),
        );
    }
    r
}

extern "system" fn hook_pass_4<const IDX: usize>(a: u64, b: u64, c: u64, d: u64) -> u64 {
    let orig: unsafe extern "system" fn(u64, u64, u64, u64) -> u64 =
        unsafe { std::mem::transmute(ORIG_PTRS[IDX].load(Ordering::Acquire)) };
    let probe = probe_enabled();
    let t0 = if probe { read_tsc() } else { 0 };
    let token = OwnerToken::try_enter();
    // SAFETY: 4-argument ABI verified in Ghidra for `gfx_draw`/`gfx_compute_dispatch`/`gfx_draw_indexed_alt`.
    let r = unsafe { orig(a, b, c, d) };
    if probe {
        record_probe_passthrough(
            ProbeWrapper::from_index(IDX),
            read_tsc().wrapping_sub(t0),
            !token.is_owner(),
        );
    }
    r
}

extern "system" fn hook_gfx_draw_indexed(
    ctx: u64,
    idx_count: u64,
    inst_count: u64,
    start_idx: u64,
    base_vtx: u64,
) -> u64 {
    let orig: unsafe extern "system" fn(u64, u64, u64, u64, u64) -> u64 = unsafe {
        std::mem::transmute(ORIG_PTRS[WrapperId::GfxDrawIndexed.as_index()].load(Ordering::Acquire))
    };
    let probe = probe_enabled();
    let t0 = if probe { read_tsc() } else { 0 };
    let token = OwnerToken::try_enter();
    // SAFETY: 5-argument ABI verified in `ALVOS_1_A_6.md` & Ghidra (`0x14248ce00`).
    let r = unsafe { orig(ctx, idx_count, inst_count, start_idx, base_vtx) };
    if probe {
        record_probe_passthrough(
            ProbeWrapper::GfxDrawIndexed,
            read_tsc().wrapping_sub(t0),
            !token.is_owner(),
        );
    }
    r
}

fn hook_address_for(id: WrapperId) -> usize {
    match id {
        WrapperId::GfxDispatch => hook_gfx_dispatch as *const () as usize,
        WrapperId::GfxExecuteIndirect => hook_gfx_execute_indirect as *const () as usize,
        WrapperId::GfxExecuteIndirectV3 => hook_gfx_execute_indirect_v3 as *const () as usize,
        WrapperId::GfxDrawIndexed => hook_gfx_draw_indexed as *const () as usize,
        WrapperId::GfxDraw => hook_pass_4::<{ WrapperId::GfxDraw.as_index() }> as *const () as usize,
        WrapperId::GfxComputeDispatch => {
            hook_pass_4::<{ WrapperId::GfxComputeDispatch.as_index() }> as *const () as usize
        }
        WrapperId::GfxDrawIndexedAlt => {
            hook_pass_4::<{ WrapperId::GfxDrawIndexedAlt.as_index() }> as *const () as usize
        }
        WrapperId::GfxExecuteIndirectV2 => {
            hook_pass_3::<{ WrapperId::GfxExecuteIndirectV2.as_index() }> as *const () as usize
        }
        WrapperId::GfxExecuteIndirectV5 => {
            hook_pass_3::<{ WrapperId::GfxExecuteIndirectV5.as_index() }> as *const () as usize
        }
        WrapperId::GfxExecuteIndirectV7 => {
            hook_pass_3::<{ WrapperId::GfxExecuteIndirectV7.as_index() }> as *const () as usize
        }
        WrapperId::GfxExecuteIndirectV9 => hook_gfx_execute_indirect_v9 as *const () as usize,
        WrapperId::GfxExecuteIndirectV4 => {
            hook_pass_2::<{ WrapperId::GfxExecuteIndirectV4.as_index() }> as *const () as usize
        }
        WrapperId::GfxExecuteIndirectV6 => {
            hook_pass_2::<{ WrapperId::GfxExecuteIndirectV6.as_index() }> as *const () as usize
        }
        WrapperId::GfxExecuteIndirectV8 => {
            hook_pass_2::<{ WrapperId::GfxExecuteIndirectV8.as_index() }> as *const () as usize
        }
        WrapperId::GfxDispatchMesh => hook_gfx_dispatch_mesh as *const () as usize,
        WrapperId::GfxExecuteIndirectV10 => hook_gfx_execute_indirect_v10 as *const () as usize,
    }
}

/// Installs the opt-in T3.3 / V35 seam detours when enabled.
pub fn install(blake3_hex: &str, base: usize, image_len: usize) {
    if !dispatcher_enabled() {
        return;
    }
    let Some(specs) = wrappers(blake3_hex) else {
        tracing::warn!(blake3 = blake3_hex, "seam V35: unsupported build; skipped");
        return;
    };

    // SAFETY: `base..base + image_len` is the mapped title image before execution begins.
    unsafe { seam::arm(base, image_len) };

    let all = all_wrappers_enabled();
    let mut installed = 0usize;
    for w in specs.iter() {
        let install_fast_path = matches!(
            w.id,
            WrapperId::GfxDispatch
                | WrapperId::GfxExecuteIndirect
                | WrapperId::GfxExecuteIndirectV3
                | WrapperId::GfxDispatchMesh
                | WrapperId::GfxExecuteIndirectV9
                | WrapperId::GfxExecuteIndirectV10
        );
        if !all && !install_fast_path {
            continue;
        }
        let f = &w.func;
        let hook_addr = hook_address_for(w.id);
        let orig_slot = &ORIG_PTRS[w.id.as_index()];
        // SAFETY: title image mapped at `base`, prologue verified clean (9-11 B, 0 RIP-rel).
        match unsafe { larp_loader::detour(base + f.rva, f.entry, f.rip_relative, hook_addr, orig_slot) } {
            Ok(()) => installed += 1,
            Err(e) => tracing::warn!(
                wrapper = w.name,
                rva = format_args!("{:#x}", f.rva),
                error = %e,
                "seam V35: detour failed"
            ),
        }
    }
    tracing::info!(
        installed,
        all_wrappers = all,
        direct = seam::recording_active(),
        plain_read = seam::plain_read_enabled(),
        probe = seam::probe_enabled(),
        "seam V35: dispatcher hooks installed"
    );
}
