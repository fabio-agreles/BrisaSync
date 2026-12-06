# BrisaSync 1.2.0-rc.1 — Relatório das correções T1–T10 (2026-12-05)

## 1. Resumo

| Item | Valor |
|---|---|
| Branch / HEAD | `melhorias/revisao` / `7e9aec7` (nenhum commit novo, por instrução) |
| Estado inicial | 10 problemas apontados pelas auditorias do Codex e do Claude Code; baseline verde (cargo test 312 ok/3 ignorados; vitest 89/89) |
| Estado final | T1–T10 implementadas na árvore de trabalho, sem commit; auditoria independente sem achados críticos/altos (3 rodadas); achados corrigidos, incluindo o MÉDIO preexistente do prazo do `sync/bisync` (2ª rodada de correções); cargo test 345 ok/3 ignorados (inclui testes de integração com rclone real: parada da T1 e fluxo completo de `start_profile_inner`); vitest 95/95 |
| Confirmados no código | T1, T2, T3, T4, T5, T8, T9 (janela residual), T10 (lógica); T6 e T7 (textos) |
| Pendentes / limitações | corrida análoga no **envio** (lado nuvem, sem primitiva no rclone); temporário de download órfão removido após 24 h no próximo download da pasta; Windows e provedores reais não testados |
| Decisão do usuário nesta sessão | T10: **adiar a rodada** quando a listagem da nuvem falha (substitui a decisão anterior de manter o comportamento) |
| Alterações do usuário preservadas | READMEs e 11 capturas em `app/docs/previews/` (modificados antes da sessão) — intactos; arquivos não rastreados intactos |

## 2. Tarefas

Arquivos: `app/src-tauri/src/...` salvo indicação. Linhas referem-se à árvore de trabalho atual.

### T1 — Encerramento prematuro de tarefas
- **Causa:** `parar_tarefa` tratava o `Ok` do `job/stop` como parada; o rclone só cancela o contexto e responde (`fs/rc/jobs/job.go`, `rcJobStop`).
- **Solução:** `aguardar_fim` (`commands/sincronia.rs:594`) consulta `tarefa_ja_terminou` (`:654`) até 4 s, passo 200 ms. `fim_pelo_status` (`:678`) só aceita `finished:true` ou `job not found`; timeout/erro de comunicação = não confirmado. `tarefa_ja_terminou` compara a **geração** do daemon gravada na tarefa (um daemon novo poderia reutilizar o id). Paradas concorrentes em `parar_tarefas` (`:717`), usadas por pausa, edição, atualização, saída e pelo monitor. Não confirmada → tarefa segue em `running_job_ids` com `parada_pedida`, monitor insiste; atualização recusa.
- **Justificativa de "job not found":** no rclone, tarefa em execução nunca expira; só as terminadas somem após `--rc-job-expire-duration` (padrão 60 s, não alterado pelo app).
- **Testes:** `aguardar_fim_devolve_true_assim_que_a_consulta_confirma`, `aguardar_fim_nao_espera_se_ja_terminou`, `aguardar_fim_desiste_no_prazo`, `so_finished_ou_job_not_found_confirmam_o_fim`, `parada_nao_confirmada_continua_em_running_job_ids` (inclui `mark_job_done` duplo), `paradas_rodam_ao_mesmo_tempo_e_contam_as_falhas` (Barrier: em série travaria).
- **Riscos:** não testado contra rclone real cancelando uma rodada grande; `job/stop` lento (5 s) + espera (4 s) pode passar do teto de 5 s de `parar_ao_sair` (uma vez, não por tarefa).

### T2 — Pausa temporizada durante atualização
- **Causa:** `parar_tudo_para_atualizar` ligava `paused` sem zerar `pause_until`; o monitor retomava ao vencer; o usuário também podia retomar.
- **Solução:** `AppState.em_manutencao` (`state.rs:97`); `PausaAnterior` (`commands/system.rs:898`) guarda e zera `paused`/`pause_until`, restaurada em falha do updater e do `spawn` do instalador do Windows. Durante manutenção: `pausa_deve_acabar` (`monitor/mod.rs:195`) não retoma; `set_paused` recusa ligar e desligar (`pausa_pode_mudar`, `sincronia.rs:2107`); rodadas recusadas com o código `PAUSADA`. `parar_ao_sair` (`system.rs:967`) também liga manutenção. Prazo original vencido durante a manutenção: após restaurar, o monitor retoma no próximo tique.
- **Testes:** `atualizar_zera_o_prazo_da_pausa_temporizada`, `restaurar_desfaz_a_pausa_que_nao_existia`, `pausa_vencida_nao_retoma_em_manutencao`, `manutencao_recusa_mudar_a_pausa`, `manutencao_recusa_rodada_com_o_codigo_da_pausa`.
- **Riscos:** caminho do Windows só revisado (não compilado para Windows).

