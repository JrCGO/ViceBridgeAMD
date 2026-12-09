//! V36 Checked In-Process Plain Context Reader + barrier helper for the T3.3
//! native seam (`game_scarlett_master.exe` build `1.0.2.1`).
//!
//! Stage 2 expansion:
//! - Supports up to `DIRECT_VIEWS = 32` descriptors across `1..=4` table groups
//! - Supports `FlatKind::Constant` (`ConstantView` via `ctx + 0x5540` / `0x70c0`)
//! - Supports compute root 32-bit constants (`[program+0x10e]` / `[program+0x10f]`,
//!   dwords at `ctx + 0x475a0`)
//! - Splits `Shape` refusals into granular telemetry buckets (`ShapeSrv`, `ShapeUav`,
//!   `ShapeOverride`, `ShapeNoTables`)

use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Upper exclusive user-space virtual address limit on x64 Windows (2^47).
pub(crate) const USER_LIMIT: u64 = 0x8000_0000_0000;

/// Maximum dynamic descriptor views carried across a dispatch's tables.
pub(crate) const DIRECT_VIEWS: usize = 32;
/// Maximum table groups in a compute program record (`s = 0..4`).
pub(crate) const MOST_TABLES: usize = 4;
/// Maximum 32-bit compute/graphics root constants (`ctx + 0x475a0` / `0x47a48`).
pub(crate) const MOST_CONSTANTS: usize = 16;
/// Maximum inline root SRVs (`ctx + 0xda40` Graphics / `ctx + 0xdac0` Compute).
pub(crate) const MOST_ROOT_SRVS: usize = 8;

pub(crate) const CTX_GFX_ROOT_SRVS: u64 = 0xda40;
pub(crate) const CTX_COMPUTE_ROOT_SRVS: u64 = 0xdac0;
pub(crate) const CTX_LIST: u64 = 0x127c8;
pub(crate) const CTX_PROGRAM: u64 = 0x10;
pub(crate) const CTX_PENDING: u64 = 0x20;
pub(crate) const CTX_DRAW_RAN_FLAG: u64 = 0x121a4;
pub(crate) const CTX_CALLBACK: u64 = 0x122c0;
pub(crate) const CTX_GFX_PROGRAM: u64 = 0x12328;
pub(crate) const CTX_GFX_OVERRIDE_CACHE: u64 = 0x123b0;
pub(crate) const CTX_DIRTY_LO: u64 = 0x12520;
pub(crate) const CTX_DIRTY_HI: u64 = 0x12528;
pub(crate) const CTX_PSO_CACHE: u64 = 0x32148;
pub(crate) const CTX_ROOT_SIG_CACHE: u64 = 0x32150;
pub(crate) const CTX_TABLE_OVERRIDE: u64 = 0x32160;
pub(crate) const CTX_GFX_TABLE_CACHE: u64 = 0x32180;
pub(crate) const CTX_COMPUTE_CONSTANTS: u64 = 0x475a0;
pub(crate) const CTX_GRAPHICS_CONSTANTS: u64 = 0x47a48;

pub(crate) const HOLDER_OFFSET: u64 = 0x12780;
pub(crate) const BARRIER_COUNT_OFFSET: u64 = HOLDER_OFFSET + 0x1b1a0;

pub(crate) const MERGE_TO_GRAPHICS: u64 = 0x0000_03ff_fffd_ffff;
pub(crate) const MERGE_TO_COMPUTE: u64 = 0x0000_0372_0002_f0ff;
pub(crate) const CALLBACK_BITS: u64 = 0x0300_0000_0000;
pub(crate) const GRAPHICS_ROOT_PROPAGATE_BITS: u64 = 0x0000_0070_0000_f0ff;
pub(crate) const GFX_FAST_DISALLOWED_MASK: u64 = 0xffff_ff8f_ffff_0f00;
pub(crate) const GRAPHICS_ALL_DIRTY: u64 = 0x0000_03ff_fffd_ffff;

pub(crate) const PROGRAM_KIND: u64 = 0x50;
pub(crate) const PROGRAM_FULL_BASE: u64 = 0xe8;
pub(crate) const PROGRAM_FULL_LEN: usize = 0x128 - 0xe8;
pub(crate) const PROGRAM_TABLE_GROUPS: usize = 4;
pub(crate) const PROGRAM_TABLE_INDEX_AT: usize = 0x108 - 0xe8;
pub(crate) const PROGRAM_CONST_ROOT_AT: usize = 0x10e - 0xe8;
pub(crate) const PROGRAM_CONST_COUNT_AT: usize = 0x10f - 0xe8;
pub(crate) const PROGRAM_SRV_ROOT_AT: usize = 0x110 - 0xe8;
pub(crate) const PROGRAM_SRV_COUNT_AT: usize = 0x111 - 0xe8;
pub(crate) const PROGRAM_UAV_COUNT_AT: usize = 0x113 - 0xe8;
pub(crate) const PROGRAM_ROOT_SIG: u64 = 0x118;
pub(crate) const PROGRAM_PSO: u64 = 0x120;

/// Graphics / Mesh program offsets relative to `*(ctx + CTX_GFX_PROGRAM)` (`FUN_140032130`).
pub(crate) const PROGRAM_GFX_BASE: u64 = 0x30;
pub(crate) const PROGRAM_GFX_LEN: usize = 0x5c - 0x30;
pub(crate) const PROGRAM_GFX_TABLE_INDEX_AT: usize = 0x50 - 0x30;
pub(crate) const PROGRAM_GFX_CONST_ROOT_AT: usize = 0x56 - 0x30;
pub(crate) const PROGRAM_GFX_CONST_COUNT_AT: usize = 0x57 - 0x30;
pub(crate) const PROGRAM_GFX_SRV_ROOT_AT: usize = 0x58 - 0x30;
pub(crate) const PROGRAM_GFX_SRV_COUNT_AT: usize = 0x59 - 0x30;
pub(crate) const PROGRAM_GFX_UAV_COUNT_AT: usize = 0x5b - 0x30;

/// Image RVAs for shader-visible heaps in build `1.0.2.1`.
pub(crate) const IMAGE_VIEW_HEAP_RVA: u64 = 0x75e_7390;
pub(crate) const IMAGE_SAMPLER_HEAP_RVA: u64 = 0x75e_73d8;
/// Image RVAs for the global indirect ring buffer (`gfx_execute_indirect_v3`).
pub(crate) const IMAGE_INDIRECT_RING_RES_RVA: u64 = 0x75d_f108;
pub(crate) const IMAGE_INDIRECT_RING_BASE_RVA: u64 = 0x75d_f140;

/// Offsets inside the title's indirect buffer object (`bufobj`).
pub(crate) const BUFOBJ_FLAGS: u64 = 0x10;
pub(crate) const BUFOBJ_BASE_OFFSET: u64 = 0x14;
pub(crate) const BUFOBJ_RESOURCE: u64 = 0x20;
pub(crate) const BUFOBJ_FLAG_MASK: u16 = 0x2040;

