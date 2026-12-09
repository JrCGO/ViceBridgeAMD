# Validação do Binário de Referência (`game_scarlett_master.exe`)

**Data de validação:** 2026-12-08  
**Ambiente:** Windows 11 Pro (Build `26300`), AMD Ryzen 5 7600 (6C/12T), AMD Radeon RX 6800 XT (15,98 GiB VRAM, Adrenalin `32.0.21045.29003` / `25.10.45.29-261112a-206089C`), 32 GB RAM.  
**Status geral:** **Reproduzido — Match 100% exato (Build `1.0.2.1`)**

---

## 1. Identidade do Executável

Verificado diretamente sobre `C:\Users\Jr\Documents\GTA6\game_scarlett_master.exe` e `C:\Users\Jr\Documents\GTA6\MicrosoftGame.config`:

| Campo | Valor medido | Esperado (dossiê) | Status | Ferramenta |
|---|---|---|---|---|
| Caminho | `C:\Users\Jr\Documents\GTA6\game_scarlett_master.exe` | Mesmo | Reproduzido | PowerShell `Get-Item` / Python |
| Tamanho | `120.181.760 bytes` | `120.181.760 bytes` | **Match exato** | `os.path.getsize` / `Get-Item` |
| **BLAKE3** | `b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93` | `b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93` | **Match exato** | Rust `blake3 1.8.7` (`libblake3` rlib) |
| Build (`MicrosoftGame.config`) | `1.0.2.1` (`TargetDeviceFamily="Scarlett"`) | `1.0.2.1` | **Match exato** | `Select-String` em `MicrosoftGame.config` |
| Formato PE | PE32+ (`Magic=0x20b`, `Machine=0x8664`) | x86-64 PE | Reproduzido | Parser PE Python (`struct`) |
| `ImageBase` | `0x140000000` | `0x140000000` | **Match exato** | Parser PE Python |
| `SizeOfImage` | `0xb06d000` | — | Reproduzido | Parser PE Python |
| `EntryRVA` | `+0x56a1ec8` | — | Reproduzido | Parser PE Python |
| `TimeDateStamp` | `0x6af783d4` | — | Reproduzido | Parser PE Python |
| CodeView RSDS | `GUID=2a6912ba-eb4f-427f-4c4c-44205044422e`, `Age=1`, `PDB=game_scarlett_master.pdb` | — | Reproduzido | Parser PE Python |

### Seções PE

| Seção | VA (RVA) | VSize | RawPtr | RawSize |
|---|---:|---:|---:|---:|
| `.text` | `0x00001000` | `0x05f3f966` | `0x00000400` | `0x05f3fa00` |
| `.rdata` | `0x05f41000` | `0x008a0c0c` | `0x05f3fe00` | `0x008a0e00` |
| `.data` | `0x067e2000` | `0x043ec398` | `0x067e0c00` | `0x00622e00` |
| `.pdata` | `0x0abcf000` | `0x0036cbac` | `0x06e03a00` | `0x0036cc00` |
| `.retplne` | `0x0af3c000` | `0x000000e4` | `0x07170600` | `0x00000200` |
| `.tls` | `0x0af3d000` | `0x00001481` | `0x07170800` | `0x00001600` |
| `.voltbl` | `0x0af3f000` | `0x00000724` | `0x07171e00` | `0x00000800` |
| `.xbld` | `0x0af40000` | `0x000006b9` | `0x07172600` | `0x00000800` |
| `.reloc` | `0x0af41000` | `0x0012a350` | `0x07172e00` | `0x0012a400` |
| `.xbld` (2) | `0x0b06c000` | `0x000000dc` | `0x0729d200` | `0x00000200` |

---

## 2. Conferência dos RVAs de Referência contra `SYMBOLS.md` e Bytes da Imagem

| Símbolo | RVA | Seção / Offset arquivo | Primeiros 16 bytes na imagem | Entrada em `porto-main/docs/re/SYMBOLS.md` | Status |
|---|---|---|---|---|---|
| `mem_free_general` | `+0x3ab0` | `.text` @ `0x2eb0` | `56 57 53 48 83 ec 30 48 85 c9 0f 84 35 01 00 00` | Linha 266: `func`, nível B, E3 (prólogo `push rsi; push rdi; push rbx; sub rsp, 0x30; test rcx, rcx; jz ...`) | **Reproduzido** |
| `res_create_buffer` | `+0x6dc20` | `.text` @ `0x6d020` | `41 57 41 56 56 57 55 53 48 81 ec 98 00 00 00 0f` | Linha 291: `func`, nível A, R12 §4.2 (prólogo padrão x64 `push r15..rbx; sub rsp, 0x98`) | **Reproduzido** |
| `gfx_set_compute_root_srv` | `+0x248ff90` | `.text` @ `0x248f390` | `4c 8b 0d 29 db 98 07 48 89 d0 4c 29 c8 72 16 4c` | Linha 456: `func`, nível A, E2d (`mov r9, [rip+0x798db29]` → `0x149e1dac0`, `mem_alias_window_base`, idêntico a `ghidra_decompile_out.txt`) | **Reproduzido** |
| `res_map_cpu_pointer` | `+0x5121690` | `.text` @ `0x5120a90` | `41 57 41 56 41 55 41 54 56 57 55 53 48 81 ec f8` | Linha 543: `func`, nível B, E19a (prólogo padrão x64 `push r15..rbx; sub rsp, 0xf8`) | **Reproduzido** |
| `core_sim_step_clamp` (extra) | `+0x2226040` | `.text` @ `0x2225440` | `45 84 c9 74 51 c5 fa 10 1d 73 3e f3 03 80 3d 6c` | Linha 392: `func`, nível A, E6 §1 (`test r9b, r9b; jz +0x51; vmovss xmm3, [rip+...]`) | **Reproduzido** |
| `frame_settings_mgr_apply` (extra) | `+0x1d70c40` | `.text` @ `0x1d70040` | `41 57 41 56 41 55 41 54 56 57 55 53 48 81 ec 18` | Confirmado também em `ghidra_settings_apply.txt` | **Reproduzido** |
| `Subrender:%02u` (extra) | `+0x6779762` | `.rdata` @ `0x6778562` | `53 75 62 72 65 6e 64 65 72 3a 25 30 32 75 00 25` | String literal exata `Subrender:%02u\0` | **Reproduzido** |

