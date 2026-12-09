//! T3.3 / V37–V40 Direct Seam Compute & Graphics/Mesh Recorder (Stages 4–6):
//! - Uses `descriptor::stage` (`stage::quick` atomic slot lookup + `State::seen` + `stage::take`)
//!   instead of per-table `CreateShaderResourceView` calls, reducing hot-path cost to
//!   ~45 cycles per staged descriptor with zero driver descriptor allocations or ring thrashing.
//! - Supports Compute (`gfx_dispatch`, `gfx_execute_indirect`, `gfx_execute_indirect_v3`) AND
//!   Graphics/Mesh (`gfx_dispatch_mesh`, `gfx_execute_indirect_v9`, `gfx_execute_indirect_v10`),
//!   multi-stage pipelines (`Task`/`Mesh`/`Pixel`), `override_handle` (`ctx+0x32160`), `FLAT` slots
//!   (`0..4` tables), root 32-bit constants (`ctx+0x475a0` / `ctx+0x47a48`), `ConstantView`s,
//!   `USER_GROUP_BASE`, and up to `32` descriptors per command.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};

use larp_shader::emit::{SLOT_SHIFTS, SLOT_STRIDES, SLOT_TABLES, USER_GROUP_BASE};
use larp_shader::{ResourceType, RootType};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_GPU_DESCRIPTOR_HANDLE, ID3D12GraphicsCommandList6, ID3D12PipelineState,
    ID3D12RootSignature,
};
use windows::core::Interface;

use crate::descriptor;
use crate::draw::SeamTableEpoch;
use crate::host::HostList;
use crate::object::This;
use crate::pipeline::host::HostPipeline;
use crate::seam_read::{Direct, DirectView, MOST_ROOT_SRVS, MOST_TABLES, Refusal, ViewKind};

