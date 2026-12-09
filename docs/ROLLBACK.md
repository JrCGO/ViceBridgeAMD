# Procedimentos de Rollback por Recurso — ViceBridgeAMD

**Data:** 2026-12-08  
**Regra geral:** Toda alteração nova entra atrás de flag **opt-in (default OFF)** e pode ser desativada sem recompilar, além de possuir rollback completo de código e de binário instalado.

---

## 1. Rollback do Binário Instalado Localmente

Antes de cada instalação em `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\bin\larp.exe`, preservar cópia datada/rotulada (ex.: `larp.exe.baseline-minixs.bak`).

Para reverter instantaneamente a instalação local:
```powershell
Copy-Item "D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\bin\larp.exe.baseline-minixs.bak" `
          "D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\bin\larp.exe" -Force
```

> **Nota:** `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\cache\` permanece 100% compatível entre builds enquanto `crates/larp-shader/` e `crates/larp-gpu/src/shader_cache.rs` não forem modificados.

---

## 2. Rollback por Tarefa / Flag

| ID | Feature | Desativação em runtime (sem rebuild) | Rollback de código | Observações |
|---|---|---|---|---|
| **T2.1** | Telemetria (`tdr.rs`, `v20.rs`, `m25.rs`) | Não definir `LARP_V20_STATS`, `LARP_M25_SPANS`, `LARP_M25_RT_OFF`, `LARP_M25_RGP` (todos default OFF). `tdr.rs` apenas lê 3 DWORDs do registro no boot e loga. | Remover os 3 módulos e reverter os blocos `// porto:` em `lib.rs`, `host.rs`, `hostmem.rs`, `cardzones.rs`, `rt.rs`, `larp-hle/src/lib.rs`, `apps/larp/src/hooks.rs`. | Zero estado persistente além do CSV opt-in (`m25-spans.csv`). |
| **T1.1** | Anti-Lag 2 fix (V23) | `LARP_V23_ANTILAG2=0` (ou desativar no menu F10 / `antilag2 = off` em `options.ini`). | Reverter alterações em `antilag2.rs` / `antilag.rs` / `reflex.rs`. | Nunca altera estado persistente do driver após encerrar o processo. |
| **T1.2** | High-Res Waitable Timer (`frame.rs`, V24-lite) | `LARP_V24_HIRES_TIMER=0` (default OFF até aprovação). | Reverter `sleep_then_spin` em `crates/larp-gpu/src/frame.rs` para `std::thread::sleep` + 250 µs spin (MiniXS). | Fallback automático já incluso caso `CreateWaitableTimerExW` falhe. |
| **T1.3** | Async Save Writer (V26) | `LARP_V26_SAVE_WRITER=0` (default OFF até aprovação). | Reverter ganchos em `xgamesave.rs`, `xasync.rs`, `lifecycle.rs` e remover `porto-v26`. | Formato dos saves (`v<N>/manifest` + blobs) é 100% idêntico; sempre manter backup pré-teste de `data\7952987A\saves\`. |
| **T1.5** | Manual FG Pacing (V22 + V27 Parte 1) | `LARP_V22_FG_PACING=0`, `LARP_V27_FG_OUTPUT_CAP=0` (default OFF inicialmente). | Reverter ganchos em `dlssfg.rs`, `frame.rs`, `settings.rs` e remover `porto-fgpace`. | `v27_watch.rs` / `LARP_V27_DISPLAY_PACED` não entram no código. |
| **T1.6** | Async World PSOs (E21) | `LARP_OPT_ASYNC_WORLD_PSOS=0` (default OFF). | Reverter `perf_flags.rs`, `pipeline/make.rs`, `pipeline.rs`, `queue.rs`. | Não altera formato do cache de shaders nem de pipelines. |
| **T2.2** | Cache `zlib` DirectStorage (V16) | `LARP_V16_ZLIB_CACHE=0` (default OFF inicialmente). | Reverter ganchos em `dstorage.rs`, `dstorage/store.rs` e remover `porto-v16`. | Armazenado em subpasta isolada `<cache>/dstorage/v16-zlib/`; pode ser removida sem afetar o cache BCPack nem o shader cache. |
| **T2.3** | Controles RAM/VRAM (`ALIAS_SHARE`, `MEMORY_ORPHANS`, `v20mips`, `v20margin`) | Remover/zerar `LARP_ALIAS_SHARE`, `LARP_MEMORY_ORPHANS`, `LARP_V20_MIPS_BC`, `LARP_V20_MARGIN_MB`. | Reverter `v20mips.rs`, `v20margin.rs` e seus ganchos em `mips.rs` / `cardmem.rs`. | Zero estado persistente em disco. |
