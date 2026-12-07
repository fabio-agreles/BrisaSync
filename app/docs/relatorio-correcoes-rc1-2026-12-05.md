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

## 11. Revisão do Codex sobre a rc.2 e correções para a rc.3 (2026-12-06)

A rc.2 foi publicada (tag `v1.2.0-rc.2`, `main` em `365045f`) com um aviso de "problemas conhecidos" nas notas do release. O Codex revisou o commit `7b134d5`. CORRIGIDO: itens 1–3 (geração de ponta a ponta, código `OUTRA_GERACAO`, limite da reconciliação). PARCIAL: A2, M2, M4, M5, B2. Novos: 1 ALTO, 4 MÉDIO, 1 BAIXO. Os pontos centrais foram conferidos no código.

| Achado | Correção (não commitada) |
|---|---|
| ALTO: rodada sem registro concorre com envio pela aba Arquivos; invisível para pausa e atualização | `AppState::incertas`: a rodada fica guardada com grupo, geração e registro, e a pasta segue reservada (`starting`), o que bloqueia envio, download e outra rodada nela. `stop_running_jobs` a conta como não parada: a pausa não diz "tudo parado" e a atualização recusa. O monitor (`resolver_rodadas_incertas`, a cada tique) a acha pelo grupo e a registra (e a para, se suspenso), ou libera a pasta se ela não existe ou o daemon dela morreu. Código `RODADA_INCERTA`. Testes: `rodada_incerta_sem_daemon_libera_a_pasta` e `rodada_incerta_real_e_achada_registrada_e_parada` (rclone real) |
| MÉDIO: `.lck` ilegível ou sem PID apagada com o daemon trabalhando | Trava ilegível fica; trava sem PID só sai com o daemon ocioso (`remover_travas_antigas(.., com_tarefa, ..)`). Teste `trava_sem_pid_fica_enquanto_o_daemon_trabalha` |
| MÉDIO: recuperação de uma geração parava o daemon seguinte | Busca com `OUTRA_GERACAO` desiste (a rodada morreu com o daemon); o reinício usa `Rclone::stop_na_geracao` |
| MÉDIO: cópia de fallback com sucesso apontando para arquivo de outro programa | Depois da cópia, `ainda_e_nosso` precisa valer (Unix); senão, erro sem substituir. No erro de cópia fora do Unix, a mensagem diz que pode ter ficado um arquivo incompleto |

**Avaliados e mantidos:**
- A2: a janela entre restaurar e reconferir só deixa passar uma rodada que se registra sob a admissão, e a saída a para logo depois (ela espera a admissão e chama `stop_running_jobs`).
- B2: um filho publicado depois do `encerrar` é recolhido pelo `stop_gracioso` da saída, que vem em seguida.
- M4: a janela entre conferir e apagar continua mínima.

**Residuais:**
- MÉDIO: a espera da admissão pode chegar a ~80 s quando o rclone trava no início de uma rodada.
- MÉDIO: a interseção de `job/list` em `daemon_tem_job` ignora uma tarefa que só aparece na segunda listagem. A trava dela é nova e a idade mínima a protege.
- BAIXO: o desfecho de um órfão pode sair duas vezes.
- BAIXO: uma rodada incerta resolvida não confere se a pasta foi editada no meio.
- A publicação atômica em FAT/exFAT segue pendente.

Verificação: `cargo fmt --check` e `clippy -D warnings` limpos; `cargo test` 353 ok / 0 falhas / 3 ignorados; os testes da rodada incerta e do encerramento da subida passaram nas 3 repetições; `tsc`, vitest 95/95, `i18n:check` e o build ok. Sem commit; estas correções não passaram por revisão independente.

## 12. Revisão do Codex sobre as correções da seção 11 (2026-12-06)

