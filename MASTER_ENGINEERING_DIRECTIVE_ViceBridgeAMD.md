# MASTER ENGINEERING DIRECTIVE

## ViceBridgeAMD --- Engenharia, otimização, validação e engenharia reversa

**Projeto:** `ViceBridgeAMD`\
**Build de referência:** `larp-amd-2026.12.06-amd-4.5.1`\
**Hardware-alvo informado:** AMD Ryzen 5 7600 (Zen 4) + Radeon RX 6800
XT (RDNA 2, 16 GB VRAM)\
**Binário de referência:** `game_scarlett_master.exe`, build `1.0.2.1`\
**ImageBase:** `0x140000000`\
**Hash BLAKE3 informado:**
`b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93`\
**Projeto Ghidra existente:** `D:\Tools\ghidra_projects\gta6`\
**Documento de origem:** dossiê técnico fornecido pelo usuário sobre
`porto-main`, `larp-main` e o workspace ViceBridgeAMD.

------------------------------------------------------------------------

# 0. ORDEM EXECUTIVA --- LEIA ANTES DE QUALQUER AÇÃO

Você está encarregado de conduzir este trabalho como um engenheiro
principal (Principal Engineer), com responsabilidade sobre arquitetura,
engenharia reversa, desempenho, estabilidade, segurança de memória,
concorrência e qualidade de implementação.

Não aja como um gerador de código que recebe uma lista e começa a editar
arquivos. A sua função é investigar, formular hipóteses, obter
evidências, planejar, implementar de forma incremental, testar, comparar
e registrar resultados.

## 0.1 Objetivo central

Evoluir o `ViceBridgeAMD` para obter o melhor equilíbrio tecnicamente
demonstrável entre:

1.  Desempenho real de CPU e GPU.
2.  Frametime consistente e baixa latência.
3.  Uso eficiente de RAM, Private Commit e VRAM.
4.  Streaming e carregamento sem travamentos perceptíveis.
5.  Compatibilidade com a arquitetura AMD RDNA 2 da RX 6800 XT.
6.  Integridade dos dados e estabilidade durante sessões longas.
7.  Manutenibilidade, rastreabilidade e capacidade de reversão.

**Não considere aumento de FPS médio como prova suficiente de
melhoria.** Analise também 1% low, 0,1% low quando disponível,
P50/P95/P99 de frametime, stutter, uso de CPU por thread, tempos de GPU,
memória comprometida, VRAM por pool, falhas e estabilidade.

## 0.2 Regra de autoridade das fontes

O dossiê técnico é o ponto de partida e contém descobertas, medições,
hipóteses e resultados de estudos anteriores. Ele não substitui a
verificação no workspace atual.

Classifique toda informação relevante como:

-   **Confirmado no workspace:** observado diretamente no código atual.
-   **Confirmado por evidência externa do projeto:** sustentado por ADR,
    estudo, log, teste ou documentação de `porto-main`/`larp-main`.
-   **Reproduzido:** validado novamente no ambiente atual.
-   **Hipótese:** explicação plausível ainda não comprovada.
-   **Não verificado:** informação que ainda não foi inspecionada.
-   **Descartado:** hipótese contrariada por evidência reproduzível.

Não transforme "ganho esperado" em "ganho obtido". Não declare que um
recurso existe apenas porque aparece no dossiê. Não assuma que os
caminhos citados estão acessíveis: verifique-os no ambiente.

## 0.3 Regras inegociáveis

1.  **Não modificar vários subsistemas de uma só vez.**
2.  Não iniciar implementação antes de concluir a inspeção do subsistema
    e identificar seus contratos.
3.  Não portar código de `larp-main` ou `porto-main` sem entender
    dependências, licenças, diferenças de arquitetura, APIs, estados e
    ciclo de vida.
4.  Não substituir uma implementação funcional por outra apenas por
    parecer mais moderna.
5.  Não remover código, flags, logs ou caminhos de fallback sem
    demonstrar que são dispensáveis.
6.  Não alterar o binário do jogo nem presumir que endereços/RVAs
    permanecem válidos em outra build.
7.  Não fazer alterações destrutivas no projeto Ghidra/IDA. Preserve
    projetos e exportações originais.
8.  Não executar testes que possam corromper saves ou dados do usuário
    sem cópia de segurança.
9.  Não mascarar erros com `unwrap`, `expect`, fallback silencioso ou
    supressão de logs em caminhos críticos.
10. Não introduzir bloqueios, locks globais, I/O síncrono ou alocações
    frequentes em caminhos de frame sem justificativa e medição.
11. Não habilitar experimentalmente várias flags ao mesmo tempo.
12. Não declarar sucesso sem apresentar evidências antes/depois e
    condições do teste.
13. Quando faltar informação, investigue. Se não for possível
    investigar, registre a limitação e não invente.
14. Preserve o comportamento padrão atual, exceto quando a tarefa
    aprovada exigir mudança explícita.
15. Toda otimização precisa ter um mecanismo de desativação ou rollback
    apropriado, salvo quando for uma correção comprovadamente
    obrigatória.

## 0.4 Protocolo de execução

Trabalhe em ciclos curtos:

`INSPECIONAR → FORMULAR HIPÓTESE → DEFINIR MÉTRICA → PLANEJAR → IMPLEMENTAR → COMPILAR → TESTAR → COMPARAR → DOCUMENTAR`

Ao final de cada ciclo, apresente:

-   O que foi investigado.
-   O que foi confirmado e como.
-   Arquivos e funções afetados.
-   Alterações realizadas.
-   Testes executados e seus resultados.
-   Comparação com baseline.
-   Riscos remanescentes.
-   Decisão: aprovado, reprovado ou inconclusivo.
-   Próxima tarefa recomendada.

Não avance automaticamente para a próxima mudança se a atual falhar ou
estiver inconclusiva.

------------------------------------------------------------------------

# 1. CONTEXTO TÉCNICO E INVENTÁRIO INICIAL

## 1.1 Projeto e ambiente

O alvo é o `ViceBridgeAMD`, associado à build
`larp-amd-2026.12.06-amd-4.5.1`.

O ambiente de hardware de referência informado é:

-   CPU: AMD Ryzen 5 7600, arquitetura Zen 4.
-   GPU: AMD Radeon RX 6800 XT, arquitetura RDNA 2, 16 GB de VRAM.
-   API gráfica: DirectX 12, conforme o contexto do projeto.
-   Linguagem predominante de otimização: Rust, sem presumir que todos
    os módulos usem exclusivamente Rust.
-   Binário analisado: `game_scarlett_master.exe`, build 1.0.2.1.

Antes de qualquer alteração, confirme o hardware, driver, sistema
operacional, versão do compilador, configuração de build, branch Git,
commit atual e diretório de trabalho. Registre os dados disponíveis. Não
exponha dados pessoais desnecessários em logs.

## 1.2 Repositórios de referência

O dossiê informa as seguintes fontes:

-   `porto-main`: `D:\Arquivos\build\teste\porto-main`
    -   58 ADRs.
    -   42 documentos de engenharia reversa.
    -   19 especificações.
    -   135 estudos/tarefas.
