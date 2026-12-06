# Correções das auditorias da 1.2.0-rc.2 — Plano de implementação

> **Para agentes:** SUB-SKILL OBRIGATÓRIA: use superpowers:subagent-driven-development (recomendado) ou superpowers:executing-plans para executar este plano tarefa por tarefa. Os passos usam checkbox (`- [ ]`) para acompanhamento.

**Objetivo:** corrigir os 18 problemas apontados pelas duas auditorias somente leitura de 2026-12-06 (Claude e Codex), sem regressão nas travas de segurança da sincronização.

**Arquitetura:** cada correção fica no módulo que já é dono do comportamento (`commands/files.rs`, `commands/sincronia.rs`, `commands/system.rs`, `login_*.rs`, `rclone.rs`, `src/App.tsx`, `src/views/*`). Só um módulo novo: `src-tauri/src/redacao.rs` (redação de segredos para o relatório). Nenhuma dependência nova.

**Stack:** Tauri 2 + Rust (tokio, reqwest, serde_json), React 19 + TypeScript, Vitest, rclone 1.75.2 (RC API).

**Spec:** a seção "Inventário" abaixo consolida os dois relatórios: a resposta do Claude nesta conversa e `c9376004-attachment.txt` (Codex). Cada item aponta para a tarefa que o resolve.

## Inventário (spec consolidada)

| # | Origem | Gravidade revista | Problema | Tarefa |
|---|---|---|---|---|
| A1 | Claude 1 | Média (regressão não commitada) | Rodada sem id reinicia o rclone mesmo com transferências/outras rodadas | 1 |
| A2 | Codex 5 | Média | Envio pode sobrescrever arquivo criado na nuvem entre `stat` e `copyfile` | 2 |
| A3 | Codex 6 + Claude (suspeita) | Média | Restauração da lixeira usa `rename` (sobrescreve no Unix) e não reserva a pasta sincronizada | 3 |
| A4 | Codex 1 | Média | Arquivo comum `x.conflict1` vira "conflito" e pode ser renomeado/espelhado | 4 |
| A5 | Codex 3 | Média | Varredura de conflitos parcial (>64 níveis, erro de leitura) sem aviso | 4 |
| A6 | Codex 2 | Média | "Esvaziar lixeira" informa sucesso quando `read_dir` falha | 5 |
| A7 | Codex 7 + Claude 7 | Média | Relatório de diagnóstico pode levar segredos de mensagens de erro e expõe o nome de usuário nos caminhos; contradiz `PRIVACIDADE.md` | 6 |
| A8 | Claude 2 | Média (desempenho) | `folder_size` recursivo a cada navegação, sem cancelamento; inclui `.brisasync-lixeira` | 7 |
| A9 | Codex 4 | Baixa | Varreduras de conflitos se sobrepõem e seguram a abertura do app | 8 |
| A10 | Claude 6 | Baixa | Trocar o client_id mantém o client_secret antigo | 9 |
| A11 | Claude 5 | Baixa | `download_file` aceita destino relativo (vira remoto no rclone) | 10 |
| A12 | Claude (suspeita) | Baixa | `reveal_path` abre qualquer arquivo (no Windows, `explorer x.exe` executa) | 10 |
| A13 | Claude 3 | Baixa | "Remover conta" apaga remote do `rclone.conf` compartilhado sem avisar | 11 |
| A14 | Claude 4 | Baixa | client_secret em texto puro no `/app/manifest.json` do Flatpak | 12 |
| A15 | Claude (suspeita) | Baixa | Laço OAuth local atende uma conexão por vez (até 5 s cada) | 13 |
| A16 | Claude (suspeita) | Baixa | `engine_status` espera a trava do daemon durante a subida do rclone (até ~20 s) | 14 |

Os itens A7 e A3 juntam achados das duas auditorias que tratam do mesmo código.

## Pré-requisitos (antes da Tarefa 1)

- [ ] **P1:** O dono do repositório decide o destino das alterações não commitadas (`sincronia.rs`, `files.rs`, `rclone.rs`, `state.rs`, `monitor/mod.rs`, `commands/mod.rs`, READMEs). O plano parte delas. A Tarefa 1 corrige uma regressão que só existe nesse estado. Recomendado: commit `wip: correções rc2 em andamento` antes de criar o worktree.
- [ ] **P2:** Criar o worktree/branch `correcoes-auditorias-rc2` com superpowers:using-git-worktrees.
- [ ] **P3:** Executar onde existam `cargo` (rust 1.90+), `node 22` e `graphify`. A VM do Cowork não tem `cargo`. No computador do usuário, o git precisa de permissão de exclusão na pasta (arquivos `.lock`).
- [ ] **P4:** Linha de base verde: `cd app && npm test && npm run check && npm run i18n:check` e `cd app/src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`. Se algo já falhar, anotar antes de mexer.

## Restrições globais

