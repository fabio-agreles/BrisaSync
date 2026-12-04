# BrisaSync 1.2.0-beta.6 — correções da auditoria (Antigravity + OpenCode) — Plano de implementação

> **Para agentes:** SUB-SKILL OBRIGATÓRIA: superpowers:subagent-driven-development (um agente implementa cada tarefa, outro revisa antes da próxima). Passos com checkbox (`- [ ]`).
> **Regra do CLAUDE.md (copie no prompt de todo agente):** antes de ler código, rode `graphify query "<tarefa>"`; leia só as linhas que o grafo localizar; ao terminar, `graphify update .`. Se o comando `graphify` não existir no ambiente do agente, diga isso no relatório e siga com leituras pontuais (`grep -n` + intervalo de linhas).

**Objetivo:** corrigir todos os achados confirmados em `brisasync_antigravity.md` (A1.1–A2.5) e `brisasync_opencode.md` (M1–S7), com teste que falha antes e passa depois sempre que der para isolar.

**Arquitetura:** 13 tarefas agrupadas em 4 ondas. Dentro de uma onda, cada tarefa é dona exclusiva dos seus arquivos — os agentes rodam em paralelo sem pisar um no outro. Interfaces que cruzam tarefas estão nos blocos **Interfaces**; quem consome espera a onda anterior.

**Stack:** Rust (Tauri 2, tokio, notify 8, reqwest 0.12 — `reqwest::Url` já disponível), React + TypeScript (vitest/jsdom), rclone 1.75.2 (`rclone rcd`).

**Fonte:** os dois relatórios na raiz do repositório + a tabela de verificação abaixo (feita em 2026-12-04 sobre a árvore de trabalho atual, branch `melhorias/revisao`, base `120d8ce` + alterações não commitadas).

## Restrições globais

- Textos ao usuário em português, com a versão inglesa via `crate::idioma::texto/escolhe` (Rust) ou `t(...)` (front); toda chave nova de front entra no dicionário `EN` e `npm run i18n:check` passa.
- Nenhuma mudança de comportamento de sincronização além do descrito; travas de segurança existentes (lado vazio, `maxDelete`, pastas protegidas) continuam valendo.
- Testes Rust ficam no `#[cfg(test)] mod` do próprio arquivo; testes de front em `app/src/__tests__/`.
- Verificação completa (exigida no fim de cada onda): `cd app/src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` e `cd app && npx tsc --noEmit && npx vitest run && npm run i18n:check`.
- Commit por tarefa, mensagem em português no estilo do repositório.

## Verificação dos achados (2026-12-04)

Legenda: **C** = confirmado no código; **C-lógica** = caminho confirmado, ocorrência depende de timing/ambiente; **P** = possível, não comprovado; **N** = não procede (motivo ao lado). Duplicatas entre relatórios foram unidas.