-   `larp-main`: `D:\Arquivos\build\teste\larp-main`
    -   Referência indicada: `moesuito-dev/larp`.
-   Workspace atual: `ViceBridgeAMD`.
-   Projeto Ghidra: `D:\Tools\ghidra_projects\gta6`.

Verifique a existência e a integridade de cada diretório antes de
utilizá-lo. Se algum caminho não estiver disponível, não substitua por
um repositório de nome parecido sem informar.

## 1.3 Match do binário

O dossiê declara que o executável local possui:

-   Tamanho: `120.181.760 bytes`.
-   ImageBase: `0x140000000`.
-   Build: `1.0.2.1`.
-   BLAKE3:
    `b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93`.

Também declara correspondência dos RVAs:

  Símbolo                                 RVA
  ---------------------------- --------------
  `mem_free_general`                `+0x3ab0`
  `res_create_buffer`              `+0x6dc20`
  `gfx_set_compute_root_srv`     `+0x248ff90`
  `res_map_cpu_pointer`          `+0x5121690`

### Procedimento obrigatório

1.  Calcular o BLAKE3 do binário disponível.
2.  Conferir tamanho e ImageBase.
3.  Verificar se a build analisada é realmente 1.0.2.1.
4.  Conferir os RVAs contra `SYMBOLS.md` e contra o banco de
    símbolos/decompilação local.
5.  Registrar a evidência e a ferramenta usada.
6.  Se o hash divergir, interromper qualquer uso automático de offsets e
    classificar todos os endereços como não verificados até nova
    validação.

A igualdade de hash, quando confirmada, permite reutilizar descobertas
relativas àquela imagem. Ainda assim, valide contexto de chamada,
assinatura, convenção de chamada, estrutura, estado global e fluxo de
execução antes de criar hooks ou modificar comportamento.

## 1.4 Inventário do código atual

O dossiê relata como já presentes em `crates/larp-gpu/src` e
`crates/larp-hle/src`:

-   `pager.rs`
-   `wcdemand.rs`
-   `poolheap.rs`
-   `texheap.rs`
-   `mips.rs`
-   `sparse.rs`
-   `pieces.rs`
-   `heaps.rs`
-   `hostmem.rs`
-   `cardmem.rs`
-   `LARP_OWNERLESS_VIEWS`
-   `LARP_MEMORY_ORPHANS`
-   `LARP_AUDIO_LOCK`
-   `LARP_HOST_RAM_FLOOR_MB`
-   Otimizações P0/P1 do MiniXS-2.1.0: `frame.rs` spin de 250 µs,
    `texture.rs`, `ownedslab.rs` e `cold_skip.rs`.
-   `fsrfg.rs` com `fg_proxy` (AMD SwapChain Proxy 3.1.6).
-   `shader_replace.rs`.

Esses itens precisam ser localizados e inspecionados. Para cada um,
registre:

-   Caminho e responsabilidade.
-   API pública e consumidores.
-   Flags e valores padrão.
-   Threads que podem acessá-lo.
-   Recursos compartilhados.
-   Locks e operações de I/O.
-   Ciclo de vida e encerramento.
-   Cobertura de testes.
-   Estado real: funcional, parcial, experimental ou obsoleto.

------------------------------------------------------------------------

# 2. PROTEÇÃO DA ARQUITETURA E DO SHADER CACHE

## 2.1 Regra crítica do cache

O dossiê informa que `shader_cache::build()` calcula BLAKE3 dos arquivos
em `crates/larp-shader/src` e de `shader_cache.rs`.

**Regra operacional:** não editar `crates/larp-shader` nem
`shader_cache.rs` durante as tarefas deste roteiro, a menos que uma
tarefa específica seja aprovada após análise formal do impacto no cache.

O caminho preferencial para substituições de shader é
`shader_replace.rs`, pós-lookup e em memória, sem invalidar o cache
original.

Antes de qualquer alteração relacionada a shader:

1.  Inspecione o algoritmo de hash e todos os arquivos incluídos.
2.  Determine se a alteração modifica a identidade do cache.
3.  Registre o hash antes e depois.
4.  Confirme que o cache existente continua sendo reconhecido.
5.  Não apagar nem reconstruir caches do usuário como solução
    automática.
6.  Não alterar o comportamento dos quatro shaders de Temporal Resolve
    que o dossiê identifica como não descartáveis sem evidência
    específica.

## 2.2 Compatibilidade e contratos

Antes de integrar qualquer código externo:

-   Compare tipos e layouts de estruturas.
-   Compare alinhamento, tamanho e ownership.
-   Compare convenções de chamada e ABI quando houver FFI.
-   Compare versões de dependências.
-   Compare pressupostos de plataforma e driver.
-   Verifique Send/Sync e compartilhamento entre threads.
-   Analise estados de inicialização e encerramento.
-   Analise tratamento de falhas e caminhos de fallback.
-   Verifique se o código de origem depende de flags, globals ou módulos
    que não existem no alvo.

Não copie um arquivo isolado de outro repositório sem mapear suas
dependências.

------------------------------------------------------------------------

# 3. ESTRATÉGIA DE ENGENHARIA E GOVERNANÇA

## 3.1 Fases do trabalho

A execução deve seguir esta ordem:

**Fase 0 --- Preservação e baseline** - Confirmar Git, branch e estado
do workspace. - Registrar versão do binário e ambiente. - Criar baseline
reproduzível. - Garantir backups de configurações e saves de teste. -
Definir cenário de benchmark.

**Fase 1 --- Auditoria do workspace** - Mapear crates, módulos,
dependências e fluxo de execução. - Ler os arquivos relevantes por
completo. - Identificar código existente, parcial, duplicado e
ausente. - Mapear flags e valores padrão. - Gerar matriz de risco.

**Fase 2 --- Correlação com os repositórios de referência** - Localizar
os estudos, ADRs e implementações citados. - Identificar commit/versão
de origem. - Comparar o código de origem com o código-alvo. - Separar
resultados comprovados de hipóteses. - Elaborar plano de portabilidade
por recurso.

**Fase 3 --- Telemetria e baseline real** - Instrumentar medições opt-in
e de baixo impacto. - Validar a precisão e o custo da instrumentação. -
Executar sessões repetíveis. - Guardar logs brutos e resumos.

**Fase 4 --- Quick wins** - Implementar uma mudança por vez. - Compilar
e testar após cada alteração. - Comparar com baseline. - Manter a
mudança somente se houver benefício demonstrável e nenhuma regressão
inaceitável.

**Fase 5 --- Engenharia reversa direcionada** - Investigar os alvos
descritos na seção 7. - Atualizar símbolos, estruturas e mapas de
chamadas com evidências. - Não criar hooks até comprovar segurança
técnica.

**Fase 6 --- Otimizações de médio/longo prazo** - Executar somente
quando pré-requisitos e medições estiverem disponíveis. - Exigir
protótipo isolado, plano de rollback e benchmark.

**Fase 7 --- Estabilização** - Testes prolongados. - Testes de
encerramento e recuperação. - Revisão de concorrência e memória. -
Revisão final do diff. - Documentação de release.

## 3.2 Git e preservação

Antes de modificar:

1.  Execute `git status`.
2.  Identifique branch e commit.
3.  Verifique alterações preexistentes do usuário.
4.  Não descarte, sobrescreva, faça reset ou rebase destrutivo em
    alterações não relacionadas.
5.  Crie uma branch de trabalho se isso for compatível com o fluxo do
    projeto.
6.  Faça commits pequenos e descritivos, se autorizado pelo fluxo local.
7.  Não inclua logs, dumps, saves, binários ou caches grandes no Git sem
    necessidade e autorização.

Se houver alterações não commitadas, preserve-as. Não tente "limpar" o
workspace automaticamente.

## 3.3 Padrão de implementação

-   Respeitar o estilo, a arquitetura e as abstrações já existentes.
-   Preferir mudanças localizadas e explícitas.
-   Evitar abstrações genéricas prematuras.
-   Evitar duplicação de estado.
-   Evitar alocações no caminho quente sem justificativa.
-   Evitar locks globais em caminhos de alta frequência.
-   Não bloquear a thread de renderização com I/O.
-   Garantir ordenação e consistência de operações assíncronas.
-   Documentar invariantes de concorrência e ownership.
-   Tratar erros de inicialização, execução e encerramento.
-   Não deixar flags sem documentação ou com semântica ambígua.
-   Não mudar silenciosamente defaults de produção.

## 3.4 Padrão de evidência

Cada tarefa precisa ter um registro contendo:

-   ID da tarefa.
-   Hipótese.
-   Evidência que motivou a tarefa.
-   Estado anterior.
-   Arquivos afetados.
-   Estratégia de implementação.
-   Testes.
-   Resultados antes/depois.
-   Custo da instrumentação.
-   Riscos.
-   Decisão final.

------------------------------------------------------------------------

# 4. BASELINE E METODOLOGIA DE DESEMPENHO

## 4.1 Métricas obrigatórias

Quando tecnicamente disponíveis, coletar:

### CPU

-   Uso total e por thread.
-   Tempo de CPU por fase.
-   Tempo de gravação de comandos.
-   Tempo gasto em locks e waits.
-   Tempo de chamadas de sistema.
-   Alocações e liberações por frame, quando relevantes.

### GPU

-   GPU frame time.
-   Tempo por fase: Lighting, Post-Effects, RT, Sombras e outras
    identificadas.
-   Frequência de GPU e estado de carga, quando disponível.
-   Ocorrências de sincronização CPU/GPU.
-   Fila de apresentação e cadência de frames.

### Memória

-   Private Commit / `PrivateUsage`.
-   Working Set, apenas como métrica complementar.
-   RAM por pool.
-   VRAM por pool.
-   Recursos residentes e não residentes.
-   Alocações, desalocações e picos.
-   Hard faults e pressão de memória.
-   Memória de cache e buffers temporários.

### Frame pacing

-   FPS médio.
-   P50, P95 e P99 de frametime.
-   1% low e 0,1% low, se a amostra permitir.
-   Distribuição de intervalos entre Present.
-   Frames descartados, repetidos ou gerados.
-   Stutters e eventos de catch-up.

### Estabilidade

-   Crashes.
-   TDR.
-   Deadlocks.
-   Corrupção visual.
-   Falhas de streaming.
-   Erros de device removed/reset.
-   Falhas em save/load.
-   Crescimento de memória ao longo da sessão.

## 4.2 Protocolo de benchmark

1.  Usar sempre o mesmo cenário, rota, câmera, resolução, preset e
    condições.
2.  Separar boot, carregamento, gameplay e encerramento.
3.  Aquecer o sistema e os caches de forma consistente.
4.  Realizar múltiplas execuções comparáveis.
5.  Registrar driver, clocks, temperatura e configuração relevante.
6.  Evitar comparar uma execução com cache frio a outra com cache quente
    sem identificar essa diferença.
7.  Não misturar alterações de driver, sistema, jogo e código no mesmo
    A/B.
8.  Identificar outliers, mas não removê-los sem critério documentado.
9.  Preservar logs brutos.
10. Reportar média e dispersão; não selecionar apenas a melhor execução.

## 4.3 Critérios de aprovação

Uma otimização será aprovada quando:

-   Compilar sem erros.
-   Passar nos testes aplicáveis.
-   Não introduzir regressões funcionais.
-   Não causar corrupção visual ou de dados.
-   Apresentar ganho reproduzível na métrica que pretendia melhorar, ou
    corrigir um defeito reproduzível.
-   Não degradar materialmente métricas críticas secundárias.
-   Ter comportamento de fallback/rollback compreendido.
-   Ter documentação e configuração claras.

Se a diferença estiver dentro do ruído experimental, classifique como
**inconclusiva**, não como ganho.

------------------------------------------------------------------------

# 5. BACKLOG PRIORIZADO --- IMPLEMENTAÇÃO INCREMENTAL

## TIER 1 --- Ganhos rápidos, baixo risco relativo

### T1.1 --- Correção AMD Anti-Lag 2 (`antilag2.rs`, V23)

**Problema relatado:** o `antilag.rs` atual não chama `Update(nullptr)`
nem `MarkEndOfFrameRendering`.

**Objetivo:** corrigir a integração do Anti-Lag 2 para reduzir a fila
CPU→GPU e melhorar frametime/latência sem Frame Generation.

**Investigação obrigatória:** 1. Ler `antilag.rs` integralmente. 2.
Localizar o ciclo de vida de frame e o ponto de `Present`. 3. Localizar
a integração de callbacks e estados do driver. 4. Comparar com a
implementação V23 em `larp-main`. 5. Confirmar requisitos e semântica da
API usada. 6. Mapear interação com `fsrfg.rs` e modo de FG manual. 7.
Definir comportamento quando Anti-Lag ou FG não estiver disponível.

**Implementação:** - Criar ou adaptar `antilag2.rs` somente após a
análise. - Fazer `Update(nullptr)` no ponto correto do tick, conforme
contrato verificado. - Fazer `MarkEndOfFrameRendering` no ciclo de
apresentação correto. - Garantir que não sejam chamadas APIs após
teardown. - Tratar ausência de suporte e falhas sem travar o jogo.

**Restrição crítica:** não ativar `SetFrameGenFrameType(true)` no modo
de FG manual. O dossiê relata que essa combinação causa bloqueio de
`Present` de aproximadamente 100 ms e queda severa de FPS. A integração
V23 deve ceder quando FG manual estiver ativo.

**Testes:** - Anti-Lag desligado. - Anti-Lag ligado sem FG. - FG manual
ligado com Anti-Lag desligado. - FG manual ligado com Anti-Lag
disponível, confirmando que a combinação perigosa não é acionada. -
Alternância de foco, resize e encerramento. - Comparação de frametime e
latência, quando mensurável.

**Aceitação:** chamadas no ciclo correto, nenhuma chamada proibida no
modo FG manual, sem crash e benefício mensurável ou correção funcional
comprovada.

### T1.2 --- High-Resolution Waitable Timer (`frame.rs`, V24-lite)

**Problema relatado:** `std::thread::sleep` pode exceder o tempo
esperado no Windows, gerando pacing irregular. O código atual também usa
spin de 250 µs.

**Objetivo:** avaliar e implementar temporização de alta resolução com
`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` e ajuste final com QPC, conforme
estudo de origem.