### T3 — Listagem incorreta após envio
- **Causa:** o `load()` do fim do envio, fechado sobre a pasta A, incrementava `pedidoAtual` e invalidava a resposta da pasta B.
- **Solução:** `app/src/views/Files.tsx`: ref `aberta` (`:47`) e `montado`; `recarregarSeAberta` (`:121`) só recarrega se conta e pasta do envio ainda estão abertas; `load()` só aplica resposta se montado, mais recente e da conta+pasta abertas; sem `setState` após desmontar.
- **Testes** (`app/src/__tests__/upload.test.tsx`): envio que termina em outra pasta; mesma pasta recarrega; troca de conta; dois envios; respostas fora de ordem; desmontar com pendências.

### T4 — Descarte de marcas de alteração
- **Causa:** `take_dirty`/`take_nuvem` consumiam as marcas antes de a rodada começar.
- **Solução:** `autosync.rs`: `restaurar_marcas` (`:241`) uma vez por sequência de falhas (limpa em `rodada_comecou`, `:271`); marca local restaurada com `entry().or_insert` (não atropela marca nova); `gatilhos` (`:279`) mantém o `COOLDOWN` contado da tentativa falha; `deve_restaurar` (`:1169`) não restaura em `PAUSADA`, `PASTA_ALTERADA`, `PASTA_SINCRONIZANDO`.
- **Testes:** 7 (`restaurar_marcas_*`, `deve_restaurar_so_falha_antes_do_registro`).
- **Riscos:** caminho assíncrono de `iniciar_automatica` não testado diretamente (exige `AppHandle`); segunda falha seguida perde a marca até o próximo intervalo (por projeto).

### T5 — Exclusão de backup sem verificação confiável
- **Solução:** `original_igual_a_copia` (`commands/files.rs:387`): tamanho igual **e** ao menos um hash do mesmo algoritmo, não vazio, presente nos dois lados, e todos os algoritmos em comum iguais. `ModTime` não é mais prova. Sem isso, a cópia fica. A comparação usa stats lidos após a falha do envio, imediatamente antes do `deletefile`; após envio bem-sucedido a cópia sempre fica.
- **Provedores** (mesmo remoto nos dois lados, nomes de hash iguais): Drive md5/sha1/sha256; OneDrive quickxor; Dropbox `dropbox`; Nextcloud/WebDAV sha1/md5 quando expostos — sem hash, a cópia fica.
- **Testes:** `copia_so_sai_com_o_original_comprovadamente_igual` ampliado (mesmo tamanho+data com hash diferente, algoritmos diferentes, hash vazio, sem hashes).

### T6 — Mensagens sobre backups
- **Fatos confirmados:** cópia em `<conta>:.brisasync-lixeira/envios/AAAA-MM-DD/<caminho>.anterior-<ms>` (dia UTC), oculta na aba Arquivos (`ocultar_cofre`) e excluída da sincronização; retenção 30 dias pela data da pasta do dia (`DIAS_NA_LIXEIRA_DA_NUVEM`, poda diária pelo monitor); **não há restauração pelo app** (a lixeira do app cobre só a local).
- **Solução:** textos de confirmação em `app/src/lib/i18n.ts` (PT/EN, únicos idiomas) e comentário em `Files.tsx`. Mensagens do backend já davam o caminho exato.
- **Risco:** "30 dias" depende de o app rodar a poda (com o app fechado, duram mais; nunca menos).

### T7 — Nome vazio ao remover conta
- **Solução:** `nome_da_pasta_na_nuvem` (`commands/contas.rs:1039`): caminho vazio ou `/` → "raiz da nuvem"/"cloud root". Teste `pasta_na_raiz_da_conta_tem_nome_legivel`. Nenhuma outra mensagem com o problema.