- Todo prompt de subagente que explore código inclui literalmente: "Antes de grep/leitura de arquivo, rode `graphify query \"<pergunta>\"` (ou `graphify path`/`explain`/`section`). Leia só as linhas que o grafo localizar. Depois de alterar código, rode `graphify update .`" (regra do `CLAUDE.md`).
- Nenhuma dependência nova em `Cargo.toml` nem em `package.json`.
- Toda mensagem de erro nova usa `crate::idioma::texto`/`escolhe` com PT e EN. Todo texto novo da interface passa por `t()` com a tradução em `src/lib/i18n.ts`, e `npm run i18n:check` precisa continuar passando.
- Erros que a interface precisa distinguir usam `AppError::com_codigo` com código em `snake_case` português, como os existentes (`pasta_sincronizando`, `arquivo_existe`).
- Comentários e nomes em português, no estilo do arquivo que estiver sendo editado.
- Testes Rust ficam no `mod tests` do próprio arquivo. Testes de frontend ficam em `app/src/__tests__/`.
- Commits terminam com as linhas de atribuição da sessão:
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`
- Ao final de cada tarefa: `cargo fmt`, `cargo clippy --all-targets -- -D warnings` e os testes da tarefa.

## Foco da revisão

1. **Disco removível ou rede lenta durante restauração/download:** `hard_link` falha com EXDEV e a cópia é usada. Nada pode ser sobrescrito nem apagado da lixeira se a cópia falhar (teste na Tarefa 3).
2. **Provedor sem hash comum com o disco local:** WebDAV/Nextcloud sem `sha1`/`md5`. A confirmação do envio (Tarefa 2) não pode acusar "arquivo apareceu" à toa: sem hash comparável, compara tamanho e só falha se o tamanho divergir (teste na Tarefa 2).
3. **Conflito antigo com só um lado presente** (o usuário apagou `.conflict2` à mão): deixa de aparecer. A regra precisa ser explícita e testada (Tarefa 4).
4. **`resolve_conflict` dispara `start_profile` com a própria `Transferencia` ativa:** com a Tarefa 1, uma rodada sem id nesse caminho vira `rodada_incerta` e não reinicia o motor. Isso precisa ser o comportamento esperado (teste na Tarefa 1).
5. **Usuário sem `$HOME` definido ou com `$HOME` = `/`:** a redação de caminhos (Tarefa 6) não pode trocar todo `/` por `~` (teste na Tarefa 6).

---

### Tarefa 1: rodada sem id não derruba o motor de quem está trabalhando (A1)

**Arquivos:**
- Modificar: `app/src-tauri/src/commands/sincronia.rs:860-880` (`SemId`, `desfecho_sem_id`) e `:1206-1258` (uso em `start_profile_inner`)
- Teste: mesmo arquivo, `rodada_sem_id_so_desiste_com_prova` (~linha 3703)

**Interfaces:**
- Produz: `fn desfecho_sem_id(respondeu: bool, busca: &AppResult<Option<u64>>, outros_trabalhando: bool) -> SemId`; nova variante `SemId::Incerta`; código de erro `pub(crate) const RODADA_INCERTA: &str = "rodada_incerta";`

- [ ] **Passo 1: atualizar o teste** `rodada_sem_id_so_desiste_com_prova` para a nova assinatura (as chamadas existentes passam `false` no terceiro argumento) e acrescentar:

```rust
// Com outra rodada ou transferência no mesmo daemon, não reinicia: fica incerta.
assert_eq!(desfecho_sem_id(false, &Ok(None), true), SemId::Incerta);
assert_eq!(desfecho_sem_id(true, &falha(), true), SemId::Incerta);
// Prova continua valendo com outros trabalhando.
assert_eq!(desfecho_sem_id(true, &Ok(None), true), SemId::Desistir);
assert_eq!(desfecho_sem_id(false, &Ok(Some(3)), true), SemId::Registrar(3));
```

- [ ] **Passo 2:** `cargo test rodada_sem_id_so_desiste_com_prova`. Esperado: falha de compilação (3 argumentos).
- [ ] **Passo 3: implementar.** `Incerta` substitui `Reiniciar` quando `outros_trabalhando`. Em `start_profile_inner`, calcular `outros_trabalhando = !state.pending_jobs().await.is_empty() || state.transferencias.load(Ordering::SeqCst) > 0` antes da busca. No braço `SemId::Incerta`, devolver `AppError::com_codigo(RODADA_INCERTA, …)`. PT: "o motor não confirmou se a rodada começou; para não interromper outras tarefas ele não foi reiniciado — a pasta será conferida na próxima rodada". EN equivalente. Não chamar `stop_na_geracao`. A trava `.lck` do bisync protege a pasta; `limpar_travas_do_bisync` só limpa com o daemon ocioso (já é assim).
- [ ] **Passo 4:** `cargo test rodada_sem_id` e `cargo test --lib sincronia`. Esperado: PASS.
- [ ] **Passo 5:** commit `fix(sincronia): rodada sem id não reinicia o motor com outras tarefas ativas`.

### Tarefa 2: envio nunca sobrescreve o que apareceu na nuvem durante a transferência (A2)

**Arquivos:**
- Modificar: `app/src-tauri/src/commands/files.rs:517-680` (`upload_file`)
- Teste: `mod tests` de `files.rs`

**Interfaces:**
- Consome: `original_igual_a_copia(original: Option<&Value>, copia: Option<&Value>) -> bool` e `ler_stat(state, fs, remote) -> Option<Value>` (já existem).
- Produz: `pub(crate) fn config_do_envio(existia: bool, backup: Option<String>) -> Value` e `pub(crate) fn envio_confere(local: Option<&Value>, remoto: Option<&Value>) -> bool`; código `arquivo_apareceu`.

- [ ] **Passo 1: testes que falham**

```rust
#[test]
fn envio_sem_destino_nao_sobrescreve() {
    assert_eq!(config_do_envio(false, None), json!({ "IgnoreExisting": true }));
    assert_eq!(config_do_envio(true, Some("c:.b/x".into())), json!({ "BackupDir": "c:.b/x" }));
}

