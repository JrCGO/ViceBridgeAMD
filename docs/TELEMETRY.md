# Plano de Telemetria Opt-In Mínima (`T2.1`)

**Data:** 2026-12-08  
**Objetivo:** Obter visibilidade real, de baixíssimo impacto e reproduzível na **AMD Radeon RX 6800 XT (16 GB VRAM, RDNA 2)** e **Ryzen 5 7600 (Zen 4, 32 GB RAM)** antes de executar otimizações de GPU, memória ou shaders.

---

## 1. Contadores Disponíveis na Máquina e no Workspace

### 1.1 Já existentes no ViceBridgeAMD (confirmado no código)
- **Frametime / Pacing (`crates/larp-gpu/src/host.rs`, ativo em release a cada 5 s):** min, P50 (mediana), P95, P99, max entre `Present`s, além de delta quadro-a-quadro (P50, P95, max), FPS médio, CPU preparing ms, GPU ms estimado e draws/frame.
- **GPU Timestamps por pipeline/dispatch (`crates/larp-gpu/src/cardzones.rs`, opt-in `LARP_CARD_TIMES=1`):** usa `D3D12_QUERY_TYPE_TIMESTAMP` em `graphics` e `compute` (nunca em `copy`, por compatibilidade). Mede ms/frame, stretches/frame, longest ms por shader/pipeline (top-40) e tempo de espera entre listas (`behind` copy/compute/relay) + custo da própria leitura de timestamps (`PROBE_EVERY`).
- **Contabilidade de VRAM/RAM em 13 pools (`crates/larp-gpu/src/hostmem.rs` + `cardmem.rs`):** atomics sem lock (`BYTES[13][2]`, `HEAPS[2]`, `IN_HEAPS[2]`, D3D12MA `texheap::bytes`, DXGI `QueryVideoMemoryInfo` Local + NonLocal, `wcdemand::figures`). **Porém hoje bloqueado por `if !tracing::enabled!(DEBUG) { return; }`.**
- **Memória do processo (`crates/larp-gpu/src/host.rs:1635-1688`):** `K32GetProcessMemoryInfo` (`PROCESS_MEMORY_COUNTERS_EX2`):
  - `private_resident()` retorna `PrivateWorkingSetSize` (impresso em `shadow.rs`).
  - `private_bytes()` retorna `PagefileUsage` (**Private Commit**), mas hoje só compila em `#[cfg(feature = "diagnostics")]`!

### 1.2 Lacunas fechadas por `T2.1` (`tdr.rs`, `v20.rs`, `m25.rs`)

| Módulo | Flags & Default | O que mede / registra | Frequência & Unidades | Custo com flag OFF | Custo esperado com flag ON |
|---|---|---|---|---|---|
| **`tdr.rs`** | Sempre no boot (somente leitura do registro) | Lê `HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers`: `TdrLevel`, `TdrDelay`, `TdrDdiDelay`. Emite `WARN` se `TdrLevel` for 0 ou 1. **Nunca altera o registro.** | 1 vez na criação do device D3D12 (ms/s). | **0** em gameplay (~0,1 ms único no boot). | ~0,1 ms único no boot. |
| **`v20.rs`** | `LARP_V20_STATS=1` (**default OFF**) | Abre o gate de `hostmem::second()` em builds release (imprime em `INFO`): VRAM em uso e orçamento DXGI (`Local`), RAM compartilhada (`NonLocal`), 13 pools por `Card`/`Pc`, espaço livre em heaps, `wcdemand` commits/decommits, `cardmem` classes **+ `private_commit_mb` (`PagefileUsage`) e `private_ws_mb` (`PrivateWorkingSetSize`)** (ADR 0043). | A cada **30 s** (e imediatamente ao cruzar o budget). Unidades: **MiB** (`>> 20`) e **ms/frame**. | 1 leitura de `OnceLock<bool>` por segundo (**~0 ns**). | < 0,05 ms a cada 30 s (leitura de atomics + 1 `QueryVideoMemoryInfo` + 1 `K32GetProcessMemoryInfo`). |
| **`m25.rs`** | `LARP_M25_SPANS=1` ou `<caminho.csv>` (**default OFF**)<br>`LARP_M25_RT_OFF=1` (**default OFF**)<br>`LARP_M25_RGP=1` (**default OFF**) | 1. **GPU time** por `(queue, render_phase, pipeline/shader_hash)` via `cardzones.rs` (wall-clock de GPU ticks → `ms_per_frame`, `count_per_frame`, `longest_ms`, coluna `rt=0\|1`).<br>2. **CPU wall-clock** por `render_phase` na thread de gravação (`phase_begin`/`phase_end` no detour `frame_render_phase_invoke`).<br>3. **`LARP_M25_RT_OFF=1`** (diagnóstico): descarta dispatches com ray queries para isolar custo real de RT na RX 6800 XT.<br>4. **`LARP_M25_RGP=1`**: emite marcadores na extensão AMD `IAmdExtD3DDevice1` (`amdxc64.dll`) para correlação no Radeon GPU Profiler. | Agregado em memória e anexado ao CSV a cada **5 s** (janela do `cardzones::report`). Unidades: **ms/frame**, contagens/frame. | 1 leitura de `OnceLock` por chamada; **hook `render_phases` nem é instalado** quando `m25` e `tracy` estão off (**0 overhead**). | `LARP_CARD_TIMES` + ~1 mutex leve por stretch no landing thread + append CSV a cada 5 s. **Deve ser medido A/B** contra controle (flag OFF) antes de confiar nos números. |