### T8 — Sobrescrita durante download (TOCTOU)
- **Confirmado:** `exists()` seguido de `copyfile` direto no destino.
- **Solução:** download para temporário oculto exclusivo na mesma pasta (`.brisasync-<16hex>.tmp`, tamanho fixo, `create_new`); `finalizar_download` (`commands/files.rs:850`): sem autorização → `hard_link` (atômico, falha se existir) com fallback `create_new`+cópia em FS sem hard link; com autorização → `rename`; destino symlink ou pasta sempre recusado; temporário removido em todos os caminhos de erro. Hoje o front não envia sobrescrita (`downloadFile` sem confirmação), então produção usa sempre "sem substituir".
- **Testes:** `caminho_feliz_poe_o_arquivo_no_lugar`, `destino_criado_durante_o_download_nao_e_sobrescrito` (bytes conferidos), `sobrescrita_autorizada_substitui`, `destino_link_simbolico_e_recusado` (unix), `destino_pasta_e_recusado`.
- **Riscos:** fallback sem hard link sem teste; Windows não executado; temporário órfão se o app cair no meio.
- **Pendente (registrado):** corrida análoga no envio (checagem na nuvem → `copyfile`); o rclone rcd não oferece criação atômica condicional na nuvem.

### T9 — Sincronização com configuração antiga
- **Causa:** entre a reconferência e o `sync/bisync` a pasta podia ser editada; a tarefa começava com a configuração antiga e só depois era parada.
- **Solução:** trava `AppState.admissao` (`state.rs:106`): `start_profile_inner` a segura de `conferir_admissao` (`sincronia.rs:793`) até o registro da tarefa; edições/remoções gravam via `editar_perfis` (`state.rs:391`) sob a mesma trava e a soltam antes de parar tarefas; pausa e manutenção passam pela trava antes de coletar tarefas. Ordem documentada: `admissao` antes de `profiles`/`jobs`. O `sync/bisync` é `_async`, então a trava dura pouco. Reconferência posterior mantida.
- **Teste:** `edicao_espera_a_admissao_e_a_reconferencia_ve_a_mudanca` (determinístico, sem sleep).
- **Risco:** rclone que não responde ao `sync/bisync` segura a trava até 60 s; pausa/edição esperam junto.

### T10 — Proteção quando a listagem falha
- **Investigação:** `contar_itens_remotos` engolia qualquer erro do topo (rede, `invalid_grant`, 403, 5xx, timeout 30 s) e a rodada seguia só com `maxDelete: 50`. Pasta remota inexistente é recriada vazia por `preparar_pastas` e já era barrada. Proteções passadas ao bisync: `maxDelete`, `backupDir1/2`, resolução de conflitos; ausentes: `checkAccess`, `resilient`, `recover`, `maxLock`.
- **Solução (decisão do usuário):** `contar_itens_remotos` (`sincronia.rs:312`) devolve erro `LISTAGEM_ADIADA` (`erro_listagem_adiada`, `:298`) com o texto bruto do rclone; `conferir_lados` propaga — o bisync não começa, nada é apagado. Prazo do topo 120 s. `retry.rs`: "operation timed out" transitório; `rclone.rs` (`erro_de_envio`) só acrescenta esse texto ao estouro de prazo de `operations/list` — o de `sync/bisync` continua não transitório (ver seção 5). Agendador restaura as marcas (T4) e mostra o erro; `invalid_grant` continua reconhecido (`monitor/texto.rs`).
- **Testes:** `listagem_que_falha_adia_a_rodada_e_guarda_o_erro_bruto`, `prazo_da_listagem_e_transitorio_e_o_do_bisync_nao` (servidor local que não responde).
- **Risco:** pasta cujo topo sempre passe de 120 s não sincroniza (erro visível). `maxDelete` preservado, não é tratado como garantia.

## 3. Skills e subagentes

| Recurso | Uso efetivo |
|---|---|
| Superpowers (`using-superpowers`, carregado no início) | orientou o fluxo; `subagent-driven-development`/`dispatching-parallel-agents` seguidos na prática (não carregados como skill separada) |
| Subagente backend-concorrência (worktree) | T1, T2, T9 + investigação T10 |
| Subagente backend-arquivos (worktree) | T5, T7, T8 + fatos T6 |
| Subagente autosync (worktree) | T4 |
| Subagente frontend (árvore principal) | T3, T6 |
| Agente principal | planejamento, decisão T10 com o usuário, implementação T10, integração, verificação |
| Auditor independente | revisão pós-implementação (seção 5) |
| Graphify | consultado pelos agentes (grafo da árvore principal); `graphify update .` rodado pelo agente de frontend |