Parecer: "a 1.2.0-rc.3 ainda não está pronta". CORRIGIDO: travas `.lck`, reinício por geração, cópia de fallback. PARCIAL: rodada incerta, A2, B2, M4. Novos: 4 ALTO, 2 MÉDIO, 1 BAIXO, todos conferidos no código.

| Achado | Correção (não commitada) |
|---|---|
| ALTO: a pausa ou a atualização podia não ver uma rodada que passava de incerta para registrada | O monitor registra a tarefa **antes** de tirá-la das incertas, e `stop_running_jobs` lê as incertas **antes** das tarefas: ela aparece em pelo menos uma das leituras |
| ALTO: o retorno do início podia liberar a reserva de uma operação posterior | A reserva é do monitor quando o resultado tem o código `RODADA_INCERTA` (`reserva_passou_ao_monitor`), sem consultar o mapa. Teste `so_a_rodada_incerta_deixa_a_reserva_com_o_monitor` |
| ALTO: uma id da geração antiga podia sobrescrever o registro de uma tarefa viva | Sob a admissão, o monitor reconfere a geração antes de registrar; se o daemon mudou, não registra |
| ALTO: pasta editada ou removida com a rodada incerta: a rodada antiga seguia escrevendo | `stop_profile_jobs` marca a incerta (`parada_pedida`) e a conta como não parada; o monitor a para ao achá-la. Testes `edicao_marca_a_rodada_incerta_para_parar` e `rodada_incerta_real_de_pasta_editada_e_parada_ao_ser_achada` (rclone real) |
| MÉDIO: busca falhando para sempre prendia a pasta e a atualização | Depois de 10 min (`PRAZO_DA_INCERTA`), o daemon dela é reiniciado se não atende mais ninguém; no tique seguinte a pasta é liberada |
| MÉDIO: reinícios ignoravam outras rodadas incertas | O reinício por proxy (Ajustes e início de rodada) e o da busca pelo grupo contam também as incertas |

**Residuais:**
- BAIXO: se a rodada incerta nunca começou, o autosync perde o gatilho imediato e a pasta roda no próximo intervalo.
- MÉDIO: a resolução faz consultas em série dentro do tique do monitor (até 10 s por id desconhecida).
- A2: se a saída esperar mais de 5 s pela admissão, ela segue para o encerramento do daemon, que derruba o que estiver rodando.
- B2 (suspeita, não confirmada): o rclone pode sobreviver ao app se a parada da saída expirar esperando a trava. Uma garantia exigiria `PR_SET_PDEATHSIG` (dependência nova).
- M4: a janela entre conferir e apagar segue mínima.

Verificação: `cargo fmt --check` e `clippy -D warnings` limpos; `cargo test` 356 ok / 0 falhas / 3 ignorados; os testes da rodada incerta (5) e do encerramento da subida passaram nas 3 repetições; `tsc`, vitest 95/95, `i18n:check` e o build ok. Sem commit; estas correções não passaram por revisão independente.

## 13. Nova revisão do Codex sobre a seção 12 (2026-12-06)

Parecer: "a 1.2.0-rc.3 ainda não está pronta". CORRIGIDO: ordem de leitura em `stop_running_jobs`, dono da reserva pelo código `RODADA_INCERTA`, reinícios contando as incertas. PARCIAL: o resolvedor e a marca de parada por edição. Novos: 2 ALTO, 3 MÉDIO, 1 BAIXO. Os residuais B2, A2 e M4 tinham sido subestimados.

