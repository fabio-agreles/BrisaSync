# Auditoria de UI/UX — BrisaSync 1.2.0-rc.4

Data: 07/12/2026 · Commit auditado: `b8e81e5` · Modo: somente leitura (nenhum arquivo do projeto foi alterado)

---

## 1. Resumo executivo

O BrisaSync tem uma interface **coesa, calma e claramente superior à média de apps utilitários de código aberto**. A identidade (fundo azulado, um só acento índigo→violeta, cantos generosos, sombras difusas) é reconhecível e consistente nas telas vistas. A navegação é enxuta (7 telas, atalhos 1–7, paleta Ctrl K), os modais têm foco preso e devolvido, e quase todo botão só de ícone tem `aria-label`.

O que impede o salto de "bom" para "profissional e confiável":

1. **Bug de comunicação de estado (P0):** com erro em alguma pasta, o banner principal da Visão geral continua **verde** (classe `idle`), com título "Uma pasta com erro". A cor diz "tudo certo" no ponto onde o produto promete que "o status fica claro de longe".
2. **Contraste dos selos de estado no tema claro abaixo do AA** (2,6:1 a 4,1:1; o texto tem 11 px). O próprio DESIGN.md já diagnostica o problema ("The Ink Rule") e as variáveis `-ink` que o documento descreve **não existem no CSS**.
3. **Vocabulário técnico na superfície** (`rclone conectado`, `bisync`, `..path1`/`..path2`) contradiz o princípio nº 2 do PRODUCT.md (ninguém precisa saber o que é rclone).
4. **Erros que somem em 4,2 s** (toasts de erro com `role="status"`) e erros do motor mostrados como texto cru truncado em 46 caracteres.
5. **Design system documentado ≠ implementado:** 15 tamanhos de fonte, ~20 valores de raio, ≥150 `style={{…}}` inline, e o banner principal viola duas regras do próprio DESIGN.md.

**Veredito:** não precisa de redesign. São refinamentos pontuais, a maioria de baixo esforço. Classificação de maturidade: **Pré-RC** (a versão já se chama rc.4, mas há 1 P0 e 5 P1 que eu corrigiria antes de chamar de RC). Nota geral nos critérios avaliados: **6,8/10**. Pontuação pelo rubric técnico do Impeccable: **13/20 (Aceitável)**.

> **Limite importante:** não consegui executar o app. As conclusões visuais vêm das 9 capturas reais em modo demonstração (`app/docs/previews/`, 1240×900 @2x, geradas em 06/12). Elas **não mostram a tela "Lixeira"** que existe no código (7 telas; as capturas mostram 6), então estão defasadas em relação ao rc.4. Tudo o que é visual abaixo está marcado como *visto* (captura), *código* (lido no fonte) ou *a testar*.

---

## 2. Metodologia

- **Projeto:** leitura de `CLAUDE.md`, `PRODUCT.md`, `DESIGN.md`, `app/package.json`, `styles.css` (2.535 linhas, métricas por script), `Modal`, `Sidebar`, `TopBar`, `Toasts`, `OnboardingModal`, `Dashboard`, `Folders`, `Conflicts` (trechos), `Settings`, `navegacao.ts`, `App.tsx` (trechos). Não li `Files.tsx`, `Activity.tsx`, `Trash.tsx`, `AbaContas.tsx`, `AddAccountModal.tsx` e o backend Rust além de grep pontual.
- **Graphify:** o CLI `graphify` não existe no shell do computador. Usei apenas o cabeçalho do `GRAPH_REPORT.md` (grafo gerado do commit `b8e81e5`, igual ao HEAD, portanto atual). Consultas `query/path/explain` **não foram feitas**.
- **Visual:** 9 capturas (Visão geral claro e escuro, Pastas, Conflitos, Ajustes, Adicionar pasta, Atividade, Arquivos, Paleta). Não vi: Lixeira, Contas, Avançado, onboarding, bandeja, notificações, estados de erro/vazio reais, Dropbox/Nextcloud.
- **Números:** contrastes WCAG calculados por script a partir dos tokens do CSS; contagens por `grep`.
- **Não executado de propósito:** `impeccable context`/`detect` (o launcher pode baixar binário dentro da pasta da skill; o detector não roda em Tauri/WebKitGTK de qualquer forma), `graphify update`, testes, build.
- **Fora do projeto:** clonei as 4 coleções de skills do GitHub em diretório temporário da nuvem (nada gravado na sua pasta).

## 3. Skills utilizadas e contribuições

Só a `impeccable` está instalada no projeto (`.claude/skills/impeccable`). As demais coleções eu li direto do GitHub.

| Skill | Efetivamente usada? | Contribuição |
|---|---|---|
| **impeccable** (`audit.md`, modo *Operate*) | Sim | Estrutura do relatório (5 dimensões 0–4), regras de contraste/foco/reduced-motion ("flag a global 0.01ms kill"), toque ≥24 px (WCAG 2.5.8), leitura de PRODUCT.md/DESIGN.md como "verdade" do projeto. |
| **emilkowalski/review-animations** e **emil-design-eng** | Sim (§12) | Régua de motion: frequência × animação, `ease` nativo fraco, `ease-out` custom, GPU-only, reduced-motion "mais gentil, não zero", `backdrop-filter`. |
| **nextlevelbuilder/ui-ux-pro-max** | Parcial | Só a tabela de prioridades (acessibilidade > toque > performance > …) e anti-padrões (ícone sem rótulo, raw hex, placeholder como rótulo). **Não rodei o script de busca** (110 estilos/paletas de web/landing não se aplicam a um utilitário). |
| **anthropics/frontend-design** | Parcial | Apenas os alertas contra "tells" de UI genérica (rótulos em caixa alta, estruturas decorativas, entrada animada em tudo). Pouco aplicável: foi escrita para construir, não auditar. |
| **Leonxlnx/taste-skill** | Não aplicada | É voltada a *sites institucionais/landing* (hero, fotos, seções por tela). Conflita com "app utilitário"; li só o cabeçalho e **descartei** conforme a regra de prioridade (usabilidade > identidade). |

Conflitos resolvidos pela ordem pedida: p.ex. as skills incentivam um "momento marcante" no hero; no BrisaSync, que é usado de vez em quando para checar status, prevaleceu a clareza (§5, P0-1 e P2-3).

---

## 4. Diagnóstico geral

