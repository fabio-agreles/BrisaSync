# BrisaSync 1.2.0-rc.1 — correções da revisão do Codex — Plano de implementação

> **Para agentes:** SUB-SKILL OBRIGATÓRIA: superpowers:subagent-driven-development (um agente implementa cada tarefa, outro revisa antes da próxima, uma tarefa por vez). Passos com checkbox (`- [ ]`).
> **Regra do CLAUDE.md (copie no prompt de todo agente):** antes de ler código, rode `graphify query "<tarefa>"`; leia só as linhas que o grafo localizar; ao terminar, `graphify update .`. Se o comando `graphify` não existir no ambiente do agente, diga isso no relatório e siga com leituras pontuais (`grep -n` + intervalo de linhas).

**Objetivo:** corrigir os achados 1, 2, 4 e 5 e uma das duas suspeitas da revisão do Codex sobre a 1.2.0-rc.1, cada um com um teste que falha antes e passa depois.

**Arquitetura:** cinco tarefas pequenas e independentes, na ordem T1 → T5, cada uma dona dos seus arquivos. Nenhuma tarefa muda o protocolo com o rclone nem o formato dos arquivos de dados.

**Status:** plano salvo, **não executado**. Decisão do usuário em 2026-12-05: a suspeita da conferência de lado vazio (antiga T5) fica como está, sem mudança de comportamento.

> **Atualização 2026-12-05 (execução):** escopo ampliado para T1–T10 (ver "Execução e conciliação" no fim). **Nova decisão do usuário (2026-12-05, via pergunta explícita): a conferência de lado vazio com listagem que falha passa a ADIAR a rodada** (substitui a decisão acima). Sem commits por instrução do usuário: os passos "commit" das tarefas abaixo não foram executados.

**Stack:** Rust (Tauri 2, tokio, notify 8), React + TypeScript (vitest/jsdom), rclone 1.75.2 (`rclone rcd`).

**Fonte:** relatório do Codex sobre a 1.2.0-rc.1 (texto na conversa de 2026-12-05) + a tabela de verificação abaixo, feita lendo o código da árvore atual (branch `melhorias/revisao`, base `f78eac8`). Nada foi executado: o app e os provedores reais ficaram sem validação.

## Restrições globais

- Textos ao usuário em português, com a versão inglesa via `crate::idioma::texto/escolhe` (Rust) ou `t(...)` (front); toda chave nova de front entra no dicionário `EN` e `npm run i18n:check` passa.
- Nenhuma mudança de comportamento de sincronização além do descrito; as travas de segurança existentes (lado vazio, `maxDelete: 50`, pastas protegidas) continuam valendo.
- Testes Rust ficam no `#[cfg(test)] mod tests` do próprio arquivo; testes de front em `app/src/__tests__/`.
- Verificação completa, exigida no fim de cada tarefa: `cd app/src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` e `cd app && npx tsc --noEmit && npx vitest run && npm run i18n:check`.
- Um commit por tarefa, mensagem em português no estilo do repositório. A versão (rc.2) e o lançamento ficam fora deste plano.

## Verificação dos achados (2026-12-05)

Legenda: **C** = confirmado no código; **C-limitado** = existe, mas é limitação conhecida do projeto, sem correção barata.