| Achado | Correção (não commitada) |
|---|---|
| ALTO: pedido de parada perdido entre a cópia do registro e a publicação da tarefa | O resolvedor segura `incertas` da cópia do registro até a retirada: o pedido entra antes (na cópia) ou depois (já acha a tarefa registrada) |
| ALTO: remover ou editar a pasta liberava os caminhos da rodada incerta para envio, download ou outra pasta | `editar_perfis` recusa (código `PASTA_SINCRONIZANDO`) qualquer mudança ou remoção de uma pasta com rodada incerta, sob a admissão. Teste `pasta_com_rodada_incerta_nao_muda_nem_sai` |
| MÉDIO: duas incertas bloqueavam o prazo de recuperação para sempre | O reinício por prazo vale quando **todas** as incertas daquele daemon venceram (e não há tarefa nem transferência) |
| MÉDIO: o reinício por prazo podia cortar a resolução de um conflito | `resolve_conflict` conta como transferência (`Transferencia::comecar`) |
| MÉDIO: "parar tudo" contava a incerta, mas não deixava pedido de parada | `stop_running_jobs` marca `parada_pedida` em todas as incertas; o monitor as para ao achá-las. Teste `parar_tudo_marca_as_rodadas_incertas` |
| M4 (subestimado): apagar pelo nome podia atingir o arquivo de outro programa | Na falha da cópia de fallback, o app não apaga mais pelo nome. Esvazia o próprio arquivo pelo descritor e pede para a pessoa apagá-lo |

**Residuais:**
- BAIXO: uma rodada que muda de incerta para registrada entre as leituras pode contar duas vezes nas paradas não confirmadas (o aviso exagera, sem risco).
- BAIXO: o autosync perde o gatilho imediato quando a rodada incerta nunca começou.
- MÉDIO: a resolução faz consultas em série dentro do tique do monitor: até 10 s do `job/list` mais 10 s por id desconhecida, por incerta, além da espera pela admissão e da confirmação de parada.
- A2: os dois tetos de 5 s da saída podem expirar antes de a rotina obter a trava do daemon.
- B2 (suspeita): o rclone pode sobreviver à saída se a parada expirar; isso depende do descarte do `Child` (`kill_on_drop`) no encerramento.
- Uma pasta com rodada incerta fica sem edição até a rodada se resolver (no máximo ~10 min, se o daemon não responder).

Verificação: `cargo fmt --check` e `clippy -D warnings` limpos; `cargo test` 358 ok / 0 falhas / 3 ignorados; os 7 testes da rodada incerta passaram nas 3 repetições; `tsc`, vitest 95/95, `i18n:check` e o build ok. Sem commit; estas correções não passaram por revisão independente.

## 14. Decisão: caminho simples para a rodada sem confirmação (2026-12-06)

Quatro revisões seguidas do Codex acharam novas disputas de tempo no mecanismo da "rodada incerta" (seções 11 a 13). A pedido do usuário, o mecanismo saiu inteiro: `AppState::incertas`, `RodadaIncerta`, `resolver_rodadas_incertas`, o código `RODADA_INCERTA`, o prazo de 10 min, a recusa de edição em `editar_perfis` e as contagens e marcas em `stop_running_jobs`/`stop_profile_jobs`.

**Regra atual:** se o `sync/bisync` não devolve id e a busca pelo grupo falha duas vezes, o app reinicia o daemon que recebeu o pedido (`Rclone::stop_na_geracao`) e devolve o erro. Uma busca que acusa daemon já trocado (`OUTRA_GERACAO`) só devolve o erro: a rodada morreu com ele.
- **Garante:** nenhuma rodada fica rodando sem registro, ou seja, invisível para a pausa, a atualização e a aba Arquivos.
- **Custo:** as tarefas e transferências das outras pastas nesse daemon são interrompidas. O monitor dá as tarefas como interrompidas (geração trocada), a próxima rodada as retoma, e envios e downloads cortados falham com erro.
- **Não derruba um daemon que subiu depois:** reinício preso à geração (teste em `parada_graciosa_e_geracao`).

**Mantido das seções 11–13:**
- trava `.lck` ilegível, ou sem PID com o daemon trabalhando, não é apagada;
- `OUTRA_GERACAO`;
- download de fallback: conferência da identidade depois da cópia, e na falha o arquivo é esvaziado pelo descritor em vez de apagado pelo nome;
- `resolve_conflict` conta como transferência.