**Investigação:** 1. Ler `frame.rs` e todos os seus consumidores. 2.
Mapear frequência e origem do QPC. 3. Verificar criação, sinalização,
cancelamento e liberação do timer. 4. Avaliar comportamento em falha de
criação. 5. Comparar V24 e E6 com o código atual. 6. Identificar
interação com `LARP_EVEN_PACING` e `core_sim_step_clamp` (`+0x2226040`).

**Regras:** - Fazer pacing no início do frame/tick. - Nunca segurar um
quadro pronto antes de `Present`. - Não criar busy-wait longo. - Evitar
consumo excessivo de CPU. - Tratar timer de alta resolução
indisponível. - Preservar o comportamento atual como fallback.

**Teste:** 30 FPS e outros limites suportados, com captura de
intervalos, P95/P99, CPU consumida e ocorrência de catch-up.

**Aceitação:** redução de jitter sem aumento injustificado de CPU, sem
regressão de simulação e sem rajadas de catch-up.

### T1.3 --- Async Save Writer (`xgamesave.rs`, porto-v26)

**Problema relatado:** gravação, `sync_all` e `rename` síncronos na
thread do jogo causam hitches de 14--37 ms.

**Objetivo:** mover o trabalho de persistência para uma thread escritora
dedicada e ordenada.

**Investigar:** - Todas as rotas de save/load. - Ordem e atomicidade de
escrita. - Semântica de rename e flush. - Leitura imediatamente após
gravação. - Encerramento do processo. - Falha de disco, falta de espaço
e falha de permissão. - Chamadas concorrentes e sobrescritas.

**Requisitos:** 1. A thread do jogo não deve aguardar I/O normal de
save. 2. Preservar ordem das operações. 3. Preservar consistência
read-after-write. 4. Não perder silenciosamente solicitações aceitas. 5.
Implementar fila limitada ou política explícita de backpressure. 6.
Implementar drain de até 1 segundo no encerramento, conforme dossiê, mas
validar o ciclo de vida real. 7. Não bloquear indefinidamente no
shutdown. 8. Propagar erros ao sistema de logs/estado. 9. Preservar o
formato e compatibilidade dos saves.

**Testes:** autosave repetido, gravações consecutivas, load logo após
save, encerramento durante save, falha simulada de I/O e sessão longa.

**Aceitação:** redução dos hitches sem perda, corrupção ou reordenação
indevida dos saves.

### T1.4 --- Proteção de VA abaixo de 4 GiB (`low_room.rs`) e diagnóstico TDR (`tdr.rs`)

**Objetivo:** investigar proteção opt-in para espaço de endereço virtual
baixo e coleta de diagnóstico TDR.

**Contexto do dossiê:** crash AMD relacionado ao `DxcCache`, em VA
abaixo de 4 GiB, com referência a `+0x19f4f58`.

**Investigar:** - Evidência do crash e condições de reprodução. -
Reserva de VA e alinhamento. - Momento correto antes de
`CreateDevice`. - Colisões com outras reservas. - Compatibilidade com
Windows e versões de driver. - Efeito em ASLR e demais componentes.

**Regras:** - `LARP_LOW_ROOM_MB` deve ser opt-in inicialmente. - Validar
limites e entradas. - Falha de reserva não pode causar corrupção ou
encerramento inesperado. - Não reservar arbitrariamente grandes
regiões. - TDR logging deve ser diagnóstico, sem alterar valores de
registro do sistema.

**Aceitação:** diagnóstico correto e, se ativada, reserva segura,
mensurável e reversível.

### T1.5 --- Frame pacing do FG manual (`porto-fgpace`, V22 + V27 Parte 1)

**Objetivo:** corrigir cadência irregular e descarte indevido de frames
gerados quando `fg_proxy=off`.

**Contexto relatado:** intervalos de aproximadamente 6 ms / 29 ms, com
alvo próximo de 16,9 ms, e descarte de frames em condições específicas
de base FPS e cap.

**Investigar:** - `fsrfg.rs`. - `fg_proxy`. - `dlssfg::catch_up`. -
Relação entre FPS base, cap e frames gerados. - V22 e somente a parte
aprovada de V27. - Interação com Anti-Lag 2.

**Restrição absoluta:** não portar nem ativar `v27_watch.rs` /
`LARP_V27_DISPLAY_PACED`. O estudo E31 relata oscilação severa de
frametime.

**Aceitação:** cadência mais estável, sem descarte indevido, sem
regressão de FG e sem dependência de código experimental descartado.

### T1.6 --- Async World PSOs (`LARP_OPT_ASYNC_WORLD_PSOS`, E21)

**Objetivo:** evitar freezes de 0,8--3 s ao encontrar PSOs inéditos
durante gameplay.

**Investigação:** - Fluxo de criação e publicação de PSOs. - Thread
safety e lifetime dos objetos. - Estado de cache e sincronização. -
Estratégia de fallback. - Momento de ativação após estabilidade de
frames. - Consequência visual de pop-in.

**Regra:** manter opt-in. O trade-off relatado é possível pop-in de um
frame no objeto inédito em vez de freeze. Não assumir que esse trade-off
é aceitável sem teste visual.

**Aceitação:** redução reproduzível dos freezes, sem deadlocks, uso
incorreto de objetos ou corrupção de cache.

------------------------------------------------------------------------

## TIER 2 --- Memória, VRAM, I/O e perfilamento

### T2.1 --- Telemetria real (`m25.rs`, `v20.rs`, `tdr.rs`)

**Prioridade inicial recomendada.**

Implementar ou integrar instrumentação opt-in para medir a RX 6800 XT
antes de otimizar subsistemas de GPU.

**Itens citados:** - `LARP_V20_STATS=1`: estatísticas de RAM/VRAM por
pool, com periodicidade indicada de 30 segundos. - `LARP_M25_SPANS=1`:
medição de spans por fase. - `LARP_M25_RT_OFF=1`: opção de diagnóstico
para isolar RT, conforme semântica real a confirmar. - `tdr.rs`:
informações de TDR.

**Antes de portar:** 1. Encontrar a implementação original. 2. Entender
fonte dos contadores. 3. Confirmar unidades e frequência. 4. Medir
overhead. 5. Validar se os dados representam alocação, residência,
orçamento ou uso efetivo. 6. Diferenciar CPU time, GPU time e
wall-clock. 7. Confirmar que desligar a flag elimina a instrumentação ou
reduz seu custo ao mínimo.

**Relatório obrigatório:** - RAM por pool. - VRAM por pool. - Private
Commit (`PrivateUsage`). - Working Set como dado complementar. - GPU/CPU
por fase. - P50/P95/P99. - Overhead da instrumentação. - Condições
exatas de captura.

**Regra:** não começar otimizações de shader ou RT com base apenas em
estimativas antigas. Primeiro gerar baseline local.

### T2.2 --- Cache zlib para DirectStorage (`porto-v16`, `LARP_V16_ZLIB_CACHE`)

**Objetivo:** reduzir custo de descompressão zlib e melhorar
carregamento/streaming.

**Contexto:** o dossiê informa que a implementação está habilitada por
padrão em `larp-main`.

