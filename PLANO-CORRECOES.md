# BrisaSync 1.2.0-beta.6 — plano de verificação e correção (2026-12-02)

Base: commit `120d8ce` (branch `melhorias/revisao`). Fontes: `problemas-confirmados.md`
(itens A1–A9) e `analise-confirmados.md` (itens B1–B5). As mudanças estão no
diretório de trabalho, **sem commit**.

## Método

1. **Verificar**: ler o trecho apontado e seguir o fluxo de dados até a origem.
2. **Confirmar**: só corrigir o que a leitura (ou uma reprodução) confirmou.
3. **Corrigir na causa**, com teste que falha antes e passa depois quando dá
   para isolar.
4. **Checar tudo**: `cargo fmt --check`, `cargo clippy --all-targets -D warnings`,
   `cargo test` (com o rclone 1.75.2 real), `tsc --noEmit`, `vitest run`,
   `i18n:check`.

Resultado final: 232 testes Rust (antes 223) e 39 testes de front (antes 37),
clippy e fmt limpos, i18n completo.

## Itens

| # | Gravidade | Verificação | Correção |
|---|---|---|---|
| A1 | Alta | Confirmado: `start_profile_inner` usa uma cópia do perfil; `stop_profile_jobs` só vê tarefas já registradas. | A preparação reconfere o perfil (conta, caminhos, excluídas, ativa) antes do `sync/bisync` e de novo logo após registrar a tarefa; se mudou, para e desiste com o código `pasta_alterada` (silencioso no agendador). Como a edição grava e depois para as tarefas, uma das duas reconferências sempre pega a corrida. |
| A2 | Alta | Confirmado: `stop_running_jobs` marcava concluída antes do `job/stop` e ignorava o erro. | Novo `parar_tarefa`: marca `parada_pedida`, pede `job/stop` e só encerra quando o rclone confirma (ou `job/status` diz que terminou, ou o daemon não existe). Sem confirmação, a tarefa continua ativa na tela e o monitor insiste a cada tique, inclusive pausado. O resultado de tarefa parada é sempre descartado. "Todas as tarefas foram paradas" só aparece quando é verdade; senão, aviso de "Parada não confirmada". |
| A3 | Alta | Confirmado: `return` no erro do observador encerrava o laço inteiro. | O laço segue sem observador (nuvem e intervalo continuam), avisa uma vez na atividade e tenta criar o observador de novo a cada 10 min. |
| A4 | Média | Confirmado: lista sem dono e respostas fora de ordem. | A listagem guarda a conta e a pasta de origem e só aparece se baterem com as abertas; cada pedido tem número e só o último vale; baixar usa a conta da listagem. Teste de interface com respostas fora de ordem. |
| A5 | Média | Confirmado: memória alterada antes de gravar em `create_profile`, `update_profile`, `delete_profile` e `save_settings`. | Os quatro editam uma cópia, gravam e só então trocam a memória. |
| A6 | Média | Confirmado: o original era movido para `.anterior-…` antes do envio. | O original é **copiado** para `.anterior-…` e substituído pelo envio; se o envio falhar, o original fica intacto e a cópia é apagada. O caminho nunca fica vazio. |
| A7 | Média | Confirmado: mudança da nuvem em pasta ocupada (ou na carência) era descartada. | A mudança fica guardada por pasta até ela rodar. |
| A8 | Média | Confirmado: as preparações rodavam em sequência no supervisor. | Cada rodada automática é preparada em tarefa própria (pastas em preparação contam como ocupadas) e a conferência de subpastas tem prazo total de 45 s; esgotado, o que falta conta como cheio (o lado seguro). |
| A9 | Baixa | Confirmado: HTTP de erro virava `Ok(None)`. | Vira erro com o status e o motivo (limite da API, indisponível); a versão já exibida não é apagada. |
| B1 | Média | Confirmado: cartão e "Sincronizar tudo" mandavam `resync=true` = resync forçado sem trava. | Os dois mandam `false`; o backend já ressincroniza pasta marcada e mantém a conferência de lado vazio. O botão explícito "Ressincronizar" continua forçando. |
| B2 | Média | Confirmado: `install_update` reiniciava sem olhar as tarefas. | Com sincronização ativa, o backend devolve `sincronizacao_ativa` e a interface pergunta. Confirmado, pausa, para as tarefas e só reinicia se todas pararem. No Flatpak não pergunta (o app não reinicia). |
| B3 | Média | Confirmado: falha do `config dump` virava "não é OneDrive". | Provedor vem da leitura atual, senão da última leitura boa, senão do que a última rodada aplicou; sem nenhuma, a rodada não começa (em vez de mudar as regras e forçar resync). |
| B4 | Baixa | Confirmado: consulta a cada 30 s. | A cota lida fica válida por 10 min no backend; a tela relê a cada 5 min e só visível; o botão de atualizar força a leitura. |
| B5 | Baixa | **Reproduzido** com o rclone 1.75.2: o nome do `.lck` passa de 255 bytes → `file name too long` → "prior lock file found". Limite medido: sessão de 238 bytes funciona, 242 falha. | O app calcula o nome da sessão como o rclone e recusa pares acima de 236 bytes ao criar/editar a pasta e antes de cada rodada, com mensagem clara. Teste de integração confirma que o limite funciona no rclone real; os testes de bisync passam a funcionar com `TMPDIR` longo. |

