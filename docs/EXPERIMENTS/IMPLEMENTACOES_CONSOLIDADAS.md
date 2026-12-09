# Registro Consolidado de Experimentos e Implementações — ViceBridgeAMD

**Diretiva:** [MASTER_ENGINEERING_DIRECTIVE_ViceBridgeAMD.md](../../MASTER_ENGINEERING_DIRECTIVE_ViceBridgeAMD.md) §3.4 · **Data:** 2026-12-09  
**Hardware:** AMD Ryzen 5 7600 + AMD Radeon RX 6800 XT (15,98 GiB VRAM, RDNA 2) · Windows 11 Pro Build `26300` · SSD NVMe `D:` (`Samsung SSD 970 EVO 1TB`)  
**Nota de Governança:** Todas as novas features entraram **opt-in (OFF por padrão)**. `crates/larp-shader/*` e `crates/larp-gpu/src/shader_cache.rs` permaneceram 100% intocados.

---

## T1.1 — AMD Anti-Lag 2 (`LARP_V23_ANTILAG2=1`)
- **Hipótese:** Corrigir a integração do Anti-Lag 2 enviando `Update(nullptr)` no início do tick (`reflex::tick_begin`) e `MarkEndOfFrameRendering` no submit do frame (`reflex::present_begin`), cedendo 100% (`MODE_OFF`) quando houver FG manual (`dlssfg::generated_each() != 0 || xefg::presents()`), reduz latência de fila sem travamento de 100 ms.
- **Arquivos:** `crates/larp-gpu/src/{antilag2.rs,antilag.rs,reflex.rs,lib.rs}`.
- **Validação & Resultado (`play-t11-antilag2.log`):** `600 Update(nullptr) delays asked of the driver` sem erros; `avg=34,9 FPS`, `P50=28,0 ms`, `P95=34,1 ms`, `P99=53,2 ms`. No teste geral (`play-all.log`): ativo e limpo.
- **Decisão:** **Aprovado (Gate C)** como opt-in (`LARP_V23_ANTILAG2=1`, SEM V28).

## T1.2 — High-Resolution Waitable Timer (`LARP_V24_HIRES_TIMER=1`)
- **Hipótese:** Substituir `std::thread::sleep` no wait grosso de `sleep_then_spin` por `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` reduz jitter P95/P99 de pacing.
- **Arquivo:** `crates/larp-gpu/src/frame.rs`.
- **Validação & Resultado:** Teste unitário `hires_waitable_timer_handles_short_waits_cleanly` OK; `play-t12-timer.log` rodou limpo (`avg=35,2 FPS`, `P50=29,0 ms`, `P95=34,3 ms`, `P99=51,5 ms`).
- **Decisão:** **Mantido opt-in** (`LARP_V24_HIRES_TIMER=1`).

## T1.3 — Async Save Writer (`LARP_V26_SAVE_WRITER=1` + `LARP_V26_PROBE=1`)
- **Hipótese:** Mover `write_all` + `sync_all` + `rename` + remoção da versão antiga para thread escritora dedicada (`larp-v26-save-writer`) elimina hitches de autosave (14–37 ms) preservando atomicidade e read-after-write.
- **Arquivos:** `crates/larp-hle/src/modules/{xgamesave.rs,lifecycle.rs}`.
- **Validação & Resultado:**
  - Backup de saves em `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\data\7952987A\saves.pre-t13.bak`.
  - Teste unitário `v26_async_save_writer_preserves_order_and_read_after_write` OK.
  - Em gameplay (`play-all.log`): profile save (`2.012 B`) e autosave (`534.384 B`) gravados sem falhas, e `v26 save writer drain at close drained=true` (< 900 ms).
- **Decisão:** **Aprovado** como opt-in (`LARP_V26_SAVE_WRITER=1`).

## T1.4 — Proteção de Espaço Virtual < 4 GiB (`LARP_LOW_ROOM_MB`)
- **Hipótese:** Reserva opt-in pré-D3D12 + recuperação dinâmica de alocações 32-bit consecutivas evita falhas de `DxcCache` grande sem alterar runs com a flag desligada (cushion padrão de 512 MiB preservado).
- **Arquivos:** `crates/larp-hle/src/modules/{low_room.rs,mod.rs,xmem.rs}`, `apps/larp/src/run.rs`.
- **Validação:** Testes unitários em `low_room::tests` aprovados.
- **Decisão:** **Implementado opt-in** (`LARP_LOW_ROOM_MB=<MiB>`, OFF por padrão).

