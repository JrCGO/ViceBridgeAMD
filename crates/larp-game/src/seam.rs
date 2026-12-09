//! Native draw/dispatch `list-wrapper` metadata for the T3.3 / V35 seam
//! dispatcher (`build 1.0.2.1`).
//!
//! All 16 wrappers have verified 9–11 byte callee-saved prologues with zero
//! RIP-relative instructions (`docs/REVERSE_ENGINEERING/ALVOS_1_A_6.md`), safe
//! for 5-byte `E9 rel32` trampoline detours via `larp_loader::detour`.

use crate::hooks::Function;

/// Build hash verified for the 16 `list-wrapper` entries below.
pub const BUILD_1_0_2_1_BLAKE3: &str =
    "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// `gfx_flush_pending_barriers(holder)` in build `1.0.2.1`.
pub const BARRIER_FLUSH_RVA: usize = 0x4e3_4010;
pub const BARRIER_FLUSH_WINDOW: usize = 32;
pub const BARRIER_FLUSH_BLAKE3: &str =
    "8b4d1bd8c684e29f82bbf103cc8b7accc1c0fcd08bc4639b2aed25bd398d9ad5";

/// Image-relative pointers to the title's live shader-visible descriptor heaps.
pub const IMAGE_VIEW_HEAP_RVA: usize = 0x75e_7390;
pub const IMAGE_SAMPLER_HEAP_RVA: usize = 0x75e_73d8;

/// Global indirect ring `ID3D12Resource*` and base GPUVA used by `v3`/`v6`/`v8`/`v10` (`1.0.2.1`).
pub const IMAGE_INDIRECT_RING_RES_RVA: usize = 0x75d_f108;
pub const IMAGE_INDIRECT_RING_BASE_RVA: usize = 0x75d_f140;

/// Coarse pipeline queue / context class of a `list-wrapper`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrapperKind {
    /// Compute wrapper on the graphics recording context (`ctx`).
    Compute,
    /// Compute wrapper on the async compute context (`ccx`).
    ComputeAsync,
    /// Graphics draw / mesh / indirect wrapper on `ctx`.
    Graphics,
}

/// Stable index for each of the 16 engine `list-wrapper` functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum WrapperId {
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

impl WrapperId {
    pub const COUNT: usize = 16;

    #[inline]
    pub const fn as_index(self) -> usize {
        self as usize
    }
}

/// Verified entry point & prologue metadata for one `list-wrapper`.
#[derive(Debug, Clone, Copy)]
pub struct WrapperSpec {
    pub id: WrapperId,
    pub name: &'static str,
    pub kind: WrapperKind,
    pub func: Function,
}

/// All 16 `list-wrapper` entries in build `1.0.2.1` (ordered by RVA).
pub const WRAPPERS_1_0_2_1: [WrapperSpec; WrapperId::COUNT] = [
    WrapperSpec {
        id: WrapperId::GfxDispatch,
        name: "gfx_dispatch",
        kind: WrapperKind::Compute,
        func: Function {
            rva: 0x056_A20,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxExecuteIndirectV2,
        name: "gfx_execute_indirect_v2",
        kind: WrapperKind::ComputeAsync,
        func: Function {
            rva: 0x094_360,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxDraw,
        name: "gfx_draw",
        kind: WrapperKind::Graphics,
        func: Function {
            rva: 0x0BF_A70,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxComputeDispatch,
        name: "gfx_compute_dispatch",
        kind: WrapperKind::ComputeAsync,
        func: Function {
            rva: 0x13E_340,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxDrawIndexedAlt,
        name: "gfx_draw_indexed_alt",
        kind: WrapperKind::Graphics,
        func: Function {
            rva: 0x274_750,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxExecuteIndirect,
        name: "gfx_execute_indirect",
        kind: WrapperKind::Compute,
        func: Function {
            rva: 0x248_CA90,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxExecuteIndirectV3,
        name: "gfx_execute_indirect_v3",
        kind: WrapperKind::Compute,
        func: Function {
            rva: 0x248_CBE0,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxExecuteIndirectV4,
        name: "gfx_execute_indirect_v4",
        kind: WrapperKind::ComputeAsync,
        func: Function {
            rva: 0x248_CD20,
            entry: &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxDrawIndexed,
        name: "gfx_draw_indexed",
        kind: WrapperKind::Graphics,
        func: Function {
            rva: 0x248_CE00,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxExecuteIndirectV5,
        name: "gfx_execute_indirect_v5",
        kind: WrapperKind::Graphics,
        func: Function {
            rva: 0x248_D000,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxExecuteIndirectV6,
        name: "gfx_execute_indirect_v6",
        kind: WrapperKind::Graphics,
        func: Function {
            rva: 0x248_D1B0,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxExecuteIndirectV7,
        name: "gfx_execute_indirect_v7",
        kind: WrapperKind::Graphics,
        func: Function {
            rva: 0x248_D350,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxExecuteIndirectV8,
        name: "gfx_execute_indirect_v8",
        kind: WrapperKind::Graphics,
        func: Function {
            rva: 0x248_D500,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxExecuteIndirectV9,
        name: "gfx_execute_indirect_v9",
        kind: WrapperKind::Graphics,
        func: Function {
            rva: 0x4E3_3E10,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxDispatchMesh,
        name: "gfx_dispatch_mesh",
        kind: WrapperKind::Graphics,
        func: Function {
            rva: 0x555_E640,
            entry: &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x28],
            rip_relative: &[],
        },
    },
    WrapperSpec {
        id: WrapperId::GfxExecuteIndirectV10,
        name: "gfx_execute_indirect_v10",
        kind: WrapperKind::Graphics,
        func: Function {
            rva: 0x555_E800,
            entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53],
            rip_relative: &[],
        },
    },
];

/// Returns the verified 16 `list-wrapper` specs for `blake3_hex`, if supported.
pub fn wrappers(blake3_hex: &str) -> Option<&'static [WrapperSpec; WrapperId::COUNT]> {
    if blake3_hex.eq_ignore_ascii_case(BUILD_1_0_2_1_BLAKE3) {
        Some(&WRAPPERS_1_0_2_1)
    } else {
        None
    }
}

/// Returns a specific wrapper spec by [`WrapperId`] for `blake3_hex`.
pub fn wrapper_by_id(blake3_hex: &str, id: WrapperId) -> Option<&'static WrapperSpec> {
    wrappers(blake3_hex).map(|list| &list[id.as_index()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_16_wrappers_have_clean_detour_prologues() {
        let specs = wrappers(BUILD_1_0_2_1_BLAKE3).expect("build 1.0.2.1 seam wrappers");
        assert_eq!(specs.len(), WrapperId::COUNT);
        for (idx, w) in specs.iter().enumerate() {
            assert_eq!(w.id.as_index(), idx, "wrapper {} index order", w.name);
            assert!(
                w.func.entry.len() >= 5,
                "wrapper {} prologue shorter than 5-byte JMP",
                w.name
            );
            assert!(
                w.func.rip_relative.is_empty(),
                "wrapper {} must not have RIP-relative instructions in prologue",
                w.name
            );
            assert!(w.func.rva > 0, "wrapper {} RVA must be non-zero", w.name);
        }
    }
}