| Aspecto | Leitura |
|---|---|
| Stack | Tauri 2 (Rust) + React 19 + Vite, **um único `styles.css`** de 2.535 linhas, sem Tailwind/CSS-in-JS. Sem biblioteca de componentes: `Modal`, `Icons`, `Toasts`, `CommandPalette` próprios. |
| Navegação | Barra lateral fixa de 248 px, 7 telas (`navegacao.ts`), `aria-current`, atalhos 1–7, paleta Ctrl K. |
| Tokens | Cores e sombras em variáveis (`:root` + `[data-theme=dark]`). **Não há** tokens de tipografia, raio (só 3), espaçamento nem as variáveis `-ink`. |
| Temas | Claro/escuro/sistema; mesmos papéis de cor. |
| Responsivo | Breakpoints 1120/900/820/560 px. App desktop: adequado. |
| Testes | Vitest + Testing Library (smoke de telas, modal, toasts). Sem teste visual/contraste. |

## 5. Pontos positivos

- **Identidade e restrição de cor:** um acento, estados em pares "cor + fundo suave", o banner/botão/interruptor como únicos pontos fortes. Visto nas capturas.
- **Modal exemplar** (`Modal.tsx`): portal, `role=dialog`, `aria-modal`, Esc, foco preso (Tab/Shift+Tab), foco devolvido ao gatilho.
- **Rótulos acessíveis incluídos nos botões de ícone da linha de pasta** (`aria-label` contextual com o nome da pasta, `role="switch"` + `aria-checked`).
- **Prevenção de perda de dados:** confirmação ao remover pasta (explica que nada é apagado), ao esvaziar lixeira, ao remover conta (avisa sobre pastas e sobre outros programas que usam o remote), resolução de conflito "lado a lado" com cópia descartada indo para a lixeira.
- **Copy honesta e útil** em vários pontos ("Nada é sobrescrito sem você ver", "A pasta local não será apagada").
- **Paleta de comandos** com atalhos visíveis; **tema claro/escuro** em 1 clique na barra superior.
- **Estados com ícone + texto** (não só cor) no hero, nos selos e na Atividade.
- **Tema escuro bem construído** em superfícies/texto: acento 6,97:1 sobre o fundo, `muted` 6,52:1 sobre a superfície.

---

## 6. Problemas identificados (fichas P0–P1)

### P0-1 · Banner da Visão geral fica verde quando há erro
- **Tela/arquivo:** Visão geral · `app/src/views/Dashboard.tsx:97` (`const heroClass = snapshot.paused ? "paused" : sincronizando ? "" : "idle"`); `styles.css:608-632` (só existem `.hero`, `.hero.idle`, `.hero.paused`).
- **Evidência (código):** `estadoGeral` devolve `"erro"` e o título mostra "Uma pasta com erro" com ícone de alerta (linhas 98–105/130), mas a classe cai em `idle` = gradiente verde. A barra superior (`TopBar`) trata `erro` corretamente, então as duas peças se contradizem.
- **Impacto visual/UX:** a maior área colorida do app sinaliza "ok" durante uma falha. Em `idle` também aparece "Sincronizar agora" como ação principal em vez de levar ao erro.
- **Recomendação:** criar `.hero.error` (tom vermelho/âmbar sóbrio, ver P1-1) e ligar `geral === "erro"` a ele; o botão primário do banner vira "Ver o problema" (abre Pastas).
- **Justificativa:** estados distintos (§8 do pedido); Soft Pair Rule do DESIGN.md.
- **Skill/princípio:** impeccable (Operate: estado legível de longe).
- **Esforço:** baixo (≈1 h). **Risco de regressão:** baixo (testes de Dashboard).
- **Aceite:** com `profile.lastError`, banner e selo da barra superior têm o mesmo tom e o mesmo texto; teste de snapshot cobre `idle`, `paused`, `error`, `busy`.
- **Categoria:** Correção.