**Investigar:** - Local do cache. - Chave e validade dos itens. -
Integridade dos dados. - Concorrência e deduplicação. - Limites de
tamanho e limpeza. - Falhas e recuperação. - Impacto de cache
frio/quente. - Interação com DirectStorage e armazenamento.

**Regra de armazenamento:** `LARP_CACHE_DIR` deve apontar para SSD/NVMe.
Não usar HDD como cache de trabalho, conforme estudo E23.

**Aceitação:** melhoria reproduzível em descompressão/streaming, sem
crescimento descontrolado, corrupção ou contenção.

### T2.3 --- Controles de RAM/VRAM e memória órfã

Investigar conjuntamente, mas implementar separadamente:

-   `LARP_ALIAS_SHARE=1`
-   `LARP_V20_MIPS_BC=1`
-   `LARP_MEMORY_ORPHANS=1`
-   `LARP_V20_MIPS` / `v20mips.rs`
-   `v20margin.rs`

**LARP_ALIAS_SHARE** - Dossiê relata economia potencial de 600--1.170
MiB em VRAM por empacotamento de RTs aliased. - Validar se a medição é
aplicável à RX 6800 XT. - Medir frametime e sincronização, não apenas
VRAM. - Não ativar por padrão sem evidência local.

**LARP_V20_MIPS_BC** - Investigar despejo de mips BC1--BC7 antigos, com
idade mínima relatada de dois frames. - Confirmar sincronização e
residência. - Não aplicar política genérica a texturas sem compressão. -
Capturar cortes de câmera e cenas com iluminação complexa para detectar
artefatos.

**LARP_MEMORY_ORPHANS** - Dossiê relata liberação de cópias órfãs após
oito frames ociosos. - Confirmar critérios de ownership e ausência de
referências válidas. - Provar que não existe uso tardio por GPU/CPU. -
Testar cenários de alta carga e encerramento.

**Métrica obrigatória:** Private Commit (`PrivateUsage`), VRAM por pool
e P95/P99. Working Set isolado não representa economia real de memória.

### T2.4 --- Depth of Field e Post-Effects (`dof.rs`)

**Objetivo:** investigar o borrado à distância relatado no preset Alto
sem quebrar Temporal Resolve.

Hashes informados: - `CS_Composite`: `8bdf68156179f2a0` -
`CS_SkipComposite`: `0e0a8a266fe79a4a`

**Investigar:** 1. Encontrar os shaders e confirmar hashes. 2. Rastrear
entradas e saídas de recursos. 3. Identificar o papel de `u7`. 4.
Verificar se `CS_SkipComposite` é semanticamente compatível. 5.
Localizar possível flag nativa de DoF. 6. Identificar a passagem
responsável pelo draw de Post-Effects. 7. Capturar imagens comparáveis
em cenas controladas.

**Proibição:** não simplesmente pular `CS_Composite` se isso deixar `u7`
sem conteúdo ou quebrar dependências. Não pular os quatro shaders de
Temporal Resolve citados no dossiê.

**Aceitação:** imagem mais nítida conforme objetivo, sem artefatos,
perda de efeitos não relacionados ou regressão temporal.

------------------------------------------------------------------------

## TIER 3 --- Otimizações de médio e longo prazo

### T3.1 --- Substituição dos shaders mais caros (`V18`, `shader_replace`)

O dossiê relata medições de referência: - Um draw full-screen de
Post-Effects: aproximadamente 3,24 ms. - Lighting: aproximadamente
10,05--10,88 ms.

Esses valores não devem ser tratados como baseline da RX 6800 XT até
serem medidos novamente.

**Procedimento:** 1. Executar telemetria local. 2. Identificar top-5
shaders por custo real. 3. Obter hashes exatos. 4. Identificar entradas,
saídas, formatos e dependências. 5. Verificar precisão e comportamento
visual. 6. Criar substituição isolada em `shader_replace`. 7. Comparar
GPU time, frametime e qualidade visual. 8. Confirmar que shader cache
não foi invalidado.

Não otimizar um shader apenas por ser caro em outra GPU ou em outro
cenário.

### T3.2 --- DirectStorage e streaming (`E23`)

Investigar: - `Lane::flush` bloqueante em ordem. - Loop `Sleep(1)` de
`dstorage::is_complete`. - Callers de `title_sleep`. -
`pieces::wait_for_room`. - `ReadFile`. - Fila, sincronização,
backpressure e conclusão de I/O.

Mapear os callers no binário e confirmar os caminhos efetivamente
executados.

**Objetivo:** reduzir micro-freezes e travamentos de 1--6 segundos
relatados em streaming.

Não trocar espera por polling agressivo sem medir custo de CPU. Avaliar
eventos, conclusão assíncrona e estratégias de espera apropriadas à API.

### T3.3 --- Seam nativo de comandos (`V35–V40`)

O dossiê informa que 16 `list-wrappers` cobrem 100% dos draws/dispatches
e consomem 57--60% da CPU de gravação, com teto teórico removível de
47--49%.

Também informa que V21c/V21d ficaram 2,3--2,5 vezes mais lentos que
`larp` devido a `ReadProcessMemory` e mutexes por chamada.

**Regra:** não iniciar o seam nativo antes de concluir os pré-requisitos
V36--V40 e os estudos correspondentes.

**Investigar:** - Prólogos das funções. - Instruções relocáveis. -
Trampolins e alinhamento. - Concorrência. - Reentrância. - Vida útil dos
objetos. - Estado dos command lists. - Publicação de PSOs. - Buffers
compartilhados. - Custo de leitura de memória entre processos. - Locks
por chamada.

**Endereços indicados no dossiê:** - `+0xbfa70` - `+0x248ce00` -
`+0x274750` - `+0x555e640` - `+0x56a20` - `+0x13e340` - Faixa
`+0x248d000..+0x555e800`

**Outros pontos:** - `pso_cache_published`: `+0x75d5ad8`. - Grupo sujo:
`0x80fd0000`. - Buffers compartilhados de `ExecuteIndirect`:
`+0x75df108` / `+0x75df140`.

Cada endereço precisa ser confirmado na imagem exata e correlacionado
com símbolos e referências cruzadas. Não instalar hooks com base apenas
nesta lista.

------------------------------------------------------------------------

# 6. LISTA VERMELHA --- NÃO REPETIR SEM NOVA EVIDÊNCIA