Paralelismo: as 4 frentes rodaram em paralelo com donos de arquivo disjuntos; worktrees com `CARGO_TARGET_DIR` compartilhado. Integração por `git apply` (aplicação limpa). As worktrees partiram de `dfbfbf7` (merge de `7e9aec7` em `main`); `app/src-tauri/src` idêntico nos dois, conferido por `git diff`.

## 4. Testes e compatibilidade

| Comando | Baseline | Final |
|---|---|---|
| `cargo fmt --check` | exit 0 | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0 | exit 0 |
| `cargo test` | 312 ok / 0 falhas / 3 ignorados | 345 ok / 0 falhas / 3 ignorados |
| `npx tsc --noEmit` | exit 0 | exit 0 |
| `npx vitest run` | 89 ok (15 arquivos) | 95 ok (15 arquivos) |
| `npm run i18n:check` | ok | ok |
| `npx vite build` | — | ok |
| ESLint | não configurado | — |
| Build Tauri completo | não executado | não executado |

Os 3 ignorados são preexistentes. Nenhuma falha preexistente. Testes de concorrência (`aguardar_fim`, `paradas_rodam`, `edicao_espera`, `manutencao*`, `restaurar_marcas*`, `destino_criado*`, prazo) repetidos 10× seguidas: 10/10 (19 ok cada, após a 2ª rodada) (repetições não somadas na contagem acima).

| Ambiente / provedor | Validação |
|---|---|
| Linux (Manjaro, KDE) | automatizada (unitários/concorrência determinística); app não executado |
| Windows | apenas análise estática; não compilado nem executado |
| Google Drive, OneDrive, Dropbox, Nextcloud | análise estática dos hashes e das mensagens de token; nenhum teste real |
| OneDrive `invalid_grant` / `couldn't fetch token` | detecção preservada (texto bruto mantido em T10); renovação de token não alterada nem testada |

## 5. Auditoria independente

Auditor: subagente que não escreveu o código; recebeu problemas, critérios, diff e testes; somente leitura. Duas rodadas (inicial + revisão das correções).

| Achado | Gravidade | Evidência / cenário | Ação |
|---|---|---|---|
| Saída do app presa até ~75 s esperando `admissao` com rclone travado | MÉDIO | `parar_ao_sair` esperava a trava sem prazo | **Corrigido:** espera dentro do `timeout(5s)` |
| `admissao` segura durante a parada (até ~14 s) | MÉDIO | `registrar_ou_parar → parar_tarefa` sob a trava | **Corrigido:** registro sob a trava; parada em `depois_do_registro`, fora dela |
| Prazo do reqwest não reconhecido como transitório | BAIXO | texto "error sending request" sem "timed out" | **Corrigido** só para `operations/list` (`erro_de_envio`) |
| Corrida entre checagem de manutenção e gravação da pausa | BAIXO | `set_paused`/monitor × `parar_tudo_para_atualizar` | **Corrigido:** checagem+gravação sob `admissao`; monitor toma a trava só ao retomar; autosync usa `rodadas_suspensas` |
| `job/stop` em id de daemon antigo pode matar rodada nova | BAIXO (preexistente) | ids recomeçam por daemon | **Corrigido:** geração diferente → concluída sem `job/stop` |
| Nome temporário longo → ENAMETOOLONG | BAIXO (regressão) | `.{nome}.brisasync-….tmp` | **Corrigido:** `.brisasync-<16hex>.tmp` |
| Mensagem de listagem adiada vazia sem erro bruto | BAIXO | resposta sem `list` | **Corrigido:** texto padrão |
| **Novo na 2ª rodada:** minha 1ª correção do prazo tornava transitório também o prazo do `sync/bisync` → nova tentativa poderia limpar o `.lck` de rodada viva | BAIXO (suspeita, introduzida e removida) | `From<reqwest::Error>` global | **Corrigido:** prefixo restrito a `operations/list`, com teste |
| Temporário pode sobrar (antivírus no Windows, app fechado) | BAIXO | `remove_file` ignorado | Pendente (filtro padrão `*.tmp` evita envio) |
| Pasta cujo topo sempre passa de 120 s fica adiada para sempre | BAIXO (suspeita) | T10 | Pendente: avisar após N adiamentos |
| Tique do monitor pode levar ~14 s com parada não confirmada | BAIXO | `insistir_nas_paradas` | Pendente |
| Testes de T1/T9/T10 exercitam funções auxiliares, não o fluxo completo de `start_profile_inner`; teste de unmount do front não prova ausência de setState (React 18 não avisa) | INFORMATIVO | — | Registrado |
| Código morto: `finalizar_download(substituir=true)` e `parar_tudo_para_atualizar(ja_instalada=true)` | INFORMATIVO | — | Mantido (sem mudança de escopo) |
| Envio/download síncronos não são parados pela atualização | INFORMATIVO (preexistente) | `files.rs` não registra tarefas | Registrado |
| Segunda falha seguida perde as marcas até o intervalo | INFORMATIVO | por projeto (sem laço) | Registrado |
| Prazo esgotado do `sync/bisync` (60 s): rodada pode ter começado sem registro, invisível para pausa/atualização | MÉDIO, preexistente | exige rclone que aceita mas não responde em 60 s. Obs.: a limpeza de `.lck` já preservava a trava (`daemon_tem_job`), então não havia dois bisync | **Corrigido (2ª rodada):** ver seção 5.1 |