| Achado | Veredito | Tarefa |
|---|---|---|
| A1.1 sobreposição escapa (`canonicalize` cai no texto; TOCTOU entre validar e gravar) | C | T1 |
| A1.2 / M7 / B1 Nextcloud: `endereco_local` por prefixo (`http://localhost:x@evil`) + usuário sem percent-encoding | C | T2 |
| A1.3 `useT()` novo a cada render → listener de drag & drop desmonta | C | T10 |
| A1.4 TOCTOU da porta do `rclone rcd` + aceita qualquer 2xx | C-lógica | T3 |
| A1.5 `listagens_da_conta` não canoniza espaços (`Google Drive 1_` ≠ `Google_Drive_1_`) | C | T2 |
| A1.6 `RemoteWatcher` não esquece conta; `refresh_token` rotacionado descartado | C | T4 |
| A1.7 Esvaziar lixeira sem confirmação, sem coordenação com bisync, índice sem trava, IO síncrono | C | T7 (back) / T12 (front) |
| A1.8 `closeQuits` sai sem perguntar; `stop()` = `start_kill` | C | T3 / T8 |
| A1.9 `update_profile` sem checar conta / `local_path` vazio | C | T1 |
| A1.10 recusar sobrescrita ainda mostra "Enviado" | C | T10 |
| A1.11 / B3 toasts otimistas (pasta, seleção, proxy, Google, Dropbox) | C | T11 / T12 |
| A1.12 / B8 observador acorda por `node_modules`, regras e pastas excluídas | C | T5 |
| A1.13 retomar/"Sincronizar agora" ignoram `deletes_blocked`; `set_paused(false)` serial no IPC | C | T6 / T11 |
| A1.14 retentativa roda como manual, não reagenda se a preparação falhar, `"eof"` amplo | C | T9 |
| A1.15 `atualizar_perfil` devolve `Some` para pasta removida | C | T9 |
| A1.16 `connect_account` sem trava (comentário promete uma); nome não revalidado; remote OneDrive incompleto fica | C | T2 |
| A1.17 / B6 lixeira local só expira ao abrir Conflitos; lixeira da nuvem de pasta removida nunca podada | C | T6 / T9 / T1 |
| A1.18 `settings://changed` fora da fila sobrescreve com valor velho | C-lógica | T11 |
| A1.19 / M2 `sync://changed` → `config dump` + varredura completa; polling de 2 s com janela oculta | C | T11 |
| A1.20 colisão arquivo×pasta no envio; download/drop sem checar `busy` | C | T7 / T10 |
| A1.21 / S1 `split_remote` aceita `\` | **P** — o backend local do rclone no Windows codifica `\` (vira `＼`), então a escrita fora da pasta é improvável; o `target.exists()` porém confere o caminho errado. Corrigir como defesa. | T7 |
| A1.22 / B4 / B5 Dashboard "Tudo em dia" com erro; bandeja conta pasta desativada; texto "conflitos-resolvidos" errado; lixeira não recarrega; textos de AbaContas; Sidebar ignora `closeQuits`; preparação (`starting`) não conta como "sincronizando" | C | T9 / T12 |
| A1.23 autostart Flatpak espera 60 s se `remove_file` falha | C-lógica | T8 |
| A1.24 / S7 glob exponencial em `filtro.rs` | C (só regra do próprio usuário) | T6 |
| A1.25 atalhos com modal aberto; menu "Pausar por…" não fecha | C | T11 / T12 |
| A1.26 `formatBytes(0.5)` → `undefined`; `formatEta(119.6)` → `1 min 60 s` | C | T10 |
| A1.27 `traduzir("en","constructor")` devolve função | C | T10 |
| A1.28 `account_emails` não renova OneDrive; usa client do app para Drive do rclone | C | T2 |
| A1.29 / B11 `docs_conversion`, `symlinks`, `last_bytes` sem efeito | C | T8 |
| A1.30 `read_json` trata qualquer erro como "não existe" | C | T8 |
| A1.30 `.bak` nasce com umask | **N** — `std::fs::copy` cria o destino com o modo do original (0600); só instalações antigas 0644 já são corrigidas por `restringir`. | — |
| A1.30 `fsync` dentro de locks async | C (impacto baixo) | T8 |
| A2.1 / S6 updater ignora proxy; instala antes de parar as tarefas | C | T8 |
| A2.2 movimento para fora da pasta não acorda a origem; Nextcloud sem `ensure()` | P (movimento) / C (`ensure`) | T4 |
| S5 Nextcloud só olha a raiz | **N provável** — o Nextcloud propaga mtime/etag/tamanho às pastas-pai; fica só o `ensure()` (T4). | — |
| A2.3 resolução "both" sem rollback do 1º `rename` | P | T7 |
| A2.4 eventos durante `starting` descartados por `take_dirty` | C-lógica (pasta perde a mudança se a preparação aborta) | T5 |
| A2.4 symlink no caminho da pasta | **N** no Linux (inotify devolve o caminho observado); macOS não é suportado | — |
| A2.5 cartão "Lendo a cota…" eterno se `account_usage` falha | C | T11 |
| M1 upload/download avulso sem coordenar com o bisync da pasta | C | T7 |
| M3 `check_accounts` em série dentro do supervisor atrasa todas as pastas | C | T5 |
| M4 `contar_itens_locais` síncrono no executor | C (curto-circuita no 1º arquivo; pior caso em árvores grandes sem arquivos) | T6 |
| M5 5 falhas de `job/status` dão a tarefa por concluída; trava com PID do daemon é apagada | C-lógica | T6 / T9 |
| M6 `Promise.all` na abertura: falha de `listAccounts` esconde tudo e não mostra onboarding | C | T11 |
| B2 trocar conta no "Adicionar pasta" mantém o caminho remoto | C | T12 |
| B7 cópia `.anterior-…` do envio fica dentro da pasta sincronizada | C | T7 |
| B9 regra de ignorar inválida não é validada | P (depende do parser do rclone) | T6 / T8 |
| B10 `get_settings` entrega os `client_secret` ao webview | C | T8 / T12 |
| B12 `is_valid_binary` aceita binário gravável pelo grupo | C | T3 |
| B13 mensagens de erro do backend só em português | C | T13 |
| S2 pastas protegidas dependem do daemon responder `config/paths` | C-lógica | T6 |
| S3 `completar_onedrive` devolve `Ok` sem `drive_id` (reparo anuncia sucesso falso) | C | T2 |
| S4 IDs de job recomeçam com o daemon; poda e "última rodada" usam o maior ID | C-lógica | T3 / T9 |

## Foco de revisão (o que nenhum teste unitário pega sozinho)

1. **Sair do app com bisync rodando** (X com `closeQuits`, "Sair" da bandeja, atualização): sempre pergunta, pede `job/stop` e espera; nunca deixa `.lck` órfão. → teste em T8 (`saida_com_tarefa_pergunta_antes`) + roteiro manual no fim.
2. **Conta removida e reconectada com o mesmo nome sem reiniciar o app**: watcher, cache de e-mails e listagens do bisync não usam nada da conta antiga. → testes em T2 e T4.
3. **Pasta com 100 mil arquivos**: abrir o app, concluir uma rodada e editar um arquivo não travam a interface (sem varredura completa por evento, contagem fora do executor). → teste em T11 (`sync_changed_nao_varre_conflitos_sem_rodada`) + medição manual.
4. **Caminhos com espaço, acento, `#`, `\` e symlink** em pasta local, nome de conta e usuário Nextcloud. → testes em T1, T2, T7.
5. **Rede caindo no meio de uma retentativa**: as tentativas 2 e 3 continuam agendadas e o erro aparece na pasta. → teste em T9.

---

## Onda 0 — preparação (sequencial, agente único)

### Tarefa 0: base limpa

- [ ] **Passo 1:** o diretório de trabalho tem 22 arquivos alterados sem commit (correções do plano de 2026-12-02). Commitar esse estado em `melhorias/revisao` (o usuário decide a mensagem) **antes** de qualquer agente começar — senão as ondas paralelas misturam diffs.
- [ ] **Passo 2:** criar worktree `../brisasync-auditoria` no branch novo `correcoes/auditoria-2026-12` (superpowers:using-git-worktrees).
- [ ] **Passo 3:** rodar a verificação completa e anotar a contagem de testes (esperado hoje: 232 Rust, 39 front, tudo verde). Se algo falhar, parar e reportar.

> Nota de ambiente: na VM do Claude o `git` não pode apagar arquivos (trava `.lock`) até o usuário liberar exclusão na pasta; peça a permissão uma vez antes do Passo 1.

---

## Onda 1 — backend independente (paralelo: T1, T2, T3, T4, T5, T6, T7)

### Tarefa 1: perfis — sobreposição e validação de edição (A1.1, A1.9, parte de A1.17)

**Arquivos:** Modificar `app/src-tauri/src/commands/perfis.rs:5-62, 69-131, 183-268`.

**Interfaces:**
- Consome: `super::sincronia::canonico_com_ancestral(&Path) -> PathBuf` (já existe, `sincronia.rs:870`); `podar_lixeira_inteira(state, conta, profile_id)` de T6 (Onda 2 — só o Passo 7).
- Produz: nada novo para outras tarefas.