### P1-1 · Banner de estado em preenchimento cheio com texto branco (contraste e contra o DESIGN.md)
- **Arquivo:** `styles.css:608-632, 396-401, 660-685`.
- **Evidência (cálculo):** branco sobre o degradê verde `idle` (#0f8f4e → #3ccf7a): **4,15 → 2,02:1**; sobre o âmbar `paused` (#a86b00 → #e0a428): **4,40 → 2,21:1**; no azul `busy`: 5,81 → 4,23:1. Subtítulo a 85 % e rótulos a 70 % de branco ficam ainda piores. O tema escuro **reutiliza o mesmo verde** (visto na captura escura), sem variante.
- **Viola o DESIGN.md:** *Soft Pair Rule* ("nunca fundo de estado cheio com texto branco") e *One Gradient Rule* (degradê só em botão principal, interruptor e marcador de página). O banner usa 3 degradês diferentes, e as barras de progresso também usam degradê (visto).
- **Impacto:** texto principal ilegível na ponta clara (≈2:1), principalmente em telas de baixa qualidade; no escuro, o elemento mais claro e saturado da tela.
- **Recomendação:** banner em superfície neutra (Papel) com faixa/ícone na cor de estado e título em Tinta, **ou** manter preenchimento mas escurecer o fim do degradê para ≥4,5:1 em todo o gradiente e criar variante escura mais contida. Preferência: neutro + ícone colorido (menos "gritante", coerente com "quando está tudo bem, a interface praticamente some").
- **Skill:** impeccable (contraste), DESIGN.md. **Esforço:** médio. **Risco:** médio (é a tela mais vista; refazer capturas/site).
- **Aceite:** todo texto do banner ≥4,5:1 (≥3:1 só para ≥18,66 px bold) em claro e escuro; banner não contém mais que o degradê da marca.
- **Categoria:** Refinamento visual / Acessibilidade.

### P1-2 · Selos e links coloridos sem contraste AA no tema claro
- **Arquivo:** `styles.css:1238-1272` (`.badge.*`), `a { color: var(--accent) }`, `.nav-item.active`.
- **Evidência (cálculo, 11 px peso 600):** `ok` sobre `ok-soft` **3,02:1**; `warn` **2,60:1**; `danger` **3,58:1**; `info`/accent **3,82:1**; `muted` sobre `surface-3` **4,14:1**. Accent como texto sobre o fundo: 3,98:1. Visto nas capturas: "sincronizando", "conectada", "2 enviados · 1 baixado…" (Atividade).
- **O DESIGN.md já diz isso** (The Ink Rule: "corrigir lá também") e lista `accent-ink #3d58d6` (5,41:1), `ok-ink`, `warn-ink`, `danger-ink`, `muted-ink`. **Nenhuma dessas variáveis existe em `styles.css`** (grep vazio).
- **Recomendação:** criar as variáveis `-ink` nos dois temas e aplicá-las a texto de selo/link/item ativo/ contador. Usar a cor cheia só em ícone, ponto e preenchimento.
- **Esforço:** baixo (≈2 h). **Risco:** baixo (só cor). **Aceite:** script de contraste (ver checklist) passa ≥4,5:1 para todo par texto/fundo de selo em ambos os temas.
- **Categoria:** Acessibilidade / Padronização.

### P1-3 · Jargão técnico na interface principal
- **Evidências:** `Sidebar.tsx` (cartão fixo "rclone conectado / versão…" ou "Instale o rclone para sincronizar de verdade"); `Conflicts.tsx:94-100` ("O bisync guarda as duas versões com os sufixos `..path1` e `..path2`" e caminhos `…docx..path1` em mono no cartão); `Folders.tsx` rodapé ("O modo **bisync** compara…"); `Dashboard`/`AbaContas`: "credenciais… do rclone". Visto em Conflitos e Pastas.
- **Impacto:** contradiz PRODUCT.md (princípio 2) e confunde o público leigo; ocupa a barra lateral o tempo todo com informação que só importa se algo falhar.
- **Recomendação:** (a) cartão "rclone conectado" some quando está ok e vira alerta só em falha ("O motor de sincronização não foi encontrado"); versão e "rclone" vão para Sobre/Avançado; (b) trocar a linha de Conflitos por "Mantivemos as duas versões. Escolha qual fica."; caminhos `..path1/2` só em "Detalhes técnicos" recolhido; (c) rodapé de Pastas → uma frase sem a palavra bisync (ou remover).
- **Esforço:** baixo (texto + i18n PT/EN). **Risco:** baixo; checar `i18n:check` e testes que busquem esses textos.
- **Aceite:** busca por `rclone|bisync|path1|path2` na UI principal (fora de Ajustes › Avançado e Sobre) retorna zero.
- **Categoria:** Simplificação / Melhoria de UX.

### P1-4 · Toasts de erro desaparecem sozinhos e não são anunciados como erro
- **Arquivo:** `App.tsx:111-117` (remoção em 4.200 ms para todos os tipos), `Toasts.tsx:23` (`role="status" aria-live="polite"` para todos), `Toasts.tsx` (sem pausa por hover/foco).
- **Impacto:** falha de envio/autenticação pode passar despercebida se o usuário olhar para o lado; leitor de tela anuncia erro como mensagem educada. WCAG 2.2.1 (tempo ajustável) e 4.1.3 (mensagens de status).
- **Recomendação:** erros persistem até serem dispensados (ou ≥10 s com pausa ao passar o mouse/foco), contêiner separado `role="alert"` para `kind: error`; erros relevantes também entram em Atividade (já entram em parte).
- **Esforço:** baixo. **Risco:** baixo. **Aceite:** toast de erro permanece após 10 s; pausa em hover/foco; teste em `Toasts` cobre `role=alert`.
- **Categoria:** Acessibilidade / Melhoria de UX.

### P1-5 · Erros do motor aparecem crus e truncados
- **Arquivo:** `Folders.tsx:13-17` (`resumoDoErro` corta em 46 caracteres; o comentário admite mensagens tipo "bisync aborted") e botão-selo com `title` longo (~139-160).
- **Evidência:** o texto completo só existe em tooltip (inacessível por toque/teclado). Um mesmo elemento é **status e ação** (clicar = ressincronizar ou decidir exclusões) sem rótulo visível de ação.
- **Impacto:** o usuário leigo vê "bisync abor…" sem saber o que fazer (§7: "o que fazer para resolver"). *A tradução de erros no backend não foi verificada: pode já existir em Rust. A testar.*
- **Recomendação:** mapear as ~8 causas comuns (sem internet, token expirado, cota, lado vazio, conflito, arquivo bloqueado, proxy, permissão) para mensagem + ação ("Entrar de novo", "Tentar agora"); selo mostra a frase curta, e um botão claro "Resolver…" abre um painel com explicação, ação recomendada e "Detalhes técnicos" copiáveis.
- **Esforço:** médio. **Risco:** médio (backend + i18n). **Aceite:** para cada causa mapeada existe texto PT/EN, ação e teste; nenhum erro é exibido só em `title`.
- **Categoria:** Melhoria de UX.

### P1-6 · Documentação do design system não corresponde ao código
- **Evidência:** DESIGN.md descreve `accent-ink`, `cta-from/to`, `rounded.{control,md,banner,brand}`, `spacing.*` — nada disso é variável CSS (só `--radius-sm/--radius/--radius-lg`). Medido em `styles.css`: **15 tamanhos de fonte** (10, 10.5 ×10, 11 ×9, 11.5 ×18, 12 ×9, 12.5 ×22, 13 ×9, 13.5, 14, 14.5, 15, 16, 20, 21, 25 px) contra 6 níveis documentados; **~20 valores de `border-radius`** (5, 6, 7, 8, 9, 10, 11, 12, 14, 15, 16, 18, 20, 22, 99, 999…) contra 9 documentados; **24 hex fora do `:root`** (14 legítimos de marcas de nuvem, o resto são cores de estado/hero soltas e `.badge-beta` fixa); **≥154 `style={{…}}`** em 12+ componentes (Dashboard 28, Folders 24, AbaContas 20, AvancadoDropbox 14…), inclusive repetindo estilos de `.badge` dentro de `Folders.tsx`.
- **Impacto:** a próxima tela nova repete a deriva; o DESIGN.md serve como engano. Faz diferença no código mais do que na tela hoje, mas é o que separa "aparência boa" de "sistema".
- **Recomendação:** (1) criar tokens `--fs-*`, `--radius-*`, `--space-*` e `--ink-*`; (2) convergir os 15 tamanhos para ~7 (11, 12, 13, 14, 16, 20, 25) e os raios para 6/9/11/14/20/pílula; (3) mover estilos inline repetidos para classes (`.stack`, `.muted-sm`, `.badge-btn`); (4) atualizar DESIGN.md para refletir o que existe (ou o contrário).
- **Esforço:** médio-alto, fazer em PRs pequenos. **Risco:** médio (mudança de 0,5–1 px visível em tudo). **Aceite:** `grep` não encontra `font-size` fora da escala nem `border-radius` fora dos tokens; DESIGN.md e CSS conferem; capturas antes/depois sem diferença perceptível além do intencional.
- **Categoria:** Padronização.

---

## 7. Tabela consolidada dos demais problemas (P2–P3) e dos P0–P1

Colunas de aceite resumidas ao essencial; arquivo/linha quando identificável. "Verificar" = não confirmado sem executar o app.

| ID | Pri | Tela/arquivo | Problema e evidência | Recomendação | Categoria | Skill | Esforço / Risco |
|---|---|---|---|---|---|---|---|
| P0-1 | P0 | Dashboard.tsx:97 | Banner verde em erro | `.hero.error` + ação "Ver o problema" | Correção | impeccable | B / B |
| P1-1 | P1 | styles.css:608 | Texto branco em fundo de estado, 2,0–4,2:1; escuro sem variante | Banner neutro + ícone colorido | Refinamento | impeccable | M / M |
| P1-2 | P1 | styles.css:1238 | Selos 2,6–4,1:1; tokens `-ink` inexistentes | Criar e aplicar `-ink` | Acessibilidade | impeccable | B / B |
| P1-3 | P1 | Sidebar, Conflicts:94, Folders | rclone/bisync/path1 na UI | Esconder; "Detalhes técnicos" | Simplificação | PRODUCT.md | B / B |
| P1-4 | P1 | App.tsx:111, Toasts:23 | Erro some em 4,2 s; `role=status` | Persistir + `role=alert` | Acessibilidade | impeccable | B / B |
| P1-5 | P1 | Folders.tsx:13 | Erro truncado em 46 car.; ação escondida em tooltip | Mapear causas + painel "Resolver" | UX | impeccable | M / M |
| P1-6 | P1 | styles.css, DESIGN.md | 15 fontes, ~20 raios, ≥154 inline; doc ≠ código | Tokens + consolidar | Padronização | ui-ux-pro-max | M-A / M |
| P2-1 | P2 | Conflitos (visto) | **"Manter a minha" é o botão primário** (empurra para sobrescrever a nuvem); rótulos assimétricos "da nuvem / a minha"; sem prévia/abrir arquivos lado a lado | Nenhum botão primário até escolher; rótulos "Manter versão da nuvem / deste computador / as duas"; mostrar quem é mais novo/maior (já há tamanho e hora) | UX | impeccable | B / B |
| P2-2 | P2 | Visão geral (visto) | **Redundância:** "Contas" e "Armazenamento" repetem as mesmas contas; "Na fila" vazio ocupa ~450 px dizendo "Nada para transferir" logo abaixo de "Tudo em dia"; "conectada" repetido por conta; zeros em Velocidade/Transferido em estado ocioso | Fundir Contas+Armazenamento num cartão; mostrar "conectada" só como exceção; ocultar Na fila e estatísticas quando ocioso | Simplificação | impeccable | M / B |
| P2-3 | P2 | Dashboard/hero | `backdrop-filter: blur` em botões do banner e overlays (5 usos); `on-hero` translúcido sobre gradiente varia de contraste | Remover blur dos botões; manter só no overlay (testar em WebKitGTK) | Refinamento/Perf | emil | B / B |
| P2-4 | P2 | Pastas (visto), Folders.tsx ~203 | **Linha com 6 controles** (subpastas, abrir, select, ressincronizar, interruptor, lixeira); o ícone "camadas" da barra lateral (Pastas) é reutilizado para "Escolher subpastas"; `select` nativo "Padrão" com seta do SO | Deixar visíveis interruptor + "Sincronizar"; resto em menu "⋯"; ícone próprio para subpastas; mover intervalo para um detalhe da pasta | UX/Simplificação | impeccable | M / M |
| P2-5 | P2 | Pastas/Arquivos/Adicionar pasta (visto) | `select` nativos com seta do SO divergem do resto do visual e variam entre GTK/Windows; *verificar render no WebKitGTK* | Componente `Select` próprio ou estilo `appearance: none` + chevron | Padronização | ui-ux-pro-max | M / M |
| P2-6 | P2 | App.tsx:489, paleta | **Atalhos de tecla única 1–7** sem opção de desligar (WCAG 2.1.4); só ativos fora de campos de texto | Exigir Alt+número ou oferecer desligar em Ajustes; manter Ctrl K | Acessibilidade | impeccable | B / B |
| P2-7 | P2 | Dashboard.tsx ~158 | Menu "Pausar por…" com `role=menu` mas **sem setas/Home/End** e sem `aria-haspopup`; item ativo não recebe foco | Foco no 1º item ao abrir, setas, fechar devolve foco | Acessibilidade | impeccable | B / B |
| P2-8 | P2 | styles.css:2528 | Reduced motion com "kill global" de 0,001 ms **e** bloco específico duplicado (2358) | Remover o global; manter só animações contínuas desligadas, fades curtos permanecem | Acessibilidade | impeccable/emil | B / B |
| P2-9 | P2 | styles.css | 27 transições em `ease` genérico, 4 em `ease-in-out`; barras animam `width` (0,4–0,5 s); sem curva própria | Duas curvas (`--ease-out` p/ entrada, `--ease` p/ hover); barras com `transform: scaleX` | Microinteração/Perf | emil | B / B |
| P2-10 | P2 | Barra lateral, Atividade | Rótulos em caixa alta com tracking (NAVEGAÇÃO, HOJE, NA NUVEM, VELOCIDADE…) em 11 px | Manter só onde agrupa de verdade (Atividade); remover "NAVEGAÇÃO" (7 itens não precisam de título) | Simplificação | frontend-design | B / B |
| P2-11 | P2 | Ajustes (visto) | Abas e **filtros da Atividade usam a mesma pílula**, mas significam coisas diferentes (navegar × filtrar); cartões de duas colunas com alturas desiguais; "Contas e Avançado" mistura conceitos | Abas sublinhadas (ou segmentadas) distintas dos chips de filtro; separar "Contas" de "Avançado" | Padronização/UX | impeccable | M / B |
| P2-12 | P2 | Atividade (visto) | Linha com 3 cores de mini-selos ("2 enviados" azul, "1 baixado" verde, "1 apagado na nuvem" vermelho) + ícone colorido + selo de hora: cor demais para informação secundária; "apagado na nuvem" em **vermelho** sugere erro | Texto neutro com contagem ("2 enviados · 1 baixado · 1 apagado"); vermelho só para erro real | Simplificação | impeccable | B / B |
| P2-13 | P2 | Tipografia (DESIGN.md) | **Inter não é embutida**; no Linux cai em Cantarell (métrica diferente), no Windows em Segoe UI; capturas usam Inter | Embutir Inter variável (woff2 ≈100 KB) ou assumir a fonte do sistema e ajustar a escala; *a testar* nos 3 ambientes | Padronização | impeccable | B / M |
| P2-14 | P2 | Tipografia | Texto utilitário em **10,5–11,5 px** (~37 ocorrências de 10,5/11/11,5); mínimo recomendado 12 px | Piso de 12 px para texto legível; 11 só para contadores | Acessibilidade | ui-ux-pro-max | B / M |
| P2-15 | P2 | Barra superior | Pílula de status e botão "Buscar" têm a mesma aparência; "Ctrl K" fixo (ok para Linux/Windows) | Pílula com tom de estado (só ponto de cor muda hoje); `Ctrl K` só | Refinamento | impeccable | B / B |
| P2-16 | P2 | Visão geral (visto) | Alinhamento: ponto + "conectada" desalinhado entre linhas (~11 px, depende do texto à esquerda); e-mail truncado com "…" havendo largura livre | Coluna de status com largura fixa/alinhada à direita | Padronização | impeccable | B / B |
| P2-17 | P2 | Arquivos (visto) | Breadcrumb "Início" sem aparência de link; coluna de ações vazia à direita; pastas sem checkbox (assimetria) | Breadcrumb clicável com `/`; ações por linha no hover/foco | UX | impeccable | B / B |
| P3-1 | P3 | styles.css:145 | `.badge-beta` com hex fixos (#fde68a/#92400e) | Tokenizar | Padronização | ui-ux-pro-max | B / B |
| P3-2 | P3 | Onboarding | 2 passos com cartões coloridos e estilo inline (11 `style={{}}`); passo 2 "apagado" com opacidade 0,75 | Mover para classes; texto "sincronização bidirecional" → "manter igual nos dois lados" | Padronização | impeccable | B / B |
| P3-3 | P3 | Sombras | Cartões com sombra difusa **e** borda de 1 px; algumas listas (Atividade) empilham cartões com sombra por grupo | Borda **ou** sombra nos cartões de lista; manter sombra só no que flutua | Refinamento | impeccable | B / B |

*Esforço: B = baixo, M = médio, A = alto. Risco de regressão: B/M/A. Critérios de aceite completos para os itens P2/P3 seguem o padrão "grep/captura antes e depois sem diferença não intencional + teste existente passando"; os mensuráveis estão no §16 (checklist).*

Contagem: **P0: 1 · P1: 6 · P2: 17 · P3: 3.**

---

## 8. Análise individual das telas

*(V = visto em captura · C = lido no código · T = a testar)*

| Tela | O que funciona | Problemas |
|---|---|---|
| **Visão geral** (V,C) | Hierarquia clara: estado → fila → contas → atividade. Fila com percentual e ETA. Pausar por tempo. | P0-1, P1-1, P2-2, P2-3, P2-7, P2-16. 5 cartões + banner na mesma tela. |
| **Arquivos** (V) | Navegador simples, "Enviar", aviso correto de que não substitui uma pasta de sincronização. | P2-5, P2-17. |
| **Pastas** (V,C) | Linha legível (provedor, nome, caminho, estado). Confirmação de remoção honesta. | P1-3 (rodapé), P1-5, P2-4, P2-5. |
| **Atividade** (V) | Agrupamento por dia, filtros com contagem, busca. | P2-11, P2-12, P2-10. |
| **Conflitos** (V,C) | Comparação lado a lado (nuvem × computador) é um acerto. | P1-3, P2-1. |
| **Lixeira** (C) | Confirmação ao esvaziar; contagem na barra lateral. | Não vista renderizada. T. |
| **Ajustes** (V,C) | Linhas "rótulo + descrição + controle" limpas; opção de fechar vs. bandeja bem explicada. | P2-11. Aba "Contas e Avançado" não vista (Avançado Dropbox 246 linhas e 14 estilos inline: C). |
| **Adicionar pasta** (V,C) | Seletor de pasta na nuvem navegável, dica "A pasta é criada se não existir". | P2-5 (select), texto "vazio = raiz da conta" repetido em placeholder e dica. |
| **Paleta** (V) | Atalhos visíveis, agrupada. | Mostra 6 itens (defasada: o código tem 7). |
| **Onboarding** (C) | Dois passos objetivos, "Configurar depois". | P3-2. |
| **Bandeja, notificações, diálogos nativos, Dropbox/Nextcloud, estados de carregamento e erro** | — | **Não avaliados** (sem acesso ao app em execução). |

## 9. Inconsistências do design system

1. **Banner principal contra a própria regra do degradê** (3 gradientes, barras com degradê) — P1-1.
2. **Tokens documentados inexistentes** (`-ink`, `cta-*`, `rounded.*`, `spacing.*`) — P1-2, P1-6.
3. **Tipografia fora de escala:** 15 tamanhos, 0,5 px de diferença entre vários (11/11,5/12/12,5/13/13,5).
4. **Raios:** `border-radius` de 5 a 22 px sem relação com os tokens `--radius-sm/--radius/--radius-lg`.
5. **Controles nativos × customizados:** `select` com seta do SO ao lado de interruptores e botões customizados.
6. **Pílula com 2 significados** (abas × filtros) e **ícone com 2 significados** ("camadas": Pastas × subpastas).
7. **Estilos duplicados em JSX** (`Folders.tsx` repete as propriedades do `.badge` num botão; ≥154 inline no total).
8. **Cores soltas:** `#24304a` (texto do botão `.light`), `#9aa3b2`, `#6b7280` e `#8b5cf6` fora de tokens.

## 10. Análise de UX

**Iniciante:** o app responde bem às perguntas "está ok?", "o que mudou?" e "quanto falta?". Falha nas perguntas "o que é isso?" (rclone/bisync) e "e agora, o que faço?" (erros truncados, P1-3/P1-5). **Experiente:** paleta, atalhos e pausa por tempo são ótimos; a linha de pasta com 6 controles (P2-4) é densa. **Descoberta:** Lixeira e subpastas ignoradas são fáceis de achar; "ressincronizar" só existe clicando no selo de erro (ação escondida em selo).

| Pergunta do pedido | Resposta (V/C) |
|---|---|
| Qual conta está conectada? | Sim (Visão geral › Contas; e-mail truncado) |
| Qual provedor? | Sim, pelo ícone colorido + nome no seletor |
| Quais pastas? | Sim (Pastas; Visão geral lista só as primeiras) |
| Ativa/pausada/concluída? | Sim no banner; **exceto erro (P0-1)** |
| Última sincronização? | Sim ("Última verificação há 6 min" só em estado ocioso; em outros estados não aparece) |
| Existe erro? | Pílula da barra superior sim; banner não |
| O que fazer? | Parcial (P1-5) |

Estados cobertos no código (`estadoDaPasta`): sincronizando, erro, desativada, primeira, ressincronizar, em dia; banner: pausado/sincronizando/erro/ocioso. **Não encontrei estados distintos** para "sem internet", "token expirado", "preparando/analisando" ou "serviço em segundo plano" **na interface**; podem existir como texto do erro (ver P1-5; *a testar*).

**Ações destrutivas:** bem tratadas (remover pasta, conta, esvaziar lixeira, exclusões em massa). Pontos a rever: "Manter a minha/da nuvem" **têm** modal de confirmação (corrigido após leitura do `Conflicts.tsx`); o risco era só o botão primário destacar "a minha" (P2-1); desativar pasta é imediato e reversível (ok).

## 11. Acessibilidade (WCAG 2.2 AA)

**Comprovado (código/cálculo):**
- Contraste de selos/links no claro < 4,5:1 (P1-2); banner (P1-1).
- Erros em toast que somem e anunciados como `status` (P1-4).
- Atalhos de tecla única (P2-6); menu sem teclado completo (P2-7).
- Texto de 10,5–11,5 px em ~37 declarações (P2-14).
- `outline: none` em `.input`, `.search-field input`, `.palette-input input`: o campo `.input` compensa com borda accent (4,34:1 sobre branco) + anel, o que **passa**; os dois de busca dependem do contêiner (T).

**Bom:** `aria-label` contextual nos controles de linha, `aria-current`, `role=switch/tab/tabpanel/dialog`, foco preso em modal, `Fechar`/`Dispensar` rotulados, estados com ícone e texto, alvos de 28 px (≥24 px = passa o 2.5.8 AA; abaixo dos 44 px recomendados para toque, irrelevante em desktop).
**A testar (não comprovado):** leitor de tela (Orca/NVDA), ordem de foco nas abas (setas?), escala de interface a 125/150/200 %, foco visível em `.switch`/`.chip`, alto contraste do Windows/GTK, `forced-colors`, WebKitGTK × WebView2.

## 12. Temas claro e escuro

- **Claro:** neutros ótimos; problemas só nos selos e no banner (P1-1/P1-2).
- **Escuro:** tokens bem escolhidos (acento 6,97:1, `muted` 6,52:1, `ok-soft` legível — visto). **Problema:** o banner não tem variante escura (verde saturado #3ccf7a domina a tela, texto branco 2:1), o que não aparece no claro. `box-shadow` do cartão (85 %) é ok.
- **Não medidos:** contraste de todos os pares escuros, `warn` sobre `warn-soft` escuro, foco no escuro.
- **Integração com SO:** "Sistema" existe em Ajustes; não verificado o comportamento ao trocar o tema do SO com o app aberto nem a barra de título (GTK/Windows).

## 13. Animações e microinterações

Régua: Emil (frequência × movimento, curvas, GPU-only) + impeccable (reduced-motion).

**Bom:** durações de 120–200 ms; `.btn:active` com afundamento; entrada de modal `pop` com 8 px/0,99 (sem `scale(0)`); `rise` de 6 px na troca de tela; spinner só durante a sincronização; progresso indeterminado com `shimmer` funcional.
**Ajustar:** 27 `ease` nativos (fraco) e nenhuma curva própria; barras de progresso animam `width` (0,4–0,5 s); `backdrop-filter` ×5; reduced-motion com "kill global" (P2-8/9/3). Nenhuma animação nova é necessária; **uma só** vale: transição suave (≤150 ms, `opacity`) do selo/banner ao mudar de estado, para que a mudança de "sincronizando" → "tudo em dia" seja percebida sem texto novo.
**Não recomendo:** animar a troca de telas além do `rise` atual, nem hover/entradas decorativas.

## 14. Comparação com referências (conceitual)

- **Insync / Dropbox / OneDrive / Google Drive desktop:** a maioria vive na bandeja com um painel pequeno de estado. O BrisaSync vai além (janela completa, conflitos lado a lado, lixeira), o que é um diferencial, mas **herda o risco de mostrar demais**: a Visão geral concorre com a clareza de um popover de bandeja.
- **Nextcloud Desktop:** expõe jargão e opções demais; o BrisaSync está bem à frente em linguagem.
- **Syncthing:** painel de nós/rótulos técnicos; o BrisaSync deve manter distância desse vocabulário (daí P1-3).
- **Oportunidade própria:** "status de longe" (cor + palavra únicos), erros com **ação única**, e conflitos explicados em português. Sem copiar identidade visual de ninguém.

---

## 15. Notas por categoria (0–10)

| Critério | Nota | Justificativa (evidência) |
|---|---|---|
| Identidade visual | **7,5** | Acento único, logo preservada, tom calmo (V). Descontada: banner de 3 degradês e verde saturado. |
| Consistência visual | **6,5** | Cartões, linhas e botões coerentes (V); 15 fontes, ~20 raios, selects nativos, pílula polissêmica. |
| Hierarquia da informação | **7,0** | Títulos/subtítulos claros; Visão geral com 5 cartões e redundâncias (P2-2). |
| Tipografia | **6,5** | Uma família, peso > tamanho; mas Inter não embutida e 10,5–11,5 px em excesso. |
| Paleta | **7,0** | Boa e contida; contraste dos estados no claro (P1-2). |
| Espaçamentos e alinhamentos | **7,0** | Ritmo regular (V); sem escala em tokens; pequenos desalinhamentos. |
| Design system | **5,5** | DESIGN.md excelente como texto, **desatualizado** em relação ao CSS; inline demais. |
| Navegação | **8,0** | 7 telas, rótulos claros, atalhos, paleta. |
| Usabilidade | **7,0** | Fluxos principais simples; jargão e ações escondidas em selo. |
| Acessibilidade | **6,0** | Base técnica boa (modal, rótulos); falhas de contraste, toasts, atalhos. **Parcialmente testado.** |
| Temas claro e escuro | **7,0** | Ambos completos; escuro mais coeso; banner sem variante escura. |
| Animações e microinterações | **6,5** | Funcionais e sóbrias; curvas/props a ajustar. Avaliado só por código. |
| Feedback operacional | **7,0** | Banner, pílula, toasts, Atividade; o P0 pesa. |
| Tratamento de erros | **5,5** | Mensagens truncadas, ação escondida; *backend não verificado* (nota provisória). |
| Integração desktop | **Não avaliado** | Sem executar: bandeja, Wayland/X11, KDE/GNOME, notificações, seletores nativos, HiDPI. |
| Qualidade visual geral | **7,5** | Acima da média para o segmento (V). |
| Maturidade profissional | **7,0** | Acabamento forte; bugs de estado e jargão ainda perceptíveis. |
| **Nota geral (16 critérios avaliados)** | **6,8** | Média simples; sobe a ~8 com a Etapa 1 e 2 concluídas. |

**Rubric Impeccable (0–4 por dimensão):** Acessibilidade 2 · Performance 3 (sem medir) · Tema 3 · Responsivo 3 · Integridade de implementação 2 = **13/20 — Aceitável**.

## 16. Melhorias de baixo esforço e alto impacto

1. `.hero.error` + botão "Ver o problema" (P0-1).
2. Variáveis `-ink` e aplicação aos selos/links (P1-2).
3. Esconder "rclone conectado" quando ok; reescrever as 3 frases com jargão (P1-3).
4. Erro em toast persistente com `role=alert` (P1-4).
5. Botão "Manter a minha" sem destaque de primário (P2-1).
6. Ocultar "Na fila" e estatísticas zeradas no estado ocioso (P2-2).
7. Remover o kill global de reduced-motion (P2-8).
8. Texto neutro (sem 3 cores) nas contagens de Atividade (P2-12).
9. Remover o título "NAVEGAÇÃO" (P2-10).

## 17. Plano de implementação por etapas (para sua aprovação)

### Antes da RC — Etapas 1 e 2 (+ itens críticos da 4)

**Etapa 1 · Correções necessárias para a RC**
- *Objetivo:* nenhum estado contradiz outro; erro nunca parece sucesso.
- *Melhorias:* P0-1, P1-4, P1-3 (texto), P2-1 (primário no conflito).
- *Afeta:* `Dashboard.tsx`, `styles.css` (`.hero`), `Toasts.tsx`, `App.tsx`, `Sidebar.tsx`, `Conflicts.tsx`, `Folders.tsx` (rodapé), `i18n.ts`, testes `views.smoke`/`app-eventos`/`toasts`.
- *Dependências:* decisão de cor do estado de erro (vermelho vs âmbar).
- *Complexidade:* baixa. *Benefício:* alto (confiança). *Risco:* baixo.
- *Aceite:* P0-1/P1-3/P1-4 com testes; busca de jargão zerada; i18n PT/EN completo (`npm run i18n:check`).

**Etapa 2 · Padronização visual**
- *Objetivo:* tokens que o DESIGN.md já promete.
- *Melhorias:* P1-2 (`-ink`), P1-1 (banner), P1-6 (tokens de fonte/raio/espaço, estilos inline → classes), P3-1.
- *Afeta:* `styles.css`, `DESIGN.md`, componentes com `style={{}}`, `scripts/capture-previews.mjs`, capturas do README/site.
- *Dependências:* Etapa 1 (banner).
- *Complexidade:* média-alta (fatiar). *Benefício:* alto. *Risco:* médio (diferenças de 1 px).
- *Aceite:* script de contraste ≥4,5:1 nos dois temas; zero `font-size`/`border-radius` fora dos tokens; capturas antes/depois revisadas.

### Antes da estável

**Etapa 3 · Refinamento profissional** — P2-2 (fundir Contas+Armazenamento, ocultar vazio), P2-4 (linha de pasta), P2-10/12/15/16/17, P3-3. *Risco:* médio (layout). *Aceite:* Visão geral cabe em 900 px de altura sem rolar no estado ocioso; linha de pasta com ≤3 controles visíveis.

**Etapa 4 · Experiência e acessibilidade** — P1-5 (mensagens de erro acionáveis), P2-5/6/7/13/14, abas e filtros distintos (P2-11), teste com leitor de tela e escala de interface. *Dependências:* backend (mapa de erros). *Aceite:* cada erro mapeado tem texto+ação PT/EN; roteiro de teclado sem armadilhas; contraste e foco validados.

### Depois / futuro

**Etapa 5 · Microinterações e acabamento** — P2-3/9 (curvas, `scaleX`, blur), transição de estado do banner (≤150 ms), `@media (hover: hover)`. *Risco:* baixo.

**Etapa 6 · Validação final** — Linux (KDE/GNOME, Wayland/X11, HiDPI 100/150/200 %), Windows 10/11 (WebView2, SmartScreen), claro/escuro/sistema, 1120/900/820/560 px, tema do SO alterado em execução, bandeja, notificações nativas, `forced-colors`. *Aceite:* checklist §19 100 % marcada.

---

## 18. Elementos a preservar (não mexer)

- O **acento único** e as três cores de estado em pares suaves.
- **Barra lateral + paleta Ctrl K + atalhos** (mudar só P2-6).
- **Modal** (`Modal.tsx`) como está.
- **Conflitos lado a lado** e a lixeira para a cópia descartada.
- **Confirmações destrutivas** e seu texto ("nada é apagado na nuvem nem no disco").
- **Ritmo de cartões de 20 px/inputs de 38 px/botões de 11 px**: coerente e agradável.
- **Interruptor** (40×23, `role=switch`) e **selo "RC"** com explicação em tooltip.
- **Tema escuro** (exceto o banner).
- **Texto de ajuda das linhas de Ajustes**: curto e claro.
- O hábito de manter **DESIGN.md/PRODUCT.md**: ótimo, só precisa estar sincronizado.

## 19. Limitações da auditoria

1. **O app não foi executado.** Visual = 9 capturas do modo demonstração (dados simulados, 1240×900, tema claro/escuro, **06/12**); sem tamanhos de janela menores, sem HiDPI real, sem tema do SO.
2. **Capturas defasadas:** não mostram a tela Lixeira nem a barra de 7 itens do rc.4.
3. **Não vistas:** Lixeira, Contas, Avançado, Sobre, onboarding, AddAccountModal, estados de erro/carregamento/vazio reais, Dropbox e Nextcloud, bandeja, notificações nativas, diálogos nativos.
4. **Arquivos não lidos por completo:** `Files.tsx`, `Activity.tsx`, `Trash.tsx`, `AbaContas.tsx`, `AvancadoDropbox.tsx`, backend Rust (mensagens de erro, tray, notificações).
5. **Integração Linux/Windows não avaliada** (KDE, GNOME, Wayland, X11, WebView2). Nenhuma compatibilidade foi dada como validada.
6. **Graphify:** CLI ausente; consultas ao grafo não feitas.
7. **Skills:** só impeccable instalada no projeto; as outras foram lidas do GitHub e usadas parcialmente (ver §3). O detector do Impeccable e o script de busca da ui-ux-pro-max não foram executados.
8. **Contraste:** calculado a partir dos tokens, para pares escolhidos; não medido em pixels renderizados. Valores do tema escuro só parciais.
9. Documentos antigos do repositório (`analise-codex.md`, `PLANO-CORRECOES.md`, relatórios de rc1/rc2) **não foram lidos**; pode haver achados já tratados ou decisões já tomadas que eu desconheço.

## 20. Checklist de validação para a RC

- [ ] Banner reflete erro/pausa/sincronizando/ocioso e coincide com a pílula da barra superior.
- [ ] Todo texto de selo/link ≥4,5:1 no claro e no escuro (script de contraste).
- [ ] Texto do banner ≥4,5:1 em todo o gradiente (ou banner neutro).
- [ ] Nenhuma ocorrência de `rclone`, `bisync`, `path1/2` fora de Avançado/Sobre.
- [ ] Toast de erro persiste e usa `role=alert`.
- [ ] Erro de pasta tem frase curta + ação visível (sem depender de tooltip).
- [ ] Navegação só por teclado: abas, menu "Pausar por…", paleta, modais.
- [ ] Reduced motion: sem movimento contínuo, estados ainda perceptíveis.
- [ ] Capturas atualizadas (7 telas, claro/escuro) conferidas visualmente.
- [ ] Linux KDE/GNOME (Wayland e X11) e Windows 10/11: janela, minimizar/fechar, bandeja, notificação, seletor de pasta, HiDPI.
- [ ] Inter ou fonte de sistema validada nas 3 plataformas.
- [ ] `npm run check`, `npm test`, `npm run i18n:check` passando.

## 21. Parecer final sobre a Release Candidate

| Pergunta | Resposta |
|---|---|
| Visualmente coerente? | **Sim, em grande parte.** Exceção: o banner da Visão geral foge da própria regra. |
| Identidade consistente? | **Sim.** Reconhecível; precisa de tokens para continuar assim. |
| Transmite confiança e profissionalismo? | **Em geral sim**; o P0 e o jargão (rclone/bisync) enfraquecem exatamente onde confiança importa. |
| Sinais de "ainda em desenvolvimento"? | Sim, sutis: documentação ≠ código, ≥154 estilos inline, estados sem variante (erro, escuro), 15 tamanhos de fonte. |
| Características de UI gerada por IA? | **Poucas.** Rótulos em caixa alta, 3 cores em mini-selos de Atividade e o banner em degradê são os "tells". Copy e hierarquia têm voz própria. |
| **Cinco ajustes de maior impacto** | **1)** Banner de erro (P0-1). **2)** Tokens `-ink` e contraste dos selos (P1-2). **3)** Tirar jargão técnico da superfície (P1-3). **4)** Erros persistentes e acionáveis (P1-4/P1-5). **5)** Banner neutro/escuro e consolidação de tokens (P1-1/P1-6). |
| Redesign ou refinamento? | **Refinamentos pontuais.** Nenhum redesign. |
| Pronta para RC? | **Quase.** Com Etapa 1 (1–2 dias) **e** P1-2, sim. Hoje há 1 P0 e 6 P1 abertos. |
| O que impede a versão estável? | Mensagens de erro acionáveis (P1-5), design system sincronizado (P1-6), acessibilidade validada com ferramentas reais, e **validação em Windows/Wayland/KDE/GNOME** que esta auditoria não pôde fazer. |
| O que pode esperar? | Etapa 5 inteira, P2-3/9/10/11/13/15/16/17, P3-*, qualquer nova microinteração. |