Verificação: `cargo fmt --check` e `clippy -D warnings` limpos; `cargo test` 351 ok / 0 falhas / 3 ignorados; `tsc`, vitest 95/95, `i18n:check` e o build ok. Sem commit.

## 15. Espera da admissão reduzida (2026-12-06)

Com a regra simples da seção 14, o motivo para manter 60 s no `sync/bisync` (seção 5) deixou de valer. Se o rclone não responde, a rodada é achada pelo grupo ou o daemon é reiniciado; nada fica escondido.

- `PRAZO_DO_PEDIDO_DA_RODADA` = 15 s (era 60 s). Com `_async`, o rclone responde assim que cria a tarefa.
- `PRAZO_DA_CONSULTA_DO_GRUPO` = 5 s por `job/list`/`job/status` (era 10 s).
- `PRAZO_DA_BUSCA_DO_GRUPO` = 10 s de teto para as duas tentativas juntas. Ao vencer, a busca conta como falha e o daemon é reiniciado.

A pior espera da admissão (pausa, ajustes, edição de pastas, início de envio ou download) cai de ~80 s ou mais para ~25 s.
**Troca:** um rclone muito lento, mas vivo, que demore mais de 15 s para aceitar o pedido e mais de 10 s para listar as tarefas, agora é reiniciado.

Verificação: fmt/clippy limpos; `cargo test` 351 ok (inclui `rodada_real_comeca_registrada_e_com_o_grupo_da_rodada` com o rclone real); `tsc`, vitest 95/95 e `i18n:check` ok. Sem commit.

## 16. Revisão do Codex da versão simplificada (2026-12-06)

O Codex considerou correta a ordem de travas e a remoção do mecanismo da rodada incerta (sem resto de código nem contagens erradas). Confirmou no código do rclone 1.75.2 que, com `_async`, o `jobid` volta antes de o bisync começar a trabalhar. Achados, todos conferidos no código:

| Achado | Correção (não commitada) |
|---|---|
| ALTO: depois de um prazo estourado, a busca vazia não prova nada: o pedido ainda pode criar a tarefa depois do `job/list` | Erro de resposta do rclone ganhou código (`RECUSADO_PELO_RC`). A decisão saiu para `desfecho_sem_id`: busca vazia só encerra quando o rclone **respondeu** (2xx sem id ou recusa). Pedido sem resposta, ou busca que falhou, reinicia o daemon daquela geração. Teste `rodada_sem_id_so_desiste_com_prova` cobre todas as combinações |
| MÉDIO: a mensagem da falha de cópia mandava apagar um nome que podia ser de outro programa | Só pede para apagar se o nome ainda é o arquivo do app (`ainda_e_nosso`); senão, pede para conferir |
| MÉDIO: o reinício no meio de um download deixava o `.partial` do rclone | Na falha do download saem também os `<tmp>.<hash>.partial` do temporário sorteado (`apagar_parciais_do_temporario`). Teste `so_os_parciais_do_nosso_temporario_saem` |

**Residuais:**
- MÉDIO: a resolução de conflito interrompida por um reinício entre duas operações remotas fica aplicada no disco e só em parte na nuvem, com aviso na atividade.
- MÉDIO: envios de pasta interrompidos pelo reinício ficam parciais na nuvem e retornam erro.
- BAIXO: a conferência de identidade no fim da cópia de fallback só existe no Unix.
- BAIXO: o desfecho de um órfão pode sair duas vezes.
- A espera da admissão tem mais até ~3 s da parada graciosa no reinício.
- A2 e B2 (suspeita) seguem como na seção 15.

Verificação: `cargo fmt --check` e `clippy -D warnings` limpos; `cargo test` 353 ok / 0 falhas / 3 ignorados; `tsc`, vitest 95/95, `i18n:check` e o build ok. Sem commit; estas três correções ainda não foram revisadas pelo Codex.

