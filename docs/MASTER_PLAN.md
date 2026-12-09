# Plano Mestre de Execução — ViceBridgeAMD

**Data:** 2026-12-08  
**Hardware-alvo confirmado:** AMD Ryzen 5 7600 (6C/12T, Zen 4) · 32 GB RAM · AMD Radeon RX 6800 XT (15,98 GiB VRAM, RDNA 2, Adrenalin `32.0.21045.29003`) · Windows 11 Pro Build `26300`.  
**Binário validado:** `game_scarlett_master.exe` Build `1.0.2.1`, `120.181.760 bytes`, `ImageBase 0x140000000`, BLAKE3 `b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93` ([BINARY_VALIDATION.md](BINARY_VALIDATION.md)).  
**Baseline de testes:** `351 passed, 0 failed, 20 ignored` (`cargo test --workspace`).

---

## 1. Regras de Governança Ativas

1. **Preservação absoluta do Shader Cache:** jamais editar `crates/larp-shader/*` ou `crates/larp-gpu/src/shader_cache.rs`. Conferir BLAKE3 após cada build.
2. **Um ajuste isolado por vez:** cada item abaixo segue o ciclo completo `INSPECIONAR → IMPLEMENTAR → cargo test → cargo build --release → INSTALAR EM D:\Arquivos\build\Larp\larp-amd-fix-4.5.1 → MEDIR A/B → DECIDIR`.
3. **Sem push / sem release sem autorização explícita.**
4. **Sem alteração destrutiva no Git** (preservar ajustes MiniXS-2.1.0 P0/P1 da working tree) e **sem alteração destrutiva em `D:\Tools\ghidra_projects\gta6.*`**.
5. **Defaults preservados:** toda feature nova entra **opt-in (OFF por padrão)** até medição A/B reproduzível na RX 6800 XT.
6. **Lista Vermelha bloqueada:** não portar `v27_watch.rs` / `LARP_V27_DISPLAY_PACED` (E31), não combinar `SetFrameGenFrameType(true)` com FG manual (V28), não rebaixar prioridade de threads auxiliares (E22), não julgar RAM apenas por Working Set (ADR 0043).

---

## 2. Matriz de Execução Priorizada (Ação 6)