> **Atenção crítica ao `launch.ps1`:** `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\bin\launch.ps1:145` limpa todas as variáveis `env:LARP_*` do shell antes de executar `larp.exe`. Para medições limpas, usaremos um script de benchmark dedicado (ou pass-through explícito opt-in) e confirmaremos no `play.log` as linhas de anúncio (`M25 spans: on/off`, `GPU timeout detection`, `the layer's memory on the host device`).

---

## 2. Diff Planejado para `T2.1` (Antes de Qualquer Edição)

**Arquivos protegidos intocados:** `crates/larp-shader/*` e `crates/larp-gpu/src/shader_cache.rs` (**0 linhas alteradas**).

### Novos arquivos (3)
1. `crates/larp-gpu/src/tdr.rs` — port direto de `larp-main/crates/larp-gpu/src/tdr.rs` (somente leitura do registro + 5 testes unitários).
2. `crates/larp-gpu/src/v20.rs` — port direto de `larp-main/crates/larp-gpu/src/v20.rs` (`LARP_V20_STATS=1` + teste unitário).
3. `crates/larp-gpu/src/m25.rs` — port direto de `larp-main/crates/larp-gpu/src/m25.rs` (`LARP_M25_SPANS`, `LARP_M25_RT_OFF`, `LARP_M25_RGP` + 2 testes unitários).

### Arquivos modificados (7, alterações cirúrgicas marcadas com `// porto:`)
1. `crates/larp-gpu/src/lib.rs`:
   - Declarar `mod tdr;`, `pub mod v20;`, `pub mod m25;`.
2. `crates/larp-gpu/src/host.rs`:
   - Em criação do device D3D12 (`Host::new`): chamar `crate::tdr::log();` uma única vez.
   - Remover `#[cfg(feature = "diagnostics")]` de `pub(crate) fn private_bytes() -> u64` (ou expor `private_commit_and_ws() -> (u64, u64)`) para que `hostmem::line` em modo `LARP_V20_STATS=1` reporte **Private Commit (`PagefileUsage`)** e **Private Working Set** lado a lado.
3. `crates/larp-gpu/src/hostmem.rs`:
   - Em `second()`: `if !tracing::enabled!(tracing::Level::DEBUG) && !crate::v20::on() { return; }`.
   - Em `line()`: incluir `process commit {} MB (private WS {} MB)` quando `v20::on()`, e emitir em `tracing::info!` quando `v20::on() && !tracing::enabled!(DEBUG)` (mantendo `tracing::debug!` caso contrário).
4. `crates/larp-gpu/src/cardzones.rs`:
   - Em `times()`: adicionar `|| crate::m25::on()`.
   - Em `marked()` / `close_on()`: chamar `crate::m25::rgp_mark(...)` / `crate::m25::rgp_close(...)` (no-op quando `LARP_M25_RGP` off).
   - Em `sum()`: chamar `crate::m25::card_stretch(queue, mark.scope, mark.name.as_ref(), ticks)`.
   - Em `report()`: chamar `crate::m25::report(frames)`.
5. `crates/larp-gpu/src/rt.rs`:
   - Em `structure()` (linha 1209): `let ready = made().filter(|_| crate::m25::ray_queries(hash));`.
   - Em `heap_structures()` (linha 1854): `if made().is_none() || !crate::m25::ray_queries(hash)`.
6. `crates/larp-hle/src/lib.rs`:
   - Re-exportar `pub use larp_gpu::m25;` (beside `pub use larp_gpu::cardzones;`).
7. `apps/larp/src/hooks.rs`:
   - Em `phase_invoke()`: `let m25 = larp_hle::m25::phase_begin();` antes de `original(phase)` e `larp_hle::m25::phase_end(m25, names.map(|n| n.0));` após.
   - Em `render_phases()`: trocar `if !larp_tracy::ON { return; }` por `if !larp_hle::m25::announce() && !larp_tracy::ON { return; }`.

---

## 3. Protocolo de Validação de Overhead da Telemetria

Antes de usar os números para otimização:
1. **Testes automatizados:** `cargo test --workspace` (todos os 351 testes baseline + 8 novos testes de `tdr`, `v20`, `m25`).
2. **Build release e verificação de cache:** `cargo build --release -p larp` + conferir BLAKE3 inalterado de `crates/larp-shader/src/*.rs` e `shader_cache.rs` + conferir que o jogo reconhece o cache existente sem recompilar.
3. **Medição de overhead (A/B na RX 6800 XT, cenário fixo em 2560×1440, FG off, cap 60 FPS ou 30 FPS conforme protocolo):**
   - **Arm 0 (Controle):** binário novo com todas as flags OFF → confirmar comportamento idêntico ao baseline e zero arquivo CSV gerado.
   - **Arm 1 (`LARP_V20_STATS=1`):** confirmar linha de 13 pools + Private Commit + Working Set a cada 30 s e delta de FPS/P95/P99 < 1%.
   - **Arm 2 (`LARP_M25_SPANS=1` + `LARP_V20_STATS=1`):** confirmar geração de `m25-spans.csv` com `card` + `cpu` por fase e quantificar o custo exato de GPU timestamps (`ms/frame` e `PROBE_EVERY`).
   - **Arm 3 (`LARP_M25_SPANS=1` + `LARP_M25_RT_OFF=1`, apenas diagnóstico):** isolar o custo total de Ray Tracing na RX 6800 XT.