## 17. Revisão do Codex da seção 16 (2026-12-06)

O Codex deu o bloqueador da seção 16 como **CORRIGIDO**: com `_async`, os erros do rclone vêm antes da inserção do job, e um 2xx (com ou sem id) só sai depois dela. Não achou ALTO novo. Itens 2 e 3 ficaram PARCIAIS; há 1 MÉDIO (regressão) e 1 BAIXO novos, todos conferidos no código.

| Achado | Correção (não commitada) |
|---|---|
| MÉDIO, regressão: a busca seguia consultando depois de achar a rodada, e uma falha ou o teto numa consulta seguinte a perdia e reiniciava o daemon | `procurar_rodada_do_grupo` devolve assim que acha o grupo |
| Item 2 parcial: sem identidade confirmada, a mensagem ainda mandava apagar | Sem confirmação, a mensagem pede para conferir antes de apagar e diz que pode ser um arquivo de outro programa |
| Item 3 parcial: `RCLONE_PARTIAL_SUFFIX` herdado mudaria o nome do parcial | O daemon sobe com `--partial-suffix .partial` (a opção prevalece sobre a variável) |
| BAIXO: a limpeza aceitava nomes que o rclone não gera | Só apaga `<tmp>.<8 hex>.partial`; o teste ganhou um caso que precisa ficar |
| Comentário de `RECUSADO_PELO_RC` amplo demais | Reescrito: prova que o pedido terminou, não que nada mudou (um `sync/copy` síncrono pode falhar no meio) |

**Residuais** (como na seção 16, confirmados pelo Codex):
- MÉDIO: resolução de conflito e envio de pasta interrompidos pelo reinício ficam parciais na nuvem, com erro ou aviso.
- BAIXO: a identidade depois do sucesso da cópia de fallback não é conferida fora do Unix.
- BAIXO: o desfecho de um órfão pode sair duas vezes.
- A pior espera da admissão é ~28 s, mais a espera pela trava do daemon.
- A2 confirmado; B2 segue como suspeita.

Verificação: `cargo fmt`/`clippy -D warnings` limpos; `cargo test` 353 ok / 0 falhas / 3 ignorados (os testes com rclone real sobem o daemon com a opção nova); `tsc`, vitest 95/95, `i18n:check` e o build ok. Sem commit.

## 18. Residuais da seção 17 corrigidos (2026-12-06)

| Residual | Correção (não commitada) |
|---|---|
| BAIXO: o desfecho de um órfão podia sair duas vezes | A reconciliação só dá o desfecho se foi ela que concluiu o registro (`AppState::concluir_se_pendente`). Se um daemon novo reaproveitou a id, o desfecho já saiu pelo `registrar_job`. Teste em `id_reaproveitado_devolve_o_orfao_pendente` |
| A2/B2: a saída podia terminar sem alcançar o rclone (trava presa) e deixá-lo vivo | O PID de cada processo do rclone fica em `Inner::pids` desde a criação (`PidVivo`) até ser recolhido. Se a parada da saída estoura o prazo, `Rclone::matar_restantes` mata pelo PID (`kill -KILL` / `taskkill /F`), sem esperar a trava. Teste `matar_restantes_derruba_o_rclone_sem_a_trava` (rclone real, 3 execuções estáveis) |

**Seguem abertos, sem solução simples e segura:**
- MÉDIO: resolução de conflito ou envio de pasta cortados pelo reinício (rclone que não confirma o início de uma rodada) ficam em parte na nuvem, com erro ou aviso. Evitar isso exigiria parar só a rodada escondida, o que é impossível sem a id; foi exatamente essa a troca aceita na seção 14.
- BAIXO: conferir a identidade do arquivo depois do sucesso da cópia de fallback, fora do Unix, exigiria a API de identidade do Windows (`same-file` ou `GetFileInformationByHandle`), ou seja, uma dependência nova.
- A saída com a admissão presa (A2) ainda pula a parada graciosa das tarefas; o rclone agora morre de qualquer jeito.

