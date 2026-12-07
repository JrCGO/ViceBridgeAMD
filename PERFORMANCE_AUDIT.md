# Auditoria de Performance e Mapeamento Arquitetural (`larp-amd`)

> **Escopo:** Etapa 1 (Read-Only) do [Plano Mestre de Engenharia](roteiro_de_engenharia_e_otimiza_o_de_performance_larp_amd.md) sobre o fork `iceboerg00/larp-amd` (`2026.12.06-amd-4.5.1`). Nenhum código-fonte foi modificado nesta etapa.

---

## 1. Fluxo de Execução Real (do `larp-loader` até o `IDXGISwapChain::Present`)

O `larp` executa o binário nativo x86-64 do Xbox Series X|S (`game_scarlett_master.exe`) diretamente no processo do Windows, interceptando suas importações via HLE (`larp-hle`) e traduzindo comandos D3D12.X para Direct3D 12 nativo (`larp-gpu` + Agility SDK 1.620.2).

```mermaid
flowchart TD
    A["apps/larp/src/main.rs -> run.rs<br/>CLI & Init (Agility SDK 620, D3D12MA 3.3.0)"] --> B["crates/larp-loader/src/prepare.rs & windows.rs<br/>Mapeia PE32+ como DLL, resolve IAT -> larp-hle"]
    B --> C["crates/larp-loader/src/detour.rs & callhook.rs<br/>Inline hooks x86-64 (iced-x86) + VEH (crash.rs)"]
    C --> D["Execução Nativa: game_scarlett_master.exe<br/>(Game Loop, Render Thread, Streaming, Audio)"]

    D --> E["crates/larp-hle/src/modules/*<br/>xmem, dstorage, audio/apu/dsp, gameinput"]
    D --> F["crates/larp-gpu/src/list.rs<br/>Intercepta D3D12.X Command List<br/>(limits=0: cada comando vira chamada)"]

    F --> G["crates/larp-gpu/src/draw.rs<br/>State::bind / prepare_for / draw / dispatch<br/>(Upload Views, Descriptors, Root Constants)"]
    G --> H["crates/larp-gpu/src/descriptor.rs & host.rs<br/>Espelhamento de Views (VIEWS Mutex / CopyDescriptorsSimple)"]
    G --> I["crates/larp-gpu/src/barriers.rs & rt.rs<br/>Enhanced Barriers + Global UAV Barriers (BVH/RT)"]

    I --> J["crates/larp-gpu/src/host.rs<br/>Host::execute -> Host::submit<br/>(Lock global self.submitted, settle/relay_wait, sweep)"]
    J --> K["Host::send_lists / send_groups<br/>ID3D12CommandQueue::ExecuteCommandLists + Signal"]
    K --> L["crates/larp-gpu/src/copyback/readbacks.rs<br/>Readbacks GPU -> CPU (UMA Emulation + blake3 hash)"]
    K --> M["crates/larp-gpu/src/host.rs<br/>Host::present (Lock self.presenter, Blit/DLSS/FSR, IDXGISwapChain::Present)"]
    M --> N["Thread lander() (host.rs)<br/>Recicla HostLists, Allocators e Descriptor Slots"]
```

---

## 2. Top 10 Gargalos Críticos de FPS Identificados no Código

### 1. Serialização Global de Submissões e Drenagem de Pipeline (`self.submitted` + `settle` / `relay_wait`)
* **Arquivo / Função / Linha:** `crates/larp-gpu/src/host.rs` — `Host::submit` (linhas **9341–9393**) e `settle_now` (linhas **5658–5669**).
* **Explicação Técnica:**
  * Toda submissão de Command Lists adquire o lock exclusivo global `self.submitted.lock()` (linha **9364**), serializando completamente a preparação, *sweep* de recursos, *copy-back* e submissão entre threads de gráficos e compute.
  * Quando `!late` (linha **9379**), ou quando `late_blocked(runs)` detecta dependência de leitura/escrita (linha **9381**), o código chama `self.settle(&mut submitted, ...)` ou `relay_wait(...)`, bloqueando a CPU até que flights anteriores da GPU completem (via `WaitForSingleObject` em fences). Em jogos que submetem múltiplas listas por frame, isso induz *CPU-GPU bubbles* severos e impede o *pipelining* adequado de frames.