#[test]
fn envio_confere_por_hash_ou_tamanho() {
    let local = json!({"Size": 3, "IsDir": false, "Hashes": {"md5": "aa", "sha1": "s"}});
    let igual = json!({"Size": 3, "IsDir": false, "Hashes": {"md5": "aa"}});
    let outro = json!({"Size": 3, "IsDir": false, "Hashes": {"md5": "bb"}});
    let sem_hash_igual = json!({"Size": 3, "IsDir": false});
    let sem_hash_outro = json!({"Size": 9, "IsDir": false});
    assert!(envio_confere(Some(&local), Some(&igual)));
    assert!(!envio_confere(Some(&local), Some(&outro)));
    assert!(envio_confere(Some(&local), Some(&sem_hash_igual)));   // WebDAV sem hash comum
    assert!(!envio_confere(Some(&local), Some(&sem_hash_outro)));
    assert!(!envio_confere(Some(&local), None));
}
```

- [ ] **Passo 2:** `cargo test envio_`. Esperado: FAIL (funções inexistentes).
- [ ] **Passo 3: implementar.**
  - `config_do_envio` substitui a montagem de `_config` nos dois ramos (pasta e arquivo).
  - Ramo **arquivo**: o `copyfile` leva `"_config": config_do_envio(existente.is_some(), None)` quando não existia.
  - Depois do envio sem destino prévio, ler `ler_stat` do local (`srcFs` = pasta pai, `showHash`) e do remoto. Se `!envio_confere`, devolver `AppError::com_codigo("arquivo_apareceu", …)`. PT: "outro programa criou \"{name}\" na nuvem durante o envio; nada foi substituído — confira as duas versões".
  - `envio_confere`: com hash comum, igual a `original_igual_a_copia`; sem hash comum, compara só `Size`.
  - Ramo **pasta**: `sync/copy` com `IgnoreExisting` quando não existia. Não há conferência por arquivo; o efeito é só não sobrescrever.
  - A janela que sobra fica dentro do provedor; registrar isso num comentário.
- [ ] **Passo 4:** `cargo test envio_` e `cargo test --lib files`. Esperado: PASS.
- [ ] **Passo 5:** no frontend, `upload.test.tsx`: o erro com código `arquivo_apareceu` vira toast de erro com a mensagem do backend e a listagem é recarregada. Rodar `npm test -- upload`. Esperado: PASS.
- [ ] **Passo 6:** commit `fix(envio): não sobrescreve arquivo criado na nuvem durante o envio`.

### Tarefa 3: restaurar da lixeira sem sobrescrever e com a pasta reservada (A3)

**Arquivos:**
- Modificar: `app/src-tauri/src/commands/files.rs` — `colocar_no_lugar` (~linha 905), `restaurar_da_lixeira` (~1727), `restore_trash_item` (~1773)
- Teste: `mod tests` de `files.rs`

**Interfaces:**
- Consome: `colocar_no_lugar(tmp: &Path, dest: &Path, substituir: bool) -> AppResult<()>`, `unique_path`, `perfis_que_cobrem_local`, `reservar_pastas`, `liberar_pastas` (todos em `files.rs`).
- Produz: código `destino_apareceu` no erro `apareceu()` de `colocar_no_lugar`.

- [ ] **Passo 1: testes que falham**

```rust
#[test]
fn restaurar_nao_troca_arquivo_existente_e_mantem_item() {
    // lixeira/a.txt = "velho"; destino/a.txt já existe = "do usuário"
    let alvo = restaurar_da_lixeira(&lixeira, "a.txt", &destino).unwrap();
    assert_eq!(alvo, destino.join("a 2.txt"));
    assert_eq!(fs::read_to_string(destino.join("a.txt")).unwrap(), "do usuário");
    assert_eq!(fs::read_to_string(&alvo).unwrap(), "velho");
    assert!(!lixeira.join("a.txt").exists());
}

#[test]
fn colocar_no_lugar_sem_substituir_da_codigo_destino_apareceu() {
    // origem e destino existem
    let erro = colocar_no_lugar(&origem, &destino, false).unwrap_err();
    assert_eq!(erro.code.as_deref(), Some("destino_apareceu"));
    assert!(origem.exists());
    assert_eq!(fs::read_to_string(&destino).unwrap(), "do usuário");
}
```

- [ ] **Passo 2:** `cargo test -- restaurar_ colocar_no_lugar_`. Esperado: o segundo teste falha (sem código).
- [ ] **Passo 3: implementar.**
  - `apareceu()` passa a usar `AppError::com_codigo("destino_apareceu", …)`.
  - `restaurar_da_lixeira` troca `rename`/`copy` por um laço de até 5 tentativas:
    1. `target = unique_path(...)`;
    2. `colocar_no_lugar(&candidate, &target, false)`;
    3. `Ok` → `remove_file(&candidate)`;
    4. erro com `destino_apareceu` → tenta o próximo nome;
    5. outro erro → devolve o erro sem apagar o item da lixeira.
  - `restore_trash_item`: antes de restaurar, `perfis_que_cobrem_local(&profiles, Path::new(&destination_dir))` + `reservar_pastas`; `liberar_pastas` em qualquer caminho, no mesmo padrão de `download_file`.
- [ ] **Passo 4:** `cargo test --lib files`. Esperado: PASS, incluindo os testes antigos de `colocar_no_lugar`/download.
- [ ] **Passo 5:** commit `fix(lixeira): restauração não sobrescreve e reserva a pasta sincronizada`.

### Tarefa 4: conflitos — sem falsos positivos e com aviso de varredura parcial (A4, A5)

**Arquivos:**
- Modificar: `app/src-tauri/src/commands/files.rs:124-282` (`ConflictSlot`, `scan_conflicts_inner`, `collect_conflict_files`) e a validação `verify` em `resolver_com_a_pasta_reservada` (~1170-1210)
- Modificar: `app/src-tauri/src/state.rs` (campo novo em `AppState`)
- Teste: `mod tests` de `files.rs`

**Interfaces:**
- Produz:
  - `ConflictSlot { …, legado: bool }`;
  - `pub(super) fn collect_conflict_files(dir: &str, depth: usize, found: &mut HashMap<String, ConflictSlot>, incompletas: &mut Vec<String>)`;
  - `pub(crate) fn conflito_valido(slot: &ConflictSlot) -> bool`;
  - `AppState.conflitos_incompletos: tokio::sync::Mutex<Vec<String>>`.
- Regra: o par legado (`.conflict1`/`.conflict2`) só vale com **os dois** arquivos presentes. O par atual (`..path1`/`..path2`) vale com um lado só, como hoje.

- [ ] **Passo 1: testes que falham**

```rust
#[test]
fn arquivo_conflict1_sozinho_nao_e_conflito() {
    // pasta com só "relatorio.conflict1"
    let achados = varrer(&pasta);
    assert!(achados.values().filter(|s| conflito_valido(s)).count() == 0);
}