- [ ] **Passo 1: testes que falham** em `mod testes_caminhos`:
  - `subpasta_inexistente_de_pasta_existente_colide`: cria `tmp/docs`; `caminho_normalizado(tmp/docs/sub_inexistente)` começa com `caminho_normalizado(tmp/docs)`.
  - `symlink_no_ancestral_colide` (`#[cfg(unix)]`): `tmp/atalho -> tmp/docs`; `locais_se_sobrepoem(norm("tmp/atalho/sub"), norm("tmp/docs"))` é `true`.
  - `ponto_ponto_colide`: `norm("tmp/x/../docs/sub")` colide com `norm("tmp/docs")`.
  - `update_recusa_caminho_vazio_e_conta_inexistente`: função pura nova `validar_edicao(profile: &Profile, contas: &[String]) -> AppResult<()>` devolve erro para `local_path = "  "` e para conta fora da lista.
- [ ] **Passo 2:** `cargo test testes_caminhos` → FALHA.
- [ ] **Passo 3:** `caminho_normalizado` passa a chamar `canonico_com_ancestral` (no Windows ele já tira o prefixo `\\?\`? — conferir; se não, aplicar `dunce`-like strip local: remover `\\?\` quando seguido de letra de unidade). `validar_sem_sobreposicao` vira `fn validar_sem_sobreposicao_em(profiles: &[Profile], ...)` (síncrona) e `create_profile`/`update_profile` a chamam **dentro** do mesmo `state.profiles.lock()` que grava (fim do TOCTOU). `update_profile` chama `validar_edicao` com `list_accounts_inner` sempre (não só quando `revalidar`).
- [ ] **Passo 4:** `cargo test testes_caminhos` → PASSA.
- [ ] **Passo 5:** commit `perfis: sobreposição resolve symlink/.. e pasta nova; edição valida conta e caminho`.

### Tarefa 2: contas — Nextcloud, cache do bisync, conexão concorrente, OneDrive, e-mails (A1.2, M7, B1, A1.5, A1.16, S3, A1.28)

**Arquivos:** Modificar `app/src-tauri/src/commands/contas.rs:107-146, 175-345, 450-600, 852-901`; `app/src-tauri/src/login_comum.rs:14-27` (só o comentário); `app/src-tauri/src/state.rs` (campo novo `conexao: tokio::sync::Mutex<()>` em `AppState`).

**Interfaces:**
- Consome: `super::sincronia::canonico_do_bisync(&str) -> String` (tornar `pub(crate)`; T6 não mexe nessa função).
- Produz: `AppState::conexao` (só usado aqui). `completar_onedrive` passa a devolver `Err` quando termina sem `drive_id` — T9 já trata o `Err` (log) sem mudança.

- [ ] **Passo 1: testes que falham** no `mod` de testes existente (`contas.rs:956`):
  - `userinfo_nao_e_local`: `normalizar_url_nextcloud("http://localhost:8080@evil.com", "ana")` é `Err`; idem `"http://127.0.0.1:1@evil.com"`, `"http://[::1].evil.com"`, `"http://[::1]@evil.com"`. `"http://localhost:8080"` e `"http://[::1]:8080/nc"` continuam `Ok`.
  - `usuario_codificado`: `normalizar_url_nextcloud("https://nc.ex", "Ana Souza#1")` == `"https://nc.ex/remote.php/dav/files/Ana%20Souza%231/"`.
  - `listagens_com_espaco`: `listagens_da_conta(&["Google_Drive_1_Docs..home_u_Docs.path1.lst"], "Google Drive 1", &["Google Drive 1"])` contém o arquivo; com `todas = ["Google Drive 1", "Google Drive 10"]`, o arquivo `Google_Drive_10_X..y.lst` fica de fora.
- [ ] **Passo 2:** `cargo test contas` → FALHA.
- [ ] **Passo 3:** implementar:
  - `endereco_local` passa a usar `reqwest::Url::parse`: local só se `url.username()` e `password()` vazios **e** `host()` for `Domain("localhost")`, `Ipv4(127.0.0.1)` ou `Ipv6(::1)`. O endpoint é montado com `Url::path_segments_mut().extend(["remote.php","dav","files", user.trim(), ""])`.
  - `listagens_da_conta` compara com `canonico_do_bisync(conta) + "_"` (e o mesmo para `outros`).
  - `connect_account` segura `state.conexao.lock().await` do início ao fim; recalcula `escolher_nome_da_conta` com um `dump` novo logo antes do `config/create` e devolve erro se o nome ficou ocupado; se o OneDrive terminar sem `drive_id`, chama `config/delete` do remote antes do `Err`. Comentário de `login_comum.rs` volta a ser verdade.
  - `completar_onedrive`: ao sair do laço (qualquer caminho), relê o dump e devolve `Err("onedrive sem drive_id")` se faltar.
  - `account_emails`: OneDrive com token vencido renova via `login_microsoft::renovar_token_json` (T4 não altera essa função) sem gravar; Drive sem `client_id` próprio não tenta renovar (mesma regra de `remote_changes::client_para_renovar`).
- [ ] **Passo 4:** `cargo test contas` → PASSA.
- [ ] **Passo 5:** commit `contas: Nextcloud local por host real, usuário codificado, limpeza do bisync com espaço, conexão única`.

### Tarefa 3: daemon do rclone — porta, prontidão, parada graciosa, binário, geração (A1.4, A1.8-back, B12, S4-base)

**Arquivos:** Modificar `app/src-tauri/src/rclone.rs:151-169, 270-400, 404-482`.

**Interfaces:**
- Produz:
  - `RcloneDaemon::stop_gracioso(&self, prazo: Duration)` — tenta `core/quit`, espera o processo sair até `prazo`, só então `start_kill`. `stop()` continua existindo (chama `stop_gracioso(Duration::from_secs(3))`).
  - `RcloneDaemon::geracao(&self) -> u64` — incrementa a cada daemon novo. T9 usa.
- [ ] **Passo 1: testes que falham:**
  - `binario_gravavel_pelo_grupo_recusado` (`#[cfg(unix)]`): arquivo modo `0o775` → `is_valid_binary` é `false`; `0o755` → `true`.
  - `prontidao_exige_versao`: função pura nova `resposta_de_versao_valida(&Value) -> bool` — `{}` é `false`, `{"version":"v1.75.2"}` é `true`.
- [ ] **Passo 2:** `cargo test rclone::` → FALHA.
- [ ] **Passo 3:** implementar:
  - Porta: iniciar o rclone com `--rc-addr 127.0.0.1:0` e ler a porta real da linha `Serving remote control on http://127.0.0.1:<porta>/` no stderr (timeout de 10 s). Sem janela entre reservar e usar a porta. Se a versão mínima suportada não imprimir essa linha, manter o método atual **e** a checagem do passo seguinte.
  - No laço de prontidão: `child.try_wait()` antes de aceitar a resposta, e só aceita se `resposta_de_versao_valida`.
  - `is_valid_binary`: rejeitar `mode & 0o022 != 0`.
  - `geracao`: `AtomicU64` incrementado ao criar `Daemon`.
- [ ] **Passo 4:** `cargo test rclone::` (inclui `daemon_sobe_autenticado` com rclone real) → PASSA.
- [ ] **Passo 5:** commit `rclone: porta escolhida pelo próprio daemon, prontidão validada, parada graciosa`.

### Tarefa 4: mudanças remotas e token da Microsoft (A1.6, A2.2)

**Arquivos:** Modificar `app/src-tauri/src/remote_changes.rs:277-433, 706-742`; `app/src-tauri/src/login_microsoft.rs:44-59`.

**Interfaces:**
- Produz: `RemoteWatcher::esquecer_contas_ausentes(&mut self, existentes: &HashSet<String>)` e `RemoteWatcher::esquecer(&mut self, conta: &str)`. T5 chama `esquecer_contas_ausentes` a cada `check_accounts` (feito dentro do próprio `check_accounts` com as chaves do `dump` — T5 não precisa chamar nada).
- [ ] **Passo 1: testes que falham:**
  - `conta_reconectada_esquece_token_e_cursor`: preenche `tokens`, `refreshed_tokens`, `arvores` para `"Drive"`; `esquecer_contas_ausentes(&{})` limpa os três.
  - `token_do_conf_mudou_descarta_renovado`: novo campo `origem_do_renovado: HashMap<String,String>` guarda o `refresh_token` do conf usado na renovação; se o conf traz outro `refresh_token`, `token_atual` ignora o renovado.
  - `renovacao_onedrive_devolve_json_completo`: com o servidor falso existente (`renovar_token_em`), `renovar_token` (nova assinatura abaixo) devolve o `refresh_token` novo.
- [ ] **Passo 2:** `cargo test remote_changes login_microsoft` → FALHA.
- [ ] **Passo 3:** implementar:
  - `login_microsoft::renovar_token(token, client_id) -> Option<Value>` (JSON inteiro). No OneDrive, `refresh_for_account` grava o token novo no `rclone.conf` com `config/update` `{"name": conta, "parameters": {"token": <json>}}` quando o `refresh_token` mudou, e guarda só o `access_token` em memória. Ajustar o outro chamador de `renovar_token` (grep) para `.get("access_token")`.
  - `check_accounts` chama `esquecer_contas_ausentes(&dump.keys())`.
  - `check_nextcloud` chama `state.rclone.ensure().await` antes do `operations/list`.
  - Movimento para fora (A2.2): em `localizar`, antes de `arvore.guardar` do item, registrar o caminho **antigo** do item (se estava no cache) em `caminhos`. Teste `mover_para_fora_acorda_origem`: item `id=f1` em `Docs/a.txt` no cache, mudança traz `pai = outra_pasta`; `Alcance::Caminhos` contém `Docs/a.txt`.
- [ ] **Passo 4:** `cargo test remote_changes login_microsoft` → PASSA.
- [ ] **Passo 5:** commit `mudanças remotas: esquece conta removida, grava refresh_token rotacionado, acorda a pasta de origem`.

### Tarefa 5: autosync — filtros no observador, checagem remota fora do supervisor, eventos na preparação (A1.12, B8, M3, A2.4)

**Arquivos:** Modificar `app/src-tauri/src/autosync.rs:84-120, 240-345, 495-570`.

**Interfaces:**
- Consome: `crate::filtro::Filtro` (já existe; T6 só otimiza o casamento, não muda a API) e a mesma lista de regras de `sincronia::regras_de_filtro` — expor `pub(crate) async fn regras_de_filtro` (T6 é dona de `sincronia.rs`; peça a T6 só o `pub(crate)`, ou faça esta mudança de visibilidade em T6).
- Produz: nada.
- [ ] **Passo 1: testes que falham:**
  - `evento_em_node_modules_nao_suja`: `Shared` com perfil `p` em `/r` e filtro `["- node_modules/"]`; `handle_event` com `/r/node_modules/x/y.js` não marca `p`.
  - `evento_em_pasta_excluida_nao_suja`: excluída `Fotos` → `/r/Fotos/a.jpg` ignorado; `/r/Docs/a.txt` marca.
  - `evento_durante_preparacao_nao_some`: perfil em `ocupadas` mas fora de `pending` → depois do tique, `dirty` ainda contém `p`.
- [ ] **Passo 2:** `cargo test autosync` → FALHA.
- [ ] **Passo 3:** implementar:
  - `Shared.watched` passa a guardar `(profile_id, Filtro)`; `handle_event` descarta o caminho relativo que `filtro.exclui(...)`/`exclui_pasta(...)` recusa.
  - `sync_watches` registra watches **não recursivos** por diretório, percorrendo a árvore com `spawn_blocking` e pulando diretórios excluídos pelo filtro; diretório novo (evento `Create` de pasta) ganha watch na hora. Isso resolve o consumo de `max_user_watches`.
  - Checagem remota: `RemoteWatcher` vai para uma tarefa própria (`tauri::async_runtime::spawn`) que roda a cada `REMOTE_POLL_INTERVAL` e entrega `HashMap<String, Alcance>` por `tokio::sync::mpsc`; `supervise` só faz `try_recv` (nunca espera).
  - Em `supervise`, `take_dirty` só para `pending` (tarefa registrada); para `ocupadas` sem job, mantém o `dirty`.
- [ ] **Passo 4:** `cargo test autosync` → PASSA.
- [ ] **Passo 5:** commit `autosync: observador respeita filtros, checagem da nuvem não segura o agendador`.

### Tarefa 6: sincronia — retomar, contagem fora do executor, pastas protegidas, travas, glob, regras, poda (A1.13-back, M4, S2, M5-trava, A1.24, B9, A1.17-nuvem)

**Arquivos:** Modificar `app/src-tauri/src/commands/sincronia.rs:85-139, 326-383, 870-1010, 1140-1160, 1407-1462, 1557-1614`; `app/src-tauri/src/filtro.rs:180-275`.

**Interfaces:**
- Produz:
  - `pub(crate) fn validar_regra(regra: &str) -> Result<(), String>` em `filtro.rs` (T8 usa em `save_settings`).
  - `pub(crate) async fn podar_lixeira_inteira(state: &AppState, conta: &str, profile_id: &str)` — apaga `.brisasync-lixeira/<profile_id>` inteira na nuvem e `lixeira/<profile_id>` no disco (T1 chama no `delete_profile`).
  - `pub(crate) async fn regras_de_filtro` (visibilidade para T5).
- [ ] **Passo 1: testes que falham:**
  - `glob_patologico_rapido`: `Filtro` com `- *a*a*a*a*a*a*a*b` contra `"a".repeat(40) + ".txt"` termina em < 100 ms.
  - `regra_invalida_recusada`: `validar_regra("[")` e `validar_regra("{a,b")` são `Err`; `"*.tmp"`, `"node_modules/"`, `"/Fotos/**"` são `Ok`.
  - `trava_do_daemon_com_job_vivo_fica`: `trava_pode_sair` ganha parâmetro `job_rodando: bool`; com PID do daemon e `job_rodando = true` → `false`.
  - `protegidas_sem_daemon_incluem_conf_padrao`: `pastas_protegidas_de(None, dir)` (função pura nova) inclui a pasta de `rclone_conf_padrao()` (`$XDG_CONFIG_HOME/rclone` ou `~/.config/rclone`; no Windows `%APPDATA%\rclone`).
- [ ] **Passo 2:** `cargo test sincronia filtro` → FALHA.
- [ ] **Passo 3:** implementar:
  - `casa_em` com memoização (`HashSet<(usize, usize)>` de pares peça/posição que já falharam).
  - `validar_regra` = compilar a regra com o parser do `Filtro` e recusar colchete/chave sem fechamento.
  - `conferir_lados`: `contar_itens_locais` dentro de `tokio::task::spawn_blocking`.
  - `pastas_protegidas`: chama `state.rclone.ensure()` antes de `config/paths`; se ainda falhar, usa `rclone_conf_padrao()` e o cache padrão.
  - `limpar_travas_do_bisync`: antes de remover trava com PID do daemon, consulta `job/list`; se houver job em execução, não remove.
  - `set_paused(false)`: limpa a pausa, devolve o snapshot na hora e dispara, em tarefa à parte, `start_profile_auto` para `enabled && !deletes_blocked` (mesmo comportamento da pausa temporizada, que hoje só limpa — alinhar `retomar_pausa_vencida` em T9 a chamar a mesma função `pub(crate) fn disparar_retomada(app, state)`; produzir essa função aqui).
  - `podar_lixeira_inteira` conforme a interface.
- [ ] **Passo 4:** `cargo test sincronia filtro` → PASSA.
- [ ] **Passo 5:** commit `sincronia: retomada em segundo plano sem pastas barradas, contagem fora do executor, travas e pastas protegidas mais seguras`.

### Tarefa 7: arquivos, conflitos e lixeira local — coordenação com o bisync (M1, A1.7-back, A1.20-back, A1.21, B7, A2.3, A1.17-local)

**Arquivos:** Modificar `app/src-tauri/src/commands/files.rs:300-600, 670-1010, 1100-1226`; `app/src-tauri/src/commands/mod.rs:57-69`.

**Interfaces:**
- Consome: `AppState::begin_start/end_start/perfil_tem_job_pendente` (existem).
- Produz:
  - código de erro `"pasta_sincronizando"` em `upload_file`/`download_file`/`empty_trash` (front trata em T10/T12).
  - `pub(crate) fn purgar_lixeira_vencida(state: &AppState)` (síncrona; T9 chama 1×/dia em `spawn_blocking`).
  - código `"tipo_diferente"` quando arquivo colide com pasta (ou o inverso).
- [ ] **Passo 1: testes que falham:**
  - `split_recusa_barra_invertida`: `split_remote("a/..\\x.txt")` e `split_remote("C:\\x")` são `Err`.
  - `existe_no_stat_tipo`: nova `tipo_no_stat(resp) -> AppResult<Option<bool /*is_dir*/>>`; `{"item":{"IsDir":false}}` → `Some(false)`.
  - `backup_do_envio_fica_na_lixeira_da_nuvem`: `backup_do_envio("D","Docs/a.pdf",42)` == `"D:.brisasync-lixeira/envios/Docs/a.pdf.anterior-42"` (caminho já excluído pelo filtro `- /.brisasync-lixeira/**`). Ajustar a cópia de arquivo para o mesmo destino.
  - `perfis_que_cobrem`: função pura `perfis_que_cobrem(profiles, conta, remoto) -> Vec<String>` e `perfis_que_cobrem_local(profiles, caminho) -> Vec<String>`.
  - `indice_da_lixeira_serializado`: duas chamadas concorrentes de `atualizar_indice` (sob `state.lixeira_trava: tokio::sync::Mutex<()>`) não perdem entradas.
- [ ] **Passo 2:** `cargo test files` → FALHA.
- [ ] **Passo 3:** implementar:
  - `upload_file`/`download_file`: para cada perfil em `perfis_que_cobrem*`, `begin_start`; se falhar ou houver job pendente → libera os já reservados e devolve `pasta_sincronizando`; libera tudo no fim (guarda `scopeguard`-like com `Drop` não serve em async — usar bloco `let r = async {..}.await; end_start...; r`). Depois do envio para pasta sincronizada, `start_profile_auto` na pasta.
  - colisão: usar `tipo_no_stat`; tipo diferente → `tipo_diferente`.
  - `list_trash`, `restore_trash_item`, `empty_trash` sob `lixeira_trava` e com o trabalho de disco em `spawn_blocking`. `empty_trash` pula `lixeira/<id>` de perfil com job pendente e devolve `pasta_sincronizando` se pulou algo (o resto é apagado).
  - `aplicar_no_disco("both")`: se o 2º `rename` falhar, desfaz o 1º antes de devolver o erro. `resolve_conflict` registra na atividade se `start_profile` falhar (hoje `let _`).
- [ ] **Passo 4:** `cargo test files` → PASSA.
- [ ] **Passo 5:** commit `arquivos: envio e download esperam a pasta, backup fora da sincronização, lixeira com trava`.

---

## Onda 2 — backend dependente (paralelo: T8, T9; depois T1-passo-7)

### Tarefa 8: sistema — saída, atualização, segredos, ajustes, estado, autostart (A1.8, A2.1/S6, B10, A1.29/B11, A1.30, A1.23, B9-salvar)

**Arquivos:** Modificar `app/src-tauri/src/lib.rs:101-176`; `app/src-tauri/src/tray.rs:203-240`; `app/src-tauri/src/commands/system.rs:36-99, 370-405, 830-905`; `app/src-tauri/src/state.rs:455-540`; `app/src-tauri/src/autostart.rs:157-170`; `app/src-tauri/src/models.rs:29, 247-270, 316-317`.

**Interfaces:**
- Consome: `RcloneDaemon::stop_gracioso` (T3), `filtro::validar_regra` (T6).
- Produz: `get_settings` devolve `driveClientSecret`/`dropboxClientSecret` vazios e dois campos novos `driveSecretSalvo: bool`, `dropboxSecretSalvo: bool`; `save_settings` com segredo vazio **e** `*SecretSalvo = true` mantém o segredo gravado. T12 adapta a tela.
- [ ] **Passo 1: testes que falham:**
  - `segredos_mascarados`: `mascarar(&settings)` zera os dois segredos e liga as flags; `mesclar_segredos(novo, antigo)` mantém o antigo quando o novo vem vazio com flag ligada, e apaga quando a flag vem `false`.
  - `regras_invalidas_nao_salvam`: `validar_ajustes(&Settings{ignore_rules: vec!["[".into()], ..})` é `Err`.
  - `read_json_permissao_negada_avisa` (`#[cfg(unix)]`, pular se root): arquivo `chmod 000` → `(None, Some(aviso))`.
  - `saida_com_tarefa_pergunta_antes`: função pura `decidir_fechamento(encerra_ao_fechar: bool, ha_tarefa: bool) -> Fechamento { Esconder | PerguntarSaida | Sair }` — `(true, true)` → `PerguntarSaida`.
- [ ] **Passo 2:** `cargo test system state` → FALHA.
- [ ] **Passo 3:** implementar:
  - `on_window_event` usa `decidir_fechamento`; `PerguntarSaida` chama `tray::pedir_saida(app)` (que já pergunta e para as tarefas). `RunEvent::ExitRequested`: `stop_running_jobs` com prazo de 5 s, depois `stop_gracioso(3 s)`.
  - `install_update`: `parar_tudo_para_atualizar(&state, false)` **antes** de `download_and_install`; builder `app.updater_builder().proxy(url)` quando `settings.proxy` não é vazio (e ajustar a frase "vale para as atualizações" só se ficar verdadeira).
  - `read_json`: `ErrorKind::NotFound` → `(None, None)`; outro erro → `(None, Some(aviso))` e o app **não** grava por cima (marcar `somente_leitura` no estado até reiniciar).
  - `autostart::request(false)`: se `remove_file` deu erro diferente de `NotFound`, ir direto ao portal.
  - Remover `docs_conversion`, `symlinks` e `last_bytes` dos modelos com `#[serde(default)]` mantido apenas na leitura (campo ignorado: `#[serde(skip_serializing)]` + remoção do uso) e tirar a linha do diagnóstico; atualizar `app/src/lib/types.ts:89-90` (dono: esta tarefa).
  - `write_json` (fsync) chamado via `spawn_blocking` em `push_activity` e `clear_activity` (os de perfis/ajustes ficam: precisam do resultado síncrono para a ordem "grava e troca").
- [ ] **Passo 4:** `cargo test` (todo) → PASSA.
- [ ] **Passo 5:** commit `sistema: sair pergunta e para com calma, atualização para antes de instalar e usa o proxy, segredos não vão ao webview`.

### Tarefa 9: monitor, retentativas e jobs (A1.14, A1.15, M5, S4, A1.22-bandeja, A1.17-local agendada)

**Arquivos:** Modificar `app/src-tauri/src/monitor/mod.rs:60-170, 280-310, 405-440, 595-667`; `app/src-tauri/src/retry.rs:14-55`; `app/src-tauri/src/state.rs:200-310` (structs `JobRecord`/métodos de job — T8 não toca nessas linhas).

**Interfaces:**
- Consome: `RcloneDaemon::geracao` (T3), `purgar_lixeira_vencida` (T7), `disparar_retomada` (T6), `start_profile_auto` (existe).
- Produz: `JobRecord.geracao: u64`.
- [ ] **Passo 1: testes que falham:**
  - `eof_so_como_palavra`: `is_transient("failed to copy thereof.txt: permission denied")` é `false`; `"unexpected EOF"` e `"read tcp: EOF"` são `true`.
  - `perfil_removido_nao_conclui`: `atualizar_perfil` com `profile_id` ausente → `None`.
  - `poda_respeita_geracao`: jobs concluídos `{(gen1,id 50),(gen2,id 1),(gen2,id 2)}` com `keep=2` → sobra `gen2/1` e `gen2/2`; `escritas_da_ultima_rodada` devolve a de `gen2/2`.
  - `bandeja_ignora_desativada`: função pura `ha_erro_visivel(&[Profile]) -> bool` só conta `enabled && last_error.is_some()`.
  - `retentativa_reagenda_falha_de_preparo`: `proximo_passo_da_retentativa(erro_de_preparo: &str, tentativas: u32) -> Option<Duration>` devolve espera para erro transitório e `None` quando atinge `MAX_ATTEMPTS`.
- [ ] **Passo 2:** `cargo test monitor retry state` → FALHA.
- [ ] **Passo 3:** implementar:
  - `TRANSIENT`: trocar `"eof"` por casamento de palavra inteira (`regex`-free: checar limites não alfanuméricos) e `"try again"` idem.
  - `schedule_retry` → `start_profile_auto`; em `Err`, grava `last_error` no perfil e, se `proximo_passo_da_retentativa` devolver espera, `bump_attempt` + reagenda.
  - `atualizar_perfil`: sem perfil → `None` sem gravar.
  - M5: ao chegar a 5 falhas de `job/status`, conferir `rclone.vivo()` (novo, `try_wait` do filho — pode ficar em T3 se preferir; aqui como `state.rclone.ensure_vivo()` lendo `geracao`): daemon vivo → continua esperando (zera misses e avisa uma vez na atividade); daemon morto → conclui como hoje.
  - `JobRecord.geracao` preenchido no registro (`sincronia.rs` registra via `registrar_ou_parar` — passar `state.rclone.geracao()` lá: 1 linha em `sincronia.rs`, combinar com T6 já concluída); poda e "última rodada" ordenam por `(geracao, id)`.
  - `mostrar_status_ocioso` usa `ha_erro_visivel`.
  - Uma vez por dia (guardar `ultimo_expurgo` em memória), `spawn_blocking(purgar_lixeira_vencida)`.
  - `retomar_pausa_vencida` chama `disparar_retomada`.
- [ ] **Passo 4:** `cargo test` → PASSA.
- [ ] **Passo 5:** commit `monitor: retentativas automáticas de verdade, jobs por geração do daemon, lixeira expira sozinha`.

### Tarefa 1 — Passo 7 (após T6)
- [ ] `delete_profile` chama `podar_lixeira_inteira(&state, &conta, &id)` em tarefa à parte; teste: com `profile_id` removido, a pasta `lixeira/<id>` some do disco. Commit `perfis: remover pasta limpa a lixeira dela`.

---

## Onda 3 — frontend (paralelo: T10, T11, T12) e mensagens (T13 depois)

### Tarefa 10: i18n, formatação e aba Arquivos (A1.3, A1.27, A1.26, A1.10, A1.20-front, M1-front)

**Arquivos:** `app/src/lib/i18n.ts:52-79`; `app/src/lib/format.ts:5-32`; `app/src/views/Files.tsx`; testes `app/src/__tests__/i18n.test.ts`, `format.test.ts`, `files-view.test.tsx`, `upload.test.tsx`.

- [ ] **Passo 1: testes que falham:**
  - `useT estável`: `renderHook(useT)` re-renderizado sem trocar idioma devolve a mesma referência.
  - `traduzir("en","constructor") === "constructor"`.
  - `formatBytes(0.5) === "1 B"` (arredonda para byte) e `formatEta(119.6) === "2 min 0 s"`.
  - upload: recusar sobrescrita de 1 de 2 arquivos → toast `"1 de 2 arquivos enviados para {conta}:{caminho}."` (chave nova); recusar o único → nenhum toast verde.
  - erro `pasta_sincronizando` → toast `"Essa pasta está sincronizando agora. Tente de novo quando a rodada terminar."`.
  - download com `busy !== null` não chama `api.downloadFile`; drop com `busy === "upload"` é ignorado.
- [ ] **Passo 2:** `npx vitest run src/__tests__/i18n.test.ts src/__tests__/format.test.ts src/__tests__/files-view.test.tsx src/__tests__/upload.test.tsx` → FALHA.
- [ ] **Passo 3:** `useT` com `useCallback(..., [lang])`; `traduzir` usa `Object.hasOwn(EN, texto)`; `formatBytes` com `exponent = Math.max(0, ...)`; `formatEta` calcula a partir de `Math.round(seconds)`; `Files.tsx` conta enviados/pulados, usa `busyRef` para o drop e desabilita o botão de baixar quando `busy !== null`.
- [ ] **Passo 4:** mesmos testes → PASSA; `npm run i18n:check` → PASSA.
- [ ] **Passo 5:** commit `arquivos: arrastar e soltar estável, toasts honestos, formatação corrigida`.

### Tarefa 11: App e hooks — inicialização, eventos, ajustes, polling, atalhos (M6, A1.18, A1.19/M2, A1.25-atalhos, A1.11-perfil, A1.13-front, A2.5)

**Arquivos:** `app/src/App.tsx:172-310, 376-414`; `app/src/hooks/useEngineStatus.ts`; `app/src/hooks/useProfiles.ts`; `app/src/hooks/useUsage.ts`; teste novo `app/src/__tests__/app-eventos.test.tsx`.

**Interfaces:** Produz `updateProfile(profile, mensagem?: string): Promise<boolean>` em `useProfiles` (T12 passa a mensagem certa e aguarda). Produz `usage: AccountUsage[] | "erro"` não — manter tipo e adicionar `usageErro: boolean` exportado de `useUsage`.

- [ ] **Passo 1: testes que falham:**
  - `inicializa_mesmo_sem_rclone`: `listAccounts` rejeita → perfis aparecem, onboarding/estado inicial carrega e um banner de erro do motor aparece.
  - `settings_changed_nao_desfaz_fila`: dois `updateSettings` seguidos com `settings://changed` resolvendo fora de ordem → estado final = segundo patch.
  - `sync_changed_nao_varre_conflitos_sem_rodada`: evento com payload `{ concluidas: 0 }` não chama `scanConflicts` nem `listAccounts` (o backend passa a mandar `concluidas` — 1 linha em `monitor/mod.rs:94`, coordene com T9 já mesclada).
  - `polling_para_com_janela_oculta`: `document.visibilityState = "hidden"` → sem chamadas a `syncStatus`.
  - `atalho_ignorado_com_modal`: com `[role=dialog]` aberto, tecla `6` não troca de tela e `/` não abre a paleta.
  - `syncAll_pula_pasta_barrada`: perfil `deletesBlocked: true` não recebe `startSync`.
  - `updateProfile` devolve `false` em erro e mostra a mensagem passada em sucesso.
- [ ] **Passo 2:** `npx vitest run src/__tests__/app-eventos.test.tsx` → FALHA.
- [ ] **Passo 3:** `Promise.allSettled` na abertura (cada parte aplica o que veio); `settings://changed` entra na `filaSalvar` (`getSettings` encadeado na fila); `sync://changed` com debounce de 1 s e varredura só quando `concluidas > 0`; polling de 2 s só com janela visível e só enquanto `snapshot.running`; atalhos checam `document.querySelector('[role="dialog"]')`; `useUsage` expõe `usageErro`.
- [ ] **Passo 4:** `npx vitest run` → PASSA.
- [ ] **Passo 5:** commit `app: abre mesmo sem rclone, ajustes sem corrida, menos varreduras e polling`.

### Tarefa 12: telas e componentes (A1.22, B4, B5, A1.7-front, A1.11-telas, A1.25-menu, B2, B10-front, A2.5-front)

**Arquivos:** `app/src/views/Dashboard.tsx`, `views/Conflicts.tsx`, `views/Folders.tsx`, `views/settings/AbaSincronizacao.tsx`, `AbaContas.tsx`, `AvancadoDropbox.tsx`, `components/TopBar.tsx`, `components/Sidebar.tsx`, `components/AddFolderModal.tsx`, `lib/estadoDaPasta.ts`; testes em `topbar.test.tsx`, `folders.test.tsx`, `settings.test.tsx`, `views.smoke.test.tsx`.

**Interfaces:** Consome `updateProfile(profile, mensagem)` e `usageErro` (T11), `*SecretSalvo` (T8), códigos `pasta_sincronizando` (T7).

- [ ] **Passo 1: testes que falham:**
  - Dashboard com perfil ativo em erro mostra `"Uma pasta com erro"` (mesma regra da TopBar, extraída para `estadoGeral(snapshot, profiles)` em `lib/estadoDaPasta.ts`) e, com `snapshot.startingProfiles` (campo já existe? se não, usar `runningProfiles`) não vazio, mostra `"Sincronizando agora"`.
  - "Esvaziar lixeira" abre confirmação; cancelar não chama `api.emptyTrash`.
  - Resolver conflito chama `loadTrash`; o texto do modal fala em "Lixeira e versões anteriores" (destino real `lixeira/conflitos`), e "Manter a minha" diz que a cópia da nuvem vai para a lixeira do provedor.
  - Trocar a conta no `AddFolderModal` zera `remotePath`.
  - Salvar proxy/credenciais/Dropbox com `onUpdate` resolvendo `false` não mostra toast verde; apagar credenciais Google mostra a mensagem do projeto que de fato passa a valer (`oauthInfo` relido depois de salvar).
  - Intervalo da pasta → toast `"Intervalo da pasta salvo."`; seleção salva só depois do `await`.
  - Menu "Pausar por…" fecha com `Escape` e clique fora.
  - Sidebar com `closeQuits` mostra `"Fechar a janela encerra o app."`.
  - Credenciais salvas aparecem como "salvo" (campo vazio + marcador) e o campo vazio não apaga o segredo.
  - Cartão de armazenamento com `usageErro` mostra `"Não foi possível ler a cota."` + botão "Tentar de novo".
- [ ] **Passo 2:** `npx vitest run` → FALHA nos novos.
- [ ] **Passo 3:** implementar o que cada teste pede (sem lógica nova além disso).
- [ ] **Passo 4:** `npx vitest run && npm run i18n:check` → PASSA.
- [ ] **Passo 5:** commit `telas: estado coerente, confirmações e toasts só após o salvamento`.

### Tarefa 13 (após T1–T12): mensagens de erro do backend em inglês (B13)

**Arquivos:** todos os `AppError::new("…")` com texto fixo em `app/src-tauri/src/commands/*.rs` e `monitor/mod.rs` (sozinha nesta onda — toca muitos arquivos).
- [ ] **Passo 1:** teste `nenhum_apperror_fixo`: script de teste (Rust `#[test]` que lê os fontes com `include_str!`) falha se houver `AppError::new("` seguido de literal sem passar por `idioma::`; lista de exceções vazia.
- [ ] **Passo 2:** `cargo test nenhum_apperror_fixo` → FALHA (conta atual ~60).
- [ ] **Passo 3:** trocar cada literal por `crate::idioma::texto("pt", "en")` / `escolhe(format!..)`.
- [ ] **Passo 4:** verificação completa → PASSA.
- [ ] **Passo 5:** commit `backend: mensagens de erro também em inglês`.

---

## Fechamento

- [ ] Verificação completa (Rust + front + i18n) e `graphify update .`.
- [ ] Revisão final do branch inteiro por um agente novo (superpowers:requesting-code-review), com a tabela de verificação acima como checklist.
- [ ] Roteiro manual no app (Linux; Windows se houver máquina): (1) fechar com `closeQuits` durante bisync; (2) arrastar arquivo na aba Arquivos; (3) remover e reconectar "Google Drive 1" e conferir `~/.cache/rclone/bisync`; (4) pasta com `node_modules` + `npm install` sem rodada; (5) Nextcloud `http://localhost:8080@exemplo.com` recusado.
- [ ] Atualizar `PLANO-CORRECOES.md` com uma seção "Auditoria 2026-12-04" apontando para este plano.