Parecer final do auditor: T1, T3–T9 atendem; T2 e T10 atendiam parcialmente na 1ª rodada e as ressalvas foram corrigidas e revisadas; sem deadlock (ordem `admissao` → `profiles`/`jobs` respeitada; nada reentra na trava).

### 5.1 Segunda rodada de correções (pedido do usuário: "corrigir problemas restantes")

| Item | Solução | Teste | Revisão do auditor |
|---|---|---|---|
| Rodada sem resposta do `sync/bisync` (MÉDIO) | `_group` único por rodada (`grupo_da_rodada`); em erro, `procurar_rodada_do_grupo` acha a tarefa não registrada **da geração atual** pelo `group` do `job/status` e a adota sob a admissão; consulta falhou duas vezes → `rclone.stop()` (encerra a órfã). Comportamento do `_group` conferido empiricamente no rclone 1.75.2 com daemon isolado e pastas temporárias | `rodada_sem_resposta_e_reencontrada_pelo_grupo` | resolve; BAIXO-A (id reaproveitada) e BAIXO-B (reinício por falha passageira) apontados e corrigidos |
| Tique do monitor lento (BAIXO-10) | `parar_tarefa_em`/`parar_tarefas_em`; monitor com prazo zero | `aguardar_fim_com_prazo_zero_consulta_uma_vez_sem_dormir` | resolve |
| Pasta adiada sem saída (BAIXO-9) | mensagem orienta "Ressincronizar" (dispensa conferência; resync nunca apaga) | — | resolve |
| Envio/download durante atualização (INFORMATIVO preexistente) | `AppState::transferencias` + guarda `Transferencia` em `upload_file`/`download_file`; atualização recusa com transferência em curso e restaura o estado; nenhuma transferência nova na manutenção | `atualizacao_recusa_com_transferencia_e_transferencia_nova_recusa_na_manutencao` | resolve, sem corrida nem vazamento |

### 5.2 Terceira rodada de correções

| Item | Solução / evidência | Teste |
|---|---|---|
| T1 validada só por funções auxiliares (INFORMATIVO) | **Evidência real (rclone 1.75.2, daemon isolado, pastas temporárias):** logo após `job/stop`, `job/status` = `finished:false`; ~500 ms depois, `true` — confirma a causa raiz da T1. Teste de integração novo com rclone real | `parar_tarefa_real_so_confirma_com_a_tarefa_terminada` (falharia no código antigo) |
| Temporário de download órfão (BAIXO-7) | `varrer_temporarios_velhos`: ao reservar um novo, remove só `.brisasync-<16hex>.tmp` (e o `.partial` derivado), arquivo comum, **criado** há mais de 24 h. Auditor (rodada 3) apontou que o mtime não serve — o rclone grava a data da nuvem e um download em curso pareceria velho; corrigido para a data de criação; sem data de criação, o arquivo fica | `so_temporarios_nossos_e_velhos_sao_varridos` |
| `.partial` do rclone disparava rodada extra | `autosync::ignored` ignora `*.partial` | assert em teste existente |

Revisão do auditor (rodada 3): teste real de parada bom, sem risco ao `rclone.conf` (só caminhos locais; daemon morto por `kill_on_drop`); `ignored` correto; varredura corrigida como acima (ramo da data de criação exercitado: tmpfs informa `btime`).

Não feito por decisão técnica: regra fixa de filtro para `.partial`/temporários — mudar regras força ressincronização completa de todas as pastas na atualização (custo maior que o risco; os temporários são removidos e `*.tmp` já está nas regras padrão).

