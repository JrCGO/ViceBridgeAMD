# ViceBridgeAMD v1.0.0

Camada de compatibilidade otimizada para **AMD Radeon (RDNA 2 / RDNA 3)** no Windows x64, com foco em estabilidade, alto FPS, controles nativos de PC e ferramentas práticas prontas para uso.

---

## Principais Recursos da v1.0.0

### Performance & Estabilidade (AMD Radeon)
- **Root Signature global cache** (`crates/larp-gpu/src/pipeline/host.rs`) + zero-copy `code_bytes`
- **`O(1)` descriptor slot freeing** (`crates/larp-gpu/src/slotfree.rs`)
- **Mescla de estabilidade da base 4.6** (`dlssfg.rs`, `pager.rs`, `object.rs`, `host::host_ram_ok`, `draw::forget_heap`, `xasync.rs`, `barriers.rs`, `descriptor.rs`, `sparse.rs`, `hdr.rs`) mantendo o cache de shaders intacto
- **Correções de crash:** `sysMemAllocator::Free` (`title+0x3bf4`) + guard `safe_4f80b70` (`title+0x4f80b70`)
- **XeSS Frame Generation 2x** e **FSR 3.1 Frame Generation 2x** com suporte a `fg_hudless`, `fg_proxy` e resoluções 1080p / 2.5K / 4K

### Mouse & Teclado Nativo + Prompts
- **Câmera 1:1 via Raw Input** (`darner_mouse = on`), sem aceleração, com sensibilidade ajustável ao vivo no **menu F10** (ou teclas `[` e `]`) e `F6` para soltar/capturar
- **Layout FPS de PC** em `package/bindings.ini`: `Shift` correr, `Espaço` pular, `R` recarregar, `C` abaixar, `Ctrl`/`Q` cover, `Tab` roda de armas, `CapsLock` foco/câmera lenta, `F`/`E` interagir/veículo
- **Mouse no Mapa do Mundo (`mapmouse.rs`):** scroll para zoom, clicar e arrastar para mover o mapa 1:1, clique esquerdo para waypoint, direito para voltar
- **Prompts selecionáveis no menu F10:** `Auto`, `Xbox`, `PlayStation (PSN)` ou `PC` (teclas do teclado)

### Scripts Prontos (`package/`)
- **`trocar-framegen.cmd`** — assistente em 4 passos (FSR 2x / XeSS 2x / OFF → Resolução → FPS Cap → Upscaler Mode)
- **`trocar-preset.cmd`** — troca rápida entre presets gráficos (`Baixo`, `Médio`, `Alto`, `Ultra`, `Mesclado` — todos com **RTGI/BVH Default**)
- **`converter-save-xbox.cmd`** — conversor gráfico de saves do Xbox Series S|X (XBsync) para o PC
- **`F2` Mod Menu** — controle de densidade de tráfego, veículos, teleporte e cheats

---

## Como Compilar do Zero

```powershell
$env:RUSTFLAGS = '-C target-cpu=native'
cargo build --release -p larp
```

O executável será gerado em `target\release\larp.exe`. Copie-o para `bin\larp.exe` junto com os arquivos da pasta `package\`.