### 2. Barreiras Globais `FULL` (`SYNC_ALL / ACCESS_COMMON`) em Sincronizações e Transições Legadas
* **Arquivo / Função / Linha:** `crates/larp-gpu/src/barriers.rs` — `sync_wait` (linhas **1090–1096**), `sync_on` (linhas **1102–1105**) e `title_transition` (linhas **1074–1086**).
* **Explicação Técnica:**
  * O `pipeline sync 0x420` do Xbox é traduzido por `sync_wait` diretamente para `record(&list.list7, &[FULL], &[])` — uma barreira global `SYNC_ALL / ACCESS_COMMON -> SYNC_ALL / ACCESS_COMMON`, que força um *drain* completo de todos os estágios da pipeline na GPU (especialmente destrutivo em RDNA 2/3/4).
  * Além disso, `title_transition` traduz cada `ResourceBarrier` legado individualmente com `SYNC_ALL` / `ACCESS_COMMON` e invoca `title_groups` imediatamente (1 barreira por chamada de driver), sem acumular/agrupar transições consecutivas antes de um draw/dispatch.

### 3. Barreiras Globais `NULL UAV` Antes e Depois de Builds de BVH / Ray Tracing
* **Arquivo / Função / Linha:** `crates/larp-gpu/src/rt.rs` — `l4.ResourceBarrier(&[uav_barrier()])` nas linhas **2318**, **2339**, **3068**, **3078**, **3354–3359** e **3383**.
* **Explicação Técnica:**
  * O módulo de Ray Tracing emite repetidamente barreiras `D3D12_RESOURCE_BARRIER_TYPE_UAV` com `pResource = NULL` (sincronização global de todos os UAVs em voo na GPU) antes e depois de `BuildRaytracingAccelerationStructure`, além de alocar um `Vec` na heap (`vec![uav_barrier()]`, linhas **3078** e **3354**) no hot path de gravação.
  * Em GPUs AMD Radeon e NVIDIA, barreiras UAV globais serializam compute/RT shaders que não possuem dependência real de dados, derrubando a ocupação de CUs/SMs.

### 4. Contenção de `Mutex<draw::State>` por Comando na Gravação de Command Lists
* **Arquivo / Função / Linha:** `crates/larp-gpu/src/list.rs` — `with_state` (linhas **147–154**) e `with_recording` (linhas **216–234**), operando sobre `state: std::sync::Mutex<crate::draw::State>` (linha **119**).
* **Explicação Técnica:**
  * Como explicado em `crates/larp-gpu/src/lib.rs` (linhas 3–6), o `larp` mantém os limites de ring buffer do D3D12.X em zero para que **cada comando gráfico do jogo vire uma chamada de função**.
  * Cada chamada de estado (`SetPipeline`, `SetTopology`, `Draw`, `Dispatch`, etc.) passa por `with_state` ou `with_recording`, adquirindo um `std::sync::Mutex` do Windows (SRWLock) milhares de vezes por frame. Como Command Lists D3D12 são gravadas por uma única thread por vez, esse `Mutex` adiciona overhead puro de sincronização no caminho mais quente da CPU.

### 5. Contenção no Lock Global `VIEWS` e `SHADER_HEAPS` + Cópias de Descritores na CPU
* **Arquivo / Função / Linha:** `crates/larp-gpu/src/descriptor.rs` — `static SHADER_HEAPS: RwLock<...>` (linha **149**), `static VIEWS: Mutex<Views>` (linha **519**; locks nas linhas **656**, **930**, **943**, **976**, **1415**, **1451**) e `crates/larp-gpu/src/descriptor/host.rs` — `CopyDescriptorsSimple` (linhas **623**, **629**).
* **Explicação Técnica:**
  * O espelhamento de descritores do Xbox para o Descriptor Heap do host consulta e muta um `Mutex<Views>` global único. Durante a gravação de draws e *drains* de texturas, múltiplas threads disputam esse lock.
  * Quando combinado com `CopyDescriptorsSimple` por lote de descritores e `SetDescriptorHeaps` (que invalida `self.host_roots` em `draw.rs:3019`), isso eleva drasticamente o custo de CPU por *draw call*.

