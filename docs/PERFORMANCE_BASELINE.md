# Baseline de Desempenho e Metodologia — ViceBridgeAMD

**Data:** 2026-12-09  
**Status:** **Gate B APROVADO — Baseline real capturado na RX 6800 XT (`2560x1440`, FSR Quality, 60 FPS cap, FG OFF)**

---

## 1. Ambiente de Referência Confirmado

| Componente | Especificação verificada |
|---|---|
| SO | Microsoft Windows 11 Pro, `10.0.26300` (Build `26300`) |
| CPU | AMD Ryzen 5 7600 (6 núcleos / 12 threads, Zen 4) |
| GPU | AMD Radeon RX 6800 XT (15,98 GiB VRAM, RDNA 2) |
| Driver GPU | Adrenalin `32.0.21045.29003` (`25.10.45.29-261112a-206089C`) |
| RAM | 31,66 GiB (`33.997.832.192 bytes`) |
| Armazenamento (`D:`) | Samsung SSD 970 EVO 1TB (NVMe) |
| TDR Windows (somente leitura) | `TdrLevel=default (3)`, `TdrDelay=default (2 s)`, `TdrDdiDelay=default (5 s)` |
| Binário do jogo | `game_scarlett_master.exe` Build `1.0.2.1`, BLAKE3 `b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93` |
| Perfil de teste atual (`settings.ini`) | Series X, `2560x1440`, FSR Quality (`sharpening=0.4`), `borderless=on`, Preset Alto (`graphics_quality_preset=2`, RT ligado) |

---

## 2. Pré-Leitura Observada (Log Existente — Pré-T2.1, Não Controlado)

Extraído de `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\logs\play.log` (sessão anterior com `xess_fg=2`, `frame_rate=30`, `antilag2=on` [pausado pelo XeSS FG], `2560x1440` Preset Alto):

- **Menu / cena leve (~84–90 draws/frame):** 30,0 fps estável, P50 33,3 ms, P95 33,7 ms, P99 33,8 ms; picos isolados de transição em 221,4 ms e 323,0 ms.
- **Gameplay pesado (5.547–7.151 draws/frame):** queda para **23,6–25,3 fps base** (`42,4 ms/frame`, P50 41,4 ms, P95 45,3 ms, P99 58,3 ms, max 59,6 ms; `2,6–6,9 ms preparing`; `4,7 ms on the GPU` estimado).
- **Memória reportada pelo `shadow.rs`:** `11.246 MB private and resident` (**Private Working Set**, não Private Commit — lacuna corrigida em `T2.1`).

> **Classificação:** **Evidência observacional pré-baseline** (não comparável A/B por envolver XeSS FG 2x e rota não padronizada).

---

## 3. Protocolo Oficial de Captura A/B (RX 6800 XT)

Regras obrigatórias (Seção 4.2 da Diretiva):
1. Mesma cena, rota, câmera, resolução (`2560x1440`), Preset Alto e cache quente.
2. **Para medições de gargalo puro e comparabilidade:** executar **com Frame Generation OFF** (`xess_fg=off`, `frame_generation=off`) e cap definido conforme o teste (cap 60 para medir headroom real de GPU/CPU sem bater no teto de 30; cap 30 para testes de lock/pacing T1.2).
3. **Atenção ao `launch.ps1`:** como `bin\launch.ps1:145` limpa variáveis `env:LARP_*`, executar os arms de telemetria diretamente via `larp.exe` com exatamente o mesmo conjunto base de variáveis (ver comandos em `docs/EXPERIMENTS/T2.1-telemetry.md`).
4. Preservar todos os logs brutos e CSVs em `artifacts/experiments/<ID>-<nome>/` (fora do Git).
5. Nunca julgar memória apenas por Working Set — registrar sempre `Private Commit`, `Private Working Set` e VRAM por pool (`LARP_V20_STATS=1`).

---

## 4. Tabela de Baseline Controlado — RX 6800 XT (Reproduzido em 2026-12-09)

Célula fixa: **Series X, `2560x1440`, FSR Quality (67%), Preset Alto, RT ON, Cap 60 FPS, Frame Generation OFF, cache quente**.