### 5.3 Quarta rodada: cobertura de ponta a ponta

| Item | Resultado |
|---|---|
| Fluxo completo de `start_profile_inner` com rclone real | `rodada_real_comeca_registrada_e_com_o_grupo_da_rodada`: conta de teste definida só por variáveis de ambiente (`alias` para pasta temporária; `rclone.conf` não é lido para ela nem alterado), admissão, `_group` `brisasync/<id>/…`, registro da tarefa, bisync `--resync` concluído com sucesso e arquivos nos dois lados; listas do bisync removidas do cache ao fim |
| T10 de ponta a ponta | **Não viável offline.** Achado empírico: o backend local do rclone 1.75.2 lista pasta sem permissão como `list: []` (HTTP 200), não como erro. Não afeta os provedores suportados (APIs devolvem erro); e lista vazia cai na trava de lado vazio. Teste removido em vez de mantido enganoso; T10 segue coberta pelo teste unitário |
| Limpeza | primeira versão da limpeza do cache não casava (o rclone nomeia a sessão pelo caminho real por trás do `alias`); corrigida para o nome único da pasta do teste; restos dos testes removidos (1 pasta em `/tmp`, 4 listas `tmp_brisasync-bisync-fluxo-*` no cache); a limpeza roda num guarda (`Drop`), inclusive quando o teste falha |
| Revisão do auditor (rodada 4) | sem problemas reais: `set_var` com nomes únicos por teste, limpeza só casa o nome único da pasta do teste, baixo risco de intermitência; sugestão de limpar no `Drop` aplicada |

Riscos residuais desta rodada: `rclone.stop()` (só com daemon que não responde duas vezes) interrompe rodadas de outras pastas e transferências — reconciliados pelo monitor; a busca pode prender a admissão ~10 s + 10 s por id desconhecida nesse caminho raro.

Divergência resolvida: o auditor sugeriu reduzir o prazo de 60 s do `sync/bisync`; mantido, porque prazo menor aumenta a chance de rodada iniciada e não registrada.

## 6. Alterações

| Arquivo | Tarefas |
|---|---|
| `app/src-tauri/src/commands/sincronia.rs` | T1, T2, T9, T10 |
| `app/src-tauri/src/commands/system.rs` | T2 |
| `app/src-tauri/src/monitor/mod.rs` | T1, T2 |
| `app/src-tauri/src/state.rs` | T2, T9, transferências |
| `app/src-tauri/src/commands/perfis.rs` | T9 |
| `app/src-tauri/src/autosync.rs` | T4 |
| `app/src-tauri/src/commands/files.rs` | T5, T8 |
| `app/src-tauri/src/commands/contas.rs` | T7 |
| `app/src-tauri/src/retry.rs`, `app/src-tauri/src/rclone.rs` | T10 / auditoria |
| `app/src-tauri/src/commands/teste_bisync.rs` | testes de integração com rclone real (T1 e fluxo completo) |
| `app/src/views/Files.tsx`, `app/src/lib/i18n.ts`, `app/src/__tests__/upload.test.tsx` | T3, T6 |
| `superpowers/plans/2026-12-05-correcoes-rc1-codex.md` | plano atualizado |
| `app/docs/relatorio-correcoes-rc1-2026-12-05.md` | este relatório (novo) |

Nenhum segredo, configuração real de conta, versão ou lockfile alterado.

## 7. Prontidão

**Classificação: 3 — PRONTO PARA NOVA RELEASE CANDIDATE** (para validação real, não como estável).

- Nenhum achado crítico ou alto aberto; os 2 médios da auditoria e 5 baixos foram corrigidos e revisados de novo.
- Suítes automatizadas verdes (339 Rust, 95 front), clippy/fmt/tsc/i18n/build do front limpos.
- O MÉDIO preexistente (prazo do `sync/bisync`) foi corrigido na 2ª rodada e revisado. Abertos só itens baixos/informativos sem perda de dados conhecida.
- Antes da estável ainda faltam: build Tauri e execução do app; testes no Windows (rename/hard link/antivírus, instalador, encerramento); validação real nos quatro provedores (token do OneDrive, hashes, listagens grandes com o prazo de 120 s); auditoria externa pelo Codex.

Nada foi commitado, versionado, publicado ou distribuído. Worktrees dos subagentes em `.claude/worktrees/agent-*` (branches `worktree-agent-*`) ainda existem; seus diffs já estão integrados e podem ser removidas com `git worktree remove`.