Verificação: `cargo fmt --check` e `clippy -D warnings` limpos; `cargo test` 354 ok / 0 falhas / 3 ignorados; nenhum `rclone rcd` restante depois da suíte; `tsc`, vitest 95/95, `i18n:check` e o build ok. Sem commit.

## 19. Revisão do Codex das seções 17 e 18 (2026-12-06)

O Codex deu como **CORRIGIDOS** quatro itens: o retorno da busca assim que acha a rodada, a mensagem da cópia de fallback, o comentário de `RECUSADO_PELO_RC` e o desfecho duplicado do órfão. Apontou duas **REGRESSÕES**, ambas conferidas no código e revertidas ou trocadas:

| Achado | Decisão (não commitada) |
|---|---|
| ALTO: `matar_restantes` copiava os PIDs e soltava a trava antes do `kill`/`taskkill`. Se outra tarefa ou o reaper do tokio recolhesse o filho e o sistema reaproveitasse o número, o sinal atingiria outro processo do usuário. Além disso, `status()` não tinha prazo e descartava falhas | **Mecanismo removido** (`Inner::pids`, `PidVivo`, `matar_restantes` e o teste). Matar pelo PID sem o handle do processo não é seguro, e B2 nunca passou de suspeita: o remédio era pior que a doença. A saída volta à parada graciosa com prazo |
| MÉDIO: `--partial-suffix` impede que um rclone externo anterior à 1.65 (`BRISASYNC_RCLONE`) suba | Troca por `env_remove("RCLONE_PARTIAL_SUFFIX")`, que dá o mesmo sufixo padrão em qualquer versão |
| BAIXO: na 1.65–1.67 o parcial tem 8 letras/dígitos aleatórios, não hex | O filtro aceita 8 caracteres alfanuméricos; o teste ganhou o formato antigo |

**Residuais** (confirmados pelo Codex como bem caracterizados):
- MÉDIO: resolução de conflito ou envio de pasta cortados pelo reinício ficam parciais na nuvem, com erro ou aviso.
- BAIXO: fora do Unix, não há conferência de identidade depois do sucesso da cópia de fallback.
- A2: com a admissão presa por 5 s, a saída pula a parada graciosa das tarefas. B2 (o rclone sobrevivendo ao app) segue como **suspeita** não confirmada; pede um teste prático de fechamento com a rc.2 instalada, não código.

Verificação: `cargo fmt --check` e `clippy -D warnings` limpos; `cargo test` 353 ok / 0 falhas / 3 ignorados; nenhum `rclone rcd` restante depois da suíte. O front não mudou desde a seção 18 (`tsc`, vitest 95/95, `i18n:check` e o build ok). Sem commit.

## 20. Correções das auditorias da rc.2 e preparação da 1.2.0-rc.3 (2026-12-06)

As 16 falhas das duas auditorias somente leitura da rc.2 (A1–A16, plano `superpowers/plans/2026-12-06-correcoes-auditorias-rc2.md`) foram corrigidas, cada uma com revisão própria, e o branch inteiro passou por uma revisão final. Ficaram registrados como aceitos, sem correção: rodada em `rodada_incerta` invisível para pausa/parar/atualização (a trava `.lck` protege a pasta), tarefa de tamanho que adia a limpeza de travas velhas (até 300 s), restauração entre discos sem permissões e data originais (comportamento antigo) e `rodada_incerta` mostrada como erro genérico da pasta.