| Arm | Configuração | Janelas mundo | FPS (med / média) | P50 (ms) | P95 (ms) | P99 (ms) | Delta P95 (ms) | Prep (ms) | Private Commit (MiB) | Private WS (MiB) | VRAM Local (MiB) |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **Arm 0 (Run 1)** | Controle (flags OFF) | 15 | 28,6 / 29,7 | 34,3 | 40,3 | 42,7 | 10,8 | 3,4 | — | 10.303 | — |
| **Arm 0 (Run 2)** | Controle (flags OFF) | 17 | 30,1 / 31,2 | 33,3 | 38,2 | 41,3 | 10,2 | 2,9 | — | 10.082 | — |
| **Arm 2** | `LARP_V20_STATS=1` + `LARP_M25_SPANS` | 23 (3.759 quadros CSV) | 29,7 / 30,0 | 33,4 | 39,2 | 43,9 | 11,0 | 3,3 | **24.606** | **10.391** | **11.724 / 14.981** |
| **Arm 3** | Arm 2 + `LARP_M25_RT_OFF=1` (diagnóstico) | _opcional_ | _pendente_ | _pendente_ | _pendente_ | _pendente_ | _pendente_ | _pendente_ | _pendente_ | _pendente_ | _pendente_ |

### Overhead de Telemetria (`Arm 2` vs média `Arm 0`)
- FPS mediano: `29,7` vs `29,35` (dentro do ruído experimental, **<2%**).
- P50 / P95: `33,4 / 39,2 ms` vs `33,8 / 39,25 ms` (**overhead desprezível** para diagnóstico).

### Raio-X GPU & CPU na RX 6800 XT + Ryzen 5 7600 (`m25-baseline.csv`, 3.759 quadros de mundo)
- **Total GPU `graphics` queue:** **`29,55 ms/frame`** (picos de `34,5–36,3 ms` nas ruas densas); **`compute` queue:** `0,00 ms/frame`. **Gargalo dominante confirmado: GPU-bound na RX 6800 XT.**
- **Total CPU recording (soma nos workers):** `145,58 thread-ms/frame` (`Prep = 3,3 ms`).
- **Top 5 Fases de GPU:**
  1. `phase 1: lighting`: **9,71 ms/frame** (32,9%)
  2. `phase 11: scene, water`: **3,67 ms/frame** (12,4%)
  3. `phase 15: scene, post effects`: **3,01 ms/frame** (10,2%)
  4. `phase 36`: **1,57 ms/frame** (5,3%)
  5. `phase 78`: **1,39 ms/frame** (4,7%) — inclui `layer: ray-tracing structure builds` (**1,245 ms/frame**, max 4,97 ms)
- **Top 5 Shaders / Itens de GPU:**
  1. `phase 15` — `draws: vertex e732a8b4bea4c0dd + pixel 456f02b52910aabc` (**`PS_CompositeIndirectDrawBlend`, DoF!**): **1,552 ms/frame** (max 2,31 ms)
  2. `phase 78` — `layer: ray-tracing structure builds` `[RT]`: **1,245 ms/frame** (max 4,97 ms)
  3. `phase 1` — `compute 39f0e9aeb156a61c`: **1,022 ms/frame** (max 1,40 ms)
  4. `phase 1` — `compute 191ecaed66eea3b1`: **0,812 ms/frame** (max 2,30 ms)
  5. `phase 36` — `compute f8425d3c03df62a0`: **0,641 ms/frame**
- **Top 5 Fases de CPU (gravação):**
  1. `phase 65: g-buffer, depth prepass`: **11,99 thread-ms/f**
  2. `phase 69: g-buffer, batch lod`: **11,08 thread-ms/f**
  3. `phase 1: lighting`: **9,54 thread-ms/f**
  4. `phase 67`: **8,87 thread-ms/f**
  5. `phase 78`: **8,59 thread-ms/f**
- **Memória VRAM (`LARP_V20_STATS=1`, fim da sessão):** `11.724 / 14.981 MiB` (`2.319 MiB` abaixo do target `14.044 MiB`, **0 despejos**): `streamed textures 2.820` (`kept mips 1.752`), `texture objects 2.615`, `driver/runtime/unpooled 2.203`, `title memory copies 1.269`, `geometry pieces 1.052`, `ray tracing 889`, `free heaps 516`, `bind 184`, `fed graphics heap 174`.
- **Memória RAM:** **Private Commit = `24.606 MiB` (~24,0 GiB)** vs **Private Working Set = `10.391 MiB` (~10,1 GiB)** (confirmando ADR 0043).