## 8. Auditoria externa do Codex (2026-12-05) e correções

Parecer do Codex: "ainda não pronto para nova RC" (3 ALTO, 6 MÉDIO, 2 BAIXO, 1 INFORMATIVO). Saída completa em `/tmp/claude-1000/s/949133807639/scratchpad/codex-audit.md` (sessão Codex `01a248ae-bb49-7793-bcc3-9fa774318133`).

| Achado | Status |
|---|---|
| ALTO parada/conclusão pela id sem geração | **Corrigido:** `Rclone::call_na_geracao`; `concluir_job`/`mark_job_done`/`pedir_parada` exigem a geração; coleta carrega `(id, geração)` (`tarefas_ativas`, `paradas_pendentes`); monitor lê pela geração. Testes: geração em `parada_graciosa_e_geracao` (rclone real) e em `state.rs` |
| ALTO atualizações concorrentes liberam a manutenção | **Corrigido:** manutenção exclusiva (`compare_exchange`); `AppState::saindo` dá precedência à saída. Teste `manutencao_e_exclusiva_e_a_saida_tem_precedencia` |
| ALTO varredura apaga arquivo do usuário pelo nome | **Corrigido:** varredura removida (temporário órfão volta a ser risco baixo, oculto e coberto por `*.tmp`) |
| MÉDIO pânico com nome Unicode | **Corrigido** (código removido junto com a varredura) |
| MÉDIO regras globais/proxy fora da admissão | **Corrigido:** `save_settings` sob `admissao`; admissão compara `ignore_rules`; reinício por proxy sob admissão e sem transferência. Teste `regra_de_ignorar_mudada_na_preparacao_invalida_a_admissao` |
| MÉDIO agendador consome marca que não disparou | **Corrigido:** `consumir_marcas` (só a que disparou, local só se pronta sob a trava) e restauração com o instante original. Teste `consumir_marcas_so_leva_o_que_disparou_e_devolve_o_consumido` |
| MÉDIO fallback sem hard link expõe arquivo incompleto | **Parcial:** falha de limpeza agora propagada com orientação; publicação atômica sem substituir em FAT/exFAT pendente (exigiria dependência nova) |
| MÉDIO 2xx sem `jobid` fora da recuperação | **Corrigido:** qualquer resposta sem id vai para a busca por `_group` |
| MÉDIO token na preparação com orientação genérica | **Corrigido:** erro bruto sem a dica de resync; agendador chama `reparar_contas_em_segundo_plano` |
| BAIXO timeout na leitura do corpo não classificado | **Corrigido:** `erro_de_envio` também em `response.text()`. Teste `prazo_no_meio_do_corpo_da_listagem_e_transitorio` (servidor que trava no meio do corpo) |
| BAIXO (suspeita) daemon em subida durante a saída | **Confirmado e corrigido:** `ensure` segura a trava por até ~20 s na subida e a saída desistia em 5 s. `Rclone::encerrar` (marca + `Notify`) interrompe a subida, mata o filho e impede outra; chamado em `parar_ao_sair`. Teste `encerrar_interrompe_a_subida_e_impede_outra` (rclone real, 5 execuções estáveis) |
| INFORMATIVO testes de coordenação com servidor RC controlável | **Pendente** |

Verificação após as correções (2026-12-06): `cargo fmt --check` e `clippy -D warnings` limpos; `cargo test` 349 ok / 0 falhas / 3 ignorados; `tsc` ok; vitest 95/95; `i18n:check` ok; build do Vite ok. Arquivos do usuário (READMEs, `app/docs/previews`) intocados. Nova revisão independente do Codex solicitada sobre estas correções (resultado na seção 9).

## 9. Re-revisão do Codex (2026-12-06) e correções

Parecer do Codex sobre a seção 8: "não está pronto para nova RC". CORRIGIDO: A3, M3, M6, B1. PARCIAL: A1, A2, M2, B2. REGRESSÃO: M4, M5. Achados novos: 3 ALTO (um anterior a estas mudanças), 3 MÉDIO, 1 BAIXO. Todos foram conferidos no código e confirmados; o Codex não rodou `cargo test` (ambiente somente leitura).