pub(crate) const MOST_DWORDS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PipeOp {
    Table { table_idx: usize, word_index: usize },
    Constant { dword: usize, word_index: usize },
    Zero { word_index: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RootSrvBind {
    pub(crate) ctx_slot: usize,
    pub(crate) param: u32,
    pub(crate) biased: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StageSpec {
    pub(crate) user_data: Option<(u32, usize, Vec<PipeOp>)>,
    pub(crate) tables_param: Option<u32>,
    pub(crate) shifts_param: Option<u32>,
    pub(crate) strides_param: Option<u32>,
    pub(crate) root_srvs: Vec<RootSrvBind>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PipeSpec {
    pub(crate) stages: Vec<StageSpec>,
    pub(crate) table_reaches: [usize; MOST_TABLES],
    pub(crate) named_kinds: [Vec<Option<ResourceType>>; MOST_TABLES],
    pub(crate) needs_tables: bool,
    pub(crate) needs_shifts: bool,
    pub(crate) needs_strides: bool,
}

pub(crate) struct TableCheck {
    pub(crate) slot: u8,
    pub(crate) indexed_empty: bool,
    pub(crate) half_dwords_empty: bool,
    pub(crate) named: Vec<Option<ResourceType>>,
}

pub(crate) struct StageParts {
    pub(crate) quad: bool,
    pub(crate) words: Vec<(RootType, u8, u32, u32)>,
    pub(crate) user_data: Option<(u32, u32)>,
    pub(crate) root_srvs: Vec<(u8, u32, bool)>,
    pub(crate) root_cbvs: usize,
    pub(crate) root_uavs: usize,
    pub(crate) lists: bool,
    pub(crate) memory: bool,
    pub(crate) structures: bool,
    pub(crate) walks_listed: bool,
    pub(crate) heap_structures: bool,
    pub(crate) has_half_views: bool,
    pub(crate) tables: Vec<TableCheck>,
}

pub(crate) struct PipeParts {
    pub(crate) compute: bool,
    pub(crate) mesh: bool,
    pub(crate) rects: bool,
    pub(crate) slots: u32,
    pub(crate) stages: Vec<StageParts>,
    pub(crate) is_builder_or_skipped: bool,
}

impl PipeSpec {
    pub(crate) fn check(
        parts: &PipeParts,
        expected_compute: bool,
        table_roots: &[u32],
        const_root: u32,
        const_count: u8,
        root_srv_root: u32,
        root_srv_count: u8,
    ) -> Result<Self, &'static str> {
        if parts.is_builder_or_skipped {
            return Err("builder or skipped pipeline");
        }
        if parts.compute != expected_compute || parts.stages.is_empty() {
            return Err("pipeline kind/stages mismatch");
        }
        if expected_compute {
            if parts.stages.len() != 1 {
                return Err("not a single compute stage");
            }
        } else {
            if !parts.mesh {
                return Err("not a mesh pipeline");
            }
            if parts.slots != 0 || parts.rects {
                return Err("has input slots or rectangle geometry");
            }
        }

        let mut table_reaches = [0usize; MOST_TABLES];
        let mut named_kinds: [Vec<Option<ResourceType>>; MOST_TABLES] = Default::default();
        let mut stages = Vec::with_capacity(parts.stages.len());
        let mut needs_tables = false;
        let mut needs_shifts = false;
        let mut needs_strides = false;

        for st in &parts.stages {
            if st.quad {
                return Err("uses quad mask");
            }
            if st.root_cbvs != 0 || st.root_uavs != 0 {
                return Err("has root CBVs or UAVs");
            }
            if st.memory || st.structures || st.walks_listed || st.heap_structures {
                return Err("uses memory or RT structures");
            }
            if st.has_half_views {
                return Err("uses half-view twins");
            }

            let user_data = match st.user_data {
                Some((param, dwords)) => {
                    let dwords = dwords as usize;
                    if dwords == 0 || dwords > MOST_DWORDS {
                        return Err("user-data constants out of bounds");
                    }
                    let mut ops = Vec::with_capacity(st.words.len());
                    for &(root_type, slot, index, dword) in &st.words {
                        let word_index = index as usize;
                        if word_index >= dwords {
                            return Err("user-data index past parameter size");
                        }
                        match root_type {
                            RootType::Table => {
                                let Some(table_idx) =
                                    table_roots.iter().position(|&r| r == u32::from(slot))
                                else {
                                    return Err("user-data table slot not active");
                                };
                                ops.push(PipeOp::Table {
                                    table_idx,
                                    word_index,
                                });
                            }
                            RootType::Constants => {
                                if u32::from(slot) != const_root || dword >= u32::from(const_count) {
                                    return Err("user-data constant slot/dword mismatch");
                                }
                                ops.push(PipeOp::Constant {
                                    dword: dword as usize,
                                    word_index,
                                });
                            }
                            RootType::Other(USER_GROUP_BASE) => {
                                ops.push(PipeOp::Zero { word_index });
                            }
                            _ => return Err("unsupported user-data root type"),
                        }
                    }
                    Some((param, dwords, ops))
                }
                None => {
                    if !st.words.is_empty() {
                        return Err("missing user-data constant parameter");
                    }
                    None
                }
            };

            for tp in &st.tables {
                if !tp.indexed_empty || !tp.half_dwords_empty {
                    return Err("unsupported indexed or half table plan");
                }
                let Some(table_idx) = table_roots.iter().position(|&r| r == u32::from(tp.slot))
                else {
                    return Err("table plan references inactive root slot");
                };
                if tp.named.iter().flatten().any(|k| *k == ResourceType::Sampler) {
                    return Err("table plan reads samplers");
                }
                table_reaches[table_idx] = table_reaches[table_idx].max(tp.named.len());
                if named_kinds[table_idx].len() < tp.named.len() {
                    named_kinds[table_idx].resize(tp.named.len(), None);
                }
                for (i, &opt_k) in tp.named.iter().enumerate() {
                    if let Some(k) = opt_k {
                        if let Some(prev) = named_kinds[table_idx][i]
                            && prev != k
                        {
                            return Err("conflicting table view kinds across stages");
                        }
                        named_kinds[table_idx][i] = Some(k);
                    }
                }
            }

            let mut tables_param = None;
            let mut shifts_param = None;
            let mut strides_param = None;
            let mut root_srvs = Vec::new();
            for &(srv_slot, srv_param, biased) in &st.root_srvs {
                if srv_slot == SLOT_TABLES {
                    if tables_param.replace(srv_param).is_some() {
                        return Err("duplicate SLOT_TABLES SRV");
                    }
                } else if srv_slot == SLOT_SHIFTS {
                    if shifts_param.replace(srv_param).is_some() {
                        return Err("duplicate SLOT_SHIFTS SRV");
                    }
                } else if srv_slot == SLOT_STRIDES {
                    if strides_param.replace(srv_param).is_some() {
                        return Err("duplicate SLOT_STRIDES SRV");
                    }
                } else if srv_slot < 248 {
                    let ctx_slot = usize::from(srv_slot)
                        .checked_sub(root_srv_root as usize)
                        .filter(|&i| i < usize::from(root_srv_count))
                        .unwrap_or(usize::MAX);
                    root_srvs.push(RootSrvBind {
                        ctx_slot,
                        param: srv_param,
                        biased,
                    });
                } else {
                    return Err("unsupported root SRV");
                }
            }
            if st.lists && tables_param.is_none() {
                return Err("shader does not use SLOT_TABLES");
            }
            if !st.lists {
                tables_param = None;
            }
            needs_tables |= tables_param.is_some();
            needs_shifts |= shifts_param.is_some();
            needs_strides |= strides_param.is_some();
            stages.push(StageSpec {
                user_data,
                tables_param,
                shifts_param,
                strides_param,
                root_srvs,
            });
        }

        if expected_compute && !needs_tables {
            return Err("shader does not use SLOT_TABLES");
        }

        Ok(Self {
            stages,
            table_reaches,
            named_kinds,
            needs_tables,
            needs_shifts,
            needs_strides,
        })
    }
}

struct Pipe {
    title: usize,
    compute: bool,
    table_roots: [u32; MOST_TABLES],
    table_count: u8,
    const_root: u32,
    const_count: u8,
    root_srv_root: u32,
    root_srv_count: u8,
    spec: PipeSpec,
    pso: ID3D12PipelineState,
    root: ID3D12RootSignature,
    stores: bool,
    has_group_base: bool,
    name: &'static str,
}

const MAX_CACHED_TABLES: usize = 16;

struct CachedTableBatch {
    epoch: SeamTableEpoch,
    null_slot: u32,
    table_count: usize,
    reaches: [usize; MOST_TABLES],
    lens: [u32; MOST_TABLES],
    views: Vec<DirectView>,
    word_starts: [usize; MOST_TABLES],
    gpu_ptr: u64,
    base_offset: u64,
}

struct SeamScratch {
    all_words: Vec<u32>,
    word_starts: [usize; MOST_TABLES],
    table_cache: Vec<CachedTableBatch>,
    cache_next: usize,
}

impl SeamScratch {
    const fn new() -> Self {
        Self {
            all_words: Vec::new(),
            word_starts: [0; MOST_TABLES],
            table_cache: Vec::new(),
            cache_next: 0,
        }
    }
}

thread_local! {
    /// V37: per-thread shape & pipeline cache avoiding mutex locks and shader plan scans.
    static PIPES: RefCell<Vec<Pipe>> = const { RefCell::new(Vec::new()) };
    static LANDED: Cell<bool> = const { Cell::new(false) };
    static SCRATCH: RefCell<SeamScratch> = const { RefCell::new(SeamScratch::new()) };
}

fn parts_of(host: &HostPipeline, title: usize) -> PipeParts {
    let builder_or_skipped =
        crate::pipeline::is_builder(title as This) || crate::pipeline::is_skipped(title as This);
    let stages = host
        .stages
        .iter()
        .map(|stage| {
            let t = stage.translated();
            StageParts {
                quad: stage.quad,
                words: t
                    .host
                    .user_data
                    .iter()
                    .map(|u| (u.root, u.slot, u.index, u.dword))
                    .collect(),
                user_data: stage.user_data,
                root_srvs: stage
                    .root_srvs
                    .iter()
                    .map(|&(slot, param)| (slot, param, stage.plan.biased(slot)))
                    .collect(),
                root_cbvs: stage.root_cbvs.len(),
                root_uavs: stage.root_uavs.len(),
                lists: stage.plan.lists,
                memory: stage.plan.memory,
                structures: stage.plan.structures,
                walks_listed: stage.walks_listed,
                heap_structures: stage.heap_structures,
                has_half_views: !t.host.half_views.is_empty(),
                tables: stage
                    .plan
                    .tables
                    .iter()
                    .map(|tp| TableCheck {
                        slot: tp.slot,
                        indexed_empty: tp.indexed.is_empty(),
                        half_dwords_empty: tp.half_dwords.is_empty(),
                        named: tp.named.clone(),
                    })
                    .collect(),
            }
        })
        .collect();
    PipeParts {
        compute: host.compute,
        mesh: host.mesh,
        rects: host.rects,
        slots: host.slots,
        stages,
        is_builder_or_skipped: builder_or_skipped,
    }
}

enum PipeLookup {
    Hit(usize),
    Making,
    Odd(&'static str),
}

impl Pipe {
    fn find(pipes: &mut Vec<Pipe>, title: usize, d: &Direct, compute: bool) -> PipeLookup {
        let mut table_roots = [0u32; MOST_TABLES];
        for (i, t) in d.tables[..usize::from(d.table_count)].iter().enumerate() {
            table_roots[i] = t.root_index;
        }
        if let Some(idx) = pipes.iter().position(|p| {
            p.title == title
                && p.compute == compute
                && p.table_count == d.table_count
                && p.table_roots[..usize::from(p.table_count)]
                    == table_roots[..usize::from(d.table_count)]
                && p.const_root == d.const_root_index
                && p.const_count == d.const_count
                && p.root_srv_root == d.root_srv_root_index
                && p.root_srv_count == d.root_srv_count
        }) {
            return PipeLookup::Hit(idx);
        }
        let Some(host) = crate::pipeline::host_pipeline(title as This) else {
            return PipeLookup::Making;
        };
        let parts = parts_of(host, title);
        let spec = match PipeSpec::check(
            &parts,
            compute,
            &table_roots[..usize::from(d.table_count)],
            d.const_root_index,
            d.const_count,
            d.root_srv_root_index,
            d.root_srv_count,
        ) {
            Ok(spec) => spec,
            Err(why) => return PipeLookup::Odd(why),
        };
        let stores = host.stages.iter().any(|s| s.translated().stores);
        let has_group_base = crate::draw::group_base(host).is_some();
        let name: &'static str = Box::leak(host.name.clone().into_boxed_str());
        let idx = pipes.len();
        pipes.push(Pipe {
            title,
            compute,
            table_roots,
            table_count: d.table_count,
            const_root: d.const_root_index,
            const_count: d.const_count,
            root_srv_root: d.root_srv_root_index,
            root_srv_count: d.root_srv_count,
            spec,
            pso: host.pso.clone(),
            root: host.root.clone(),
            stores,
            has_group_base,
            name,
        });
        PipeLookup::Hit(idx)
    }
}

pub(crate) fn landed() -> bool {
    LANDED.with(Cell::get)
}

pub(crate) fn checked(res: Result<(), Refusal>) -> Result<(), Refusal> {
    match res {
        Ok(()) if !landed() => Err(Refusal::Lost),
        other => other,
    }
}

/// Records `d` straight onto the open `HostList` backing `d.list`.
pub(crate) fn dispatch(d: &Direct) -> Result<(), Refusal> {
    LANDED.with(|l| l.set(false));
    crate::list::with_recording(d.list as This, |list, state| {
        state.seam_record_cmd(list, d, CmdMode::Compute { indirect_arg_addr: None })
    })
    .unwrap_or(Err(Refusal::ListClosed))
}

/// Records an indirect compute dispatch (`ExecuteIndirect` stride 12, count 1)
/// directly onto the open `HostList` backing `d.list`.
pub(crate) fn execute_indirect_compute(d: &Direct, arg_addr: u64) -> Result<(), Refusal> {
    LANDED.with(|l| l.set(false));
    crate::list::with_recording(d.list as This, |list, state| {
        state.seam_record_cmd(
            list,
            d,
            CmdMode::Compute {
                indirect_arg_addr: Some(arg_addr),
            },
        )
    })
    .unwrap_or(Err(Refusal::ListClosed))
}

/// Records a direct mesh dispatch (`DispatchMesh(x, 1, 1)`) onto `d.list`.
pub(crate) fn dispatch_mesh(d: &Direct) -> Result<(), Refusal> {
    LANDED.with(|l| l.set(false));
    crate::list::with_recording(d.list as This, |list, state| {
        state.seam_record_cmd(list, d, CmdMode::Mesh { indirect_arg_addr: None })
    })
    .unwrap_or(Err(Refusal::ListClosed))
}

/// Records an indirect mesh dispatch (`ExecuteIndirect` DISPATCH_MESH stride 12, count 1).
pub(crate) fn execute_indirect_mesh(d: &Direct, arg_addr: u64) -> Result<(), Refusal> {
    LANDED.with(|l| l.set(false));
    crate::list::with_recording(d.list as This, |list, state| {
        state.seam_record_cmd(
            list,
            d,
            CmdMode::Mesh {
                indirect_arg_addr: Some(arg_addr),
            },
        )
    })
    .unwrap_or(Err(Refusal::ListClosed))
}

#[derive(Clone, Copy)]
enum CmdMode {
    Compute { indirect_arg_addr: Option<u64> },
    Mesh { indirect_arg_addr: Option<u64> },
}

impl CmdMode {
    const fn is_compute(self) -> bool {
        matches!(self, Self::Compute { .. })
    }

    const fn indirect_addr(self) -> Option<u64> {
        match self {
            Self::Compute { indirect_arg_addr } | Self::Mesh { indirect_arg_addr } => {
                indirect_arg_addr
            }
        }
    }
}

#[inline(always)]
fn resource_kind(vk: ViewKind) -> ResourceType {
    match vk {
        ViewKind::Srv => ResourceType::Srv,
        ViewKind::Uav => ResourceType::Uav,
        ViewKind::Cbv => ResourceType::Cbv,
    }
}

impl crate::draw::State {
    fn seam_record_cmd(
        &mut self,
        list: &HostList,
        d: &Direct,
        mode: CmdMode,
    ) -> Result<(), Refusal> {
        let is_compute = mode.is_compute();
        if !is_compute && !self.seam_can_gfx_direct(list, d.pipeline as usize)? {
            LANDED.with(|l| l.set(true));
            return Ok(());
        }

        let views_heap_this = d.heaps.views as This;
        let samplers_heap_this = d.heaps.samplers as This;
        if views_heap_this.is_null() || samplers_heap_this.is_null() {
            return Err(Refusal::RecordFailed("null descriptor heap"));
        }
        if !descriptor::is_live_shader_heap(views_heap_this as usize)
            || !descriptor::is_live_shader_heap(samplers_heap_this as usize)
        {
            return Err(Refusal::RecordFailed("heap not live shader heap"));
        }
        let views_heap = descriptor::heap(views_heap_this);
        let samplers_heap = descriptor::heap(samplers_heap_this);
        if views_heap.samplers() || !samplers_heap.samplers() {
            return Err(Refusal::RecordFailed("descriptor heap kind mismatch"));
        }
        let host_views = views_heap
            .host()
            .ok_or(Refusal::RecordFailed("view heap missing host heap"))?;
        let host_samplers = samplers_heap
            .host()
            .ok_or(Refusal::RecordFailed("sampler heap missing host heap"))?;
        let heap_key = std::ptr::from_ref(views_heap) as usize;
        let null_slot = host_views.title_null();

        PIPES.with_borrow_mut(|pipes| {
            let pipe = match Pipe::find(pipes, d.pipeline as usize, d, is_compute) {
                PipeLookup::Hit(i) => &pipes[i],
                PipeLookup::Making => return Err(Refusal::PipelineMaking),
                PipeLookup::Odd(why) => return Err(Refusal::PipelineOdd(why)),
            };

            if pipe.spec.needs_tables && d.table_count == 0 {
                return Err(Refusal::ShapeNoTables);
            }

            let indirect = match mode.indirect_addr() {
                Some(arg_addr) => {
                    if is_compute && pipe.has_group_base {
                        return Err(Refusal::IndirectSplit);
                    }
                    let sig_kind = if is_compute { 2 } else { 10 };
                    let signature =
                        crate::draw::host_signature(sig_kind, 12).ok_or(Refusal::IndirectArgs)?;
                    let args = self
                        .seam_indirect_shadow(arg_addr)
                        .ok_or(Refusal::IndirectArgs)?;
                    Some((arg_addr, args, signature))
                }
                None => None,
            };

            let list6 = if !is_compute && indirect.is_none() {
                Some(
                    list.list
                        .cast::<ID3D12GraphicsCommandList6>()
                        .map_err(|_| Refusal::RecordFailed("list6 unavailable"))?,
                )
            } else {
                None
            };

            let shifts_gpu = if pipe.spec.needs_shifts {
                Some(
                    host_views
                        .shifts_gpu()
                        .ok_or(Refusal::RecordFailed("host heap missing shifts table"))?,
                )
            } else {
                None
            };

            SCRATCH.with_borrow_mut(|scratch| {
                let mut table_gpu_handle: Option<D3D12_GPU_DESCRIPTOR_HANDLE> = None;
                let mut base_offset = 0u64;

                if pipe.spec.needs_tables {
                    let (staged_here, epoch) =
                        self.seam_begin_stage(list, host_views, heap_key, pipe.stores);

                    let table_slice = &d.tables[..usize::from(d.table_count)];
                    let all_flat = table_slice.iter().all(|dt| dt.override_handle == 0);
                    let tc = table_slice.len();
                    let mut lens = [0u32; MOST_TABLES];
                    for (i, dt) in table_slice.iter().enumerate() {
                        lens[i] = dt.len;
                    }
                    let views_slice = &d.views[..usize::from(d.view_count)];

                    let cached_hit = if all_flat {
                        scratch.table_cache.iter().rev().find(|c| {
                            c.epoch == epoch
                                && c.null_slot == null_slot
                                && c.table_count == tc
                                && c.reaches[..tc] == pipe.spec.table_reaches[..tc]
                                && c.lens[..tc] == lens[..tc]
                                && c.views.as_slice() == views_slice
                        })
                    } else {
                        None
                    };

                    if let Some(hit) = cached_hit {
                        scratch.word_starts = hit.word_starts;
                        table_gpu_handle = Some(D3D12_GPU_DESCRIPTOR_HANDLE { ptr: hit.gpu_ptr });
                        base_offset = hit.base_offset;
                        self.seam_end_stage();
                    } else {
                        scratch.all_words.clear();
                        let mut cacheable = all_flat;

                        let res: Result<(), Refusal> = (|| {
                            for (ti, dt) in table_slice.iter().enumerate() {
                                let reach = pipe.spec.table_reaches[ti];
                                let word_start = scratch.all_words.len();
                                scratch.word_starts[ti] = word_start;

                                if dt.override_handle != 0 {
                                    cacheable = false;
                                    if views_heap.index(dt.override_handle).is_none() {
                                        return Err(Refusal::ShapeOverride);
                                    }
                                    let named = &pipe.spec.named_kinds[ti];
                                    let list_len = named.len().max(reach);
                                    if list_len == 0 {
                                        return Err(Refusal::Layout);
                                    }
                                    scratch.all_words.resize(word_start + list_len, null_slot);
                                    let avail = ((views_heap
                                        .end()
                                        .saturating_sub(dt.override_handle))
                                        / 32) as usize;
                                    let scan_len = named.len().min(avail);
                                    for (k, &opt_rk) in named[..scan_len].iter().enumerate() {
                                        let Some(rk) = opt_rk else {
                                            continue;
                                        };
                                        let handle = dt.override_handle + (k as u64) * 32;
                                        let (word, _) = self
                                            .seam_resolve_handle(
                                                list,
                                                host_views,
                                                heap_key,
                                                staged_here,
                                                handle,
                                                rk,
                                            )
                                            .ok_or(Refusal::RecordFailed(
                                                "staged/single slot exhausted",
                                            ))?;
                                        scratch.all_words[word_start + k] = word;
                                    }
                                } else {
                                    let start = usize::from(dt.start);
                                    let end = start + usize::from(dt.count);
                                    let group_views =
                                        d.views.get(start..end).ok_or(Refusal::TooManyViews)?;
                                    let list_len = (dt.len as usize).max(reach);
                                    if list_len == 0 {
                                        return Err(Refusal::Layout);
                                    }
                                    scratch.all_words.resize(word_start + list_len, null_slot);
                                    for &v in group_views {
                                        if usize::from(v.at) >= list_len {
                                            return Err(Refusal::Layout);
                                        }
                                        let word = if v.handle == 0 {
                                            null_slot
                                        } else {
                                            let (w, ok_cache) = self
                                                .seam_resolve_handle(
                                                    list,
                                                    host_views,
                                                    heap_key,
                                                    staged_here,
                                                    v.handle,
                                                    resource_kind(v.kind),
                                                )
                                                .ok_or(Refusal::RecordFailed(
                                                    "staged/single slot exhausted",
                                                ))?;
                                            cacheable &= ok_cache;
                                            w
                                        };
                                        scratch.all_words[word_start + usize::from(v.at)] = word;
                                    }
                                }
                            }
                            Ok(())
                        })();
                        self.seam_end_stage();
                        res?;

                        let (ptr, off) = self
                            .seam_put_list(list, heap_key, host_views, &scratch.all_words)
                            .ok_or(Refusal::RecordFailed("no scratch memory for table list"))?;
                        table_gpu_handle = Some(D3D12_GPU_DESCRIPTOR_HANDLE { ptr });
                        base_offset = off;

                        if cacheable {
                            let entry = CachedTableBatch {
                                epoch,
                                null_slot,
                                table_count: tc,
                                reaches: pipe.spec.table_reaches,
                                lens,
                                views: views_slice.to_vec(),
                                word_starts: scratch.word_starts,
                                gpu_ptr: ptr,
                                base_offset: off,
                            };
                            if scratch.table_cache.len() < MAX_CACHED_TABLES {
                                scratch.table_cache.push(entry);
                            } else {
                                let slot = scratch.cache_next % MAX_CACHED_TABLES;
                                scratch.table_cache[slot] = entry;
                                scratch.cache_next = slot + 1;
                            }
                        }
                    }
                }

                let mut resolved_srvs = [(0u32, 0u64); MOST_ROOT_SRVS * 3];
                let mut resolved_srv_len = 0usize;
                for stage in &pipe.spec.stages {
                    for bind in &stage.root_srvs {
                        let addr = d.root_srvs.get(bind.ctx_slot).copied().unwrap_or(0);
                        let gpu = self
                            .seam_resolve_root_srv(list, addr, bind.biased)
                            .ok_or(Refusal::RecordFailed("no zero root srv buffer"))?;
                        if resolved_srv_len >= resolved_srvs.len() {
                            return Err(Refusal::ShapeSrv);
                        }
                        resolved_srvs[resolved_srv_len] = (bind.param, gpu);
                        resolved_srv_len += 1;
                    }
                }

                if let Some((arg_addr, args, _)) = &indirect {
                    args.refresh(
                        list,
                        *arg_addr,
                        12,
                        crate::askwhy::Ask::sized(crate::askwhy::Who::Indirect, 12),
                    );
                }

                crate::cardzones::mark(list, pipe.pso.as_raw() as u64, || {
                    Cow::Borrowed(pipe.name)
                });

                self.seam_prepare_bind(
                    list,
                    [d.heaps.views as usize, d.heaps.samplers as usize],
                    [
                        Some(host_views.heap.clone()),
                        Some(host_samplers.heap.clone()),
                    ],
                    &pipe.pso,
                    &pipe.root,
                    pipe.name,
                    is_compute,
                );

                let strides_gpu = if pipe.spec.needs_strides {
                    self.seam_heap_buffers(list)
                } else {
                    None
                };

                // SAFETY: open host list with descriptor heaps & compute/graphics root signature bound.
                unsafe {
                    for &(param, gpu) in &resolved_srvs[..resolved_srv_len] {
                        if is_compute {
                            list.list.SetComputeRootShaderResourceView(param, gpu);
                        } else {
                            list.list.SetGraphicsRootShaderResourceView(param, gpu);
                        }
                    }
                    for stage in &pipe.spec.stages {
                        if let Some(tp) = stage.tables_param
                            && let Some(gpu_handle) = table_gpu_handle
                        {
                            if is_compute {
                                list.list.SetComputeRootDescriptorTable(tp, gpu_handle);
                            } else {
                                list.list.SetGraphicsRootDescriptorTable(tp, gpu_handle);
                            }
                        }
                        if let Some(sp) = stage.shifts_param
                            && let Some(gpu) = shifts_gpu
                        {
                            if is_compute {
                                list.list.SetComputeRootShaderResourceView(sp, gpu);
                            } else {
                                list.list.SetGraphicsRootShaderResourceView(sp, gpu);
                            }
                        }
                        if let Some(stp) = stage.strides_param
                            && let Some(gpu) = strides_gpu
                        {
                            if is_compute {
                                list.list.SetComputeRootShaderResourceView(stp, gpu);
                            } else {
                                list.list.SetGraphicsRootShaderResourceView(stp, gpu);
                            }
                        }
                        if let Some((param, dwords, ops)) = &stage.user_data {
                            let mut words = [0u32; MOST_DWORDS];
                            for &op in ops {
                                match op {
                                    PipeOp::Table {
                                        table_idx,
                                        word_index,
                                    } => {
                                        let byte_off = base_offset
                                            + (scratch.word_starts[table_idx] as u64) * 4;
                                        words[word_index] = (byte_off * 8) as u32;
                                    }
                                    PipeOp::Constant { dword, word_index } => {
                                        words[word_index] = d.constants[dword];
                                    }
                                    PipeOp::Zero { word_index } => {
                                        words[word_index] = 0;
                                    }
                                }
                            }
                            if is_compute {
                                list.list.SetComputeRoot32BitConstants(
                                    *param,
                                    *dwords as u32,
                                    words.as_ptr().cast(),
                                    0,
                                );
                            } else {
                                list.list.SetGraphicsRoot32BitConstants(
                                    *param,
                                    *dwords as u32,
                                    words.as_ptr().cast(),
                                    0,
                                );
                            }
                        }
                    }

                    if let Some((arg_addr, args, signature)) = &indirect {
                        list.list.ExecuteIndirect(
                            signature,
                            1,
                            &args.buffer,
                            args.offset(*arg_addr),
                            None,
                            0,
                        );
                    } else if is_compute {
                        let [x, y, z] = d.groups;
                        list.list.Dispatch(x, y, z);
                    } else if let Some(l6) = list6 {
                        let x = d.groups[0].min(65_535);
                        l6.DispatchMesh(x, 1, 1);
                    }
                }

                if is_compute {
                    self.seam_finish_dispatch();
                } else {
                    self.seam_finish_draw(list);
                }
                LANDED.with(|l| l.set(true));
                Ok(())
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn multi_parts() -> PipeParts {
        PipeParts {
            compute: true,
            mesh: false,
            rects: false,
            slots: 0,
            stages: vec![StageParts {
                quad: false,
                words: vec![
                    (RootType::Table, 2, 0, 0),
                    (RootType::Table, 3, 1, 0),
                    (RootType::Constants, 1, 2, 0),
                    (RootType::Constants, 1, 3, 1),
                    (RootType::Other(USER_GROUP_BASE), 0, 4, 0),
                ],
                user_data: Some((0, 5)),
                root_srvs: vec![(SLOT_TABLES, 1, false), (SLOT_SHIFTS, 2, false)],
                root_cbvs: 0,
                root_uavs: 0,
                lists: true,
                memory: false,
                structures: false,
                walks_listed: false,
                heap_structures: false,
                has_half_views: false,
                tables: vec![
                    TableCheck {
                        slot: 2,
                        indexed_empty: true,
                        half_dwords_empty: true,
                        named: vec![Some(ResourceType::Srv), Some(ResourceType::Uav)],
                    },
                    TableCheck {
                        slot: 3,
                        indexed_empty: true,
                        half_dwords_empty: true,
                        named: vec![Some(ResourceType::Cbv), None],
                    },
                ],
            }],
            is_builder_or_skipped: false,
        }
    }

    fn mesh_pixel_parts() -> PipeParts {
        PipeParts {
            compute: false,
            mesh: true,
            rects: false,
            slots: 0,
            stages: vec![
                StageParts {
                    quad: false,
                    words: vec![(RootType::Table, 0, 0, 0), (RootType::Constants, 1, 1, 0)],
                    user_data: Some((0, 2)),
                    root_srvs: vec![
                        (SLOT_TABLES, 1, false),
                        (SLOT_SHIFTS, 2, false),
                        (SLOT_STRIDES, 5, false),
                        (0, 3, true),
                    ],
                    root_cbvs: 0,
                    root_uavs: 0,
                    lists: true,
                    memory: false,
                    structures: false,
                    walks_listed: false,
                    heap_structures: false,
                    has_half_views: false,
                    tables: vec![TableCheck {
                        slot: 0,
                        indexed_empty: true,
                        half_dwords_empty: true,
                        named: vec![Some(ResourceType::Srv)],
                    }],
                },
                StageParts {
                    quad: false,
                    words: vec![(RootType::Table, 0, 0, 0), (RootType::Table, 2, 1, 0)],
                    user_data: Some((3, 2)),
                    root_srvs: vec![(SLOT_TABLES, 4, false)],
                    root_cbvs: 0,
                    root_uavs: 0,
                    lists: true,
                    memory: false,
                    structures: false,
                    walks_listed: false,
                    heap_structures: false,
                    has_half_views: false,
                    tables: vec![TableCheck {
                        slot: 2,
                        indexed_empty: true,
                        half_dwords_empty: true,
                        named: vec![None, Some(ResourceType::Cbv)],
                    }],
                },
            ],
            is_builder_or_skipped: false,
        }
    }

    #[test]
    fn pipe_spec_supports_multi_tables_cbvs_constants_and_group_base() {
        let ok = PipeSpec::check(&multi_parts(), true, &[2, 3], 1, 2, 0, 0)
            .expect("multi-table + constants compute shape");
        assert!(ok.needs_tables);
        assert!(ok.needs_shifts);
        assert_eq!(ok.table_reaches[0], 2);
        assert_eq!(ok.table_reaches[1], 2);
        let st = &ok.stages[0];
        let (param, dwords, ops) = st.user_data.as_ref().expect("user_data");
        assert_eq!(*param, 0);
        assert_eq!(*dwords, 5);
        assert_eq!(ops.len(), 5);
        assert_eq!(ops[4], PipeOp::Zero { word_index: 4 });

        assert!(PipeSpec::check(&multi_parts(), true, &[2, 3], 1, 1, 0, 0).is_err());
        assert!(PipeSpec::check(&multi_parts(), true, &[2], 1, 2, 0, 0).is_err());
    }

    #[test]
    fn pipe_spec_supports_multistage_mesh_plus_pixel() {
        let ok = PipeSpec::check(&mesh_pixel_parts(), false, &[0, 2], 1, 1, 0, 1)
            .expect("mesh + pixel multi-stage shape");
        assert_eq!(ok.stages.len(), 2);
        assert!(ok.needs_tables);
        assert!(ok.needs_shifts);
        assert!(ok.needs_strides);
        assert_eq!(ok.table_reaches[0], 1);
        assert_eq!(ok.table_reaches[1], 2);
        assert_eq!(ok.stages[0].tables_param, Some(1));
        assert_eq!(ok.stages[0].strides_param, Some(5));
        assert_eq!(
            ok.stages[0].root_srvs,
            vec![RootSrvBind {
                ctx_slot: 0,
                param: 3,
                biased: true,
            }]
        );
        assert_eq!(ok.stages[1].tables_param, Some(4));
        assert_eq!(ok.stages[1].shifts_param, None);
    }
}