---

## 3. Projeto Ghidra Local e Repositórios de Referência

- **Projeto Ghidra:** existe em `D:\Tools\ghidra_projects\gta6.gpr` + `D:\Tools\ghidra_projects\gta6.rep` (formato padrão de projeto Ghidra; não é um subdiretório `gta6\`). Existe também `D:\Tools\ghidra_projects\scripts\`. Em `ghidra_decompile_out.txt` consta `Ghidra 12.2 Headless Decompilation: game_scarlett_master.exe (Total Functions: 298751)`.
  - **Observação:** em `ghidra_decompile_out.txt` linha 33–34, o Ghidra não criou função automaticamente em `+0x248ff90` (`[function not found at address]`), embora os bytes na imagem confirmem a instrução exata de `gfx_set_compute_root_srv`. Em qualquer análise futura de RE no Ghidra, verificar se o endereço precisa de `createFunction` antes de decompilar.
- **Repositórios de referência verificados:**
  - `D:\Arquivos\build\teste\porto-main` — acessível (snapshot sem `.git`).
  - `D:\Arquivos\build\teste\larp-main` — acessível (snapshot sem `.git`).

---

## 4. Baseline de Identidade do Shader Cache (Proteção — Seção 2.1)

Conforme verificado diretamente em `crates/larp-gpu/build.rs` e `crates/larp-gpu/src/shader_cache.rs`:
- `build.rs` computa `LARP_SHADER_CACHE_SOURCE` a partir de `crates/larp-gpu/src/shader_cache.rs` via `../larp-shader/src_hash.rs` e confere com `../larp-shader/translation-manifest.txt`.
- O cache local em `D:\Arquivos\build\Larp\larp-amd-fix-4.5.1\cache\` contém `dstorage/`, `images/`, `pipelines/` e `shaders/`.

Hashes BLAKE3 de referência (antes de qualquer mudança):

| Arquivo | BLAKE3 |
|---|---|
| `crates/larp-gpu/src/shader_cache.rs` | `883b594f6ddf0b51f8b02e138f5be0008ec8c4f800c57cba1f8a16ccc435297b` |
| `crates/larp-shader/src/bvh.rs` | `a22e4c1b2a39a78ea927e80d650618cfb273c5d1719cad87c30b6dd9e847b4a3` |
| `crates/larp-shader/src/dxbc.rs` | `86d9452ebfac787802da06e3db83648c1c9e5990c6321f2c5b23befb27bd0825` |
| `crates/larp-shader/src/dxil.rs` | `54a0d8da20325087ce527e916034e54eb538e233eecc7de14a58645cbda56620` |
| `crates/larp-shader/src/io.rs` | `c3347031b97eb5e59abad161f624c96874e4790238d081c98b130e54e075034c` |
| `crates/larp-shader/src/ir.rs` | `d2d5faec6655dc40e06c7dee444f75bc28ce8d40c956e0ceeb3c3108f97ea90f` |
| `crates/larp-shader/src/lib.rs` | `1b665375ee17b2d906c60a5e982ea46182603ce43c7f34be439ee3961d6b1aed` |
| `crates/larp-shader/src/native.rs` | `2f1fff7b693588920e6d13b1be31386d2b2fbab85c5988434412363ec1198cad` |
| `crates/larp-shader/src/resource.rs` | `8f5136879c941e92539bfee7a2c15e38091f95fa21b0d20643be2c9aad2643b7` |
| `crates/larp-shader/src/spill.rs` | `daefe09633ef7065428866f123e35466569304b5d83adadb044681ae06914f63` |
| `crates/larp-shader/src/structure.rs` | `a366e700127348e73b72721f406cb084dda7dce7d174d43d48382f21694bb65b` |

**Regra confirmada:** nenhum arquivo sob `crates/larp-shader/` nem `crates/larp-gpu/src/shader_cache.rs` será modificado.