| Achado do Codex | Veredito | Gravidade (minha) | Tarefa |
|---|---|---|---|
| 1. Pausa/atualizador dão a tarefa por parada após o `job/stop` | C. Na fonte do rclone (`fs/rc/jobs/job.go`, `rcJobStop`) o `job/stop` só chama o cancelamento do contexto e responde sem esperar o fim da tarefa; `parar_tarefa` trata `Ok(_)` como "parou". | média-alta | T1 |
| 2. Pausa temporizada vence durante a atualização | C. `parar_tudo_para_atualizar` liga `paused` mas não zera `pause_until`; `retomar_pausa_vencida` (monitor) retoma ao vencer. Só ocorre se já havia pausa temporizada. | baixa-média | T2 |
| 3. Rodada começa com o destino antigo | C-limitado. O código reconfere o perfil antes e depois de registrar a tarefa; a janela que sobra é curta e só se agrava pelo achado 1. | baixa | nenhuma (ver "Fora do escopo") |
| 4. Envio termina e esvazia a listagem de outra pasta | C. O `load()` do fim do envio (fechado sobre a pasta A) incrementa o contador `pedidoAtual` e invalida a resposta da pasta B. Só visual. | baixa-média | T3 |
| 5. Falha na preparação descarta mudança remota/local já detectada | C. `take_dirty`/`take_nuvem` rodam antes da preparação e não são refeitos se ela falha. Atraso até o próximo intervalo, sem perda de dados. | baixa | T4 |
| Suspeita: falha na listagem preliminar libera a rodada sem a conferência de lado vazio | C-lógica. `conferir_lados` devolve `Ok(())` quando `contar_itens_remotos` dá `None`. Atenuado por `maxDelete: 50`. | baixa | nenhuma: o usuário decidiu manter o comportamento atual |
| Suspeita: cópia de segurança descartada só por tamanho e data | C-lógica. `original_igual_a_copia` aceita `ModTime` igual quando não há hash em comum. Os provedores principais têm hash. | baixa | T5 |

## Revisão de foco

Entradas e condições que a especificação sugere mas nenhum teste cobre hoje; cada linha tem o teste pedido na tarefa dona:

1. Rclone demora mais que o prazo para cancelar uma rodada grande: a pausa não pode anunciar "Todas as tarefas foram paradas"; a tarefa continua em `running_job_ids` e o monitor insiste (T1).
2. Atualização com pausa temporizada ativa que falha na instalação: a pausa volta ao estado e ao prazo que o usuário tinha (T2).
3. Envio termina na pasta A enquanto a B ainda carrega: B mantém as próprias linhas; e, se o usuário continua em A, a lista de A é recarregada como antes (T3).
4. Rede fora: restaurar as marcas não pode gerar uma falha nova a cada ciclo; no máximo um retorno por sequência de falhas (T4).
5. Envio que falha no meio, em provedor sem hash em comum entre o original e a cópia: a cópia de segurança permanece na lixeira da nuvem (T5).

## Fora do escopo

- **Achado 3.** Eliminar a janela exigiria um bloqueio por pasta cobrindo "reconferir → disparar o bisync → registrar a tarefa" e a edição do perfil. É uma refatoração maior que o risco justifica. Com a T1, a parada deixa de ser "dada" antes da hora, o que já reduz o efeito. Registrar como limitação conhecida.
- **Conferência de lado vazio com listagem que falha** (`conferir_lados`). Decisão do usuário: manter o comportamento atual (a rodada segue sem a conferência quando a listagem preliminar falha). A proteção que sobra é o `maxDelete: 50` do bisync. Registrar como limitação conhecida.
- Executar o app, testar provedores reais e instalar no Windows: ficam para a validação manual da rc.2.

---

### Tarefa 1: Esperar o fim da tarefa depois do `job/stop`

**Arquivos:**
- Modificar: `app/src-tauri/src/commands/sincronia.rs` (`parar_tarefa`, comentário dela, constantes novas; testes no `mod tests` do arquivo)

**Interfaces:**
- Produz: `pub(crate) async fn aguardar_fim<F, Fut>(terminou: F, prazo: Duration, passo: Duration) -> bool where F: FnMut() -> Fut, Fut: std::future::Future<Output = bool>`; constantes `PRAZO_DA_PARADA: Duration = 4 s` e `PASSO_DA_PARADA: Duration = 200 ms`.
- Consome: `tarefa_ja_terminou(state: &AppState, job_id: u64) -> bool` (já existe; devolve `true` se o daemon caiu, se `job/status` diz `finished` ou se a tarefa sumiu).

- [ ] **Passo 1: escrever os testes de `aguardar_fim`** (falham: a função não existe), com `#[tokio::test]`:
  - `aguardar_fim_devolve_true_assim_que_a_consulta_confirma`: consulta que devolve `false` duas vezes e depois `true`; resultado `true`, 3 chamadas.
  - `aguardar_fim_nao_espera_se_ja_terminou`: consulta sempre `true`; resultado `true`, 1 chamada.
  - `aguardar_fim_desiste_no_prazo`: consulta sempre `false`, prazo 60 ms, passo 10 ms; resultado `false`, pelo menos 2 chamadas, e a espera total fica abaixo de 500 ms.
