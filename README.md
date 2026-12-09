# ViceBridgeAMD v1.0.2

Camada de compatibilidade otimizada para **AMD Radeon (RDNA 2 / RDNA 3)** no Windows x64, mantendo compatibilidade com **qualquer CPU x64** (build padrão **`x86_64-pc-windows-msvc`**, **sem exclusividade AVX-512**, com despacho em runtime para AVX2 / AVX-512 em `blake3` e `zlib-rs` apenas quando a CPU suportar), unindo a base de estabilidade **4.6 + 4.6.1**, telemetria completa, suíte de otimizações opt-in e o **Seam Nativo `T3.3` (`Compute` + `Graphics/Mesh`)**.

---

## Novidades da v1.0.1 → v1.0.2

Todas as novas otimizações da v1.0.2 entram **opt-in (`off` por padrão)** para preservar 100% da compatibilidade com a v1.0.1 e **sem invalidar o shader cache** (`crates/larp-shader/*` e `shader_cache.rs` intocados).

### 1. Seam Nativo `T3.3` (`Compute` + `Graphics/Mesh` — Fase 6d)
- **Fast-path lockless nativo** (`LARP_V35_DISPATCHER=1`, `LARP_V36_PLAIN_READ=1`, `LARP_T33_SEAM_REC=1`) cobrindo os 16 list-wrappers do jogo e acelerando diretamente **Compute** (`gfx_dispatch`, `gfx_execute_indirect`, `v3`) e **Graphics/Mesh** (`gfx_dispatch_mesh`, `gfx_execute_indirect_v9`, `gfx_execute_indirect_v10`).
- **Leitura direta & cache por thread:** `read_direct_gfx` / `sync_context_after_gfx_direct`, pipelines multi-stage (`1..=3` estágios), `USER_GROUP_BASE`, descritor nulo (`null_slot`), SRVs inline de raiz (`MOST_ROOT_SRVS = 8`), `SLOT_STRIDES` (`t255`) via `seam_heap_buffers` e cache lockless `SeamTableMemo` (`16` slots por thread com `SeamTableEpoch`).
- **Resultados reais no mundo 3D (Ryzen 5 7600 + RX 6800 XT):**
  - `gfx_dispatch`: `13.790–17.401` ciclos no fast-path vs `58.619–70.920` no fallback (**`4,1–5,1×` mais rápido**).
  - Gravação de CPU das principais fases Graphics/Mesh (`m25-stage6c.csv` vs baseline): cortes de **`-20%` a `-43%`** (`phase 65`: `12,22 → 9,67 ms`, `phase 69`: `11,31 → 6,95 ms`, `phase 67`: `9,06 → 5,53 ms`, `phase 76`: `7,36 → 4,58 ms`, `phase 70`: `5,68 → 3,58 ms`).
  - Redução de **`-97%`** no maior pico de entrada no mundo (`longest 2564,1 ms / P99 273,0 ms` → `longest 74,6 ms / P99 46,3 ms`).

### 2. Suíte de Otimizações Opt-in (`T1.1–T1.6`, `T2.2–T2.4`, `T3.4`)
- **`T1.1` AMD Anti-Lag 2 corrigido (`LARP_V23_ANTILAG2=1`):** envia `Update(nullptr)` no início do tick + `MarkEndOfFrameRendering` no submit, e cede 100% automaticamente quando Frame Generation manual está ativo.
- **`T1.2` High-Resolution Waitable Timer (`LARP_V24_HIRES_TIMER=1`):** usa `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` no frame pacing com menos jitter.
- **`T1.3` Async Save Writer (`LARP_V26_SAVE_WRITER=1`):** gravação atômica de autosaves (`write_all` + `sync_all` + `rename`) em thread dedicada, eliminando travamentos de disco na thread do jogo (com drain completo ao fechar).
- **`T1.4` Proteção de Virtual Address `< 4 GiB` (`LARP_LOW_ROOM_MB`):** reserva e recuperação dinâmica para `DxcCache` grandes.
- **`T1.5` Frame Pacing para FG Manual (`crates/porto-fgpace`, `LARP_V22_FG_PACING=1`, `LARP_V27_FG_OUTPUT_CAP=1`):** janela móvel de 9 chegadas e cap opcional de saída base para `FSR 3.1.6 FG`; no A/B em mundo 3D reduziu micro-rajadas `< 8 ms` em **`-76%`** (`17 → 4`) com **`0` quadros atrasados ou descartados**.
- **`T1.6` Async World PSOs (`LARP_OPT_ASYNC_WORLD_PSOS=1`, E21):** compila PSOs gráficos de mundo em workers em segundo plano após `120` quadros estáveis.
- **`T2.2` Cache persistente `zlib` no DirectStorage (`crates/porto-v16`, `LARP_V16_ZLIB_CACHE=1`):** evita descompressão repetida de fluxos `zlib`-only em SSD/NVMe (`P99` reduzido de `53,3 ms` para `42,6 ms`).
- **`T2.3` Controles de VRAM/Mips (`v20margin.rs` / `v20mips.rs`):** ajuste de margem (`LARP_V20_MARGIN_MB`) e despejo priorizado de mips BC1–BC7 (`LARP_V20_MIPS_BC=1`).
- **`T3.4` DirectStorage Background Isolation (`LARP_T34_DSTORAGE_BG=1`):** workers do `dstorage` em `THREAD_PRIORITY_BELOW_NORMAL` e teto de 6 threads no 6C/12T para não disputar com a render/main thread.