## Segunda rodada (revisão externa, 2026-12-02)

| # | Gravidade | Verificação | Correção |
|---|---|---|---|
| C1 | Alta | Confirmado: em qualquer erro do envio a cópia `.anterior-…` era apagada, mesmo que o rclone tivesse removido o destino após a verificação falhar. | A cópia só é apagada se o original ainda existe e é comprovadamente igual a ela (tamanho + hash em comum; sem hash, data). Em qualquer dúvida ela fica e o erro diz onde está a versão anterior. |
| C2 | Alta | Confirmado: qualquer `.lck` com mais de 60 s no cache padrão do rclone era removido. Lido o formato real da trava (`{"Session","PID",…}`). | Só sai a trava de um par cadastrado no app cujo dono (o `PID` gravado) é o daemon do próprio app ou já morreu. Trava de outro par, ou de processo vivo, fica. |
| C3 | Alta | Confirmado: a proteção de pastas sensíveis só rodava no cadastro/edição. | `preparar_pastas` revalida o destino real (resolvendo links) antes e depois de criar a pasta, a cada rodada. |
| C4 | Média | Confirmado: a trava só descontava `- /Nome` e `- /Nome/**` do topo. | Novo `filtro.rs` avalia as regras com a sintaxe de glob do rclone (`*`, `**`, `?`, `[…]`, `{a,b}`, âncora, regras de pasta) nos dois lados e em qualquer nível. Teste diferencial contra o `rclone lsf --filter` real confirma o mesmo resultado. |

Resultado: 239 testes Rust e 39 de front; clippy, fmt, i18n e `git diff --check` limpos.

## O que depende de teste manual na beta

- A2/B2: parada que o daemon não confirma — não dá para forçar sem um daemon travado.
- A3: cota do inotify esgotada (`fs.inotify.max_user_instances` baixo).
- A6/C1: queda de conexão no meio de uma substituição com conta real (cópia no servidor do Drive/OneDrive/Dropbox/Nextcloud).
- C2: limpeza de trava no Windows (a checagem de processo usa `tasklist`).
- A7/A8: dois perfis da mesma conta com listagem lenta.

## Auditoria 2026-12-04 (Antigravity + OpenCode)

Plano, verificação item a item e decisões: `docs/superpowers/plans/2026-12-04-correcoes-auditoria.md`.
Branch `correcoes/auditoria-2026-12` (base `80f4a36`): 13 tarefas em 4 ondas, cada uma revisada
por um agente independente, mais uma revisão final do branch inteiro e uma rodada de correção.
Resultado: 313 testes Rust (antes 239) com o rclone 1.75.2 real, 88 testes de front (antes 39),
fmt e clippy limpos, i18n completo. Pendente: rodar o roteiro manual (seção "Fechamento" do plano)
e conferir no Windows o prefixo `\\?\` e a regra de `\` em nomes da nuvem.
