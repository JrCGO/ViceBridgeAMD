# Engenharia Reversa Direcionada — Alvos 1 a 6 (Build `1.0.2.1`)

**Data:** 2026-12-09  
**Alvo binário:** `game_scarlett_master.exe` · Build `1.0.2.1` · `ImageBase 0x140000000` · BLAKE3 `b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93`  
**Projeto Ghidra consultado (`-noanalysis -readOnly`):** `D:\Tools\ghidra_projects\gta6.gpr` (`298.751` funções; 0 bytes modificados)  
**Hardware medido:** AMD Ryzen 5 7600 + AMD Radeon RX 6800 XT (15,98 GiB VRAM, RDNA 2) · `2560x1440`, FSR Quality, cap 60, FG OFF ([m25-baseline.csv](file:///D:/Arquivos/build/Larp/larp-amd-fix-4.5.1/logs/m25-baseline.csv) & [m25-arm3-rt-off.csv](file:///D:/Arquivos/build/Larp/larp-amd-fix-4.5.1/logs/m25-arm3-rt-off.csv))

---

## Alvo 1 — Orçamento de RAM/VRAM e Perfis Series S/X (`0x6F8`, E26, E27)

### Verificações estáticas (Ghidra read-only + `larp-game` + `porto-re`)
- **`frame_settings_mgr_apply` (`+0x1D70C40`) & Copy Site (`+0x1D70B98`):**
  - Bloco de `0x6F8` bytes aplicado 3 vezes no boot (`~4 s`) e mantido idêntico durante gameplay (mudando só em edição do menu F10).
  - Decompilação de `+0x1D70B98` confirma a cópia dos campos finais do bloco `0x6F8`: `+0x638..+0x650`, `+0x680..+0x6b8`, `+0x6c8..+0x6f0` (coincidindo com o intervalo onde residem os 16 campos sem nome que diferem entre Series S e X).
- **Diferenças reais S vs X (E26 + E27):**
  - `23` campos nomeados + `16` words sem nome diferem no bloco `0x6F8`.
  - **O jogo NÃO consulta memória do host (`GlobalMemoryStatus`) para dimensionar pools:** lê uma única flag booleana "is Series S" via registro no boot.
  - **`g_mem_stream_pool_budget` (`+0x9C3E060`)** e **`g_mem_stream_category_budgets` (`+0x98D26E0`)** (verificados xrefs de leitura em `+0x67e510` e `+0x221c0dc`):
    - No `larp`, a substituição do pager (`pager.rs` + `capacities`) já intercepta o alias pool (2.048 MiB) e o write-combined heap (3.840 MiB sob demanda), eliminando a alocação física única de 6.236 MiB do page pool original.
    - Os `~24,6–25,6 GiB` de Private Commit na RX 6800 XT refletem a reserva + commit virtual dos 24 GiB do console/arenas de streaming e ring buffers sob janela 2 (`LARP_V20_STATS`), não necessariamente Working Set ativo (`~10,5 GiB`).

---

## Alvo 2 — Fases de CPU (`78`, `84`, `85`, `90`) e Fases Dominantes na RX 6800 XT (E28)

### Verificações estáticas e medições locais
- **Dispatcher de fases:** `render_phases.invoke` confirmado em `+0x43C3890` (`crates/larp-game/src/hooks.rs:1486`, offset de ID `+0x1C`), e string `Subrender:%02u` em RVA `+0x6779762` (offset de arquivo `0x6778562`, `.rdata` delta `+0x1200`).
- **Mapeamento E28 (`porto-main`) vs medição local RX 6800 XT (`m25-baseline.csv`):**
  - **Phase 90 (`0` draws / `0%` in-seam):** 100% trabalho de CPU fora dos 16 `list-wrappers` (`4,96–10,28` thread-ms/f).
  - **Phase 78 (`438–525` dispatches/f):** ~`6%` in-seam (`0,77–0,86` thread-ms/f), maioria CPU fora dos dispatches baratos; na GPU RX 6800 XT custa **`1,432 ms/f` (`1,256 ms/f` com RT OFF)**.
  - **Phase 84 & 85:** `31%` (balcony, ~88 chamadas/f) e `10%` (`0,43` de `4,08` thread-ms/f) nos wrappers.
  - **Top fases GPU medidas na RX 6800 XT (`24` janelas de baseline):**
    1. `phase 1: lighting` — **`9,848 ms/f`** (cai para **`8,119 ms/f`** com `LARP_M25_RT_OFF=1`).
    2. `phase 11: scene, water` — **`3,728 ms/f`**.
    3. `phase 15: scene, post effects` — **`3,031 ms/f`**.
    4. `phase 36` — **`1,617 ms/f`**.
    5. `phase 78` — **`1,432 ms/f`**.

---

## Alvo 3 (T2.4) — Depth of Field e Post-Effects (`dof.rs` + RX 6800 XT)

### Evidências e descoberta crítica na RX 6800 XT
- **Catalogado em [`crates/larp-gpu/src/dof.rs`](file:///d:/Arquivos/build/Larp/larp-amd-2026.12.06-amd-4.5.1/larp-amd-2026.12.06-amd-4.5.1/crates/larp-gpu/src/dof.rs):** `36` programas (`PS`/`CS`) da build `1.0.2.1`, incluindo os 4 shaders obrigatórios de Temporal Resolve `Role::AwareResolve` (`83d6b67393c1aa6d`, `857144d087e8dbcb`, `c89f7bd38af4f529`, `b2b1ea29bc3987db`).
- **O que REALMENTE rodou na RX 6800 XT (`m25-baseline.csv`):**
  - `CS_Composite_19260497` (`8bdf68156179f2a0`): **`0` ocorrências** nas 24 janelas medidas em `2560x1440` FSR Quality!
  - **`PS_CompositeIndirectDrawBlend_b2bfd10d` (`pixel 456f02b52910aabc` + `vertex e732a8b4bea4c0dd`, `phase 15: scene, post effects`)**: **#1 shader individual mais caro da GPU inteira com `1,562 ms/f`!**
  - `CS_MainBlur_446b3af2` (`compute 03c01507703d7449`): `0,005 ms/f`.
  - `CS_SceneColorTemporalResolveDualOutputDOFAware_ecd3fb1f` (`compute c89f7bd38af4f529`): `0,080 ms/f` (**preservar sempre**).
- **Varredura de strings e `settings.rs`:** nenhuma chave `depthOfField` ou bit DoF dedicado foi encontrada no bloco `0x6F8` (`motion_blur`, `motion_blur_limit`, `motion_blur_scale` estão em `.rdata`, mas `DepthOfField` = 0 hits no executável).
- **Decisão técnica (conforme Diretiva §5 T2.4):** NÃO implementar bypass cego de `456f02b52910aabc` nem troca automática de `CS_Composite` → `CS_SkipComposite` antes de validar `LARP_RECORD` em `u7`/`t80` em build diagnostics (garantindo preservação total de `AwareResolve`).

---

## Alvo 4 — Consumidores de Ray Tracing na RDNA 2 (`E13` + Arm 3)

### Verificações Ghidra (`+0x6b6db0`, `+0x15ccdc0`, `+0x5b28160`, `+0xcbf8a0`)
- **`rt_shadow_bind_scenes` (`+0x6b6db0`) e `gfx_shadow_render_cascades` (`+0x15ccdc0`):** confirmados em Ghidra! Lê `rt_shadow_scene` (`+0x1484d5f40`), testa disponibilidade via `rt_scene_tlas_live` (`+0x144fd8570`), chama `rt_scene_bind` (`+0x145154190`), e possui caminho nativo de fallback quando a cena RT de sombra não está ativa (`bVar7` ajusta índice da técnica).
- **`rt_third_scene` (`+0x5b28160`) e `rt_main_scene_init` (`+0x0cbf8a0`):** confirmados os limites estáticos de alocação (`0x600`/`0xc00` vs `4000`/`8000` conforme flag `0x148d59c28 == 1`) e inicialização de buffers RT globais.
- **Top consumidores RT reais medidos na RX 6800 XT (`m25-baseline.csv` vs `m25-arm3-rt-off.csv`):**
  - `layer: ray-tracing structure builds`: `1,281 ms/f` (cai para `1,124 ms/f` na fila/contabilidade em Arm 3; nota: `LARP_M25_RT_OFF=1` zerou os passes inline de traversal).
  - Passes compute RT eliminados em Arm 3: `36f04a4ed0ad1d9b` (`0,246 -> 0,000 ms/f`), `6d7fe7745ab9c6d8` (`0,190 -> 0,000 ms/f`), `f22a76fcb967ee59` (`0,131 -> 0,000 ms/f`), `b58eb3ca6ee46427` (`0,050 -> 0,000 ms/f`), `3592426e3e9142d8` (`0,033 -> 0,000 ms/f`), `f607780aa8e502d0` (`0,032 -> 0,000 ms/f`).
  - Redução líquida medida em `phase 1: lighting`: **`9,848 -> 8,119 ms/f` (`-1,729 ms/f`)**, e GPU total de **`29,55 -> 27,01 ms/f` (`-2,54 ms/f`)**.

---

## Alvo 5 — Call Sites de Streaming / DirectStorage (`E23` + T2.2)

- **Confirmado armazenamento em NVMe (`D:` = `Samsung SSD 970 EVO 1TB`, `C:` = `Fanxiang S660 1TB`):** elimina o gargalo de HDD descrito em E21/E23 (`porto-main`).
- **Mapeamento na camada HLE (`crates/larp-hle/src/modules/dstorage.rs` e `dstorage/store.rs`):**
  - O pool único de workers serve prioridades via weighted round-robin limitado por `LARP_DSTORAGE_STAGING_MB`.
  - `Lane::flush` completa entradas de status strictly-in-order; `dstorage::is_complete` responde ao loop `Sleep(1)` do título (~1 ms/poll).
  - **Ação já implementada e validada (T2.2 / `LARP_V16_ZLIB_CACHE=1`):** no teste geral (`play-all.log`), o cache `v16-zlib` gravou **`8,59 GB`** (`data.bin` = `8.593.064.330 B`, `index.bin` = `8.913.648 B`) sem erros, preparando leituras diretas sem descompressão CPU `zlib-rs` em execuções subsequentes.

---

## Alvo 6 — Viabilidade do Seam Nativo dos 16 `list-wrappers` (`V35–V40`)

Desmontagem direta dos 16 prólogos em `game_scarlett_master.exe` via Ghidra (`-readOnly` + `DisassembleCommand`):

| Wrapper | RVA | Primeiras instruções (bytes) | Prólogo seguro sem RIP-relativo | Status de relocação |
|---|---|---|---|---|
| `gfx_dispatch` | `+0x56a20` | `41 57 41 56 41 55 41 54 56 57` | **10 bytes** (6 pushes) | **100% seguro (>=5 B)** |
| `gfx_execute_indirect_v2` | `+0x94360` | `41 57 41 56 56 57 53 48 83 ec 40` | **11 bytes** (5 pushes + `sub rsp,0x40`) | **100% seguro** |
| `gfx_draw` | `+0xbfa70` | `41 57 41 56 41 55 41 54 56 57` | **10 bytes** (6 pushes) | **100% seguro** |
| `gfx_compute_dispatch` | `+0x13e340` | `41 57 41 56 41 54 56 57 53` | **9 bytes** (6 pushes) | **100% seguro** |
| `gfx_draw_indexed_alt` | `+0x274750` | `41 57 41 56 41 55 41 54 56 57` | **10 bytes** (6 pushes) | **100% seguro** |
| `gfx_execute_indirect` | `+0x248ca90` | `41 57 41 56 41 55 41 54 56 57` | **10 bytes** (6 pushes) | **100% seguro** |
| `gfx_execute_indirect_v3` | `+0x248cbe0` | `41 57 41 56 41 55 41 54 56 57` | **10 bytes** (6 pushes) | **100% seguro** |
| `gfx_execute_indirect_v4` | `+0x248cd20` | `41 56 56 57 53 48 83 ec 38` | **9 bytes** (4 pushes + `sub rsp,0x38`) | **100% seguro** |
| `gfx_draw_indexed` | `+0x248ce00` | `41 57 41 56 41 55 41 54 56 57` | **10 bytes** (6 pushes) | **100% seguro** |
| `gfx_execute_indirect_v5` | `+0x248d000` | `41 57 41 56 41 55 41 54 56 57` | **10 bytes** (6 pushes) | **100% seguro** |
| `gfx_execute_indirect_v6` | `+0x248d1b0` | `41 57 41 56 41 54 56 57 53` | **9 bytes** (6 pushes) | **100% seguro** |
| `gfx_execute_indirect_v7` | `+0x248d350` | `41 57 41 56 41 55 41 54 56 57` | **10 bytes** (6 pushes) | **100% seguro** |
| `gfx_execute_indirect_v8` | `+0x248d500` | `41 57 41 56 41 54 56 57 53` | **9 bytes** (6 pushes) | **100% seguro** |
| `gfx_execute_indirect_v9` | `+0x4e33e10` | `41 57 41 56 41 55 41 54 56 57` | **10 bytes** (6 pushes) | **100% seguro** |
| `gfx_dispatch_mesh` | `+0x555e640` | `41 56 56 57 53 48 83 ec 28` | **9 bytes** (4 pushes + `sub rsp,0x28`) | **100% seguro** |
| `gfx_execute_indirect_v10` | `+0x555e800` | `41 57 41 56 41 54 56 57 53` | **9 bytes** (6 pushes) | **100% seguro** |

**Conclusão Alvo 6:** **16/16 wrappers têm prólogos de 9–11 bytes livres de instruções RIP-relativas**, permitindo trampolins `JMP rel32` (5 bytes) com zero fixup de deslocamento relativo, mantendo o contrato de só avançar para Tier 3 (V35–V40) após fechar os pré-requisitos V36–V40.