**Classificação de maturidade: Pré-RC.** Justificativa: interface funcional e bem acabada, mas com um erro de comunicação de estado no ponto central, déficits de contraste já conhecidos pelo próprio projeto e jargão na superfície; tudo corrigível sem redesenhar nada.

---

*Este relatório foi escrito em modo somente leitura. A Etapa 1 foi aprovada e implementada em seguida no branch `ui/etapa-1-correcoes-rc` (P0-1, P1-3, P1-4, P2-1), sem commit.*

## 22. Etapa 7: achados da auditoria do Codex (UX-01 a UX-11)

Todos os 11 achados foram conferidos no código e confirmados; todos foram tratados.

| Achado | Correção |
|---|---|
| UX-01 causa do erro por texto bruto, dica errada de autorização | O backend grava `lastErrorCode` (`monitor::texto::codigo_do_erro`, com testes). `lib/erros.ts` usa o código e só cai no texto (inclusive nas frases amigáveis PT/EN) para erros antigos. Autorização leva à tela de Contas com o passo certo. |
| UX-02 "Tudo em dia" sem pastas, sem ativas ou antes da 1ª sincronização | `estadoGeral` ganhou `semPastas`, `semAtivas` e `aguardando`, iguais na TopBar e na Visão geral (selo neutro, banner azul). |
| UX-03 modal cortado em janela baixa | `.modal` limitado à janela, corpo rolável, cabeçalho e botões sempre visíveis. |
| UX-04 paleta sem foco preso, abria sobre outro diálogo | Combobox com `aria-activedescendant`, Tab preso no campo, foco devolvido ao fechar, Ctrl+K ignorado com outro diálogo aberto. |
| UX-05 botões sobre o banner abaixo de 4,5:1 | Fundo escuro translúcido (0,28 e 0,38 no hover); teste calcula o pior ponto de cada degradê. |
| UX-06 Lixeira e Conflitos confundiam falha com vazio | Estados carregando, vazio e erro separados; a última lista fica na tela numa falha; botão de tentar de novo. |
| UX-07 Lixeira sem origem nem data completa | Linha com pasta de origem (`conta:caminho`), tempo relativo e data e hora completas. |
| UX-08 dica de rede prometia nova tentativa automática | A dica depende de `autoRetry` e `autoSync`. |
| UX-09 "0%" quando o total é desconhecido | Barra indeterminada, "Calculando o total…" e `role="progressbar"` com `aria-valuenow` só quando há total. |
| UX-10 animação na paleta e na troca de telas | Removidas (`rise` e `pop` da paleta); modais e avisos mantêm a entrada. |
| UX-11 DESIGN.md desatualizado (Inter) | Corrigido e documentadas as regras novas. |

Verificação: `tsc` limpo, testes do front, `i18n:check` limpo, testes de Rust (2 da bandeja dependem de ícones que não foram copiados para o ambiente de compilação) e build do Vite. Segue pendente a conferência em Linux e Windows reais (WebKitGTK e WebView2), com leitor de tela e em janela larga.