/// Verified `gfx_flush_pending_barriers(holder)` identity in build `1.0.2.1`.
pub(crate) const BARRIER_FLUSH_RVA: usize = 0x4e3_4010;
pub(crate) const BARRIER_FLUSH_WINDOW: usize = 32;
pub(crate) const BARRIER_FLUSH_BLAKE3: &str =
    "8b4d1bd8c684e29f82bbf103cc8b7accc1c0fcd08bc4639b2aed25bd398d9ad5";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub(crate) enum ViewKind {
    #[default]
    Srv = 0,
    Uav = 1,
    Cbv = 2,
}

struct Flat {
    kind: ViewKind,
    count_at: usize,
    objects: u64,
    len: u32,
    inline: Option<u64>,
    handle_at: u64,
}

const FLAT: [Flat; 3] = [
    Flat {
        kind: ViewKind::Srv,
        count_at: 0x0b,
        objects: 0x40,
        len: 1840,
        inline: Some(0x6200),
        handle_at: 0x18,
    },
    Flat {
        kind: ViewKind::Uav,
        count_at: 0x0d,
        objects: 0x39c0,
        len: 880,
        inline: None,
        handle_at: 0x18,
    },
    Flat {
        kind: ViewKind::Cbv,
        count_at: 0x0f,
        objects: 0x5540,
        len: 408,
        inline: Some(0x70c0),
        handle_at: 0x38,
    },
];

/// Abstract title memory reader for both plain in-process loads, syscall baseline,
/// and unit tests over synthetic sparse buffers.
pub(crate) trait Memory {
    fn read(&self, at: u64, out: &mut [u8]) -> bool;

    fn read_u64(&self, at: u64) -> Option<u64> {
        let mut b = [0u8; 8];
        self.read(at, &mut b).then(|| u64::from_le_bytes(b))
    }

    fn read_u16(&self, at: u64) -> Option<u16> {
        let mut b = [0u8; 2];
        self.read(at, &mut b).then(|| u16::from_le_bytes(b))
    }

    fn read_u32(&self, at: u64) -> Option<u32> {
        let mut b = [0u8; 4];
        self.read(at, &mut b).then(|| u32::from_le_bytes(b))
    }
}

/// Checks `[at, at + size)` lies strictly inside non-null user-mode space.
#[inline(always)]
pub(crate) fn range_in_user(at: u64, size: u64) -> bool {
    if at < 0x10000 {
        return false;
    }
    let Some(end) = at.checked_add(size) else {
        return false;
    };
    end <= USER_LIMIT && usize::try_from(at).is_ok()
}

/// V36 Checked In-Process Plain Memory reader: zero `ReadProcessMemory` syscalls.
pub(crate) struct PlainMemory;

impl Memory for PlainMemory {
    #[inline(always)]
    fn read(&self, at: u64, out: &mut [u8]) -> bool {
        if !range_in_user(at, out.len() as u64) {
            return false;
        }
        // SAFETY: validated user-mode address `[at, at + out.len())` on recording thread.
        unsafe {
            std::ptr::copy_nonoverlapping(at as *const u8, out.as_mut_ptr(), out.len());
        }
        true
    }

    #[inline(always)]
    fn read_u64(&self, at: u64) -> Option<u64> {
        if !range_in_user(at, 8) {
            return None;
        }
        // SAFETY: validated user-mode address with 8-byte extent.
        Some(unsafe { (at as *const u64).read_unaligned() })
    }

    #[inline(always)]
    fn read_u16(&self, at: u64) -> Option<u16> {
        if !range_in_user(at, 2) {
            return None;
        }
        // SAFETY: validated user-mode address with 2-byte extent.
        Some(unsafe { (at as *const u16).read_unaligned() })
    }

    #[inline(always)]
    fn read_u32(&self, at: u64) -> Option<u32> {
        if !range_in_user(at, 4) {
            return None;
        }
        // SAFETY: validated user-mode address with 4-byte extent.
        Some(unsafe { (at as *const u32).read_unaligned() })
    }
}

/// Kernel `ReadProcessMemory` reader for A/B baseline validation (`V36=0`).
pub(crate) struct RpmMemory;