Preparação feita localmente, sem commit, tag, push nem publicação:
- Versão `1.2.0-rc.3` em `app/package.json`, `app/package-lock.json`, `app/src-tauri/Cargo.toml`, `Cargo.lock` e `tauri.conf.json`.
- Entrada `1.2.0-rc.3` no metainfo do Flatpak (`appstreamcli validate` ok).
- Teste de atualização rc.2 → rc.3 em `comparacao_de_versao_ignora_prefixo_e_complemento`.
- Verificação: fmt/clippy limpos, `cargo test` 372 ok / 3 ignorados, `tsc`, vitest 101/101, i18n e build ok.

Ficam para depois da publicação: `packaging/arch/PKGBUILD` (`_tag`, `pkgver=1.2.0rc3`, `sha256` do `.deb`) e o site (`site/src/lib/release.ts`, `release.test.ts` e o `docs/` gerado).

Pendências antes de publicar: build real do Flatpak (as credenciais OAuth agora entram por `oauth.env`; não foi possível testar aqui) e o teste manual da Tarefa 15 do plano.

## 21. Ajustes pós-rc.3 e preparação da 1.2.0-rc.4 (2026-12-07)

Cinco ajustes pedidos depois da rc.3 (plano `superpowers/plans/2026-12-06-ajustes-pos-rc3.md`), cada um com revisão própria e revisão final do branch inteiro:
- Aviso do limite do app no Dropbox ao conectar a conta; "Como contornar" leva à seção do provedor em Ajustes.
- Lixeira com item próprio na barra lateral (atalho 6, Ajustes passa a 7), com contagem que acompanha conflitos resolvidos e a releitura pesada.
- Teto de pedidos só no Google Drive (`--drive-pacer-min-sleep 100ms --drive-pacer-burst 20`), por conta, no lugar do `--tpslimit` global.
- Pacote do Arch (`.zst`) gerado em toda release pelo workflow `arch-package.yml`; a rc.3 recebeu o dela (execução manual ok).
- Site e READMEs na 1.2.0-rc.3 (já publicados).
- Atualizador por formato (plano `superpowers/plans/2026-12-07-atualizador-arch.md`): Arch (`.zst`) e rpm recebem o comando do terminal (`sudo pacman -U …`, `sudo dnf install …`) no lugar do "Atualizar agora", que rodaria `dpkg` ou abriria o pacote errado; no Windows, `.deb` e AppImage o app baixa primeiro, para o motor (rclone) e só então instala, para o `rclone.exe` não ficar preso na pasta que o instalador sobrescreve.

Medição do OneDrive: as pausas longas não vêm do teto de pedidos. Um download do SharePoint fica parado até o servidor cancelar o stream; `--timeout 30s` piorou (mais tentativas) e `--disable-http2` foi mais lento sem prova de ganho. Nenhuma das duas foi adotada.

Incidente durante a medição: o `~/.config/rclone/rclone.conf` do usuário ficou vazio enquanto cópias de teste do rclone rodavam junto com o app aberto, e a conta OneDrive precisou ser reconectada. Fica para investigar se o app protege esse arquivo contra outro rclone rodando ao mesmo tempo.

Preparação feita localmente, sem commit, tag, push nem publicação:
- Versão `1.2.0-rc.4` em `app/package.json`, `app/package-lock.json`, `app/src-tauri/Cargo.toml`, `Cargo.lock` e `tauri.conf.json`.
- Entrada `1.2.0-rc.4` no metainfo do Flatpak (`appstreamcli validate` ok).
- Teste de atualização rc.3 → rc.4 em `comparacao_de_versao_ignora_prefixo_e_complemento`.
- Verificação: fmt/clippy limpos, `cargo test` 373 ok / 3 ignorados, `tsc`, vitest 111/111, i18n e build ok.

Ficam para depois da publicação: o site (`site/src/lib/release.ts`, `release.test.ts` e o `docs/` gerado) e o `packaging/arch/PKGBUILD` (o workflow já gera o `.zst` da release sozinho).

Pendência antes de publicar: o bloco 10 do roteiro de teste manual (aviso do Dropbox, Lixeira na barra lateral, download do OneDrive).