- [ ] **Passo 2:** rodar `cargo test aguardar_fim` e ver os três falharem.
- [ ] **Passo 3: implementar `aguardar_fim`** em `sincronia.rs`: laço que consulta, devolve `true` se terminou, `false` se o prazo passou, senão dorme `passo` com `tokio::time::sleep`. A consulta roda ao menos uma vez.
- [ ] **Passo 4: usar em `parar_tarefa`:** no ramo `Ok(_)` do `job/stop`, trocar `true` por `aguardar_fim(|| tarefa_ja_terminou(state, job_id), PRAZO_DA_PARADA, PASSO_DA_PARADA).await`. O ramo `Err` fica como está. Se o prazo esgota, `parar_tarefa` devolve `false`: a tarefa continua pendente, marcada com `parada_pedida`, e `insistir_nas_paradas` (monitor) tenta de novo. Atualizar o comentário da função: "parou" passa a significar que o rclone informou `finished`, não só que aceitou o pedido.
- [ ] **Passo 5: teste de estado** `parada_nao_confirmada_continua_em_running_job_ids` (estilo de `parada_sem_confirmacao_mantem_a_tarefa_e_descarta_o_resultado`): registra uma tarefa, chama `pedir_parada` sem `mark_job_done`, e confirma que ela segue em `running_job_ids` e `paradas_pendentes` (cobre a linha 1 da Revisão de foco).
- [ ] **Passo 6:** rodar a verificação completa; esperado: tudo verde.
- [ ] **Passo 7: commit** `parada: só dá a tarefa por parada quando o rclone informa que ela terminou`.

---

### Tarefa 2: A pausa temporizada não pode vencer durante a atualização

**Arquivos:**
- Modificar: `app/src-tauri/src/commands/system.rs` (`parar_tudo_para_atualizar` e seus dois chamadores em `install_update`; testes no `mod tests` do arquivo)

**Interfaces:**
- Produz: `struct PausaAnterior { pausado: bool, ate: u64 }` com `fn restaurar(&self, state: &AppState)`; `async fn parar_tudo_para_atualizar(state: &AppState, ja_instalada: bool) -> AppResult<PausaAnterior>` (hoje devolve `AppResult<()>`).
- Consome: `state.paused: AtomicBool`, `state.pause_until: AtomicU64` (0 = sem prazo).

- [ ] **Passo 1: escrever os testes** (falham: a estrutura não existe), com `AppState::load` numa pasta temporária (como em `state.rs`):
  - `atualizar_zera_o_prazo_da_pausa_temporizada`: `paused = true`, `pause_until` no futuro; após `parar_tudo_para_atualizar` (sem tarefas, não chama o rclone) `pause_until == 0` e `paused == true`; depois de `restaurar`, `pause_until` volta ao valor original e `paused` continua `true`.
  - `restaurar_desfaz_a_pausa_que_nao_existia`: `paused = false`; após a chamada `paused == true`; após `restaurar`, `paused == false` e `pause_until == 0`.
- [ ] **Passo 2:** rodar `cargo test atualizar_zera` e `cargo test restaurar_desfaz` e ver falharem.
- [ ] **Passo 3: implementar `PausaAnterior`** e mudar `parar_tudo_para_atualizar`: guardar `pausado = paused.swap(true)` e `ate = pause_until.swap(0)`; se `stop_running_jobs` devolver falhas, chamar `restaurar` e devolver o mesmo erro de hoje; se não, devolver `PausaAnterior`.
- [ ] **Passo 4: chamadores.** No caminho do updater, trocar `estava_pausado` por `let anterior = parar_tudo_para_atualizar(...).await?;` e, quando `download_and_install` falha, chamar `anterior.restaurar(&state)`. No caminho do instalador do Windows, restaurar também quando `spawn` falha. A mensagem de erro de cada caso não muda.
- [ ] **Passo 5:** rodar a verificação completa; esperado: tudo verde.
- [ ] **Passo 6: commit** `atualizador: a pausa temporizada não vence no meio da atualização e volta ao prazo original se ela falha`.