### 6. Emulação UMA via Readbacks GPU $\rightarrow$ CPU e Hashing `blake3` na CPU
* **Arquivo / Função / Linha:** `crates/larp-gpu/src/copyback/readbacks.rs` — `title_hash` (linha **476**), `created` (linha **257**), `land` (linhas **489–531**) e `sent_up` (linhas **543–544**).
* **Explicação Técnica:**
  * Para emular a memória unificada (UMA) do Xbox onde a CPU e a GPU compartilham endereços, buffers escritos pela GPU são copiados de volta para a memória do título (`land`) e comparados/rastreados usando `blake3::hash(bytes)` na CPU (linhas **531** e **544**), além de manter múltiplos locks por objeto (`rb.alive`, `rb.copy`, `rb.buffers`, `rb.in_air`, `rb.hash`) e um `RwLock<BTreeMap<usize, Arc<Readback>>>` global (linha **144**).
  * Calcular hashes criptográficos sobre buffers de readback no caminho de submissão/aterrissagem consome ciclos de CPU e largura de banda de cache L2/L3 continuamente.

### 7. Busca Linear em `upload_blocks` e `Arc`/`COM` Clones no Hot Path de `State::bind`
* **Arquivo / Função / Linha:** `crates/larp-gpu/src/draw.rs` — `State::upload_view` (linhas **2205–2220**) e `State::bind` (linhas **2984–3160**).
* **Explicação Técnica:**
  * Em `upload_view` (linha **2206**), a busca do bloco de upload faz um scan linear (`self.upload_blocks.iter_mut().find(...)`) e clona o `ID3D12Resource` COM (`buffer.clone()`, linha **2219** — `AddRef`/`Release` atômico).
  * Em `State::bind`, para cada estágio de shader de cada draw/dispatch, ocorrem múltiplos lookups de recursos (`self.memo.find`), chamadas a `list.keep(...)` (que mantêm referências COM), e em `crates/larp-gpu/src/bufobj.rs` (linha **271**) lookups em `OBJECTS: RwLock<BTreeMap<usize, Arc<Object>>>` ($O(\log N)$ com contenção de `RwLock` e *pointer chasing* de `BTreeMap`).

### 8. Compilação / Espera de Pipelines (PSOs) e Alocações em `Host::present`
* **Arquivo / Função / Linha:** `crates/larp-gpu/src/host.rs` — `Host::present` (linhas **13259–13325**), `CreateGraphicsPipelineState` / `CreateComputePipelineState` (linhas **2537**, **7592**, **7655**) e `crates/larp-gpu/src/pipeline.rs` (`SHADERS.lock()`, linha **102**).
* **Explicação Técnica:**
  * `Host::present` aloca um `Vec` por frame para os planos (`let over: Vec<...> = ...collect()`, linha **13275**) e adquire `self.presenter.lock()` (linha **13309**), podendo disparar `settle_now(WHY_SYNC)` em mudanças de formato/tamanho.
  * O gerenciamento de shaders/PSOs usa `SHADERS.lock()` global em `pipeline.rs:102` e, sem `LARP_PIPELINE_WAIT_MS` ajustado, pipelines novos compilados sob demanda travam a thread de renderização (*pipeline stutter*).

### 9. Locks Globais de Áudio (`HEAP`, `XMA`, `CONTEXTS`) na Camada HLE
* **Arquivo / Função / Linha:** `crates/larp-hle/src/modules/audio.rs` — `static HEAP: Mutex<Heap>` (linha **80**), `static CONTEXTS: Mutex<...>` (linha **475**), `static XMA: RwLock<Xma>` (linha **684**).
* **Explicação Técnica:**
  * As chamadas de áudio do Xbox (`xapu.dll` / `acphal.dll` / `chad.dll`) compartilham locks globais para o heap APU e decodificação XMA2/Opus (`opus-pure`). Sob carga alta de vozes e convolução FFT de reverb (`dsp.rs`), contenção nesses locks ou processamento síncrono na thread que invoca a API de áudio introduz jitter no *frame pacing*.

### 10. Overhead de Rastreamento em `CardClock` (Threads Extras com `WaitForSingleObject` e Lock Compartilhado)
* **Arquivo / Função / Linha:** `crates/larp-gpu/src/host.rs` — `card_clock_held` (linhas **1394–1436**), `card_clock_watch` (linhas **1446–1475**) e `Host::order` (linhas **8822–8846**).
* **Explicação Técnica:**
  * Em `Host::order` (linha **8823**), cada sincronização entre filas Graphics e Compute adquire `self.waited.lock()`, emite `queues[queue].Wait(...)` e, se `card_clock()` estiver ativo, adquire `clock.state.lock()`, faz `push_back` em uma fila e dispara `notify_one()` para threads dedicadas que fazem `SetEventOnCompletion` + `WaitForSingleObject` no kernel do Windows. Isso adiciona pressão extra de *context switches* e contenção de locks no caminho de submissão cross-queue.

