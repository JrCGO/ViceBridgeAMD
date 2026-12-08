# ViceBridgeAMD v1.0.1

Camada de compatibilidade otimizada para **AMD Radeon (RDNA 2 / RDNA 3)** no Windows x64, unindo as correções de estabilidade mais recentes (**4.6 + 4.6.1**), otimizações de performance, controles nativos de PC FPS, suporte completo ao mouse no mapa e utilitários prontos para uso.

---

## Novidades da v1.0.1

- **Mescla completa das correções da base `4.6.1`** (sem invalidar o cache de shaders):
  - **XeSS Frame Generation (`xefg.rs`, `planes.rs`, `host.rs` — PR #639):** retém os buffers de *depth* e *motion vectors* até a command list concluir e garante layout `COPY_SOURCE` exato no buffer `hudless`, eliminando travamentos/GPU hangs em AMD.
  - **Fim do flicker preto no FSR Frame Generation (`fsrfg.rs`, `dlssfg.rs`, `overlay.rs` — PR #622):** corrige frames pretos em RX 6000 / 7000 / 9000 com FSR 2x e melhora o status do Anti-Lag 2 no painel F9.
  - **Correção de Page-Fault / Device Lost (`sparse.rs`, `host.rs` — issue #698):** sincroniza a fila gráfica com as cópias de geometria em streaming antes de trocar *tile mappings* (`LARP_TILES_AFTER_COPIES`).
  - **AMD Compiler Guard (`d3d12ma/seh_guard.c`, `pipeline/blobs.rs`, `pipeline/make.rs` — PR #584):** protege a criação de pipelines com SEH — se o compilador de shaders do driver AMD falhar, o jogo registra e pula o pipeline sem fechar.
  - **Race de Descriptor Slot + VRAM atômica (`descriptor/host.rs`, `cardmem.rs` — PRs #726 e #727).**
  - **Subresource copy layout (`barriers.rs`, `resource.rs`, `list.rs` — PR #393)** e melhorias de saves/teclado (`xgamesave.rs` PR #725, `mnk.rs` issue #741 AZERTY).
- **Presets gráficos corrigidos (`package/presets/`):**
  - **RTGI / BVH (`bvh_quality`, `global_illumination_quality`, `rt_*`)** fixados em `default` em todos os presets para evitar bugs de sombras/carros.
  - **LOD / Árvores / Imposters (`lod_scale`, `grass_lod`, `tree_quality`, `imposter_quality`, `small_cull_threshold`, `tex_lod_scale_*`)** fixados em `default` para eliminar pop-in agressivo de folhas e objetos.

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
  - `W A S D`: mover / dirigir
  - `Mouse1` / `Mouse2`: atirar / mirar
  - `Shift`: correr · `Espaço`: pular / freio de mão · `R`: recarregar · `C`: abaixar
  - `Ctrl` / `Q`: se apoiar (cover) · `Tab`: roda de armas · `CapsLock`: câmera lenta / foco
  - `F` / `E`: entrar/sair de veículo / interagir · `V` / `M`: câmera / mapa · `Esc`: pause
- **Mouse no Mapa do Mundo (`crates/larp-hle/src/mapmouse.rs`):** scroll para aproximar/afastar zoom, clicar e arrastar para mover o mapa 1:1, clique esquerdo para waypoint, clique direito para voltar
- **Ícones de botão no menu F10:** `Auto`, `Xbox`, `PlayStation (PSN)` ou `PC` (teclas do teclado)

### Scripts & Ferramentas Inclusas (`package/`)
- **`configure.cmd`** — aponta a pasta do jogo (`game_scarlett_master.exe`) na primeira execução
- **`series-s.cmd` / `series-x.cmd`** — inicia o jogo em perfil Series S (mais leve/estável para 60 FPS) ou Series X
- **`trocar-framegen.cmd`** — assistente em 4 passos: Frame Gen (`FSR 2x` / `XeSS 2x` / `OFF`) → Resolução → FPS Cap (`30/40/60`) → Upscaler Mode
- **`trocar-preset.cmd`** — alterna entre presets (`Baixo`, `Médio`, `Alto`, `Ultra`, `Mesclado` — todos com RTGI/BVH e LOD `default`)
- **`converter-save-xbox.cmd`** — conversor gráfico de saves do Xbox Series S|X (XBsync) para PC
- **`F2` Mod Menu** — controle de densidade de tráfego, veículos, teleporte e cheats · **`F9`** painel de performance · **`F10`** menu de configurações

---

## Instalação Rápida (Pacote Release)

1. Baixe **`ViceBridgeAMD-v1.0.1-win64.zip`** na aba **Releases** e extraia em uma pasta.
2. Execute **`configure.cmd`** uma vez e informe a pasta onde está o `game_scarlett_master.exe`.
3. *(Opcional)* Use **`trocar-framegen.cmd`** e **`trocar-preset.cmd`** para escolher resolução, Frame Gen e preset gráfico.
   - **Dica para 60 FPS lisos com XeSS 2x:** use `series-s.cmd` + `trocar-framegen.cmd` → `XeSS 2x` + `30 FPS` cap (o jogo trava em 30.0 base e o XeSS dobra para 60.0 cravados sem judder).
4. Abra **`series-s.cmd`** ou **`series-x.cmd`**.

---

## Como Compilar do Zero (Desenvolvimento)

Requisitos: **Rust (MSVC x64)** e **Visual Studio Build Tools (C/C++)**.

```powershell
git clone https://github.com/JrCGO/ViceBridgeAMD.git
cd ViceBridgeAMD
$env:RUSTFLAGS = '-C target-cpu=native'
cargo build --release -p larp
```

O binário final será gerado em `target\release\larp.exe`. Copie-o para `bin\larp.exe` junto com os arquivos de `package\`.

### Testes unitários
```powershell
cargo test -p larp-gpu --lib
cargo test -p larp-hle --lib
```