As estratégias abaixo foram classificadas como descartadas ou
problemáticas no dossiê. Não reimplemente nem reative como tentativa
casual.

  -------------------------------------------------------------------------------
  Estratégia                      Evidência relatada      Regra
  ------------------------------- ----------------------- -----------------------
  Reduzir prioridade de threads   E22: travamentos de     Não aplicar
  auxiliares                      500--1.112 ms por       
                                  inanição                

  `LARP_V27_DISPLAY_PACED` /      E31: oscilação de -12,5 Não portar/ativar
  `v27_watch.rs`                  a +19,2 ms              

  `SetFrameGenFrameType(true)`    V28: `Present` próximo  Não combinar
  com FG manual                   de 100 ms               

  Micro-otimizações de tradução   ADR 0010 e PRs:         Não priorizar sem novo
  por draw                        diferença inferior a 2% perfil

  Hook em                         V25/E27: zero chamadas  Não investir sem novo
  `XMemGetWorkingSetStatistics`   em 600 s                uso comprovado

  ReBAR `GPU_UPLOAD` para Garlic  E12d: ponteiro fora do  Não utilizar como
                                  limite do diretório de  solução
                                  shaders                 

  Reduzir                         Tentativas repetidas de Ajustar apenas por
  `g_mem_stream_pool_budget` em   recarga por frame       mecanismo de boot
  runtime                                                 suportado

  Cap genérico de mips em         Estudo 8 GB NV:         Não aplicar
  texturas sem compressão         flashes/explosões de    
                                  luz                     

  Usar Working Set como medida de ADR 0043: discrepância  Não usar isoladamente
  economia de RAM                 frente a Private Commit 

  Retirar páginas RAM do pool ST  V7a/STATUS: sem         Não priorizar
  ou trocar bibliotecas de        benefício relevante     
  console por Windows                                     

  Colocar cache/DirectStorage em  E21/E23: freezes        Usar SSD/NVMe
  HDD                             multi-segundo           

  Hook em                         E4: callers pulam o     Não hookar sem nova
  `gfx_flush_pending_barriers`    thunk                   análise
  (`+0x4e34010`)                                          
  -------------------------------------------------------------------------------

Uma estratégia descartada só pode voltar à pauta se houver uma hipótese
nova, evidência nova e teste que não repita as condições já reprovadas.
A justificativa deve ser registrada antes de qualquer implementação.

------------------------------------------------------------------------

# 7. FASE 2 --- ROTEIRO CIRÚRGICO GHIDRA + IDA PRO

**Objetivo:** aproveitar as 298.751 funções já analisadas no projeto
Ghidra informado, evitando varredura cega do executável.

Antes de iniciar: 1. Confirmar hash do executável. 2. Confirmar
ImageBase e versão. 3. Preservar cópia do projeto Ghidra. 4. Exportar os
símbolos e anotações atuais. 5. Registrar scripts e versões das
ferramentas. 6. Confirmar que os endereços do dossiê pertencem à mesma
imagem.

## ALVO 1 --- Orçamento de RAM/VRAM e perfis Series S/X (E26, E27, E12e)

Investigar:

1.  Os 16 campos sem nome que diferem entre Series S e X no bloco de
    settings de `0x6F8` bytes.
2.  `frame_settings_mgr_apply` em `+0x1D70C40`.
3.  Copy site em `+0x1D70B98`.
4.  Criadores dos alvos que explicariam diferenças de VRAM e Private
    Commit:
    -   `x-only-4k`: dois RTs 3840×2160 RGBA8 relatados como exclusivos
        do Series X.
    -   `fx-targets`: redução relatada de 1024² para 512².
    -   Conjunto alias tardio: 2.964 MiB (X) contra 2.763 MiB (S),
        segundo o dossiê.
5.  Leitores pós-boot de:
    -   `g_mem_stream_pool_budget`: `+0x9C3E060`.
    -   `g_mem_stream_category_budgets`: `+0x98D26E0`.
6.  Blocos de boot de `XMemAllocDefault`, informados como 82,1 MB e 10,1
    MB.
7.  Composição do Private Commit residual de 20--23 GB relatado no
    `larp`.

**Resultado esperado:** mapa de campos, escritores, leitores, criadores
de recursos e relação causal com orçamento de memória.

A possibilidade de reduzir 1--2 GB de VRAM e 2--4 GB de Private Commit é
uma meta investigativa, não uma promessa. Não reduzir resolução,
qualidade ou recursos sem medir impacto visual e funcional.

## ALVO 2 --- Fases de CPU 78, 84, 85 e 90 (E28)

O dossiê relata: - Phase 90: 5,0--10,3 thread-ms/frame com zero
draws/dispatches. - Phase 78: 11,4--12,5 thread-ms/frame fora de
dispatches baratos. - Phase 84: 10,24 thread-ms/frame fora de 103
dispatches.

Investigar: 1. Strings e marcadores em `.rdata`. 2. Referência
`Subrender:%02u` em `+0x6779762`. 3. Tabela de fases. 4. Funções
chamadas em cada fase. 5. Loop de CPU. 6. Culling, preparação de
meshlets, cópias/uploads CPU, preparação de BVH ou outra atividade ---
sem assumir antecipadamente a causa. 7. Dependências e dados
compartilhados entre workers.

**Resultado esperado:** call graph por fase, funções dominantes,
hipótese causal e oportunidades reais de redução de CPU.

## ALVO 3 --- DoF e Post-Effects

Cruzar: - Hash `CS_Composite`: `8bdf68156179f2a0`. - Hash
`CS_SkipComposite`: `0e0a8a266fe79a4a`. - Bloco de settings de `0x6F8`
bytes. - Gerenciador de Post-Effects. - Dependências do Temporal
Resolve.

Objetivos: 1. Encontrar flag nativa de DoF, se existir. 2. Identificar o
pass de Post-Effects. 3. Confirmar recursos lidos e escritos. 4.
Preservar os dados exigidos por passes posteriores. 5. Produzir teste
visual reproduzível.

## ALVO 4 --- Consumidores de Ray Tracing na RDNA 2 (E13)

Investigar: - Módulo de renderização `+0x3567d20` a `+0x359a320`. - 15
consumidores de RT relatados. - Terceira cena RT em `+0x5b28160`. -
Fallback sem RT das cascatas de sombra solar: -
`gfx_shadow_render_cascades`: `+0x15ccdc0`. - `rt_shadow_bind_scenes`:
`+0x6b6db0`.

Classificar cada consumidor como reflexos, RTGI, RTAO, sombras ou outra
função comprovada.

Objetivo: construir perfis granulares de RT para a RX 6800 XT,
considerando custo e qualidade. Não presumir que todos os efeitos RT
devem ser desligados ou mantidos.

## ALVO 5 --- Call sites de travamentos de streaming (E21, E23)

Mapear callers e fluxo de: - `dstorage::is_complete` -
`pieces::wait_for_room` - `ReadFile` - `title_sleep` - `Lane::flush`

Identificar: - Quem espera. - Qual thread espera. - Qual condição libera
a espera. - Se há polling. - Se há dependência circular. - Se a espera é
causada por I/O, fila cheia, sincronização ou falta de dados.

Resultado: mapa de chamadas e proposta de correção sustentada por
reprodução ou evidência de execução.

## ALVO 6 --- Preparação do seam nativo dos 16 list-wrappers

Investigar os wrappers indicados no dossiê e seus contextos.

Validar: - Prólogo e bytes originais. - Instruções relativas e
relocação. - Tamanho mínimo seguro de patch. - Trampolim. - Reentrância
e recursão. - Threads concorrentes. - Integridade de registradores e
stack. - Exceções e unwind, quando aplicável. - Estado dos command
lists. - Publicação lockless de PSOs. - Escritores dos buffers
compartilhados de `ExecuteIndirect`.

Não instalar hooks nesta fase apenas para "ver se funciona". Primeiro
produzir um relatório de viabilidade e risco por wrapper.

------------------------------------------------------------------------

# 8. ORDEM DE EXECUÇÃO RECOMENDADA