> **Nota sobre VEH / Page Faults (`larp-loader`):** A auditoria confirmou que `AddVectoredExceptionHandler` (`crates/larp-loader/src/crash.rs:110`) é registrado apenas para captura/relatório de crashes, e `VirtualProtect` em `detour.rs` / `callhook.rs` / `after.rs` é usado apenas no momento de instalação dos hooks/trampolines — **não** há *page-fault dirty tracking* (`PAGE_GUARD` / `PAGE_READONLY`) rodando no hot path por frame.

---

## 3. Plano de Ação Priorizado (Impacto de FPS vs. Risco de Regressão)

Antes de aplicar qualquer refatoração na Etapa 3, a **Etapa 2 (Instrumentação com Tracy Profiler)** deverá confirmar quantitativamente o peso exato (em ms/frame) de cada um dos itens abaixo.

| Prioridade | Gargalo Alvo | Ação Proposta | Impacto Esperado no FPS | Risco de Regressão |
|---|---|---|---|---|
| **P0 (Imediato)** | **#2 e #3:** Barreiras `FULL` (`barriers.rs`) e `NULL UAV` (`rt.rs`) | Implementar *Barrier Batching* por Command List em `barriers.rs`, evitar `SYNC_ALL` em transições legadas quando o estado for conhecido e substituir `vec![uav_barrier()]` (global NULL) em `rt.rs` por barreiras UAV direcionadas aos recursos BVH afetados (preservando `LARP_BVH_FENCES` para AMD). | **Muito Alto** (elimina *pipeline flushes* na GPU) | **Médio** (exige validação visual em RDNA 2/3/4 e RT) |
| **P0 (Imediato)** | **#1:** `Host::submit` lock global & `settle` (`host.rs`) | Reduzir o escopo do lock `self.submitted` apenas ao momento estrito de `ExecuteCommandLists` + `Signal`, movendo preparação/copy-back/sweep para fora da seção crítica e otimizando `late_blocked` para evitar `settle` desnecessários. | **Muito Alto** (elimina *stalls* CPU-GPU) | **Alto** (concorrência entre filas Graphics/Compute) |
| **P1 (Alto)** | **#4:** `Mutex<draw::State>` por comando (`list.rs`) | Substituir `Mutex<draw::State>` por `UnsafeCell` / acesso *single-threaded* validado por invariante de gravação de Command List (ou *lock-free* ownership transfer no `Close`/`Execute`), eliminando milhares de locks por frame. | **Alto** (reduz CPU overhead por draw call) | **Baixo** (D3D12 proíbe gravação concorrente na mesma lista) |
| **P1 (Alto)** | **#5 e #7:** `VIEWS` lock, `OBJECTS` `BTreeMap` e `upload_blocks` (`descriptor.rs`, `bufobj.rs`, `draw.rs`) | Trocar `BTreeMap` por tabela hash rápida/sharded ou cache *thread-local* de último lookup; manter `upload_blocks` ordenados para busca binária ou ring buffer persistente mapeado via D3D12MA sem clonar `ID3D12Resource` a cada draw. | **Alto** (reduz latência de CPU em `State::bind`) | **Baixo / Médio** |
| **P2 (Médio)** | **#6:** Hashing `blake3` em readbacks UMA (`copyback/readbacks.rs`) | Substituir `blake3::hash` por comparação rápida SIMD (`memcmp` / `xxh3` ou dirty flags por faixa) quando apenas detecção de mudança for necessária. | **Médio** (reduz uso de CPU em cenas com muito copy-back) | **Baixo** |
| **P2 (Médio)** | **#8, #9 e #10:** `Host::present` allocs, locks de áudio (`audio.rs`) e `CardClock` | Reutilizar buffer `over` em `Host::present` (zero alloc/frame), desacoplar decodificação de áudio via ring buffer SPSC e garantir que `card_clock` fique 100% desativado fora de builds `diagnostics`. | **Baixo / Médio** (melhora *frame pacing* e *1% lows*) | **Baixo** |

---

**Próximo Passo:** Aguardar aprovação para iniciar a **Etapa 2 (Instrumentação com Tracy Profiler)**, compilando com `--profile tracy -p larp --features tracy` e expandindo spans nos pontos #1 a #7 listados acima.
