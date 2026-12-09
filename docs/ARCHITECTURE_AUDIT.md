# Auditoria Arquitetural do Workspace — ViceBridgeAMD

**Data:** 2026-12-08  
**Workspace:** `d:\Arquivos\build\Larp\larp-amd-2026.12.06-amd-4.5.1\larp-amd-2026.12.06-amd-4.5.1`  
**Branch / Commit base:** `feat/performance` @ `04e2bfc` (`release: ViceBridgeAMD v1.0.1`)  
**Estado da working tree (preservado):** alterações MiniXS-2.1.0 P0/P1 em `crates/larp-formats/src/texture.rs`, `crates/larp-gpu/src/frame.rs`, `crates/larp-gpu/src/lib.rs`, `crates/larp-gpu/src/shadow.rs`, `crates/larp-gpu/src/watch.rs`, mais novos módulos `crates/larp-gpu/src/cold_skip.rs` e `crates/larp-gpu/src/ownedslab.rs`.  
**Instalação local:** `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1` (`bin\larp.exe`, `options.ini`, `bin\launch.ps1`, `cache\`, `data\`, `logs\`).

---

## 1. Estrutura de Crates e Baseline de Testes

Workspace Rust (`edition = "2024"`, `resolver = "3"`, `rustc 1.98.1`, `cargo 1.98.1`, `[profile.release] lto = "thin"`):

| Crate / App | Responsabilidade principal | Testes baseline (`cargo test --workspace`) |
|---|---|---|
| `apps/larp` | CLI (`run`, `translate`, `inspect`), boot do título, detours (`hooks.rs`, `mips.rs`, `pieces.rs`, `copyback.rs`, `subrender.rs`) | 9 passed, 0 failed |
| `crates/larp-core` | Configuração (`LARP_CACHE_DIR`, `LARP_DATA_DIR`), i18n | 7 passed, 0 failed |
| `crates/larp-formats` | Decodificadores BCPack, XMA, detiling de texturas (`texture.rs` com ajustes P0/P1) | 45 passed, 0 failed, 4 ignored |
| `crates/larp-game` | Identificação da build (`1.0.2.1`), offsets de hooks, settings/presets, prompts | 61 passed, 0 failed |
| `crates/larp-gpu` | Tradução D3D12.X → host D3D12, memória VRAM/RAM, shaders/PSOs, FG, Anti-Lag, pacing, telemetria | 102 passed, 0 failed, 12 ignored |
| `crates/larp-hle` | HLE Xbox/GDK: `xmem`, `xgamesave`, `dstorage`, `lifecycle`, `audio`, `gameinput`, `xasync`, `cheats` | 81 passed, 0 failed, 4 ignored |
| `crates/larp-loader` | Carregamento PE, relocação, import binding, crash handler / stack dump | 3 passed, 0 failed |
| `crates/larp-pe` | Parser PE/COFF | 0 tests |
| `crates/larp-pipeline` | Cache content-addressed em disco | 0 tests |
| `crates/larp-shader` | Tradutor de shaders (DXBC/DXIL/IR/BVH) — **PROTEGIDO: NÃO MODIFICAR** | 43 passed, 0 failed |
| `crates/larp-tracy` | Integração opcional com Tracy (`--profile tracy --features tracy`) | 0 tests |
| **Total** | **11 membros** | **351 passed, 0 failed, 20 ignored** (Exit 0) |

---

## 2. Inventário dos Módulos-Chave (Seção 1.4 da Diretiva)

Todos os itens abaixo foram **Confirmados no workspace** por leitura direta do código-fonte.

| Módulo / Recurso | Caminho | Responsabilidade & API | Flags & Defaults | Threads / Locks / I/O | Testes | Estado Real |
|---|---|---|---|---|---|---|
| **Anti-Lag 2** | `crates/larp-gpu/src/antilag.rs` | `tick_start()` chamado em `apps/larp/src/hooks.rs:1053` (`ingame_ticking`). Cria `IAmdExtAntiLagApi` (`44085fbe-...`) via `amdxc64.dll!AmdExtD3DCreateInterface`. | `LARP_ANTILAG2` / menu F10 (default: off / `menu`). Cede automaticamente quando `dlssfg::generated_each() != 0 \|\| xefg::presents()`. | Thread de update do título; `GIVING: Mutex<()>` + `API: OnceLock`. Zero I/O. | 1 unit test (`antilag2_starts_off_is_asked_and_yields_to_framegen`) | **Parcial / Bugado:** só chama `update(MODE_ON/OFF)` com `ApiDataV1`; **nunca chama `Update(nullptr)` nem `MarkEndOfFrameRendering`** (confirmado nas linhas 44–97 e 246–287). |
| **Frame Pacing** | `crates/larp-gpu/src/frame.rs` | `set_interval`, `wait`, `schedule`, `current`, `statistics`. Dispara `host::tick()`, `stall::start()`, `reflex::submit_begin()` no evento `ORIGIN`. | `LARP_EVEN_PACING=1` (default: off). `SPIN_MARGIN = 250 us` (MiniXS P0/P1). | Thread de frame/present do título; `CLOCK` e `LAST_BEGIN` (`Mutex`). Sem I/O. | 1 unit test (`sleep_spin_split_keeps_zero_overhead_and_caps_spin_tail_at_250us`) | **Funcional, com limitação:** usa `std::thread::sleep` (oversleep >1 ms no Windows) + spin 250 µs; não usa `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`. |
| **XGameSave** | `crates/larp-hle/src/modules/xgamesave.rs` | Persistência versionada atômica (`v<N>.new/` → `sync_all` → `rename` → `v<N>`), hard-link de blobs inalterados, migração de layout antigo. | Sem flag async writer no workspace atual. | Chamado na thread do jogo via `submit_update_async` / `xasync::finished`; `SAVES: Mutex<()>`. **I/O síncrono (`File::create`, `write_all`, `sync_all`, `rename`) sob `SAVES` lock na thread chamadora.** | Unit tests (incluindo `a_blob_that_cannot_be_read_is_not_lost_when_the_old_layout_is_moved`) | **Funcional, mas síncrono:** bloqueia a thread do jogo durante autosaves. |
| **Lifecycle** | `crates/larp-hle/src/modules/lifecycle.rs` | `end_title`, `RegisterAppStateChangeNotification`, subclassing de `window_proc`, `SUSPEND_DEADLINE = 1s`, `TerminateProcess`. | `LARP_RELAUNCHED_FROM` (interno). | Spawna threads para suspend routines + deadline 1 s. | Unit tests (`fit_into`) | **Funcional:** ponto natural para drenar eventual save writer assíncrono no encerramento. |
| **Proteção VA `<4 GiB`** | `crates/larp-hle/src/modules/xmem.rs` | `reserve_low4g_cushion()` chamado em `apps/larp/src/run.rs:127` antes do título/D3D12; reserva 512/384/256 MiB `MEM_RESERVE` `<4 GiB` e libera sob demanda em `XMemVirtualAlloc(ADDRESS_32BIT)`; `log_low4g_map()` diagnostica falhas. | **Já ativo por padrão** (512→384→256 MiB, sem flag `LARP_LOW_ROOM_MB` configurável). | `LOW4G_CUSHION: Mutex<Option<usize>>`. Zero commit/I/O. | Testes em `xmem.rs` | **Já implementado (diferente do dossiê!):** `reserve_low4g_cushion` já existe; falta apenas avaliar se `LARP_LOW_ROOM_MB` ou proteção adicional pré-`CreateDevice` traz algum ganho extra, e adicionar `tdr.rs` (ausente). |
| **FSR FG & DLSS FG** | `crates/larp-gpu/src/fsrfg.rs`, `dlssfg.rs`, `xefg.rs` | `dlssfg.rs` coordena DLSS-G e FSR FG (manual via thread `pacer` ou proxy via `LARP_FSR_FG_PROXY=1`). `xefg.rs` oferece XeSS FG 2x–4x. | `LARP_FSR_FG_PROXY` (default: off), `LARP_FSR_FG_VERSION` (default: newest ou `3.1` no proxy), `LARP_FG_HUDLESS` (default: on), `LARP_XESS_FG`. | Thread dedicada `pacer()` usando `Condvar::wait_timeout`; `PRESENTING` + `SHOWING` (`Mutex`). | Unit tests (`proxy_uses_composited_4k_buffer_for_1440p_scene`, etc.) | **Funcional, com defeito conhecido no modo manual:** `catch_up()` descarta `Shown::Generated` sempre que o próximo quadro chega, e `pacer()` usa `Condvar::wait_timeout` sem `porto-fgpace` (V22 + V27 Parte 1). |
| **Shader Replace** | `crates/larp-gpu/src/shader_replace.rs` | Substitui DXIL pós-lookup de `shader_cache` (sem invalidar o cache), valida `PSV0` contra `HostShader`, suporta `.views` e `.interface`. | `LARP_SHADER_REPLACE` (default: `<exe_dir>/shader-replace`). | Leitura única em `open()` no boot (`OnceLock`). | Unit tests | **Funcional e pronto** para otimizações HLSL futuras (T2.4/T3.1). |
| **Shader Cache** | `crates/larp-gpu/src/shader_cache.rs` + `build.rs` | Cache content-addressed em disco chaveado por BLAKE3 de `crates/larp-shader/src`, `shader_cache.rs` e flags de tradução. | `LARP_CACHE_DIR` | `OnceLock<Cache>`, I/O em miss de shader. | Testes em `larp-shader` (`src_hash_tests`, `key::tests`) | **Funcional — PROTEGIDO (não editar).** |
| **Pipelines / PSOs** | `crates/larp-gpu/src/pipeline/make.rs`, `blobs.rs`, `created.rs` | Pool de workers (`LARP_PIPELINE_WORKERS`, cap 8 em AMD), SEH guard (`LARP_COMPILER_GUARD`, default ON em AMD), budget de espera opt-in (`LARP_PIPELINE_WAIT_MS`), `LARP_PIPELINE_HOLD=all\|drawn`. | `LARP_PIPELINE_WAIT_MS`, `LARP_PIPELINE_HOLD`, `LARP_AMD_GLASS_PREPASS`, `LARP_AMD_LEAVE_OUT`, `LARP_LEAVE_OUT`. | Pool de workers + cache em disco `pipelines/`. | Unit tests | **Funcional:** já tem `LARP_PIPELINE_WAIT_MS` opt-in, mas não possui `LARP_OPT_ASYNC_WORLD_PSOS` (E21) ainda. |
| **DirectStorage** | `crates/larp-hle/src/modules/dstorage.rs` + `store.rs` | Pool de workers para leitura + inflate (`zlib-rs`) + BCPack; cache em disco (`store.rs`) **atualmente apenas para BCPack** (`data.bin` + `index.bin`, fila 256 MiB, cap 256 GiB). | `LARP_DSTORAGE_STAGING_MB`, `LARP_DSTORAGE_CACHE_GB` (default 256), `LARP_DSTORAGE_CACHE_CHECK` (diag). | Pool de workers + thread única `dstorage store`; `RwLock<IndexMap>` + `Mutex<VecDeque>`. | Unit tests | **Funcional, sem cache zlib (`porto-v16`):** `store.rs` só cacheia BCPack, ainda não há `LARP_V16_ZLIB_CACHE`. |
| **Memória / Pager / Heaps** | `pager.rs`, `wcdemand.rs`, `poolheap.rs`, `texheap.rs`, `mips.rs`, `sparse.rs`, `pieces.rs`, `heaps.rs`, `hostmem.rs`, `cardmem.rs`, `memory.rs`, `ownedslab.rs`, `cold_skip.rs` | Arquitetura completa de gerenciamento de RAM/VRAM: buddy allocator do pager, commit sob demanda do WC heap, D3D12MA (`texheap.rs`) com alinhamento 4 KiB, `poolheap.rs` para alias pool, `sparse.rs` reservado para RT/geometria, `ownedslab.rs` (16 MiB slabs), `cold_skip.rs` (skip 2 MiB chunks), contabilidade em 13 pools (`hostmem.rs`) e orçamento em 4 classes (`cardmem.rs`). | `LARP_ALIAS_SHARE` (auto `<10 GiB` VRAM; na RX 6800 XT 16 GB fica **OFF** por padrão), `LARP_MEMORY_ORPHANS` (default **OFF**), `LARP_OWNERLESS_VIEWS` (default 1M), `LARP_HOST_RAM_FLOOR_MB` (default 768), `LARP_COLD_SKIP` (default **ON**), `LARP_AUDIO_LOCK`. | Locks finos documentados por módulo (`SPARSE`, `POOLS`, `STATE`, `LIVE`, `LOOK`); atomics sem lock em `hostmem.rs`. | Extensa suíte de unit tests (ex.: `ownedslab`, `cold_skip`, `cardmem`, `pager`, `mips`) | **Funcional e maduro.** Não há `v20.rs`, `v20mips.rs`, `v20margin.rs` nem `m25.rs` ainda. |
| **Telemetria Existente** | `host.rs`, `hostmem.rs`, `cardzones.rs`, `framewaits.rs`, `submitzones.rs`, `shadow.rs`, `overlay/perf.rs` | Release já loga a cada 5 s: percentis de frametime (min/P50/P95/P99/max + delta entre quadros), FPS, CPU prepare, GPU ms, draws/frame, Private+WorkingSet (`shadow.rs`), e `LARP_CARD_TIMES=1` (`cardzones.rs`) já mede GPU timestamps por pipeline/dispatch (top-40) e idle/wait entre listas! | `LARP_CARD_TIMES` (default off), `LARP_TRACY_FINE`, `LARP_D3D12_DRED`, `LARP_ASK_WHY`. | Atomics + query heaps por lista (só ativos se `LARP_CARD_TIMES=1` ou Tracy). | Unit tests | **Funcional (subutilizado):** já temos base forte de frametime e `cardzones`, mas faltam `v20.rs` (breakdown periódico de RAM/VRAM por pool + `PrivateUsage`), `m25.rs` (spans por fase + `LARP_M25_RT_OFF`), e `tdr.rs` (log de `TdrLevel`/`TdrDelay` no boot). |

---

## 3. Descoberta Crítica de Empacotamento / Launcher (`launch.ps1`)

**Confirmado na instalação local (`D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\bin\launch.ps1:145`):**
```powershell
Get-ChildItem env:LARP_* | ForEach-Object { Remove-Item "env:$($_.Name)" }
```
O script `launch.ps1` **apaga todas as variáveis `LARP_*` herdadas do shell** antes de iniciar `larp.exe`, só repassando opções declaradas em `options.ini` / `launch.ps1`.
- **Implicação operacional:** para testes A/B de qualquer flag nova (`LARP_V20_STATS`, `LARP_M25_SPANS`, `LARP_EVEN_PACING`, `LARP_V26_SAVE_WRITER`, etc.), é obrigatório ou (a) expor a chave opt-in no `launch.ps1` / `options.ini`, ou (b) invocar `larp.exe` diretamente via script de benchmark controlado que preserve o mesmo conjunto base de variáveis.

---

## 4. Fluxos Críticos Mapeados

1. **Frame / Tick / Present:**
   - Update thread: `apps/larp/src/hooks.rs::ingame_ticking` → `larp_gpu::antilag::tick_start()` → `reflex::tick_begin()` → original tick → `reflex::tick_end()`.
   - Render thread: `frame_token_posting` → `reflex::frame_posted(token)` → `dlss::render_frame_begins()`.
   - Frame wait (`D3D12.X WaitFrameEventX`): `crates/larp-gpu/src/frame.rs::wait` → `sleep_then_spin` (`std::thread::sleep` + 250 µs spin) → `host::tick()`, `stall::start()`, `reflex::submit_begin()`.
   - Present (`queue.rs::present` → `host.rs::present`): tenta `dlssfg::present(...)` (DLSS-G ou FSR FG manual/proxy); se inativo, executa `xefg::before_present()` → `swap_chain.Present(0, present_flags())` → `xefg::after_present()`.
2. **Estado atual observado no `logs\play.log` recente (RX 6800 XT, 2560×1440, Preset Alto, cap 30 FPS, XeSS FG 2x):**
   - Em cenas pesadas (5.500–7.150 draws/frame): base FPS cai de 30,0 para **23,6–25,3 fps** (42,4 ms/frame; P95 45,3 ms; P99 58,3 ms; max 59,6 ms), indicando gargalo real em gameplay ativo.
   - `process 11246 MB private and resident; host copies 6349 alive 1019 MB`.
   - Em menu/transição observou-se pico isolado de **323,0 ms** entre presents.
   - `settings.ini` do usuário já tem `antilag2=on` (mas `xess_fg=2` no `options.ini` mantém Anti-Lag 2 em `Paused` enquanto XeSS FG gera quadros).

---

## 5. Matriz de Risco do Workspace Atual

| Área | Risco | Severidade | Mitigação |
|---|---|---|---|
| `crates/larp-shader/` e `shader_cache.rs` | Qualquer edição invalida cache de 20–30 min de compilação na RX 6800 XT | **Crítica** | Proibido modificar; verificar BLAKE3 antes/depois de qualquer etapa. |
| Working tree com MiniXS-2.1.0 P0/P1 não commitado | Reset/checkout destrutivo perderia trabalho validado do usuário | **Alta** | Nunca rodar `git reset`/`git checkout --`; preservar working tree intacta. |
| `antilag.rs` + FG manual (`fsrfg.rs`) | Ativar `SetFrameGenFrameType(true)` com FG manual trava `Present` em ~100 ms (V28) | **Alta** | Garantir que Anti-Lag 2 ceda completamente quando FG manual ou XeSS FG estiver ativo; testar explicitamente. |
| `xgamesave.rs` async writer | Perda/corrupção de save no shutdown ou leitura após escrita (read-after-write) | **Alta** | Fila ordenada por container, barreira de leitura-após-escrita, drain com timeout em `lifecycle.rs::end_title`, backup dos saves antes de testar. |
| `launch.ps1` limpando `env:LARP_*` | Testes A/B rodarem sem a flag esperada e produzirem resultados falsos | **Média** | Logar sempre no startup o estado efetivo das flags e confirmar no `play.log`. |
| `perf_flags.rs` (flags default ON) | Interação silenciosa com novas otimizações | **Baixa** | Manter todas as flags novas **opt-in** por padrão até aprovação com medição A/B. |