## Caminho híbrido recomendado

### Etapa A --- Preparação

1.  Preservar workspace e registrar Git.
2.  Validar binário e hash.
3.  Inventariar `ViceBridgeAMD`.
4.  Localizar documentos e código de `porto-main` e `larp-main`.
5.  Criar matriz de diferenças entre origem e destino.

**Gate A:** nenhuma alteração funcional antes de concluir inventário e
baseline mínimo.

### Etapa B --- Telemetria

1.  Estudar `m25.rs`, `v20.rs` e `tdr.rs`.
2.  Implementar telemetria opt-in mínima.
3.  Medir overhead.
4.  Executar sessões de baseline na RX 6800 XT.
5.  Salvar logs e relatório.

**Gate B:** telemetria precisa ser confiável e suficientemente leve para
orientar decisões.

### Etapa C --- Primeiro quick win

1.  Auditar `antilag.rs`.
2.  Comparar com V23.
3.  Implementar correção Anti-Lag 2 isoladamente.
4.  Testar sem FG.
5.  Testar FG manual garantindo que a combinação proibida não seja
    ativada.
6.  Comparar baseline.

**Gate C:** só manter se passar nos testes e não causar regressões.

### Etapa D --- Próximas otimizações de Tier 1

Ordem sugerida: 1. T1.2 --- High-Resolution Waitable Timer. 2. T1.3 ---
Async Save Writer. 3. T1.5 --- Frame pacing FG manual, apenas V22 + V27
Parte 1. 4. T1.4 --- Proteção VA e TDR, opt-in. 5. T1.6 --- Async World
PSOs, opt-in.

A ordem pode mudar apenas com justificativa técnica registrada.

### Etapa E --- Tier 2

1.  Cache zlib DirectStorage.
2.  Controles de memória e VRAM.
3.  DoF.
4.  Validação prolongada.

Cada item continua sendo uma alteração isolada.

### Etapa F --- Engenharia reversa

Executar os alvos 1, 2 e 3 primeiro, em paralelo com análise documental
e sem conflitar com modificações do código. Depois, alvos 4 e 5. O alvo
6 só avança após seus pré-requisitos.

### Etapa G --- Tier 3

Somente iniciar quando: - Telemetria local for confiável. - Baseline
estiver documentado. - Quick wins estiverem estabilizados. -
Dependências e riscos estiverem mapeados. - Houver plano de rollback.

------------------------------------------------------------------------

# 9. TESTES E MATRIZ DE REGRESSÃO

Criar e manter uma matriz de testes aplicável ao projeto:

  -----------------------------------------------------------------------
  Área                    Cenário                 Resultado esperado
  ----------------------- ----------------------- -----------------------
  Inicialização           Boot limpo              Sem crash, deadlock ou
                                                  erro crítico

  Inicialização           Cache existente         Cache preservado e
                                                  reconhecido

  Renderização            Cena estática           Sem artefatos

  Renderização            Movimento rápido de     Sem flashes, corrupção
                          câmera                  ou perda temporal

  Renderização            DoF/Post-Effects        Resultado visual
                                                  controlado

  GPU                     Carga prolongada        Sem TDR/device removed

  Memória                 Sessão longa            Sem crescimento
                                                  inexplicado ou
                                                  vazamento

  Streaming               Deslocamento rápido     Sem freeze novo ou
                          pelo mundo              degradação

  Save                    Autosave repetido       Dados íntegros e sem
                                                  hitch inaceitável

  Save                    Encerramento durante    Consistência e
                          gravação                recuperação

  FG                      FG desligado            Caminho base funcional

  FG                      FG manual ligado        Cadência estável e sem
                                                  combinação Anti-Lag
                                                  proibida

  Anti-Lag                Ligado sem FG           Integração correta

  Timer                   Cap de 30 FPS           Pacing consistente

  Concorrência            Sessão prolongada       Sem deadlock, corrida
                                                  ou corrupção

  Fallback                API/recurso             Degradação segura
                          indisponível            
  -----------------------------------------------------------------------

Ajustar os cenários ao que o projeto realmente suporta. Não marcar um
teste como aprovado se ele não foi executado.

------------------------------------------------------------------------

# 10. FLAGS, CONFIGURAÇÃO E COMPATIBILIDADE

Para cada flag:

-   Nome exato.
-   Tipo e valores aceitos.
-   Valor padrão.
-   Módulo responsável.
-   Momento de leitura.
-   Se pode mudar em runtime.
-   Dependências.
-   Interações proibidas.
-   Efeito esperado.
-   Logs de confirmação.
-   Procedimento para desativar.

Não presumir que uma flag possa ser alterada em runtime. O dossiê cita,
por exemplo, que `g_mem_stream_pool_budget` deve ser ajustado no boot
por mecanismo suportado (`--stream-budget`) ou via
`LARP_TEXTURE_DETAIL`, e não reduzido arbitrariamente em runtime.

Criar uma tabela centralizada da configuração após o inventário. Não
duplicar nomes de flags ou implementar parsers diferentes sem
necessidade.

------------------------------------------------------------------------

# 11. OBSERVABILIDADE E LOGS

Os logs devem ajudar a diagnosticar sem causar stutter.

Requisitos: - Logs de inicialização com versão, flags relevantes e
recursos disponíveis. - Identificação de sessão. - Timestamps
consistentes. - Unidades explícitas. - Separação entre erro, warning,
informação e telemetria. - Evitar log por frame em produção. -
Bufferização e escrita assíncrona quando necessário. - Limite de tamanho
e rotação. - Não registrar dados pessoais ou conteúdo de save. - Não
engolir erros silenciosamente.

Cada experimento deve possuir uma pasta própria, por exemplo:

`artifacts/experiments/<ID>-<nome>/`

Conteúdo recomendado: - `README.md` - `environment.txt` - `baseline/` -
`candidate/` - `logs/` - `captures/` - `results.md` - `decision.md`

Não adicionar automaticamente artefatos pesados ao repositório Git.

------------------------------------------------------------------------

# 12. DOCUMENTAÇÃO QUE DEVE SER MANTIDA

Criar ou atualizar, respeitando a estrutura existente:

1.  `docs/MASTER_PLAN.md` --- visão geral, fases e prioridades.
2.  `docs/ARCHITECTURE_AUDIT.md` --- arquitetura real do workspace.
3.  `docs/REFERENCE_CORRELATION.md` --- diferenças entre ViceBridgeAMD,
    porto-main e larp-main.
4.  `docs/BINARY_VALIDATION.md` --- hash, build, ImageBase, RVAs e
    evidências.
5.  `docs/PERFORMANCE_BASELINE.md` --- metodologia e resultados.
6.  `docs/TELEMETRY.md` --- contadores, unidades, flags e overhead.
7.  `docs/REVERSE_ENGINEERING/` --- relatórios por alvo.
8.  `docs/DECISIONS/` --- decisões técnicas e motivos.
9.  `docs/EXPERIMENTS/` --- resultados de cada experimento.
10. `docs/ROLLBACK.md` --- reversão por recurso.
11. `docs/KNOWN_LIMITATIONS.md` --- limitações e hipóteses abertas.
12. `CHANGELOG.md` --- mudanças relevantes.