---

### Tarefa 3: Envio que termina em outra pasta não esvazia a lista aberta

**Arquivos:**
- Modificar: `app/src/views/Files.tsx` (`uploadPaths`)
- Testar: `app/src/__tests__/upload.test.tsx`

**Interfaces:**
- Consome: `load()` (fechado sobre `account` e `path` do momento em que foi criado) e o contador `pedidoAtual`. Nada novo é exportado.

- [ ] **Passo 1: escrever os testes** em `upload.test.tsx` (usar `rerender`, como em `files-view.test.tsx`):
  - `envio_que_termina_em_outra_pasta_nao_apaga_a_lista_aberta`: monta `Files` na pasta `A`; `open` devolve um arquivo; `uploadFile` devolve uma promessa que o teste resolve à mão; `listRemote` devolve a lista de `A` na hora e uma promessa pendente para `B`. Clica em "Enviar", faz `rerender` com `path="B"`, resolve o envio e só depois a listagem de `B` com uma entrada `b.txt`. Esperado: `await screen.findByText("b.txt")`.
  - `envio_que_termina_na_mesma_pasta_recarrega_a_lista`: mesmo cenário sem trocar de pasta; esperado: `listRemote` chamado duas vezes com `"A"`.
- [ ] **Passo 2:** rodar `npx vitest run upload` e ver o primeiro falhar.
- [ ] **Passo 3: implementar.** Guardar a pasta aberta num `useRef` atualizado a cada renderização (`{ account, path }`). Em `uploadPaths`, trocar os dois `await load()` (caminho normal e o do `catch` com `enviados > 0`) por uma chamada que só recarrega se a conta e a pasta abertas ainda forem as do envio.
- [ ] **Passo 4:** rodar a verificação completa; esperado: tudo verde.
- [ ] **Passo 5: commit** `arquivos: o fim de um envio só recarrega a lista se a pasta ainda estiver aberta`.

---

### Tarefa 4: Falha na preparação devolve a mudança detectada ao agendador

**Arquivos:**
- Modificar: `app/src-tauri/src/autosync.rs` (`Shared`, o laço do agendador, `iniciar_automatica`; testes no `mod tests` do arquivo)

**Interfaces:**
- Produz: `Shared::restaurar_marcas(&self, profile_id: &str, nuvem: bool, mudanca: bool) -> bool`; campo novo `restauradas: Mutex<HashSet<String>>`. `iniciar_automatica` passa a receber `shared: &Arc<Shared>` e dois booleanos (`por_nuvem`, `por_mudanca`) — o tick que hoje recebe `&Shared` passa a receber `&Arc<Shared>` (o `Arc` já existe onde `Shared` é criado).
- Consome: `marcar_nuvem`, `dirty`, `terminou`, as constantes `QUIET` (4 s) e `COOLDOWN` (12 s).

- [ ] **Passo 1: escrever os testes** (falham: o método não existe):
  - `restaurar_marcas_devolve_a_mudanca_da_nuvem_uma_vez_por_sequencia_de_falhas`: `marcar_nuvem` e `take_nuvem`; `restaurar_marcas(id, true, false)` devolve `true` e `tem_nuvem(id)`; `take_nuvem` de novo; a segunda chamada devolve `false` e `tem_nuvem(id)` fica `false`; depois de `terminou(id, None)` a próxima devolve `true`.
  - `restaurar_marcas_da_mudanca_local_fica_pronta_depois_da_quietude`: `restaurar_marcas(id, false, true)` deixa `dirty_for(id)` com `Some(d)` e `d >= QUIET`.