#[test]
fn par_legado_completo_continua_conflito() {
    // "nota.txt.conflict1" + "nota.txt.conflict2"
    assert_eq!(varrer(&pasta).values().filter(|s| conflito_valido(s)).count(), 1);
}

#[test]
fn varredura_alem_do_limite_fica_incompleta() {
    // 66 níveis de subpastas, par "..path1/..path2" no fundo
    let mut incompletas = Vec::new();
    collect_conflict_files(raiz.to_str().unwrap(), 0, &mut HashMap::new(), &mut incompletas);
    assert_eq!(incompletas.len(), 1);
}

#[cfg(unix)]
#[test]
fn pasta_ilegivel_entra_como_incompleta() {
    // subpasta com chmod 000; pular o teste se rodar como root (uid 0)
    assert_eq!(incompletas, vec![sub.to_string_lossy().to_string()]);
}
```

(`varrer` é um helper local do teste que chama `collect_conflict_files` com vetores vazios.)

- [ ] **Passo 2:** `cargo test -- conflict varredura pasta_ilegivel`. Esperado: FAIL.
- [ ] **Passo 3: implementar.**
  - `collect_conflict_files`: ao estourar `PROFUNDIDADE_MAXIMA`, empurra `dir` em `incompletas`. Faz o mesmo com `read_dir` que falha com erro diferente de `NotFound`, e com entradas `Err` do iterador (no lugar de `flatten`).
  - Os slots criados pelo sufixo legado ficam com `legado = true`.
  - `scan_conflicts_inner` descarta os slots `!conflito_valido`.
  - Quando o conjunto de `incompletas` **muda** em relação a `state.conflitos_incompletos`, registra uma única atividade `info`. PT "Conflitos: parte das pastas não pôde ser verificada" com o detalhe das pastas, no máximo 5, mais "e outras N". Não repete a cada varredura igual.
  - `verify` em `resolve_conflict`: um sufixo legado exige `path1` **e** `path2` válidos. Sem os dois, devolve o erro "a versão escolhida não está mais disponível".
- [ ] **Passo 4:** `cargo test --lib files`. Esperado: PASS. Conferir que o teste de integração `teste_bisync.rs` (conflito real `..path1/..path2`) continua compilando.
- [ ] **Passo 5:** commit `fix(conflitos): ignora .conflictN avulso e avisa varredura incompleta`.

### Tarefa 5: esvaziar a lixeira só diz "esvaziada" quando esvaziou (A6)

**Arquivos:**
- Modificar: `app/src-tauri/src/commands/files.rs` — `esvaziar_lixeira_em` (~1798)
- Modificar: `app/src/views/Conflicts.tsx:88-100` (`clearTrash`)
- Teste: `mod tests` de `files.rs`; `app/src/__tests__/lixeira.test.tsx` (novo)

**Interfaces:**
- Mantém: `fn esvaziar_lixeira_em(root: &Path, ocupadas: &[String]) -> AppResult<bool>`.

- [ ] **Passo 1: testes que falham**

```rust
#[cfg(unix)]
#[test]
fn lixeira_ilegivel_e_erro() {
    // root com um arquivo e chmod 000 (pular como root)
    assert!(esvaziar_lixeira_em(&root, &[]).is_err());
}
#[test]
fn lixeira_inexistente_nao_e_erro() {
    assert_eq!(esvaziar_lixeira_em(&dir.join("nao-existe"), &[]).unwrap(), false);
}
```

```tsx
it("erro ao esvaziar mantém a lista e recarrega", async () => {
  // api.emptyTrash rejeita com Error("não foi possível esvaziar a lixeira: …")
  // espera: toast de erro com a mensagem; itens continuam visíveis; listTrash chamado de novo
});
```

- [ ] **Passo 2:** `cargo test lixeira_` e `npm test -- lixeira`. Esperado: FAIL.
- [ ] **Passo 3: implementar.**
  - `read_dir` com `NotFound` → `Ok(false)`; outro erro → `Err` com a mensagem existente de "não foi possível esvaziar".
  - Entradas `Err` do iterador e `file_type()` com erro passam a contar como `primeiro_erro`.
  - No frontend, o `catch` de `clearTrash` (exceto `pasta_sincronizando`) chama `loadTrash()` depois do toast.
- [ ] **Passo 4:** rodar os mesmos dois comandos. Esperado: PASS.
- [ ] **Passo 5:** commit `fix(lixeira): falha de leitura ao esvaziar não vira sucesso`.

### Tarefa 6: relatório de diagnóstico sem segredos e sem o nome de usuário (A7)

**Arquivos:**
- Criar: `app/src-tauri/src/redacao.rs` (registrar `mod redacao;` em `lib.rs`)
- Modificar: `app/src-tauri/src/commands/system.rs:372-470` (`montar_relatorio`, `save_diagnostics`)
- Modificar: `PRIVACIDADE.md:83-86` (e a versão em inglês, se existir em `site/`/`docs/`; procurar com `graphify query "relatório de diagnóstico privacidade"`)
- Teste: `mod tests` de `redacao.rs` e os testes de `montar_relatorio` em `system.rs`

**Interfaces:**
- Produz: `pub(crate) fn redigir(texto: &str, home: Option<&str>) -> String`.
- `ContextoRelatorio` ganha `pub(super) home: Option<&'a str>`.