### 3. Telemetria, Auditoria & Chaves no `options.ini`
- **`T2.1` Telemetria (`LARP_V20_STATS=1`, `LARP_M25_SPANS`, `LARP_M25_RT_OFF=1`, `tdr.rs`):** métricas por pool de VRAM/RAM, `Private Commit`, spans GPU/CPU por fase em CSV e status TDR no log.
- **`package/options.ini` + `package/bin/launch.ps1`:** novas chaves opt-in documentadas para usar direto com `series-x.cmd` / `series-s.cmd`:
  - `vicebridge_opts = off | on` (ativa o pacote completo `T1.1–T1.6` + `T2.2–T2.3`)
  - `seam_native = off | on` (ativa `T3.3` Seam Nativo Compute + Graphics/Mesh)
  - `dstorage_bg = off | on` (ativa `T3.4` isolamento de workers DirectStorage)
  - `zero_log = off | on` (desliga `LARP_LOG`/`RUST_LOG`/DRED para menor overhead de CPU)
- **Compatibilidade garantida sem AVX-512:** binário de release compilado como **`x86_64-pc-windows-msvc` portátil** (sem `-C target-cpu=native`), rodando em qualquer CPU x64 (Ryzen 1000–9000 e Intel Core sem AVX-512).

---

## Correções preservadas da v1.0.1