impl Memory for RpmMemory {
    fn read(&self, at: u64, out: &mut [u8]) -> bool {
        if !range_in_user(at, out.len() as u64) {
            return false;
        }
        let Ok(addr) = usize::try_from(at) else {
            return false;
        };
        let mut done = 0usize;
        // SAFETY: writable `out`, kernel validates source range.
        let ok = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                addr as *const _,
                out.as_mut_ptr().cast(),
                out.len(),
                &mut done,
            )
        };
        ok != 0 && done == out.len()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DirectHeaps {
    pub(crate) views: u64,
    pub(crate) samplers: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DirectView {
    pub(crate) kind: ViewKind,
    pub(crate) at: u16,
    pub(crate) handle: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DirectTable {
    pub(crate) group: u8,
    pub(crate) root_index: u32,
    pub(crate) override_handle: u64,
    pub(crate) len: u32,
    pub(crate) start: u8,
    pub(crate) count: u8,
}

/// Parsed compute dispatch payload (1–4 tables + up to 16 root 32-bit constants)
/// read from `ctx` before `gfx_dispatch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Direct {
    pub(crate) list: u64,
    pub(crate) pipeline: u64,
    pub(crate) old_pso_cache: u64,
    pub(crate) heaps: DirectHeaps,
    pub(crate) groups: [u32; 3],
    pub(crate) pending_word: u64,
    pub(crate) merged_dirty: u64,
    pub(crate) table_count: u8,
    pub(crate) tables: [DirectTable; MOST_TABLES],
    pub(crate) const_root_index: u32,
    pub(crate) const_count: u8,
    pub(crate) constants: [u32; MOST_CONSTANTS],
    pub(crate) root_srv_root_index: u32,
    pub(crate) root_srv_count: u8,
    pub(crate) root_srvs: [u64; MOST_ROOT_SRVS],
    pub(crate) view_count: u8,
    pub(crate) views: [DirectView; DIRECT_VIEWS],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    ContextNull,
    ListNull,
    DirtyClean,
    Callback,
    ProgramNull,
    PipelineNull,
    RootSignatureNull,
    ProgramKind,
    ImageBase,
    HeapGlobal,
    ShapeSrv,
    ShapeUav,
    ShapeOverride,
    ShapeNoTables,
    ShapeConstOverflow,
    Layout,
    SlotRange,
    InlineData,
    #[allow(dead_code)]
    NoDescriptor,
    #[allow(dead_code)]
    NullView,
    TooManyViews,
    BarrierCountRead,
    NoBarrierFlush,
    ListClosed,
    PipelineMaking,
    PipelineOdd(&'static str),
    IndirectArgs,
    IndirectSplit,
    GfxStateDirty,
    PipelineMismatch,
    RecordFailed(&'static str),
    Unreadable(&'static str),
    Lost,
}

impl Refusal {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::ContextNull => "ContextNull",
            Self::ListNull => "ListNull",
            Self::DirtyClean => "DirtyClean",
            Self::Callback => "Callback",
            Self::ProgramNull => "ProgramNull",
            Self::PipelineNull => "PipelineNull",
            Self::RootSignatureNull => "RootSignatureNull",
            Self::ProgramKind => "ProgramKind",
            Self::ImageBase => "ImageBase",
            Self::HeapGlobal => "HeapGlobal",
            Self::ShapeSrv => "ShapeSrv",
            Self::ShapeUav => "ShapeUav",
            Self::ShapeOverride => "ShapeOverride",
            Self::ShapeNoTables => "ShapeNoTables",
            Self::ShapeConstOverflow => "ShapeConstOverflow",
            Self::Layout => "Layout",
            Self::SlotRange => "SlotRange",
            Self::NoDescriptor => "NoDescriptor",
            Self::InlineData => "InlineData",
            Self::NullView => "NullView",
            Self::TooManyViews => "TooManyViews",
            Self::BarrierCountRead => "BarrierCountRead",
            Self::NoBarrierFlush => "NoBarrierFlush",
            Self::ListClosed => "ListClosed",
            Self::PipelineMaking => "PipelineMaking",
            Self::IndirectArgs => "IndirectArgs",
            Self::IndirectSplit => "IndirectSplit",
            Self::GfxStateDirty => "GfxStateDirty",
            Self::PipelineMismatch => "PipelineMismatch",
            Self::PipelineOdd(w) | Self::RecordFailed(w) | Self::Unreadable(w) => w,
            Self::Lost => "Lost",
        }
    }
}

#[inline]
fn u64_at(slice: &[u8], off: usize) -> u64 {
    let mut w = [0u8; 8];
    w.copy_from_slice(&slice[off..off + 8]);
    u64::from_le_bytes(w)
}

#[inline]
fn user_or(addr: u64, what: &'static str) -> Result<u64, Refusal> {
    if range_in_user(addr, 8) {
        Ok(addr)
    } else {
        Err(Refusal::Unreadable(what))
    }
}

struct ProgramHeader {
    list: u64,
    pipeline: u64,
    old_pso_cache: u64,
    pending_word: u64,
    merged_dirty: u64,
    layouts: [u64; PROGRAM_TABLE_GROUPS],
    table_roots: [u8; PROGRAM_TABLE_GROUPS],
    const_root: u8,
    const_count: u8,
    ctx_constants_offset: u64,
    srv_root: u8,
    srv_count: u8,
    ctx_srvs_offset: u64,
    uav_count: u8,
    require_tables: bool,
}

fn read_common_ctx(
    mem: &dyn Memory,
    ctx: u64,
    dirty_offset: u64,
    merge_mask: u64,
) -> Result<(u64, u64, u64), Refusal> {
    if ctx == 0 {
        return Err(Refusal::ContextNull);
    }
    user_or(ctx, "ctx")?;

    let list = mem
        .read_u64(ctx + CTX_LIST)
        .ok_or(Refusal::Unreadable("ctx_list"))?;
    if list == 0 {
        return Err(Refusal::ListNull);
    }
    user_or(list, "list")?;

    let pending_word = mem
        .read_u64(ctx + CTX_PENDING)
        .ok_or(Refusal::Unreadable("ctx_pending"))?;
    let dirty_word = mem
        .read_u64(ctx + dirty_offset)
        .ok_or(Refusal::Unreadable("ctx_dirty"))?;
    let merged_dirty = dirty_word | (pending_word & merge_mask);

    if (merged_dirty & CALLBACK_BITS) != 0 {
        let callback = mem
            .read_u64(ctx + CTX_CALLBACK)
            .ok_or(Refusal::Unreadable("ctx_callback"))?;
        if callback != 0 {
            return Err(Refusal::Callback);
        }
    }

    Ok((list, pending_word, merged_dirty))
}

/// Reads the full compute dispatch payload from `ctx`.
pub(crate) fn read_direct(
    ctx: u64,
    image_base: usize,
    groups: [u32; 3],
    plain: bool,
) -> Result<Direct, Refusal> {
    if plain {
        read_direct_with(&PlainMemory, ctx, image_base, groups)
    } else {
        read_direct_with(&RpmMemory, ctx, image_base, groups)
    }
}

/// Reads the graphics / mesh dispatch payload from `ctx` (`FUN_14555e640` / `FUN_140032130`).
pub(crate) fn read_direct_gfx(
    ctx: u64,
    image_base: usize,
    groups: [u32; 3],
    plain: bool,
) -> Result<Direct, Refusal> {
    if plain {
        read_direct_gfx_with(&PlainMemory, ctx, image_base, groups)
    } else {
        read_direct_gfx_with(&RpmMemory, ctx, image_base, groups)
    }
}

/// [`read_direct`] over any [`Memory`] implementation.
pub(crate) fn read_direct_with(
    mem: &dyn Memory,
    ctx: u64,
    image_base: usize,
    groups: [u32; 3],
) -> Result<Direct, Refusal> {
    let (list, pending_word, merged_dirty) =
        read_common_ctx(mem, ctx, CTX_DIRTY_HI, MERGE_TO_COMPUTE)?;
    if merged_dirty == 0 {
        return Err(Refusal::DirtyClean);
    }

    let program = mem
        .read_u64(ctx + CTX_PROGRAM)
        .ok_or(Refusal::Unreadable("ctx_program"))?;
    if program == 0 {
        return Err(Refusal::ProgramNull);
    }
    user_or(program, "program")?;

    let mut prog = [0u8; PROGRAM_FULL_LEN];
    if !mem.read(program + PROGRAM_FULL_BASE, &mut prog) {
        return Err(Refusal::Unreadable("program_block"));
    }
    let pipeline = u64_at(&prog, (PROGRAM_PSO - PROGRAM_FULL_BASE) as usize);
    let root_signature = u64_at(&prog, (PROGRAM_ROOT_SIG - PROGRAM_FULL_BASE) as usize);
    if pipeline == 0 {
        return Err(Refusal::PipelineNull);
    }
    if root_signature == 0 {
        return Err(Refusal::RootSignatureNull);
    }
    user_or(pipeline, "pipeline")?;
    user_or(root_signature, "root_signature")?;

    let kind = mem
        .read_u64(program + PROGRAM_KIND)
        .ok_or(Refusal::Unreadable("program_kind"))?;
    if ((kind >> 56) & 3) == 2 {
        return Err(Refusal::ProgramKind);
    }

    let old_pso_cache = mem
        .read_u64(ctx + CTX_PSO_CACHE)
        .ok_or(Refusal::Unreadable("ctx_pso_cache"))?;

    let hdr = ProgramHeader {
        list,
        pipeline,
        old_pso_cache,
        pending_word,
        merged_dirty,
        layouts: std::array::from_fn(|g| u64_at(&prog, g * 8)),
        table_roots: std::array::from_fn(|g| prog[PROGRAM_TABLE_INDEX_AT + g]),
        const_root: prog[PROGRAM_CONST_ROOT_AT],
        const_count: prog[PROGRAM_CONST_COUNT_AT],
        ctx_constants_offset: CTX_COMPUTE_CONSTANTS,
        srv_root: prog[PROGRAM_SRV_ROOT_AT],
        srv_count: prog[PROGRAM_SRV_COUNT_AT],
        ctx_srvs_offset: CTX_COMPUTE_ROOT_SRVS,
        uav_count: prog[PROGRAM_UAV_COUNT_AT],
        require_tables: true,
    };
    read_program_tables_with(mem, ctx, image_base, groups, &hdr)
}

/// [`read_direct_gfx`] over any [`Memory`] implementation.
pub(crate) fn read_direct_gfx_with(
    mem: &dyn Memory,
    ctx: u64,
    image_base: usize,
    groups: [u32; 3],
) -> Result<Direct, Refusal> {
    let (list, pending_word, merged_dirty) =
        read_common_ctx(mem, ctx, CTX_DIRTY_LO, MERGE_TO_GRAPHICS)?;
    if (merged_dirty & GFX_FAST_DISALLOWED_MASK) != 0 {
        return Err(Refusal::GfxStateDirty);
    }

    let pipeline = mem
        .read_u64(ctx + CTX_PSO_CACHE)
        .ok_or(Refusal::Unreadable("ctx_pso_cache"))?;
    if pipeline == 0 {
        return Err(Refusal::PipelineNull);
    }
    user_or(pipeline, "pipeline")?;

    let program = mem
        .read_u64(ctx + CTX_GFX_PROGRAM)
        .ok_or(Refusal::Unreadable("ctx_gfx_program"))?;
    if program == 0 {
        return Err(Refusal::ProgramNull);
    }
    user_or(program, "gfx_program")?;

    let mut prog = [0u8; PROGRAM_GFX_LEN];
    if !mem.read(program + PROGRAM_GFX_BASE, &mut prog) {
        return Err(Refusal::Unreadable("gfx_program_block"));
    }

    let hdr = ProgramHeader {
        list,
        pipeline,
        old_pso_cache: pipeline,
        pending_word,
        merged_dirty,
        layouts: std::array::from_fn(|g| u64_at(&prog, g * 8)),
        table_roots: std::array::from_fn(|g| prog[PROGRAM_GFX_TABLE_INDEX_AT + g]),
        const_root: prog[PROGRAM_GFX_CONST_ROOT_AT],
        const_count: prog[PROGRAM_GFX_CONST_COUNT_AT],
        ctx_constants_offset: CTX_GRAPHICS_CONSTANTS,
        srv_root: prog[PROGRAM_GFX_SRV_ROOT_AT],
        srv_count: prog[PROGRAM_GFX_SRV_COUNT_AT],
        ctx_srvs_offset: CTX_GFX_ROOT_SRVS,
        uav_count: prog[PROGRAM_GFX_UAV_COUNT_AT],
        require_tables: false,
    };
    read_program_tables_with(mem, ctx, image_base, groups, &hdr)
}

fn read_program_tables_with(
    mem: &dyn Memory,
    ctx: u64,
    image_base: usize,
    groups: [u32; 3],
    hdr: &ProgramHeader,
) -> Result<Direct, Refusal> {
    if image_base == 0 {
        return Err(Refusal::ImageBase);
    }
    let base = image_base as u64;
    let view_heap = mem
        .read_u64(base + IMAGE_VIEW_HEAP_RVA)
        .ok_or(Refusal::Unreadable("image_view_heap"))?;
    let sampler_heap = mem
        .read_u64(base + IMAGE_SAMPLER_HEAP_RVA)
        .ok_or(Refusal::Unreadable("image_sampler_heap"))?;
    if view_heap == 0 || sampler_heap == 0 {
        return Err(Refusal::HeapGlobal);
    }
    user_or(view_heap, "view_heap")?;
    user_or(sampler_heap, "sampler_heap")?;

    let root_srv_count = hdr.srv_count;
    if usize::from(root_srv_count) > MOST_ROOT_SRVS {
        return Err(Refusal::ShapeSrv);
    }
    if hdr.uav_count != 0 {
        return Err(Refusal::ShapeUav);
    }

    let root_srv_root_index = u32::from(hdr.srv_root);
    let mut root_srvs = [0u64; MOST_ROOT_SRVS];
    if root_srv_count > 0 {
        let mut srv_bytes = [0u8; MOST_ROOT_SRVS * 8];
        let n_bytes = usize::from(root_srv_count) * 8;
        if !mem.read(ctx + hdr.ctx_srvs_offset, &mut srv_bytes[..n_bytes]) {
            return Err(Refusal::Unreadable("ctx_root_srvs"));
        }
        for i in 0..usize::from(root_srv_count) {
            root_srvs[i] = u64_at(&srv_bytes, i * 8);
        }
    }

    let const_count = hdr.const_count;
    if usize::from(const_count) > MOST_CONSTANTS {
        return Err(Refusal::ShapeConstOverflow);
    }
    let const_root_index = u32::from(hdr.const_root);
    let mut constants = [0u32; MOST_CONSTANTS];
    if const_count > 0 {
        let mut cb_bytes = [0u8; MOST_CONSTANTS * 4];
        let n_bytes = usize::from(const_count) * 4;
        if !mem.read(ctx + hdr.ctx_constants_offset, &mut cb_bytes[..n_bytes]) {
            return Err(Refusal::Unreadable("ctx_constants"));
        }
        for i in 0..usize::from(const_count) {
            let off = i * 4;
            constants[i] = u32::from_le_bytes([
                cb_bytes[off],
                cb_bytes[off + 1],
                cb_bytes[off + 2],
                cb_bytes[off + 3],
            ]);
        }
    }

    let mut direct = Direct {
        list: hdr.list,
        pipeline: hdr.pipeline,
        old_pso_cache: hdr.old_pso_cache,
        heaps: DirectHeaps {
            views: view_heap,
            samplers: sampler_heap,
        },
        groups,
        pending_word: hdr.pending_word,
        merged_dirty: hdr.merged_dirty,
        table_count: 0,
        tables: [DirectTable::default(); MOST_TABLES],
        const_root_index,
        const_count,
        constants,
        root_srv_root_index,
        root_srv_count,
        root_srvs,
        view_count: 0,
        views: [DirectView::default(); DIRECT_VIEWS],
    };

    for group in 0..PROGRAM_TABLE_GROUPS {
        let root_index = hdr.table_roots[group];
        if root_index == 0xff {
            continue;
        }
        let over = mem
            .read_u64(ctx + CTX_TABLE_OVERRIDE + (group as u64) * 8)
            .ok_or(Refusal::Unreadable("ctx_table_override"))?;
        if over != 0 {
            user_or(over, "table_override")?;
            let tidx = usize::from(direct.table_count);
            direct.tables[tidx] = DirectTable {
                group: group as u8,
                root_index: u32::from(root_index),
                override_handle: over,
                len: 0,
                start: direct.view_count,
                count: 0,
            };
            direct.table_count += 1;
            continue;
        }
        let layout = hdr.layouts[group];
        if layout == 0 {
            return Err(Refusal::Layout);
        }
        user_or(layout, "layout")?;

        let mut layout_head = [0u8; 8];
        if !mem.read(layout + 8, &mut layout_head) {
            return Err(Refusal::Unreadable("layout_head"));
        }
        let len = u32::from(u16::from_le_bytes([layout_head[0], layout_head[1]]));
        let counts = FLAT
            .each_ref()
            .map(|f| usize::from(layout_head[f.count_at - 8]));
        let group_total: usize = counts.iter().sum();
        let total_after = usize::from(direct.view_count) + group_total;
        if total_after > DIRECT_VIEWS {
            return Err(Refusal::TooManyViews);
        }

        let mut entries_bytes = [0u8; DIRECT_VIEWS * 4];
        if group_total > 0 && !mem.read(layout + 0x18, &mut entries_bytes[..group_total * 4]) {
            return Err(Refusal::Unreadable("layout_entries"));
        }

        let start = direct.view_count;
        let mut cursor = 0usize;
        for (f, count) in FLAT.iter().zip(counts) {
            for _ in 0..count {
                let e = u32::from_le_bytes([
                    entries_bytes[cursor],
                    entries_bytes[cursor + 1],
                    entries_bytes[cursor + 2],
                    entries_bytes[cursor + 3],
                ]);
                cursor += 4;
                let (from, at) = (e & 0x7ff, (e >> 16) & 0x3ff);
                if at >= len {
                    return Err(Refusal::Layout);
                }
                if from >= f.len {
                    return Err(Refusal::SlotRange);
                }
                if let Some(inline) = f.inline {
                    let inline_len = mem
                        .read_u16(ctx + inline + u64::from(from) * 2)
                        .ok_or(Refusal::Unreadable("inline_len"))?;
                    if inline_len != 0 {
                        return Err(Refusal::InlineData);
                    }
                }
                let object = mem
                    .read_u64(ctx + f.objects + u64::from(from) * 8)
                    .ok_or(Refusal::Unreadable("slot_object"))?;
                let handle = if object == 0 {
                    // FUN_144d9efc0 maps unset FLAT view object slots to a null descriptor.
                    0
                } else {
                    user_or(object, "slot_object")?;
                    let h = mem
                        .read_u64(object + f.handle_at)
                        .ok_or(Refusal::Unreadable("object_handle"))?;
                    if h != 0 {
                        user_or(h, "object_handle")?;
                    }
                    h
                };
                let slot = direct
                    .views
                    .get_mut(usize::from(direct.view_count))
                    .ok_or(Refusal::TooManyViews)?;
                *slot = DirectView {
                    kind: f.kind,
                    at: at as u16,
                    handle,
                };
                direct.view_count += 1;
            }
        }

        let tidx = usize::from(direct.table_count);
        direct.tables[tidx] = DirectTable {
            group: group as u8,
            root_index: u32::from(root_index),
            override_handle: 0,
            len,
            start,
            count: direct.view_count - start,
        };
        direct.table_count += 1;
    }

    if hdr.require_tables && direct.table_count == 0 {
        return Err(Refusal::ShapeNoTables);
    }

    Ok(direct)
}

/// Resolves `(res_ptr, byte_offset)` from a title indirect buffer object (`bufobj`).
/// Matches `FUN_14248ca90`: if `(flags & 0x2040) != 0`, adds `*(u32*)(bufobj + 0x14)`.
pub(crate) fn read_indirect_bufobj(bufobj: u64, off: u32, plain: bool) -> Result<(u64, u64), Refusal> {
    if plain {
        read_indirect_bufobj_with(&PlainMemory, bufobj, off)
    } else {
        read_indirect_bufobj_with(&RpmMemory, bufobj, off)
    }
}

pub(crate) fn read_indirect_bufobj_with(
    mem: &dyn Memory,
    bufobj: u64,
    off: u32,
) -> Result<(u64, u64), Refusal> {
    if bufobj == 0 || !range_in_user(bufobj, BUFOBJ_RESOURCE + 8) {
        return Err(Refusal::IndirectArgs);
    }
    let flags = mem
        .read_u16(bufobj + BUFOBJ_FLAGS)
        .ok_or(Refusal::IndirectArgs)?;
    let base_off = if (flags & BUFOBJ_FLAG_MASK) != 0 {
        mem.read_u32(bufobj + BUFOBJ_BASE_OFFSET)
            .ok_or(Refusal::IndirectArgs)?
    } else {
        0
    };
    let res_ptr = mem
        .read_u64(bufobj + BUFOBJ_RESOURCE)
        .ok_or(Refusal::IndirectArgs)?;
    if res_ptr == 0 {
        return Err(Refusal::IndirectArgs);
    }
    let total_off = u64::from(base_off).wrapping_add(u64::from(off));
    Ok((res_ptr, total_off))
}

/// Resolves `(res_ptr, byte_offset)` from the global dynamic indirect ring (`v3`:
/// `_DAT_1475df108`, `(gpu_ptr + lo) - _DAT_1475df140`).
pub(crate) fn read_indirect_ring(
    image_base: usize,
    gpu_ptr: u64,
    lo: u32,
    plain: bool,
) -> Result<(u64, u64), Refusal> {
    if plain {
        read_indirect_ring_with(&PlainMemory, image_base, gpu_ptr, lo)
    } else {
        read_indirect_ring_with(&RpmMemory, image_base, gpu_ptr, lo)
    }
}

pub(crate) fn read_indirect_ring_with(
    mem: &dyn Memory,
    image_base: usize,
    gpu_ptr: u64,
    lo: u32,
) -> Result<(u64, u64), Refusal> {
    if image_base == 0 {
        return Err(Refusal::ImageBase);
    }
    let base = image_base as u64;
    let res_ptr = mem
        .read_u64(base + IMAGE_INDIRECT_RING_RES_RVA)
        .ok_or(Refusal::IndirectArgs)?;
    let ring_base_va = mem
        .read_u64(base + IMAGE_INDIRECT_RING_BASE_RVA)
        .ok_or(Refusal::IndirectArgs)?;
    if res_ptr == 0 || ring_base_va == 0 {
        return Err(Refusal::IndirectArgs);
    }
    let total_va = gpu_ptr.checked_add(u64::from(lo)).ok_or(Refusal::IndirectArgs)?;
    let total_off = total_va.checked_sub(ring_base_va).ok_or(Refusal::IndirectArgs)?;
    Ok((res_ptr, total_off))
}

/// Number of barrier groups currently queued on `ctx`'s holder.
pub(crate) fn queued_barriers(ctx: u64, plain: bool) -> Option<u32> {
    if plain {
        queued_barriers_with(&PlainMemory, ctx)
    } else {
        queued_barriers_with(&RpmMemory, ctx)
    }
}

pub(crate) fn queued_barriers_with(mem: &dyn Memory, ctx: u64) -> Option<u32> {
    if !range_in_user(ctx, BARRIER_COUNT_OFFSET + 4) {
        return None;
    }
    mem.read_u32(ctx + BARRIER_COUNT_OFFSET)
}

/// Synchronizes the title recording context (`ctx`) after a direct compute seam
/// dispatch bypassed `gfx_dispatch` (`ADR 0056` two-way cache coherence).
///
/// # Safety
/// `ctx` must point to the current thread's writable engine graphics context.
pub(crate) unsafe fn sync_context_after_direct(ctx: u64, direct: &Direct) {
    if !range_in_user(ctx, 0x48000) {
        return;
    }
    // SAFETY: caller guarantees exclusive recording-thread access to `ctx`.
    unsafe {
        ((ctx + CTX_PENDING) as *mut u64).write_unaligned(0);
        let lo_ptr = (ctx + CTX_DIRTY_LO) as *mut u64;
        let mut lo = lo_ptr.read_unaligned() | (direct.pending_word & MERGE_TO_GRAPHICS);
        if direct.old_pso_cache != direct.pipeline {
            ((ctx + CTX_GFX_OVERRIDE_CACHE) as *mut u64).write_unaligned(0);
            lo = GRAPHICS_ALL_DIRTY;
        } else if (direct.merged_dirty & GRAPHICS_ROOT_PROPAGATE_BITS) != 0 {
            lo |= GRAPHICS_ROOT_PROPAGATE_BITS;
        }
        lo_ptr.write_unaligned(lo);

        ((ctx + CTX_PSO_CACHE) as *mut u64).write_unaligned(0);
        ((ctx + CTX_ROOT_SIG_CACHE) as *mut u64).write_unaligned(0);
        let mut recompute_mask = 1u64 << 17;
        for t in &direct.tables[..usize::from(direct.table_count)] {
            recompute_mask |= 0x1011u64 << t.group;
        }
        if direct.const_count > 0 {
            recompute_mask |= 1u64 << 38;
        }
        if direct.root_srv_count > 0 {
            recompute_mask |= 1u64 << 36;
        }
        ((ctx + CTX_DIRTY_HI) as *mut u64).write_unaligned(recompute_mask);
    }
}

/// Synchronizes the title recording context (`ctx`) after a direct graphics/mesh
/// seam command bypassed `gfx_dispatch_mesh` / `v9` / `v10`.
///
/// # Safety
/// `ctx` must point to the current thread's writable engine graphics context.
pub(crate) unsafe fn sync_context_after_gfx_direct(ctx: u64, direct: &Direct) {
    if !range_in_user(ctx, 0x48000) {
        return;
    }
    // SAFETY: caller guarantees exclusive recording-thread access to `ctx`.
    unsafe {
        ((ctx + CTX_PENDING) as *mut u64).write_unaligned(0);
        let mut recompute_mask = 0u64;
        for t in &direct.tables[..usize::from(direct.table_count)] {
            recompute_mask |= 0x1011u64 << t.group;
            ((ctx + CTX_GFX_TABLE_CACHE + u64::from(t.group) * 8) as *mut u64).write_unaligned(0);
        }
        if direct.const_count > 0 {
            recompute_mask |= 1u64 << 38;
        }
        if direct.root_srv_count > 0 {
            recompute_mask |= 1u64 << 36;
        }
        ((ctx + CTX_DIRTY_LO) as *mut u64).write_unaligned(recompute_mask);

        let hi_ptr = (ctx + CTX_DIRTY_HI) as *mut u64;
        let mut hi = hi_ptr.read_unaligned() | direct.pending_word;
        if (direct.merged_dirty & GRAPHICS_ROOT_PROPAGATE_BITS) != 0 {
            hi |= GRAPHICS_ROOT_PROPAGATE_BITS;
        }
        hi_ptr.write_unaligned(hi);
        ((ctx + CTX_DRAW_RAN_FLAG) as *mut u8).write_unaligned(1);
    }
}

/// Verified entry point to `gfx_flush_pending_barriers(holder)` in build `1.0.2.1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BarrierFlush(usize);

impl BarrierFlush {
    /// # Safety
    /// `base..base + image_len` must be a readable view of the mapped title image.
    pub(crate) unsafe fn find(base: usize, image_len: usize) -> Option<Self> {
        let end = BARRIER_FLUSH_RVA.checked_add(BARRIER_FLUSH_WINDOW)?;
        if end > image_len {
            return None;
        }
        // SAFETY: validated mapped window within image bounds.
        let window = unsafe {
            std::slice::from_raw_parts((base + BARRIER_FLUSH_RVA) as *const u8, BARRIER_FLUSH_WINDOW)
        };
        (blake3::hash(window).to_hex().as_str() == BARRIER_FLUSH_BLAKE3)
            .then_some(Self(base + BARRIER_FLUSH_RVA))
    }

    pub(crate) fn as_raw(self) -> usize {
        self.0
    }

    /// # Safety
    /// `addr` must come from [`BarrierFlush::find`] for the mapped process image.
    pub(crate) unsafe fn from_raw(addr: usize) -> Self {
        Self(addr)
    }

    /// # Safety
    /// Must run on the thread owning `ctx` with a live command list.
    pub(crate) unsafe fn flush(self, ctx: u64) {
        // SAFETY: verified `gfx_flush_pending_barriers(holder)` address and ABI.
        let flush_fn: unsafe extern "system" fn(u64) =
            unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(u64)>(self.0) };
        // SAFETY: caller guarantees `ctx` owns `ctx + HOLDER_OFFSET` on this thread.
        unsafe { flush_fn(ctx + HOLDER_OFFSET) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const CTX: u64 = 0x1_0000_0000;
    const PROGRAM: u64 = 0x2_0000_0000;
    const LIST: u64 = 0x3_0000_0000;
    const PIPE: u64 = 0x4_0000_0000;
    const ROOT: u64 = 0x5_0000_0000;
    const BASE: usize = 0x6_0000_0000;
    const VHEAP: u64 = 0x7_0000_0000;
    const SHEAP: u64 = 0x8_0000_0000;
    const LAYOUT0: u64 = 0x9_0000_0000;
    const LAYOUT1: u64 = 0x9_1000_0000;
    const OBJ: u64 = 0xA_0000_0000;
    const HANDLE: u64 = 0xB_0000_0000;

    #[derive(Default)]
    struct Sparse {
        bytes: HashMap<u64, u8>,
    }

    impl Sparse {
        fn put_u64(&mut self, at: u64, v: u64) {
            for (i, b) in v.to_le_bytes().into_iter().enumerate() {
                self.bytes.insert(at + i as u64, b);
            }
        }
        fn put_u32(&mut self, at: u64, v: u32) {
            for (i, b) in v.to_le_bytes().into_iter().enumerate() {
                self.bytes.insert(at + i as u64, b);
            }
        }
        fn put_u16(&mut self, at: u64, v: u16) {
            for (i, b) in v.to_le_bytes().into_iter().enumerate() {
                self.bytes.insert(at + i as u64, b);
            }
        }
        fn put_u8(&mut self, at: u64, v: u8) {
            self.bytes.insert(at, v);
        }
    }

    impl Memory for Sparse {
        fn read(&self, at: u64, out: &mut [u8]) -> bool {
            if !range_in_user(at, out.len() as u64) {
                return false;
            }
            for (i, slot) in out.iter_mut().enumerate() {
                let Some(&b) = self.bytes.get(&(at + i as u64)) else {
                    return false;
                };
                *slot = b;
            }
            true
        }
    }

    fn base_scene() -> Sparse {
        let mut m = Sparse::default();
        m.put_u64(CTX + CTX_LIST, LIST);
        m.put_u64(CTX + CTX_PENDING, 0);
        m.put_u64(CTX + CTX_DIRTY_HI, 1);
        m.put_u64(CTX + CTX_PROGRAM, PROGRAM);
        m.put_u64(CTX + CTX_PSO_CACHE, 0);
        m.put_u64(CTX + CTX_ROOT_SIG_CACHE, ROOT);
        for g in 0..4u64 {
            m.put_u64(CTX + CTX_TABLE_OVERRIDE + g * 8, 0);
        }
        m.put_u64(PROGRAM + PROGRAM_KIND, 0);
        for off in 0..PROGRAM_FULL_LEN as u64 {
            m.put_u8(PROGRAM + PROGRAM_FULL_BASE + off, 0);
        }
        m.put_u64(PROGRAM + PROGRAM_FULL_BASE, LAYOUT0);
        m.put_u64(PROGRAM + PROGRAM_FULL_BASE + 8, LAYOUT1);
        m.put_u8(PROGRAM + 0x108, 2);
        m.put_u8(PROGRAM + 0x109, 3);
        m.put_u8(PROGRAM + 0x10a, 0xff);
        m.put_u8(PROGRAM + 0x10b, 0xff);
        m.put_u8(PROGRAM + 0x10e, 1);
        m.put_u8(PROGRAM + 0x10f, 2);
        m.put_u8(PROGRAM + 0x111, 0);
        m.put_u8(PROGRAM + 0x113, 0);
        m.put_u64(PROGRAM + PROGRAM_ROOT_SIG, ROOT);
        m.put_u64(PROGRAM + PROGRAM_PSO, PIPE);
        m.put_u32(CTX + CTX_COMPUTE_CONSTANTS, 0x1122_3344);
        m.put_u32(CTX + CTX_COMPUTE_CONSTANTS + 4, 0x5566_7788);

        m.put_u64(BASE as u64 + IMAGE_VIEW_HEAP_RVA, VHEAP);
        m.put_u64(BASE as u64 + IMAGE_SAMPLER_HEAP_RVA, SHEAP);

        m.put_u64(LAYOUT0 + 8, 0);
        m.put_u16(LAYOUT0 + 8, 4);
        m.put_u8(LAYOUT0 + 0x0b, 1);
        m.put_u8(LAYOUT0 + 0x0d, 1);
        m.put_u8(LAYOUT0 + 0x0f, 0);
        m.put_u32(LAYOUT0 + 0x18, (0 << 16) | 3);
        m.put_u32(LAYOUT0 + 0x1c, (2 << 16) | 5);

        m.put_u64(LAYOUT1 + 8, 0);
        m.put_u16(LAYOUT1 + 8, 2);
        m.put_u8(LAYOUT1 + 0x0f, 1);
        m.put_u32(LAYOUT1 + 0x18, (1 << 16) | 7);

        m.put_u16(CTX + 0x6200 + 3 * 2, 0);
        m.put_u64(CTX + 0x40 + 3 * 8, OBJ);
        m.put_u64(CTX + 0x39c0 + 5 * 8, OBJ + 0x100);
        m.put_u16(CTX + 0x70c0 + 7 * 2, 0);
        m.put_u64(CTX + 0x5540 + 7 * 8, OBJ + 0x200);
        m.put_u64(OBJ + 0x18, HANDLE);
        m.put_u64(OBJ + 0x100 + 0x18, HANDLE + 0x20);
        m.put_u64(OBJ + 0x200 + 0x38, HANDLE + 0x40);
        m.put_u32(HANDLE, crate::descriptor::VIEW_TAG);
        m.put_u32(HANDLE + 4, 11);
        m.put_u32(HANDLE + 8, 22);
        m.put_u32(HANDLE + 0x20, crate::descriptor::VIEW_TAG);
        m.put_u32(HANDLE + 0x24, 33);
        m.put_u32(HANDLE + 0x28, 44);
        m.put_u32(HANDLE + 0x40, crate::descriptor::VIEW_TAG);
        m.put_u32(HANDLE + 0x44, 55);
        m.put_u32(HANDLE + 0x48, 66);
        m
    }

    #[test]
    fn reads_multi_table_cbv_and_root_constants() {
        let m = base_scene();
        let d = read_direct_with(&m, CTX, BASE, [8, 4, 1]).expect("multi-table direct payload");
        assert_eq!(d.table_count, 2);
        assert_eq!(d.tables[0].root_index, 2);
        assert_eq!(d.tables[0].count, 2);
        assert_eq!(d.tables[1].root_index, 3);
        assert_eq!(d.tables[1].count, 1);
        assert_eq!(d.const_root_index, 1);
        assert_eq!(d.const_count, 2);
        assert_eq!(&d.constants[..2], &[0x1122_3344, 0x5566_7788]);
        assert_eq!(d.view_count, 3);
        assert_eq!(d.views[0].kind, ViewKind::Srv);
        assert_eq!(d.views[0].handle, HANDLE);
        assert_eq!(d.views[1].kind, ViewKind::Uav);
        assert_eq!(d.views[1].handle, HANDLE + 0x20);
        assert_eq!(d.views[2].kind, ViewKind::Cbv);
        assert_eq!(d.views[2].at, 1);
        assert_eq!(d.views[2].handle, HANDLE + 0x40);
    }

    #[test]
    fn refuses_granular_shape_buckets() {
        let mut m = base_scene();
        m.put_u8(PROGRAM + 0x111, (MOST_ROOT_SRVS as u8) + 1);
        assert_eq!(
            read_direct_with(&m, CTX, BASE, [1, 1, 1]),
            Err(Refusal::ShapeSrv)
        );
        m.put_u8(PROGRAM + 0x111, 0);
        m.put_u8(PROGRAM + 0x113, 1);
        assert_eq!(
            read_direct_with(&m, CTX, BASE, [1, 1, 1]),
            Err(Refusal::ShapeUav)
        );
        m.put_u8(PROGRAM + 0x113, 0);
        m.put_u64(CTX + CTX_TABLE_OVERRIDE, 0x9_5000_0000);
        let d_over = read_direct_with(&m, CTX, BASE, [1, 1, 1]).expect("override handle");
        assert_eq!(d_over.tables[0].override_handle, 0x9_5000_0000);
    }

    #[test]
    fn sync_context_marks_all_active_tables_and_constants() {
        let mut buf = vec![0u8; 0x48000];
        let ctx = buf.as_mut_ptr() as u64;
        let mut d = Direct {
            list: LIST,
            pipeline: 0x999,
            old_pso_cache: 0x111,
            heaps: DirectHeaps::default(),
            groups: [1, 1, 1],
            pending_word: 1u64 << 18,
            merged_dirty: 0x1,
            table_count: 2,
            tables: [DirectTable::default(); MOST_TABLES],
            const_root_index: 1,
            const_count: 2,
            constants: [0; MOST_CONSTANTS],
            root_srv_root_index: 0,
            root_srv_count: 0,
            root_srvs: [0; MOST_ROOT_SRVS],
            view_count: 0,
            views: [DirectView::default(); DIRECT_VIEWS],
        };
        d.tables[0].group = 0;
        d.tables[1].group = 2;
        unsafe { sync_context_after_direct(ctx, &d) };
        unsafe {
            assert_eq!(
                ((ctx + CTX_DIRTY_HI) as *const u64).read_unaligned(),
                (0x1011u64 << 0) | (0x1011u64 << 2) | (1u64 << 17) | (1u64 << 38)
            );
        }
    }

    #[test]
    fn indirect_bufobj_and_ring_offsets_match_ghidra() {
        let mut m = Sparse::default();
        const BUFOBJ: u64 = 0x5_0000_0000;
        const RES: u64 = 0x6_0000_0000;
        const BASE: usize = 0x7_0000_0000;
        m.put_u16(BUFOBJ + BUFOBJ_FLAGS, 0x0000);
        m.put_u32(BUFOBJ + BUFOBJ_BASE_OFFSET, 0x100);
        m.put_u64(BUFOBJ + BUFOBJ_RESOURCE, RES);
        assert_eq!(read_indirect_bufobj_with(&m, BUFOBJ, 24), Ok((RES, 24)));

        m.put_u16(BUFOBJ + BUFOBJ_FLAGS, 0x0040);
        assert_eq!(read_indirect_bufobj_with(&m, BUFOBJ, 24), Ok((RES, 0x100 + 24)));

        m.put_u64(BASE as u64 + IMAGE_INDIRECT_RING_RES_RVA, RES);
        m.put_u64(BASE as u64 + IMAGE_INDIRECT_RING_BASE_RVA, 0xA000_0000);
        assert_eq!(
            read_indirect_ring_with(&m, BASE, 0xA000_0200, 12),
            Ok((RES, 0x20C))
        );
        assert_eq!(
            read_indirect_ring_with(&m, BASE, 0x9FFF_0000, 0),
            Err(Refusal::IndirectArgs)
        );
    }

    #[test]
    fn read_direct_gfx_reads_mesh_tables_constants_and_rejects_state_dirty() {
        let mut m = Sparse::default();
        const LAYOUT: u64 = 0x9_2000_0000;
        for i in 0..PROGRAM_GFX_LEN as u64 {
            m.put_u8(PROGRAM + PROGRAM_GFX_BASE + i, 0);
        }
        for i in 0..8u64 {
            m.put_u8(LAYOUT + 8 + i, 0);
        }
        m.put_u64(BASE as u64 + IMAGE_VIEW_HEAP_RVA, VHEAP);
        m.put_u64(BASE as u64 + IMAGE_SAMPLER_HEAP_RVA, SHEAP);
        m.put_u64(CTX + CTX_LIST, LIST);
        m.put_u64(CTX + CTX_PENDING, 0);
        m.put_u64(CTX + CTX_PSO_CACHE, PIPE);
        m.put_u64(CTX + CTX_GFX_PROGRAM, PROGRAM);
        m.put_u64(CTX + CTX_DIRTY_LO, 0x1);
        m.put_u64(CTX + CTX_TABLE_OVERRIDE, 0);
        m.put_u64(PROGRAM + 0x30, LAYOUT);
        m.put_u8(PROGRAM + 0x50, 0);
        m.put_u8(PROGRAM + 0x51, 0xff);
        m.put_u8(PROGRAM + 0x52, 0xff);
        m.put_u8(PROGRAM + 0x53, 0xff);
        m.put_u8(PROGRAM + 0x56, 1);
        m.put_u8(PROGRAM + 0x57, 2);
        m.put_u32(CTX + CTX_GRAPHICS_CONSTANTS, 0x1122_3344);
        m.put_u32(CTX + CTX_GRAPHICS_CONSTANTS + 4, 0x5566_7788);
        m.put_u16(LAYOUT + 8, 1);
        m.put_u8(LAYOUT + 0x0b, 1);
        m.put_u32(LAYOUT + 0x18, 2);
        m.put_u16(CTX + 0x6200 + 2 * 2, 0);
        m.put_u64(CTX + 0x40 + 2 * 8, OBJ);
        m.put_u64(OBJ + 0x18, HANDLE);

        let d = read_direct_gfx_with(&m, CTX, BASE, [4, 1, 1]).expect("clean gfx tables");
        assert_eq!(d.pipeline, PIPE);
        assert_eq!(d.const_root_index, 1);
        assert_eq!(d.const_count, 2);
        assert_eq!(d.constants[..2], [0x1122_3344, 0x5566_7788]);
        assert_eq!(d.table_count, 1);
        assert_eq!(d.view_count, 1);

        m.put_u64(CTX + CTX_DIRTY_LO, 0);
        assert!(read_direct_gfx_with(&m, CTX, BASE, [1, 1, 1]).is_ok());

        // Null FLAT object slot (object == 0) + inline root SRV at 0xda40
        m.put_u8(PROGRAM + 0x58, 2);
        m.put_u8(PROGRAM + 0x59, 1);
        m.put_u64(CTX + CTX_GFX_ROOT_SRVS, 0xD000_0000);
        m.put_u64(CTX + 0x40 + 2 * 8, 0);
        let d_null = read_direct_gfx_with(&m, CTX, BASE, [1, 1, 1]).expect("null view + root srv");
        assert_eq!(d_null.views[0].handle, 0);
        assert_eq!(d_null.root_srv_root_index, 2);
        assert_eq!(d_null.root_srv_count, 1);
        assert_eq!(d_null.root_srvs[0], 0xD000_0000);

        m.put_u64(CTX + CTX_DIRTY_LO, 1u64 << 16);
        assert_eq!(
            read_direct_gfx_with(&m, CTX, BASE, [1, 1, 1]),
            Err(Refusal::GfxStateDirty)
        );
    }

    #[test]
    fn sync_context_gfx_clears_table_cache_and_marks_recompute() {
        let mut buf = vec![0u8; 0x48000];
        let ctx = buf.as_mut_ptr() as u64;
        unsafe { ((ctx + CTX_GFX_TABLE_CACHE) as *mut u64).write_unaligned(0x1234_5678) };
        let mut d = Direct {
            list: LIST,
            pipeline: PIPE,
            old_pso_cache: PIPE,
            heaps: DirectHeaps::default(),
            groups: [2, 1, 1],
            pending_word: 0x1,
            merged_dirty: 0x1,
            table_count: 1,
            tables: [DirectTable::default(); MOST_TABLES],
            const_root_index: 1,
            const_count: 2,
            constants: [0; MOST_CONSTANTS],
            root_srv_root_index: 0,
            root_srv_count: 1,
            root_srvs: [0; MOST_ROOT_SRVS],
            view_count: 0,
            views: [DirectView::default(); DIRECT_VIEWS],
        };
        d.tables[0].group = 0;
        unsafe { sync_context_after_gfx_direct(ctx, &d) };
        unsafe {
            assert_eq!(
                ((ctx + CTX_GFX_TABLE_CACHE) as *const u64).read_unaligned(),
                0
            );
            assert_eq!(
                ((ctx + CTX_DIRTY_LO) as *const u64).read_unaligned(),
                0x1011 | (1u64 << 36) | (1u64 << 38)
            );
            assert_eq!(
                ((ctx + CTX_DRAW_RAN_FLAG) as *const u8).read_unaligned(),
                1
            );
        }
    }
}