- [ ] **Passo 2:** rodar `cargo test restaurar_marcas` e ver falharem.
- [ ] **Passo 3: implementar `restaurar_marcas`:** se `profile_id` já está em `restauradas`, não faz nada e devolve `false`; senão registra e refaz as marcas pedidas (nuvem: `marcar_nuvem`; mudança: inserir em `dirty` um instante `QUIET` no passado, com `checked_sub`) e devolve `true`. `terminou` limpa a entrada do perfil em `restauradas`.
- [ ] **Passo 4: usar no agendador.** No laço, guardar `por_nuvem` e `por_mudanca` e passá-los ao `spawn`. Em `iniciar_automatica`: se `start_profile_auto` termina bem, limpar `restauradas` do perfil; se falha por motivo que não é pausa nem pasta alterada (os mesmos casos que hoje já registram a falha), chamar `restaurar_marcas` antes de `registrar_falha_de_inicio`. Pausa e pasta alterada continuam sem restaurar (a retomada já dispara as pastas).
- [ ] **Passo 5:** rodar a verificação completa; esperado: tudo verde.
- [ ] **Passo 6: commit** `agendador: a mudança detectada volta à fila quando a preparação da rodada falha`.

---

### Tarefa 5: Sem hash em comum, a cópia de segurança de um envio fica

**Arquivos:**
- Modificar: `app/src-tauri/src/commands/files.rs` (`original_igual_a_copia`, o comentário dela e o teste `copia_so_sai_com_o_original_comprovadamente_igual`)

**Interfaces:**
- Mantém a assinatura `pub(crate) fn original_igual_a_copia(original: Option<&Value>, copia: Option<&Value>) -> bool`; só muda o caso "sem hash em comum".

- [ ] **Passo 1: atualizar o teste existente.** No bloco "Sem hash em comum, vale a data; sem data, fica", as asserções passam a esperar `false` para os três casos (mesma data, datas diferentes e sem data): sem hash comprovado, a cópia fica. Ajustar o comentário do teste.
- [ ] **Passo 2:** rodar `cargo test copia_so_sai` e ver falhar (a primeira asserção ainda devolve `true`).
- [ ] **Passo 3: implementar.** Remover o ramo final que compara `ModTime`; quando não há hash em comum, devolver `false`. Atualizar o comentário da função: "Mesmo tamanho e hash em comum igual; sem hash comprovado, na dúvida, não".
- [ ] **Passo 4:** rodar a verificação completa; esperado: tudo verde.
- [ ] **Passo 5: commit** `envio: sem hash comprovado a cópia de segurança fica na lixeira da nuvem`.

---

## Fechamento

- [ ] Rodar a verificação completa uma vez com todas as tarefas aplicadas.
- [ ] `graphify update .` (se o comando existir no ambiente).
- [ ] Registrar o achado 3 e a conferência de lado vazio com listagem que falha como limitações conhecidas (uma linha para cada em `PLANO-CORRECOES.md`, na seção de pendências).
- [ ] Revisão final do conjunto por um agente que não participou das tarefas, com o diff dos cinco commits.


---

## Execução e conciliação (2026-12-05)

Branch `melhorias/revisao`, HEAD `7e9aec7` (sem commits novos). Linha de base: cargo fmt/clippy limpos, `cargo test` 312 ok/3 ignorados; `tsc` ok, vitest 89/89 (15 arquivos), `i18n:check` ok.