Se já existirem documentos equivalentes, atualize-os em vez de criar
duplicatas. Não reorganize toda a documentação sem necessidade.

------------------------------------------------------------------------

# 13. FORMATO OBRIGATÓRIO DE CADA RELATÓRIO

Use este modelo:

## \[ID\] --- \[Nome da tarefa\]

### Objetivo

Qual problema concreto será resolvido?

### Estado inicial

O que existe hoje no workspace?

### Evidências

Quais arquivos, símbolos, logs, estudos e testes sustentam a tarefa?

### Hipótese

Qual é a explicação técnica a validar?

### Plano

Quais passos serão executados e em qual ordem?

### Arquivos afetados

Lista exata de arquivos.

### Riscos

Concorrência, memória, ABI, driver, cache, I/O, compatibilidade e
regressões.

### Implementação

O que foi efetivamente alterado?

### Validação

Comandos, testes, cenários e resultados reais.

### Comparação

Baseline versus candidato, com condições equivalentes.

### Decisão

-   Aprovado.
-   Reprovado.
-   Inconclusivo.
-   Bloqueado por dependência.

### Rollback

Como retornar ao estado anterior?

### Próximos passos

Somente ações justificadas pelos resultados.

------------------------------------------------------------------------

# 14. CONDUTA DO AGENTE --- COMO TOMAR DECISÕES

Atue com rigor de engenharia.

Quando encontrar uma possível otimização:

1.  Pergunte qual recurso está limitando o desempenho.
2.  Verifique se a métrica realmente aponta para esse recurso.
3.  Descubra se o custo está no código do projeto, no jogo, no driver,
    na sincronização ou no hardware.
4.  Identifique o caminho quente real.
5.  Determine se a mudança reduz trabalho ou apenas o desloca para outra
    thread.
6.  Analise custo de sincronização, alocação e memória.
7.  Considere o pior caso, não apenas o cenário ideal.
8.  Defina uma métrica de sucesso antes de editar.
9.  Implemente o menor diff que teste a hipótese.
10. Compare e decida.

**Não otimize por estética de código. Não reescreva módulos inteiros
para aplicar uma ideia pequena. Não confunda redução de uso de memória
com melhoria de desempenho. Não confunda maior uso de GPU com melhor
utilização. Não confunda FPS médio com fluidez.**

Se a GPU estiver subutilizada, investigue a causa: CPU, fila de
comandos, sincronização, streaming, compilação de PSO, espera de
recursos, limite de frame ou outro fator. Não tente "forçar 100% de GPU"
sem diagnóstico.

Se a CPU estiver limitada, identifique a thread e a fase dominantes. Não
altere prioridade de threads como tentativa genérica.

Se houver stutter, determine se é causado por shader/PSO, I/O,
paginação, sincronização, alocação, compilação ou pacing. Não aplique
uma correção genérica a sintomas diferentes.

Se uma mudança não demonstrar ganho, reverta-a ou mantenha-a desativada,
conforme o caso. Não preserve código experimental apenas porque levou
tempo para ser escrito.

------------------------------------------------------------------------

# 15. PRIMEIRA EXECUÇÃO --- TAREFAS IMEDIATAS DO ANTIGRAVITY

**Não comece implementando T1.1. Primeiro produza um diagnóstico
confiável.**

Execute nesta ordem:

### Ação 1 --- Reconhecimento do ambiente

-   Confirmar diretório do workspace.
-   Confirmar Git, branch, commit e alterações locais.
-   Confirmar ferramentas e versões.
-   Confirmar acesso aos repositórios de referência.
-   Confirmar acesso ao binário e ao projeto Ghidra.

### Ação 2 --- Validação do binário

-   Calcular BLAKE3.
-   Confirmar tamanho, ImageBase e build.
-   Comparar os quatro RVAs de referência.
-   Gerar `docs/BINARY_VALIDATION.md`.

### Ação 3 --- Auditoria do ViceBridgeAMD

-   Inspecionar estrutura completa de crates.
-   Mapear `larp-gpu`, `larp-hle` e demais crates.
-   Ler os módulos citados neste documento.
-   Localizar flags e pontos de entrada.
-   Mapear fluxo de frame, Present, FG, Anti-Lag, save, memória, shader
    e streaming.
-   Identificar testes existentes.
-   Gerar `docs/ARCHITECTURE_AUDIT.md`.

### Ação 4 --- Mineração das referências

-   Localizar os ADRs, estudos, specs e tarefas citados.
-   Ler as fontes originais de cada resultado relevante.
-   Comparar versões e commits.
-   Inspecionar implementações de V23, V24, V26, V22/V27 Parte 1, V16,
    V18, V20 e M25.
-   Identificar dependências que não existem no workspace atual.
-   Gerar `docs/REFERENCE_CORRELATION.md`.

### Ação 5 --- Plano de telemetria

-   Propor integração mínima de `m25.rs`, `v20.rs` e `tdr.rs`.
-   Identificar contadores disponíveis na máquina.
-   Definir custo esperado e como medi-lo.
-   Não introduzir instrumentação invasiva.
-   Apresentar diff planejado antes da implementação.

### Ação 6 --- Plano de execução

Entregar uma matriz com: - ID. - Prioridade. - Estado atual. -
Evidência. - Dependências. - Risco. - Arquivos envolvidos. - Métrica de
sucesso. - Testes. - Decisão recomendada.

### Ação 7 --- Parada para revisão

Ao terminar as ações 1--6, apresente um relatório consolidado. Não
implemente uma sequência inteira de otimizações automaticamente.

Se o ambiente permitir execução autônoma e o usuário tiver solicitado
explicitamente a implementação contínua, prossiga apenas com a primeira
tarefa aprovada e mantenha os gates de validação. Caso contrário,
aguarde a aprovação do plano.

------------------------------------------------------------------------

# 16. DEFINIÇÃO DE CONCLUÍDO

O projeto não estará concluído simplesmente porque compila.

Uma tarefa só está concluída quando: - A implementação corresponde ao
objetivo. - O comportamento está compreendido. - Os testes aplicáveis
foram executados. - O resultado foi medido. - As regressões foram
avaliadas. - O rollback está documentado. - As flags e defaults estão
claros. - A documentação foi atualizada. - O diff foi revisado. - Não
existem erros conhecidos ocultados ou ignorados.

O resultado final deve ser uma base tecnicamente sólida, mensurável,
reversível e sustentável --- não uma coleção de hacks, flags
experimentais e alterações sem comprovação.

------------------------------------------------------------------------

## INSTRUÇÃO FINAL

Leia este documento integralmente. Em seguida, inspecione o workspace e
as fontes citadas antes de tomar decisões.

Pense como responsável técnico pelo projeto: seja conservador com
mudanças de alto risco, agressivo na investigação, rigoroso na medição e
preciso na implementação.

**Sua prioridade não é produzir o máximo de código. Sua prioridade é
descobrir o que realmente limita o sistema e remover esse limite sem
introduzir outro pior.**

Nenhuma hipótese é fato até ser validada. Nenhum ganho é real até ser
medido. Nenhuma otimização é bem-sucedida se comprometer estabilidade,
integridade ou qualidade visual.