## T1.5 — Frame Pacing do FG Manual (`porto-fgpace`: V22 + V27 Parte 1, SEM `v27_watch.rs`)
- **Hipótese:** Usar janela de 9 chegadas, holding de até 1/4 do passo, spin de 2 ms fora do lock e cap de saída base (`LARP_V27_FG_OUTPUT_CAP`) estabiliza a cadência quando FSR 3.1.6 FG manual está ativo.
- **Restrição Lista Vermelha (E31):** `v27_watch.rs` / `LARP_V27_DISPLAY_PACED` permanentemente bloqueado (`display_paced_on()` retorna `false`). Ambas as flags `LARP_V22_FG_PACING` e `LARP_V27_FG_OUTPUT_CAP` configuradas como **opt-in (OFF por padrão)**.
- **Arquivos:** `crates/porto-fgpace/`, `crates/larp-gpu/src/{dlssfg.rs,frame.rs,Cargo.toml}`, `crates/larp-hle/src/settings.rs`.
- **Validação:** `22` testes unitários em `porto-fgpace` + `late_pacer_skips_only_superseded_generated_pictures` em `dlssfg::tests` aprovados.
- **A/B no mundo 3D com FG manual 2x (Stage 6d, `play-stage6d-ab.log.err` vs `play-stage6d-v22off.log.err`):** com `LARP_V22_FG_PACING=1`, rajadas `< 8 ms` em caminhada estável caíram **`-76%`** (`17 → 4` quadros nas 7 janelas após entrada), **`0` quadros atrasados/descartados** (vs `2` atrasados / `1` descartado em `V22=0`) e `95th/longest` estabilizados em `15,1–20,7 ms` (`61,2–71,6 presents/s`).
- **Comparativo GPU RT OFF (`play-stage6d-rtoff.log.err`, `LARP_M25_RT_OFF=1` + `V22=1`):** no pico de `6.871 draws/frame`, base subiu de `26,8 fps (37,3 ms/f)` para **`34,6 fps (28,9 ms/f)`** (`99th 32,4 ms`, até `41,5 fps / 79,6 presents/s` FG e `0` quadros `< 8 ms` ou `> 25 ms`), confirmando o teto da GPU em `2560x1440 FSR Balanced + RT`.

## T1.6 — Async World PSOs (`LARP_OPT_ASYNC_WORLD_PSOS=1`, E21)
- **Hipótese:** Após `120` quadros consecutivos de mundo estável (`>= 500` draws/f), PSOs gráficos não-`lasting` são enfileirados em workers sem bloquear a render thread.
- **Arquivos:** `crates/larp-gpu/src/{pipeline/make.rs,pipeline.rs,queue.rs}`.
- **Validação & Resultado (`play-all.log`):** Ativo (`E21: on`), `0` draws perdidos reportados nos logs, contribuiu junto aos demais para queda do P99.

## T2.2 — Cache `zlib` no DirectStorage (`porto-v16`, `LARP_V16_ZLIB_CACHE=1`)
- **Hipótese:** Persistir resultados decodificados de fluxos `zlib`-only em SSD NVMe (`D:`) elimina trabalho recorrente de `zlib-rs` em streaming/load. Convertido para **opt-in (OFF por padrão)**.
- **Arquivos:** `crates/porto-v16/`, `crates/larp-hle/src/modules/{dstorage.rs,dstorage/store.rs}`, `crates/larp-hle/Cargo.toml`.
- **Validação & Resultado (`play-all.log`):** `8` testes de `porto-v16` aprovados; primeira execução populou **`8,59 GB`** (`data.bin` = `8.593.064.330 B`, `index.bin` = `8.913.648 B`) em `cache\dstorage\v16-zlib` com P99 total caindo para **`42,6 ms`** (`-10,7 ms` vs baseline).

## T2.3 — Controles de VRAM/Mips/Margem (`v20margin.rs` + `v20mips.rs`)
- **Hipótese:** Permitir ajuste explícito da margem do orçamento (`LARP_V20_MARGIN_MB`) e priorização de despejo de texturas BC1–BC7 envelhecidas (`>= 2` frames, `LARP_V20_MIPS_BC=1`) antes de texturas não-comprimidas (evitando flashes de câmera).
- **Arquivos:** `crates/larp-gpu/src/{v20margin.rs,v20mips.rs,cardmem.rs,mips.rs,lib.rs}`.
- **Validação:** Todos os testes unitários de `v20margin` e `v20mips` aprovados; pronto para A/B isolado (junto com `LARP_ALIAS_SHARE` e `LARP_MEMORY_ORPHANS`) caso haja pressão de VRAM.

## T2.4 — Catálogo DoF (`dof.rs`) + Medição Real na RX 6800 XT
- **Arquivos:** `crates/larp-gpu/src/{dof.rs,lib.rs}` + análise em [ALVOS_1_A_6.md](../REVERSE_ENGINEERING/ALVOS_1_A_6.md).
- **Resultado-chave:** `pixel 456f02b52910aabc` (`PS_CompositeIndirectDrawBlend`, phase 15) é o #1 consumidor de GPU (`1,562 ms/f`), enquanto `CS_Composite` não executou na cena testada. Switch de desativação mantido pendente de validação `LARP_RECORD` em `t80`/`u7`.

