# Limitações Conhecidas e Hipóteses Abertas — ViceBridgeAMD

**Data:** 2026-12-08

---

## 1. Limitações de Ambiente e Medição

1. **Execução interativa do jogo para benchmarks A/B:** o agente de engenharia pode compilar, testar (`cargo test`), validar hashes, instalar o executável localmente e analisar logs/CSVs gerados, mas a captura de gameplay real em tela (cenas controladas na RX 6800 XT, inspeção visual de pop-in/DoF/artefatos) requer execução local do jogo pelo usuário ou harness automatizado dedicado.
2. **Isolamento de ambiente em `launch.ps1`:** `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\bin\launch.ps1:145` limpa todas as variáveis `LARP_*` do shell antes de iniciar `larp.exe`. Flags experimentais de teste não passam por `series-x.cmd` sem adaptação ou script de benchmark próprio.
3. **Working tree pré-existente:** o workspace contém alterações locais não commitadas (MiniXS-2.1.0 P0/P1 em `texture.rs`, `frame.rs`, `lib.rs`, `shadow.rs`, `watch.rs`, `cold_skip.rs`, `ownedslab.rs`). Todo baseline A/B neste projeto é medido **sobre essa base atual** (preservada intacta).
4. **Snapshots de referência sem `.git`:** `D:\Arquivos\build\teste\porto-main` e `D:\Arquivos\build\teste\larp-main` são exportações sem histórico `.git`; a versão de origem foi identificada por metadados internos (`Cargo.toml`, `STATUS.md`, `docs/fork/SYNC.md`, `docs/fork/porto-lines/`).
5. **TDR padrão do Windows:** confirmado via registro (`HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers`) que `TdrLevel`, `TdrDelay` e `TdrDdiDelay` estão no padrão do Windows (`TdrLevel=3`, `TdrDelay=2 s`, `TdrDdiDelay=5 s`). Um stall de GPU acima de 2 s dispara `DXGI_ERROR_DEVICE_HUNG`.

---

## 2. Hipóteses Abertas (Aguardando Telemetria T2.1 na RX 6800 XT)

1. **Gargalo dominante em 2560×1440 Preset Alto (Ryzen 5 7600 + RX 6800 XT):** no `play.log` recente, o FPS base cai para ~23,6–25,3 fps em cenas de 5.500–7.150 draws/frame. Ainda **não está confirmado** na RX 6800 XT quanto desse frame time é GPU (Lighting / Post-Effects / RT na RDNA 2) versus CPU (gravação de comandos / Phases 78, 84, 85, 90 / preparação do host). `T2.1` (`LARP_M25_SPANS=1` + `LARP_M25_RT_OFF=1`) responderá isso com evidência nível A.
2. **Private Commit real vs Working Set na instalação local:** o `play.log` atual mostrou `11246 MB private and resident` (que é `PrivateWorkingSetSize`, não `Private Commit`). `T2.1` (`LARP_V20_STATS=1` estendido com `PagefileUsage`) revelará o `Private Commit` real e o uso exato de VRAM por pool nos 16 GB da RX 6800 XT.
3. **Armazenamento do drive `D:` (Confirmado):** verificado via `Get-PhysicalDisk` que `D:` é um **Samsung SSD 970 EVO 1TB (NVMe)** (e o disco 0 é Fanxiang S660 1TB NVMe — zero HDDs). Portanto, `T2.2` (`LARP_V16_ZLIB_CACHE`) estará seguro quanto à regra `E23` da Lista Vermelha.
4. **Causa dos picos de 221–323 ms observados no `play.log` recente:** verificar com `M25` / `V26_PROBE` / `E21` se provêm de autosave síncrono, compilação de PSO tardia, streaming DirectStorage ou transição de menu.
5. **DoF no Preset Alto (`T2.4` / Alvo 3):** ainda não confirmado se existe flag nativo de DoF no bloco `0x6F8` de settings ou se `CS_SkipComposite` (`0e0a8a266fe79a4a`) preserva `u7`/`t80` corretamente.
6. **Otimizações de `perf_flags.rs` no `larp-main` (`ASYNC_COPY`, `FAST_BIND`, `ASYNC_RESET`, `TEX_POOL`, `FAST_STAND`, `FAST_VIEWS`):** identificadas na correlação; permanecem como hipóteses futuras caso `M25` confirme limitação de CPU no Ryzen 5 7600.