- [ ] **Passo 1: testes que falham**

```rust
#[test]
fn redige_formatos_de_segredo() {
    for (entrada, proibido) in [
        (r#"{"access_token":"abc123","x":1}"#, "abc123"),
        ("refresh_token=abc123&a=b", "abc123"),
        ("client_secret: abc123", "abc123"),
        ("Authorization: Bearer abc123", "abc123"),
        ("proxyconnect tcp: http://ana:abc123@proxy:8080", "abc123"),
        ("password=abc123", "abc123"),
    ] {
        let saida = redigir(entrada, None);
        assert!(!saida.contains(proibido), "{entrada} -> {saida}");
        assert!(saida.contains("***"));
    }
    assert_eq!(redigir("rclone: couldn't connect", None), "rclone: couldn't connect");
}

#[test]
fn troca_home_por_til_so_com_home_real() {
    assert_eq!(redigir("/home/ana/Docs/a.txt", Some("/home/ana")), "~/Docs/a.txt");
    assert_eq!(redigir("/home/anabela/x", Some("/home/ana")), "/home/anabela/x");
    assert_eq!(redigir("/etc/x", Some("/")), "/etc/x");
    assert_eq!(redigir("/etc/x", Some("")), "/etc/x");
}
```

E em `system.rs`: `relatorio_nao_leva_token_de_erro`, que monta o relatório com `last_error = Some("token expired: {\"access_token\":\"seg\"}")` e `detail` com `Bearer seg`, e verifica `!texto.contains("seg")`.