## T3.3 — PoC Seam Nativo (`V35–V40` Compute + Compute Indirect + Graphics/Mesh + `input_buffers` Fast-Skip)
- **Base & Ghidra (`1.0.2.1`, `-readOnly`):** [VerifySeamAudit.java](file:///D:/Tools/ghidra_projects/scripts/VerifySeamAudit.java) confirmou **`16/16` prólogos seguros** sem instruções RIP-relativas, máscara de merge em `0x14615c3a0` (`lo=0x000003fffffdffff`, `hi=0x000003720002f0ff`), barreiras `0x4e34010`, `FUN_140032130` / `FUN_144d9efc0` (`FLAT` idêntico para Graphics/Mesh) e todas as 5 command signatures de `FUN_142479466` (`16B` draw, `20B` indexed, `12B` dispatch 105, `12B` compute indirect, `12B` mesh indirect).
- **Implementação final (opt-in, OFF por padrão):**
  - Fast-path lockless via slots atômicos `descriptor::stage` (`stage::quick` + `seen.named`/`seen.ready` + `stage::take`) cobrindo Compute (`gfx_dispatch` `+0x56a20`, `gfx_execute_indirect` `+0x248ca90`, `gfx_execute_indirect_v3` `+0x248cbe0`) e **Graphics/Mesh** (`gfx_dispatch_mesh` `+0x555e640`, `gfx_execute_indirect_v9` `+0x4e33e10`, `gfx_execute_indirect_v10` `+0x555e800`), com `read_direct_gfx` / `sync_context_after_gfx_direct`, pipelines multi-stage (`1..=3` estágios), `USER_GROUP_BASE`, `NullView` (`null_slot`), SRVs inline de raiz (`MOST_ROOT_SRVS = 8`), `SLOT_STRIDES` (`t255`) via `seam_heap_buffers`, cache lockless `SeamTableMemo` (`SeamTableEpoch`), validação vtable `RESOURCE_FUNCTIONS` em `resource::checked_buffer_bytes` e coerência `ctx+0x32180` / `ctx+0x12520` / `ctx+0x12528`.
  - `ProbeWrapper` e `apps/larp/src/seam.rs` expandidos para **todos os 16 wrappers**.
  - Fast-skip em `draw.rs::input_buffers` quando `slots == 0 && !indexed`.
- **Validação automatizada no mundo 3D (`LARP_INPUT_SCRIPT`, RX 6800 XT):**
  - Sonda Stage 6d (`play-stage6d-probe.log.err`): `gfx_dispatch` em `13.790–17.401` ciclos (`4,1–5,1x` vs fallback), `PipelineOdd -90%`, `NullView`/`ShapeSrv` em `0`; `m25-stage6c.csv` vs baseline: corte de `-20%` a `-43%` no CPU recording das principais fases Graphics/Mesh (`phase 65`, `69`, `67`, `76`, `70`, `73`); A/B sem sonda/V27 (`play-ab-on.log.err` vs `play-ab-off.log.err`): `31,3–49,8 FPS` sem quedas `<30 FPS` e pico de entrada no mundo reduzido de `2.564,1 ms` (`99th 273,0 ms`) para `74,6 ms` (`99th 46,3 ms`).
- **Arquivos:** `crates/larp-game/src/seam.rs`, `crates/larp-gpu/src/{seam,seam_direct,seam_read,draw,resource}.rs`, `apps/larp/src/seam.rs`, [T3.3-seam-native-poc.md](T3.3-seam-native-poc.md).

## T3.4 — Isolamento de Workers DirectStorage (`LARP_T34_DSTORAGE_BG=1`) & Scripts Sincronizados
- **Hipótese (derivada da análise de `GTA5_Enhanced.exe` SGA Gen9):** isolar descompressão/leitura background para evitar disputa nos 12 threads SMT do Ryzen 5 7600 (6C/12T).
- **Implementação (opt-in, OFF por padrão):** workers `dstorage` executam em `THREAD_PRIORITY_BELOW_NORMAL` com teto padrão de 6 threads (`(logical / 2).clamp(2, 6)`), além de chaves `vicebridge_opts`, `seam_native`, `dstorage_bg` e `zero_log` adicionadas em [launch.ps1](../../package/bin/launch.ps1) / [options.ini](../../package/options.ini) e nos launchers locais (`LARP_PRELOAD_THREADS=6`).
- **Validação final:** `cargo test --workspace -q` → **`426 passed; 0 failed; 20 ignored`**; `crates/larp-shader/*` e `shader_cache.rs` intactos; `--release` compilado em `42.80s` e instalado em `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\bin\larp.exe` (`14.671.360` bytes; rollback `larp.exe.pre-t33-p6.bak`).