| Nova | Numeração antiga | Assunto | Dono (subagente) | Arquivos | Status |
|---|---|---|---|---|---|
| T1 | T1 / achado 1 | parada confirmada pelo rclone (`aguardar_fim`, paradas concorrentes, geração do daemon) | backend-concorrência (worktree) | sincronia.rs, monitor/mod.rs, state.rs | implementado + testes |
| T2 | T2 / achado 2 | manutenção: `em_manutencao`, `PausaAnterior`, `set_paused` recusado, saída do app | backend-concorrência | system.rs, sincronia.rs, monitor/mod.rs, state.rs | implementado + testes |
| T3 | T3 / achado 4 | listagem após envio, respostas fora de ordem, unmount | frontend (árvore principal) | Files.tsx, upload.test.tsx | implementado + testes |
| T4 | T4 / achado 5 | `restaurar_marcas`, `deve_restaurar`, `gatilhos` | autosync (worktree) | autosync.rs | implementado + testes |
| T5 | T5 / suspeita 2 | backup só sai com hash do mesmo algoritmo igual | backend-arquivos (worktree) | files.rs | implementado + testes |
| T6 | — | textos do backup do envio (`.brisasync-lixeira/envios/AAAA-MM-DD/`, 30 dias, sem restauração no app) | frontend | i18n.ts, Files.tsx | implementado |
| T7 | — | "raiz da nuvem" ao remover conta | backend-arquivos | contas.rs | implementado + teste |
| T8 | — | download para temporário exclusivo + finalização sem substituir (`hard_link`/`create_new`) | backend-arquivos | files.rs | implementado + testes |
| T9 | achado 3 (antes "fora do escopo") | trava `admissao` (conferência → `sync/bisync` → registro), `editar_perfis` | backend-concorrência | sincronia.rs, perfis.rs, state.rs | implementado + teste |
| T10 | suspeita 1 (antes "fora do escopo") | listagem do topo que falha → rodada adiada (`LISTAGEM_ADIADA`), prazo do topo 120 s, "operation timed out" transitório | agente principal | sincronia.rs, retry.rs | implementado + teste |

Integração: patches das três worktrees aplicados limpos sobre a árvore principal (base `dfbfbf7` = merge de `7e9aec7`, `app/src-tauri/src` idêntico). Pós-integração: `cargo test` 338 ok/3 ignorados; vitest 95/95; tsc, i18n, `vite build` ok.

Pendências conhecidas registradas: corrida análoga no **envio** (checagem de existência na nuvem → `copyfile`), sem primitiva atômica no rclone rcd; temporário `.…brisasync-….tmp` pode sobrar se o app cair no meio de um download.

Auditoria independente: 0 crítico/alto; 2 médios + 5 baixos corrigidos e revisados; 1 regressão introduzida na correção (prazo do bisync transitório) achada na 2ª rodada e corrigida. Final: cargo test 339 ok/3 ignorados. 2ª rodada (usuário escolheu "corrigir problemas restantes"): MÉDIO do prazo do `sync/bisync` corrigido (adoção pela `_group`), BAIXO-9/10 e transferências durante atualização; auditor revisou (BAIXO-A/B corrigidos). Final: cargo test 342 ok/3 ignorados.

3ª rodada (usuário: "corrigir problemas restantes" de novo): teste de integração da T1 com rclone real (evidência empírica: `finished:false` logo após `job/stop`); varredura de temporários de download por data de criação; `.partial` ignorado pelo observador. Final: cargo test 344 ok/3 ignorados.

4ª rodada: teste de ponta a ponta de `start_profile_inner` com rclone real (conta `alias` por variável de ambiente). T10 e2e inviável offline (backend local lista pasta ilegível como vazia). Final: cargo test 345 ok/3 ignorados.

Relatório final: `app/docs/relatorio-correcoes-rc1-2026-12-05.md`.

## Rodada Codex (2026-12-05/06)

- [x] A1 parada/conclusão amarradas a `(id, geração)`
- [x] A2 manutenção exclusiva; saída tem precedência
- [x] A3 + pânico Unicode: varredura de temporários removida
- [x] M2 regras de ignorar e reinício por proxy sob a admissão
- [x] M3 agendador consome só a marca que disparou
- [~] M4 falha de limpeza propagada; publicação atômica em FAT/exFAT pendente
- [x] M5 2xx sem `jobid` vai para a busca pelo grupo
- [x] M6 token recusado na preparação: erro bruto + reparo das contas
- [x] B1 prazo na leitura do corpo classificado
- [x] B2 subida do daemon interrompível na saída
- [ ] INFO testes de coordenação com servidor RC controlável
- [x] Re-revisão do Codex: achados conferidos e corrigidos (ver seção 9 do relatório)
- [ ] Revisar de forma independente as correções da seção 9 (não feito; usuário escolheu preparar a rc.2)
- [x] Preparar 1.2.0-rc.2 localmente (versão, metainfo, teste)
- [ ] Commit, tag e push (aguardando autorização)
- [ ] PKGBUILD e site após a publicação