- [ ] **Passo 2:** `cargo test -- redige troca_home relatorio_nao_leva`. Esperado: FAIL.
- [ ] **Passo 3: implementar `redigir` sem regex.**
  - A chave precisa ser palavra inteira (`passou:` não casa com `pass`). Para cada chave de `["access_token","refresh_token","id_token","token","client_secret","secret","password","pass","api_key","key"]`, procure a chave sem diferenciar maiúsculas, seguida de `"` opcional, espaços e `:` ou `=`. Troque o valor seguinte (até `"`, `&`, `,`, espaço ou `}`) por `***`.
  - `Bearer <x>` vira `Bearer ***`.
  - Em `://user:pass@`, só a senha vira `***`; para isso, reaproveite a lógica de `crate::rede::proxy_sem_senha`.
  - O prefixo `home` só é trocado por `~` quando `home` tem mais de 1 caractere e o caminho começa com `home` seguido de `/`, `\` ou fim.
  - Em `montar_relatorio`, aplicar `redigir` em `perfil.local_path`, `last_error`, `entrada.title`, `entrada.detail` e `recuperacao`. `save_diagnostics` passa `home` a partir de `std::env::var("HOME")`, ou de `USERPROFILE` no Windows.
- [ ] **Passo 4:** `cargo test --lib redacao system`. Esperado: PASS.
- [ ] **Passo 5:** atualizar `PRIVACIDADE.md`. Os erros passam por filtro de credenciais, e os caminhos da pasta pessoal aparecem como `~`. Remover a garantia absoluta "nunca" e escrever "o app remove…; confira antes de publicar".
- [ ] **Passo 6:** commit `fix(diagnostico): redige segredos e a pasta pessoal no relatório`.

### Tarefa 7: tamanho da pasta cancelável e coerente com a listagem (A8)

**Arquivos:**
- Modificar: `app/src-tauri/src/commands/files.rs:284-308` (`folder_size`)
- Modificar: `app/src-tauri/src/state.rs` (campo novo)
- Modificar: `app/src/views/Files.tsx:100-115` (`load`)
- Teste: `mod tests` de `files.rs`; `app/src/__tests__/files-view.test.tsx`

**Interfaces:**
- Produz:
  - `pub(crate) fn filtro_do_tamanho(provider: &str, caminho: &str) -> Vec<String>`;
  - `AppState.tamanho_em_curso: tokio::sync::Mutex<Option<(u64, u64)>>`, guardando `(jobid, geracao)`;
  - código de erro `tamanho_cancelado`.
- Consome: `Rclone::call_na_geracao`, `Rclone::geracao`.

- [ ] **Passo 1: testes que falham**

```rust
#[test]
fn tamanho_da_raiz_ignora_lixeira_e_cofre() {
    assert_eq!(filtro_do_tamanho("drive", ""), vec!["- /.brisasync-lixeira/**".to_string()]);
    assert!(filtro_do_tamanho("onedrive", "/").contains(&"- /Personal Vault/**".to_string()));
    assert!(filtro_do_tamanho("onedrive", "/").contains(&"- /Cofre Pessoal/**".to_string()));
    assert!(filtro_do_tamanho("drive", "Docs").is_empty());
}
```

```tsx
it("navegar rápido pede o tamanho só da última pasta", async () => {
  // vi.useFakeTimers(); abrir "A", depois "B" antes de 800 ms
  // espera: api.folderSize chamado 1 vez, com "B"
});
```

- [ ] **Passo 2:** `cargo test tamanho_da_raiz` e `npm test -- files-view`. Esperado: FAIL.
- [ ] **Passo 3: implementar o backend.**
  - `folder_size` envia `operations/size` com `"_async": true` e `"_filter": {"FilterRule": filtro_do_tamanho(provider, &path)}`. O provider vem de `list_accounts_inner`, como em `list_remote`.
  - Antes, pega `tamanho_em_curso`: se houver job anterior, chama `job/stop` nele com `call_na_geracao`, ignorando erro.
  - Grava o job novo.
  - Faz `job/status` a cada 500 ms, por até 300 s. `finished && success` → lê `output` (`count`, `bytes`, `sizeless`).
  - Se outro pedido trocou o job guardado, devolve `tamanho_cancelado`.
  - No fim, limpa `tamanho_em_curso` se ainda for o seu.
- [ ] **Passo 4: implementar o frontend.** Em `load`, o pedido de `folderSize` espera 800 ms (`setTimeout`) e só sai se `vale()` ainda for verdadeiro. O `catch` já ignora o erro (não mudar).
- [ ] **Passo 5:** `cargo test --lib files` e `npm test`. Esperado: PASS.
- [ ] **Passo 6:** commit `perf(arquivos): tamanho da pasta cancelável, adiado e sem a lixeira`.

### Tarefa 8: varreduras de conflitos sem sobreposição e fora da abertura (A9)

**Arquivos:**
- Modificar: `app/src-tauri/src/state.rs` (campo novo) e `commands/files.rs` (`scan_conflicts_inner`)
- Modificar: `app/src/App.tsx:248-258` (carga inicial) e `:286-320` (releitura pesada)
- Teste: `app/src/__tests__/app-eventos.test.tsx`

**Interfaces:**
- Produz: `AppState.varredura_conflitos: tokio::sync::Mutex<()>`. `scan_conflicts_inner` segura essa trava do começo ao fim.

- [ ] **Passo 1: testes que falham** (em `app-eventos.test.tsx`)

```tsx
it("abertura não espera a varredura de conflitos", async () => {
  // api.scanConflicts devolve uma promessa que nunca resolve
  // espera: a tela inicial aparece (initialLoaded) e a atividade é aplicada
});
it("conclusões durante uma varredura geram só mais uma", async () => {
  // scanConflicts controlado manualmente; emitir sync://changed {concluidas:1} três vezes
  // com 1,1 s de intervalo enquanto a 1ª varredura não terminou
  // espera: scanConflicts chamado 2 vezes no total depois de resolver a 1ª
});
```

- [ ] **Passo 2:** `npm test -- app-eventos`. Esperado: FAIL.
- [ ] **Passo 3: implementar.**
  - Tirar `api.scanConflicts()` do `Promise.allSettled` da abertura e chamá-lo depois de `setInitialLoaded(true)`, com `setConflictCount` no `then`.
  - Na releitura pesada, criar `varrendoConflitos = useRef(false)` e `conflitosDeNovo = useRef(false)`. Com varredura em curso, só marca `conflitosDeNovo`. No `finally`, se marcado, roda mais uma vez.
  - No backend, a trava em `scan_conflicts_inner` serializa as chamadas vindas de comandos diferentes (`resolve_conflict` também a usa).
- [ ] **Passo 4:** `npm test` e `cargo test --lib files`. Esperado: PASS.
- [ ] **Passo 5:** commit `perf(conflitos): varredura fora da abertura e sem sobreposição`.

### Tarefa 9: trocar o client_id exige o client_secret (A10)

**Arquivos:**
- Modificar: `app/src-tauri/src/commands/system.rs:55-64` (`mesclar_segredos`) e a chamada em `save_settings` (~123)
- Teste: `mod tests` de `system.rs` (procurar os testes atuais de `mesclar_segredos`/`mascarar`)

**Interfaces:**
- Produz: `fn mesclar_segredos(novo: &mut Settings, gravado: &Settings) -> AppResult<()>`, com código `secret_obrigatorio`.

- [ ] **Passo 1: teste que falha**

```rust
#[test]
fn trocar_client_id_sem_secret_recusa() {
    let gravado = Settings { drive_client_id: "a.apps.googleusercontent.com".into(),
                             drive_client_secret: "s".into(), ..Default::default() };
    let mut novo = mascarar(&gravado);
    novo.drive_client_id = "b.apps.googleusercontent.com".into();
    let erro = mesclar_segredos(&mut novo, &gravado).unwrap_err();
    assert_eq!(erro.code.as_deref(), Some("secret_obrigatorio"));
    // mesmo id: mantém o secret gravado
    let mut igual = mascarar(&gravado);
    mesclar_segredos(&mut igual, &gravado).unwrap();
    assert_eq!(igual.drive_client_secret, "s");
}
```

O mesmo teste é repetido para os campos `dropbox_client_id`/`dropbox_client_secret`.

- [ ] **Passo 2:** `cargo test trocar_client_id`. Esperado: FAIL.
- [ ] **Passo 3: implementar.** Quando o id mudou (comparação com `trim`), o secret novo está vazio e a flag está ligada, a função devolve o erro. PT: "o client_id mudou: informe o client_secret correspondente". Para o Dropbox, "app key"/"app secret". Em `save_settings`, trocar a chamada por `mesclar_segredos(&mut settings, &stored)?`, **antes** de `state.save_settings`.
- [ ] **Passo 4:** `cargo test --lib system`. Esperado: PASS. Depois `npm test -- settings` (a interface já mostra os erros de `saveSettings`).
- [ ] **Passo 5:** commit `fix(ajustes): novo client_id não herda o client_secret antigo`.

### Tarefa 10: validação dos caminhos vindos da interface (A11, A12)

**Arquivos:**
- Modificar: `app/src-tauri/src/commands/files.rs:737-760` (`download_file`) e `commands/system.rs:271-289` (`reveal_path`)
- Teste: `mod tests` de `files.rs` e `system.rs`

**Interfaces:**
- Produz: `pub(crate) fn pasta_de_destino(local_dir: &str) -> AppResult<PathBuf>` em `files.rs` e `pub(crate) fn alvo_de_revelar(path: &str) -> AppResult<PathBuf>` em `system.rs`.

- [ ] **Passo 1: testes que falham**

```rust
#[test]
fn destino_do_download_precisa_ser_absoluto() {
    assert!(pasta_de_destino("gdrive:pasta").is_err());
    assert!(pasta_de_destino("relativa/x").is_err());
    assert!(pasta_de_destino(std::env::temp_dir().to_str().unwrap()).is_ok());
}
#[test]
fn revelar_so_aceita_pasta() {
    let arquivo = std::env::temp_dir().join("brisasync-revelar.txt");
    std::fs::write(&arquivo, b"x").unwrap();
    assert!(alvo_de_revelar(arquivo.to_str().unwrap()).is_err());
    assert!(alvo_de_revelar(std::env::temp_dir().to_str().unwrap()).is_ok());
    assert!(alvo_de_revelar("tmp").is_err());
}
```

- [ ] **Passo 2:** `cargo test -- destino_do_download revelar_so`. Esperado: FAIL.
- [ ] **Passo 3: implementar.** `download_file` chama `pasta_de_destino` antes de `create_dir_all`. `reveal_path` usa `alvo_de_revelar` (absoluto e `is_dir()`) e mantém as mensagens atuais. Os dois chamadores do frontend (`Conflicts.tsx:232`, `Folders.tsx:198`) já passam pastas; confirmar com `graphify query "revealPath"`.
- [ ] **Passo 4:** `cargo test --lib`. Esperado: PASS.
- [ ] **Passo 5:** commit `fix(seguranca): destino do download absoluto e revelar só pastas`.

### Tarefa 11: aviso de configuração compartilhada ao remover conta (A13)

**Arquivos:**
- Modificar: `app/src/views/Dashboard.tsx:598-615` (modal "Remover {nome}?")
- Modificar: `app/src/lib/i18n.ts` (texto EN)
- Teste: `app/src/__tests__/views.smoke.test.tsx`

- [ ] **Passo 1: teste que falha.** O modal de remoção mostra o texto "Esta conexão fica na configuração do rclone deste computador e é compartilhada com ele: programas, scripts ou montagens que usem “{nome}” também deixam de funcionar."
- [ ] **Passo 2:** `npm test -- views.smoke`. Esperado: FAIL.
- [ ] **Passo 3: implementar.** Adicionar o parágrafo (estilo `var(--warn)`, `fontSize: 12.5`) e a tradução EN.
- [ ] **Passo 4:** `npm test` e `npm run i18n:check`. Esperado: PASS.
- [ ] **Passo 5:** commit `fix(contas): avisa que a remoção afeta o rclone.conf compartilhado`.

### Tarefa 12: credenciais OAuth fora do manifesto publicado do Flatpak (A14)

**Arquivos:**
- Criar: `app/scripts/manifesto-flatpak-oauth.py`
- Modificar: `app/scripts/build-flatpak.sh:13-60`, `.github/workflows/release.yml` (passo "Build Flatpak bundle"), `.gitignore` (raiz)
- Modificar: `SECURITY.md` (credenciais embutidas são extraíveis do binário por natureza, com PKCE em todos os logins)

**Interfaces:**
- Produz: `python3 app/scripts/manifesto-flatpak-oauth.py <origem.json> <destino.json> <pasta-oauth-env>`. O script lê `BRISASYNC_{GOOGLE,DROPBOX}_CLIENT_{ID,SECRET}` do ambiente e grava `oauth.env` (modo 0600) na pasta indicada, só com os pares completos.
  - No destino, o módulo `brisasync` ganha a fonte `{"type": "file", "path": "oauth.env"}`.
  - O comando `cargo --offline build …` passa a `sh -c 'set -a; [ -f oauth.env ] && . ./oauth.env; set +a; exec cargo --offline build …'`.
  - **Nenhum** valor vai para `build-options.env`.

- [ ] **Passo 1:** escrever o script e trocar o Python embutido de `build-flatpak.sh` e do `release.yml` por chamadas a ele. O `trap limpar` de `build-flatpak.sh` passa a apagar também `flatpak/oauth.env`. O `.gitignore` ganha `/app/flatpak/oauth.env` e `/app/flatpak/*.build.json`.
- [ ] **Passo 2: verificar localmente.** Rodar `app/scripts/build-flatpak.sh --sem-bundle` e depois `grep -c CLIENT_SECRET builddir/files/manifest.json`. Esperado: `0`. Em seguida, `flatpak run app.brisasync.BrisaSync` → Ajustes → Sobre → Salvar diagnóstico deve mostrar "credenciais OAuth: projeto do BrisaSync".
- [ ] **Passo 3:** atualizar o comentário do topo de `build-flatpak.sh`, sem a promessa de que "o segredo nunca vai…", e o `SECURITY.md`.
- [ ] **Passo 4:** commit `build(flatpak): credenciais OAuth fora do manifest.json publicado`.

### Tarefa 13: laço OAuth local atende conexões em paralelo (A15)

**Arquivos:**
- Modificar: `app/src-tauri/src/login_comum.rs` (função nova), `login_google.rs:105-195`, `login_microsoft.rs:185-330`, `login_dropbox.rs:184-325`
- Teste: `mod tests` de `login_google.rs`

**Interfaces:**
- Produz: `pub(crate) async fn atender_conexao(fluxo: tokio::net::TcpStream, estado: std::sync::Arc<str>, aviso: tokio::sync::mpsc::Sender<Retorno>)`. A função lê o pedido com `ler_pedido`, classifica com `classificar_retorno`, responde a página e, para `Codigo`/`Recusa`, envia o resultado em `aviso`.
- Nos três `esperar_codigo`, cada `accept` vira `tokio::spawn(atender_conexao(…))`. O laço faz `select!` entre o próximo `accept` e `aviso.recv()`. Prazo e cancelamento continuam como estão.

- [ ] **Passo 1: teste que falha**

```rust
#[tokio::test]
async fn conexao_muda_nao_atrasa_o_retorno() {
    // abre uma conexão que não envia nada; em seguida GET /?state=<estado>&code=abc
    // espera: esperar_codigo devolve "abc" em menos de 1 s (PRAZO_DO_PEDIDO é 5 s)
}
```

- [ ] **Passo 2:** `cargo test conexao_muda`. Esperado: FAIL por tempo.
- [ ] **Passo 3: implementar** conforme as Interfaces acima.
- [ ] **Passo 4:** `cargo test --lib login_`. Esperado: PASS, incluindo os testes atuais de `state` forjado e favicon.
- [ ] **Passo 5:** commit `fix(oauth): retorno local atende conexões em paralelo`.

### Tarefa 14: status do motor não espera a subida do rclone (A16)

**Arquivos:**
- Modificar: `app/src-tauri/src/rclone.rs` (campo em `Inner`, `ensure`, `parar_daemon`, `is_running`) e `commands/mod.rs:218` (`engine_status`)
- Teste: `mod tests` de `rclone.rs`

**Interfaces:**
- Produz: `pub fn provavelmente_rodando(&self) -> bool`, que lê um `AtomicBool` sem trava. O valor vira `true` quando `ensure` publica o `Daemon` e `false` em `parar_daemon` e quando `is_running` detecta a saída.
- Só `engine_status` passa a usar essa função. Os outros usos de `is_running` (monitor, `sincronia.rs:693`) **não mudam**, porque decidem a conclusão de tarefas.

- [ ] **Passo 1: teste que falha.** No modelo de `parada_graciosa_e_geracao` (roda só onde o rclone existe), `assert!(!rclone.provavelmente_rodando())` antes do `ensure`, `true` depois e `false` depois de `stop()`.
- [ ] **Passo 2:** `cargo test provavelmente_rodando`. Esperado: FAIL.
- [ ] **Passo 3: implementar** conforme as Interfaces.
- [ ] **Passo 4:** `cargo test --lib rclone`. Esperado: PASS.
- [ ] **Passo 5:** commit `perf(motor): status não espera a subida do rclone`.

### Tarefa 15: verificação final e revisão do branch

- [ ] **Passo 1:** `cd app && npm test && npm run check && npm run i18n:check && npm run build`. Esperado: tudo passa.
- [ ] **Passo 2:** `cd app/src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`. Esperado: tudo passa. Com o rclone instalado, os testes de integração de `teste_bisync.rs` também rodam.
- [ ] **Passo 3:** rodar `graphify update .` na raiz do repositório.
- [ ] **Passo 4: teste manual guiado** com uma conta de teste e uma pasta descartável:
  - (a) envio de arquivo novo;
  - (b) restauração da lixeira para uma pasta com um arquivo de mesmo nome;
  - (c) `relatorio.conflict1` avulso não aparece em Conflitos;
  - (d) "Esvaziar lixeira" com a pasta sem permissão de leitura mostra erro;
  - (e) navegar rápido pela raiz não acumula `operations/size` (conferir com `rclone rc job/list` não é possível com auth — observar pela atividade/velocidade);
  - (f) o relatório de diagnóstico mostra `~` e nenhum token.
- [ ] **Passo 5:** revisão do branch inteiro por um subagente novo (superpowers:requesting-code-review), conferindo item a item o Inventário e o Foco da revisão.
- [ ] **Passo 6:** superpowers:finishing-a-development-branch.

## Paralelismo e ordem para os subagentes

- A ordem é a das tarefas (prioridade). As Tarefas 2, 3, 4, 5, 7, 8 e 10 mexem em `commands/files.rs`; rodá-las **em sequência** evita conflitos de merge.
- Podem rodar em paralelo com elas, em worktrees separados e integradas ao fim: 6 (`redacao.rs`/`system.rs`), 9 (`system.rs`), 11 (frontend), 12 (scripts/CI), 13 (`login_*.rs`) e 14 (`rclone.rs`).
- 6 e 9 tocam `system.rs` em trechos distintos. Se rodarem em paralelo, integrar a 9 depois da 6.
- Cada subagente implementador recebe: a tarefa inteira, as seções "Restrições globais" e "Foco da revisão", e a regra do Graphify. Cada revisor recebe a tarefa, o diff e o item correspondente do Inventário.