- **Mescla completa das correções da base `4.6.1`** (sem invalidar o cache de shaders):
  - **XeSS Frame Generation (`xefg.rs`, `planes.rs`, `host.rs` — PR #639):** retém os buffers de *depth* e *motion vectors* até a command list concluir e garante layout `COPY_SOURCE` exato no buffer `hudless`, eliminando travamentos/GPU hangs em AMD.
  - **Fim do flicker preto no FSR Frame Generation (`fsrfg.rs`, `dlssfg.rs`, `overlay.rs` — PR #622):** corrige frames pretos em RX 6000 / 7000 / 9000 com FSR 2x e melhora o status do Anti-Lag 2 no painel F9.
  - **Correção de Page-Fault / Device Lost (`sparse.rs`, `host.rs` — issue #698):** sincroniza a fila gráfica com as cópias de geometria em streaming antes de trocar *tile mappings* (`LARP_TILES_AFTER_COPIES`).
  - **AMD Compiler Guard (`d3d12ma/seh_guard.c`, `pipeline/blobs.rs`, `pipeline/make.rs` — PR #584):** protege a criação de pipelines com SEH — se o compilador de shaders do driver AMD falhar, o jogo registra e pula o pipeline sem fechar.
  - **Race de Descriptor Slot + VRAM atômica (`descriptor/host.rs`, `cardmem.rs` — PRs #726 e #727)** e subresource copy layout (`barriers.rs`, `resource.rs`, `list.rs` — PR #393).
- **Presets gráficos corrigidos (`package/presets/`):** `bvh_quality`, `global_illumination_quality`, `rt_*`, `lod_scale`, `grass_lod`, `tree_quality`, `imposter_quality` e `small_cull_threshold` em `default`.

---

## Recursos Principais

### Performance & Estabilidade (AMD Radeon)
- **Root Signature global cache** (`crates/larp-gpu/src/pipeline/host.rs`) + zero-copy `code_bytes`
- **`O(1)` descriptor slot freeing** (`crates/larp-gpu/src/slotfree.rs`)
- **Guards de crash nativos:** `sysMemAllocator::Free` (`title+0x3bf4`) + `safe_4f80b70` (`title+0x4f80b70`)
- **Frame Generation:** suporte a **XeSS FG 2x** e **FSR 3.1 FG 2x** com `fg_hudless`, `fg_proxy` e resoluções 720p / 1080p / 2.5K / 4K

### Mouse & Teclado Nativo FPS + Mapa + Prompts
- **Câmera 1:1 via Raw Input** (`darner_mouse = on`), sem aceleração, com sensibilidade ajustável ao vivo no **menu F10** (ou teclas `[` e `]`) e **`F6`** para soltar/capturar o mouse
- **Layout FPS de PC (`package/bindings.ini`):**
  - `W A S D`: mover / dirigir · `Mouse1` / `Mouse2`: atirar / mirar
  - `Shift`: correr · `Espaço`: pular / freio de mão · `R`: recarregar · `C`: abaixar
  - `Ctrl` / `Q`: se apoiar (cover) · `Tab`: roda de armas · `CapsLock`: câmera lenta / foco
  - `F` / `E`: entrar/sair de veículo / interagir · `V` / `M`: câmera / mapa · `Esc`: pause
- **Mouse no Mapa do Mundo (`crates/larp-hle/src/mapmouse.rs`):** scroll para zoom, arrastar 1:1, clique esquerdo para waypoint, direito para voltar
- **Ícones de botão no menu F10:** `Auto`, `Xbox`, `PlayStation (PSN)` ou `PC`

### Scripts & Ferramentas Inclusas (`package/`)
- **`configure.cmd`** — aponta a pasta do jogo (`game_scarlett_master.exe`) na primeira execução
- **`series-s.cmd` / `series-x.cmd`** — inicia o jogo em perfil Series S ou Series X lendo `options.ini`
- **`trocar-framegen.cmd`** — assistente em 4 passos: Frame Gen (`FSR 2x` / `XeSS 2x` / `OFF`) → Resolução → FPS Cap (`30/40/60`) → Upscaler Mode
- **`trocar-preset.cmd`** — alterna entre presets (`Baixo`, `Médio`, `Alto`, `Ultra`, `Mesclado`)
- **`converter-save-xbox.cmd`** — conversor gráfico de saves do Xbox Series S|X (XBsync) para PC
- **`F2` Mod Menu** · **`F9`** painel de performance · **`F10`** menu de configurações

---

## Instalação Rápida (Pacote Release)

1. Baixe **`ViceBridgeAMD-v1.0.2-win64.zip`** na aba **Releases** e extraia em uma pasta. *(Se estiver atualizando da `v1.0.1`, preserve suas pastas `data\`, `cache\` e `game-dir.txt`.)*
2. Execute **`configure.cmd`** uma vez e informe a pasta onde está o `game_scarlett_master.exe`.
3. *(Opcional)* Para ativar o pacote completo da `v1.0.2` via `series-x.cmd` / `series-s.cmd`, adicione ao final do **`options.ini`**:
   ```ini
   vicebridge_opts = on
   seam_native = on
   dstorage_bg = on
   zero_log = on
   ```
   *(Observação: `vicebridge_opts = on` ativa `LARP_V27_FG_OUTPUT_CAP=1`, que fixa o render base em 30 FPS quando `frame_rate = 60` e `frame_generation = 2x` estão ativos para entregar `60 FPS` estáveis.)*
4. *(Opcional)* Use **`trocar-framegen.cmd`** e **`trocar-preset.cmd`** para escolher resolução, Frame Gen e preset gráfico.
5. Abra **`series-s.cmd`** ou **`series-x.cmd`**.

---

## Como Compilar do Zero (Desenvolvimento)

Requisitos: **Rust (MSVC x64, 1.88+)** e **Visual Studio Build Tools (C/C++)**.

Para gerar binários portáteis compatíveis com **qualquer CPU x64** (**sem** instruções AVX-512 obrigatórias de Zen 4):

```powershell
git clone https://github.com/JrCGO/ViceBridgeAMD.git
cd ViceBridgeAMD
Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
cargo build --release -p larp
```

*(As dependências como `blake3` e `zlib-rs` já usam despacho em tempo de execução para AVX2/AVX-512 apenas quando a CPU do usuário suportar. Só use `-C target-cpu=native` se o executável for exclusivamente para a máquina local.)*

O binário final será gerado em `target\release\larp.exe`. Copie-o para `bin\larp.exe` junto com os arquivos de `package\`.

### Testes unitários
```powershell
cargo test --workspace -q
```