| Achado | Correção |
|---|---|
| A1 parcial: parada logo após o registro e contador de falhas só pela id | A geração é capturada no envio do `sync/bisync` (`call_na_geracao`) e segue para o registro, a busca pelo grupo (`procurar_rodada_do_grupo(.., geracao)`), `depois_do_registro` e `parar_tarefa_em`. O atalho `parar_tarefa` (só pela id) foi removido. `record_job_miss`/`reset_job_miss` exigem a geração |
| BAIXO: erro de outra geração comparado pelo texto (falhava em inglês) | Erro com código `OUTRA_GERACAO`; `fim_pelo_status` compara pelo código |
| ALTO (anterior): monitor concluía rodada viva de daemon recém-subido | A geração é lida antes de ver o daemon parado; a reconciliação só conclui tarefas de geração `<=` à vista (daemon vivo: `< atual`) |
| A2 parcial: saída no meio da restauração era sobrescrita | `restaurar` reconfere `saindo` depois de gravar e devolve as marcas da saída (ordem SeqCst) |
| M2 / MÉDIO: filtro relia as regras; janela da transferência | O filtro usa a mesma cópia que a admissão confere (`regras_de_filtro_com`). `Transferencia::comecar` passa pela trava de admissão, então "sem transferência" conferido sob ela vale até o `stop` |
| M4 regressão / ALTO: limpeza podia apagar arquivo de outro programa | Só apaga se o nome ainda é o arquivo criado (mesmo dispositivo e inode, `ainda_e_nosso`). Fora do Unix não apaga e devolve o erro. Teste `ainda_e_nosso_nao_reconhece_arquivo_posto_no_lugar` |
| M5 regressão / ALTO: busca falha derrubava o daemon compartilhado | Reinicia só se não há outra rodada nem transferência; senão devolve o erro. A rodada incerta, se existir, fica protegida pela trava `.lck` do bisync, que só é limpa quando o daemon não tem tarefa |
| B2 parcial: `select!` podia publicar o daemon depois do encerramento | `select!` com `biased` (o encerramento vence) e a marca é reconferida antes de publicar |

**Residuais conhecidos:**
- MÉDIO: a admissão pode ficar ocupada pelos prazos de rede da partida (`sync/bisync` até 60 s, mais as buscas). Pausa, ajustes, edição de pastas e agora o início de transferências esperam por ela. É uma troca consciente por consistência; não há ciclo de travas.
- BAIXO: na limpeza do fallback (FAT/exFAT) resta uma janela mínima entre conferir a identidade e apagar. A publicação atômica sem substituir segue pendente.
- BAIXO: no fallback M5 com outras tarefas ativas, uma rodada que talvez tenha começado fica sem registro até terminar sozinha (invisível para pausa e atualização).
- INFO: faltam testes de coordenação com servidor RC controlável; o filtro da reconciliação e a reconferência da restauração não têm teste de intercalação.

Verificação: `cargo fmt --check` e `clippy -D warnings` limpos; `cargo test` 350 ok / 0 falhas / 3 ignorados; o teste de encerramento da subida passou nas 3 execuções repetidas; `tsc`, vitest 95/95, `i18n:check` e o build do Vite ok. **Estas últimas correções ainda não foram revisadas por ninguém de fora**, e não há base para declarar estabilidade.

## 10. Preparação da 1.2.0-rc.2 (2026-12-06, a pedido do usuário: opção 7)

Feito localmente, sem commit, tag, push nem publicação:
- Versão `1.2.0-rc.2` em `app/package.json`, `app/package-lock.json`, `app/src-tauri/Cargo.toml`, `Cargo.lock` e `tauri.conf.json`.
- Entrada `1.2.0-rc.2` no metainfo do Flatpak (`appstreamcli validate` ok).
- Teste de atualização rc.1 → rc.2 em `comparacao_de_versao_ignora_prefixo_e_complemento`.
- Verificação: fmt/clippy limpos, `cargo test` 350 ok, `tsc`, vitest 95/95, i18n e build ok.

Ficam para depois da publicação (dependem dos arquivos do release, como na rc.1):
- `packaging/arch/PKGBUILD`: `_tag`, `pkgver=1.2.0rc2` e o `sha256` do `.deb` publicado.
- Site (`site/src/lib/release.ts`, `release.test.ts` e o `docs/` gerado): `VERSION` e links.

Passos que só o usuário autoriza: commit (`release: 1.2.0-rc.2`), tag `v1.2.0-rc.2`, push (o workflow publica como pré-lançamento) e, depois, PKGBUILD e site.

Ressalva: as correções da seção 9 não passaram por revisão independente antes desta preparação.