| ID | Prioridade | Fase | Estado atual (Confirmado) | Evidência | Dependências | Risco | Arquivos envolvidos | Métrica de sucesso | Testes | Decisão recomendada |
|---|---|---|---|---|---|---|---|---|---|---|
| **T2.1** | **P0 (1º)** | Etapa B (Telemetria) | Ausente (`hostmem` preso em `DEBUG`; sem `Private Commit` em release; sem `m25.rs`/`tdr.rs`) | Código local + `larp-main` `M25.md`/`V20.md`/`tdr.rs` | Nenhuma | **Baixo** (100% opt-in; 0 impacto com flags OFF) | Novos: `tdr.rs`, `v20.rs`, `m25.rs`. Editados: `larp-gpu/src/{lib,host,hostmem,cardzones,rt}.rs`, `larp-hle/src/lib.rs`, `apps/larp/src/hooks.rs` | Baseline completo na RX 6800 XT: 13 pools VRAM/RAM + `Private Commit` + `Working Set` + `m25-spans.csv` (GPU/CPU ms por fase) + log TDR; overhead `V20` <1% | `cargo test` (+8 testes), controle vs `V20_STATS=1` vs `M25_SPANS=1` vs `M25_RT_OFF=1`, checagem cache | **Aprovar e implementar primeiro** (desbloqueia todas as medições reais). |
| **T1.1** | **P1 (2º)** | Etapa C (Quick Win #1) | Bugado (`antilag.rs` envia `ApiDataV1` em vez de `Update(nullptr)` e omite `MarkEndOfFrameRendering`) | `antilag.rs` local vs `larp-main/antilag2.rs` (V23) | Baseline T2.1 | **Baixo-Médio** (proibido V28/FG manual) | `crates/larp-gpu/src/{antilag2.rs,antilag.rs,reflex.rs,lib.rs}` | Com FG off: `Update(nullptr)` + `MarkEndOfFrameRendering` ativos sem erro de driver; redução de fila/latência ou melhoria P95/P99; com FG manual/XeSS FG: **cede 100% (`MODE_OFF`)** sem trava de 100 ms | Unit tests + 4 cenários matriz (AL off, AL on sem FG, FG manual + AL off, FG manual + AL disponível), alt-tab/resize/close | **Implementar após baseline T2.1** (SEM V28). |
| **T1.2** | **P1 (3º)** | Etapa D | Parcial (`frame.rs` usa `std::thread::sleep` + spin 250 µs; já tem `LARP_EVEN_PACING=1`) | `frame.rs` local + `porto-main` `E6`/`V24` (`status: open`) | Baseline T2.1 | **Baixo-Médio** (clean-room Win32 timer) | `crates/larp-gpu/src/frame.rs` | Em 30 FPS (e 40/60): redução de jitter P95/P99 e delta quadro-a-quadro sem aumento relevante de CPU e sem rajadas catch-up; fallback seguro se timer falhar | Unit tests de duração/fallback + A/B 30 FPS com/sem `LARP_EVEN_PACING=1` | **Implementar opt-in (`LARP_V24_HIRES_TIMER=1`)** após T1.1. |
| **T1.3** | **P1 (4º)** | Etapa D | Síncrono (`xgamesave.rs` faz `write_all` + `sync_all` + `rename` na thread do jogo) | `xgamesave.rs` local + `larp-main/crates/porto-v26` (`14–37 ms` hitches) | Backup de saves + T2.1 | **Médio** (integridade de save / shutdown) | Novo: `crates/porto-v26/` (ou módulo em `larp-hle`). Editados: `xgamesave.rs`, `xasync.rs`, `lifecycle.rs`, `modules/mod.rs` | Hitches de autosave eliminados na thread do jogo; 0 corrupção/perda; read-after-write íntegro; drain `<=900 ms` no fechamento | Unit tests (ordem, read-after-write, erro I/O, drain), autosave repetido, load pós-save, close durante save | **Implementar opt-in (`LARP_V26_SAVE_WRITER=1` + `LARP_V26_PROBE=1`)** após T1.2. |
| **T1.5** | **P2 (5º)** | Etapa D | Manual FG (`fg_proxy=off`) usa `Condvar::wait_timeout` e descarta gerados em `catch_up()` | `dlssfg.rs` local + `larp-main/crates/porto-fgpace` (V22 + V27 Parte 1) | Baseline FG manual | **Médio** (diferença arquitetural em `dlssfg.rs` + falta `setting_rate`) | `crates/porto-fgpace/` (V22 + V27 Parte 1 apenas), `dlssfg.rs`, `frame.rs`, `settings.rs` | Cadência FSR 3.1.6 FG manual estabilizada (~16,9 ms alvo em 60 out), queda drástica em `dropped` / `late`, **0 código de `v27_watch.rs`** | Unit tests + A/B FSR 3.1.6 manual (`fg_proxy=off`), confirmar exclusão de Anti-Lag 2 | **Implementar opt-in** (SOMENTE V22 + V27 Parte 1) após T1.3. |
| **T1.4** | **P3 (6º)** | Etapa D | **Parcialmente já atendido!** `xmem::reserve_low4g_cushion()` já roda default ON (512 MiB). `tdr.rs` já entra em T2.1. | `xmem.rs:64-119`, `run.rs:127` vs `larp-main/low_room.rs` | T2.1 (`tdr.rs`) | **Baixo** | `crates/larp-hle/src/modules/xmem.rs` (opcional `low_room.rs`) | Sem falha 32-bit em `DxcCache` grande; re-reserva opcional se múltiplos allocs 32-bit ocorrerem | Testes unitários + verificação de boot | **Baixa prioridade** (só portar `LARP_LOW_ROOM_MB`/re-hold se houver evidência de falha além do cushion atual). |
| **T1.6** | **P2 (7º)** | Etapa D | `LARP_PIPELINE_WAIT_MS` já existe; falta `LARP_OPT_ASYNC_WORLD_PSOS` (E21) | `pipeline/make.rs` local vs `larp-main/pipeline/make.rs:550` | T2.1 (confirmar se há freezes de PSO) | **Médio** (trade-off visual: 1 quadro de pop-in) | `perf_flags.rs`, `pipeline/make.rs`, `pipeline.rs`, `queue.rs` | Redução de spikes `>100 ms` causados por PSO inédito em gameplay contínuo (`>=120` frames) sem congelar `lasting` pipelines nem invalidar cache | Unit tests + teste visual de pop-in em deslocamento rápido | **Implementar opt-in (`LARP_OPT_ASYNC_WORLD_PSOS=1`, default OFF)** se baseline confirmar stalls de PSO. |
| **T2.2** | **P2 (8º)** | Etapa E | `dstorage/store.rs` cacheia só BCPack; `zlib`-only descomprime sempre | `dstorage.rs`/`store.rs` vs `larp-main/crates/porto-v16` | Confirmar `D:` é SSD/NVMe + T2.1 | **Baixo-Médio** (I/O em disco se fosse HDD) | `crates/porto-v16/` (ou módulo em `larp-hle`), `dstorage.rs`, `dstorage/store.rs` | Queda de CPU em inflate `zlib` e carregamento/streaming mais rápido (quente vs frio), cap respeitado (32 GiB) | Unit tests CRC/corrupção/cap + A/B frio vs quente | **Implementar opt-in (`LARP_V16_ZLIB_CACHE=1`)** após confirmar tipo de disco `D:`. |
| **T2.3** | **P2 (9º)** | Etapa E | `LARP_ALIAS_SHARE` e `LARP_MEMORY_ORPHANS` já existem (OFF na RX 6800 XT); faltam `v20mips`/`v20margin` | `cardmem.rs`, `memory.rs`, `mips.rs` + ADR 0043/0050 | Baseline T2.1 (VRAM/Private Commit reais) | **Médio** (`ORPHANS` pode dar 1 quadro zero se mal usado; `ALIAS_SHARE` afeta barreiras) | Primeiro apenas A/B de flags já existentes; se necessário `v20mips.rs`, `v20margin.rs` | Redução real de **Private Commit** e/ou VRAM por pool sem regressão em P95/P99 nem artefatos em cortes de câmera | A/B isolado (1 flag por vez) medindo `Private Commit`, VRAM por pool, P95/P99 e captura visual | **Testar flags já existentes primeiro** usando T2.1; portar `v20mips`/`v20margin` só se houver pressão de VRAM. |
| **T2.4 + RE Alvo 3** | **P2 (10º)** | Etapa E/F | `dof.rs` ausente; no `larp-main` é só catálogo sem switch | `larp-main/dof.rs` + Ghidra `gta6.gpr` | Baseline T2.1 + análise Ghidra | **Médio** (risco de quebrar `u7`/Temporal Resolve) | Pesquisa Ghidra (`0x6F8` settings / post-effects) + teste controlado | Eliminar borrado distante no Preset Alto preservando 100% dos 4 shaders `AwareResolve` e sem artefatos em `u7`/`t80` | Captura comparativa de cena controlada | **Investigar em Ghidra (Alvo 3) antes de qualquer código.** |
| **RE Alvos 1, 2, 4, 5** | **P2** | Etapa F | Projeto Ghidra `D:\Tools\ghidra_projects\gta6.gpr` validado com match 100% BLAKE3 | `BINARY_VALIDATION.md` + `SYMBOLS.md` | Backup de `gta6.gpr`/`gta6.rep` + baseline T2.1 | **Baixo** (somente leitura) | Relatórios em `docs/REVERSE_ENGINEERING/` | Mapas causais: (1) 16 campos S/X em `0x6F8` e criadores de VRAM/Commit; (2) Phases 78/84/85/90; (4) 15 consumidores RT RDNA 2; (5) callers streaming | Verificação cruzada de RVAs e referências no binário 1.0.2.1 | **Executar Alvos 1–3 logo após baseline T2.1** (em paralelo sem tocar no código). |
| **T3.1–T3.3** | **P3** | Etapa G | Bloqueado até telemetria + quick wins estabilizados | Diretiva Etapa G | Gate B + Gate C + RE Alvos 1–6 | **Alto** | `shader_replace`, `dstorage`, seam nativo (V35–V40) | Top-5 shaders reais na RX 6800 XT; viabilidade por wrapper antes de qualquer hook | Benchmarks dedicados + verificação visual | **Não iniciar antes do Gate B e Etapa F.** |

---

## 3. Fluxo de Instalação Local e Benchmark Reproduzível

- **Compilação:** `cargo build --release -p larp` gera `target\release\larp.exe`.
- **Instalação local segura:** fazer backup prévio de `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\bin\larp.exe` (ex.: `larp.exe.pre-t21.bak`) antes de copiar `target\release\larp.exe` para `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\bin\larp.exe`.
- **Preservação de cache e saves:** nunca apagar `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\cache\` nem `data\`. Antes de testar T1.3 (`xgamesave`), criar cópia de segurança completa de `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\data\7952987A\saves\`.
- **Atenção ao `launch.ps1`:** como `launch.ps1:145` remove `env:LARP_*`, qualquer flag nova de teste deve ser passada via invocação controlada de `larp.exe` ou opção explícita opt-in no launcher, verificando sempre no `logs\play.log` o anúncio de ativação da flag.


---

## 4. Status de implementação e validação (2026-12-09)

| ID | Flag (opt-in) | Estado | Arquivos |
|---|---|---|---|
| **T2.1** | `LARP_V20_STATS=1` / `LARP_M25_SPANS` / `LARP_M25_RT_OFF=1` | **Aprovado (Gate B)** (`<2%` overhead) | `tdr.rs`, `v20.rs`, `m25.rs`, `host.rs`, `hostmem.rs`, `rt.rs` |
| **T1.1** | `LARP_V23_ANTILAG2=1` | **Aprovado (Gate C)** (`600` updates limpos; cede sob FG) | `antilag2.rs`, `reflex.rs` |
| **T1.2** | `LARP_V24_HIRES_TIMER=1` | **Implementado e validado** (`play-t12-timer.log` + `play-all.log`) | `frame.rs` |
| **T1.3** | `LARP_V26_SAVE_WRITER=1` (+ `LARP_V26_PROBE=1`) | **Aprovado** (autosaves gravados async; `drained=true` no fechamento) | `xgamesave.rs`, `lifecycle.rs` |
| **T1.4** | `LARP_LOW_ROOM_MB` | **Implementado opt-in** (recuperação dinâmica `< 4 GiB` + cushion padrão) | `low_room.rs`, `xmem.rs`, `apps/larp/src/run.rs` |
| **T1.5** | `LARP_V22_FG_PACING=1` / `LARP_V27_FG_OUTPUT_CAP=1` | **Implementado opt-in (V22 + V27 Parte 1)**; `v27_watch.rs` / `DISPLAY_PACED` bloqueado | `crates/porto-fgpace`, `dlssfg.rs`, `frame.rs`, `settings.rs` |
| **T1.6** | `LARP_OPT_ASYNC_WORLD_PSOS=1` | **Implementado e validado** (`play-all.log`: `E21: on`, 0 drops) | `pipeline/make.rs`, `pipeline.rs`, `queue.rs` |
| **T2.2** | `LARP_V16_ZLIB_CACHE=1` | **Implementado e validado** (`8,59 GB` populados em NVMe `D:`, P99 `53,3 -> 42,6 ms`) | `crates/porto-v16`, `dstorage.rs`, `dstorage/store.rs` |
| **T2.3** | `LARP_V20_MARGIN_MB` / `LARP_V20_MIPS_BC=1` (+ `ALIAS_SHARE`, `MEMORY_ORPHANS`) | **Implementado opt-in** + flags A/B prontas | `v20margin.rs`, `v20mips.rs`, `cardmem.rs`, `mips.rs` |
| **T2.4 + RE** | Catálogo + Ghidra read-only | **Concluído (Alvos 1–6)** — ver [ALVOS_1_A_6.md](REVERSE_ENGINEERING/ALVOS_1_A_6.md) | `dof.rs`, [IMPLEMENTACOES_CONSOLIDADAS.md](EXPERIMENTS/IMPLEMENTACOES_CONSOLIDADAS.md) |
| **T3.3** | `LARP_V35_DISPATCHER=1` / `LARP_T33_SEAM_REC=1` / `LARP_V36_PLAIN_READ=1` / `LARP_V35_PROBE=1` / `LARP_V35_ALL_WRAPPERS=1` | **Fase 6 (6d) instalada opt-in (Compute + Indirect + Graphics/Mesh multi-stage, `NullView`/`RootSrv`/`SLOT_STRIDES`, `SeamTableMemo`, 16/16 wrappers + auditoria Ghidra 16/16 + teste 3D `LARP_INPUT_SCRIPT`)** | `larp-game::seam`, `larp-gpu::{seam,seam_direct,seam_read,draw,resource}`, `apps/larp/src/seam.rs`, [T3.3-seam-native-poc.md](EXPERIMENTS/T3.3-seam-native-poc.md) |
| **T3.4** | `LARP_T34_DSTORAGE_BG=1` (+ chaves `launch.ps1`/`options.ini`) | **Implementado opt-in** (`BELOW_NORMAL` + teto 6 workers no 6C/12T) | `crates/larp-hle/src/modules/dstorage.rs`, `package/bin/launch.ps1`, `package/options.ini` |

Launchers: [series-x-t33-seam.cmd](file:///D:/Arquivos/build/Larp/larp-amd-fix-4.5.1/series-x-t33-seam.cmd) (zero-log gameplay com T1–T3.4) · `series-x-all.cmd` → `logs\play-all.log`. Rollback: `bin\larp.exe.pre-t33-p6.bak` e `data\7952987A\saves.pre-t13.bak`.
