---
name: BrisaSync
description: Sincronização bidirecional de pastas com a nuvem, calma e segura, para quem não quer pensar nisso.
colors:
  bg: '#f4f5f9'
  surface: '#ffffff'
  surface-2: '#f7f8fc'
  surface-3: '#eef0f7'
  border: '#e5e8f0'
  border-strong: '#d4d9e6'
  text: '#151a23'
  text-soft: '#39414f'
  muted: '#5f6878'
  accent: '#4f6df5'
  accent-2: '#7c5cff'
  accent-soft: rgba(79, 109, 245, 0.1)
  ok: '#12a150'
  ok-soft: rgba(18, 161, 80, 0.1)
  warn: '#d98200'
  warn-soft: rgba(217, 130, 0, 0.12)
  danger: '#e0454b'
  danger-soft: rgba(224, 69, 75, 0.1)
  bg-dark: '#0b0e14'
  surface-dark: '#131821'
  surface-2-dark: '#181f2a'
  surface-3-dark: '#1f2733'
  border-dark: '#232c3a'
  border-strong-dark: '#313c4d'
  text-dark: '#e9edf6'
  text-soft-dark: '#c7cfdd'
  muted-dark: '#939db0'
  accent-dark: '#7f94ff'
  accent-2-dark: '#a78bfa'
  ok-dark: '#3ddc84'
  warn-dark: '#f5b544'
  danger-dark: '#ff6b70'
  accent-ink: '#3d58d6'
  ok-solid: '#0b7a3d'
  beta-bg: '#fde68a'
  beta-fg: '#92400e'
  ok-ink: '#0b7a3d'
  warn-ink: '#8a5300'
  danger-ink: '#b42b31'
  cta-from: '#4360e6'
  cta-to: '#6a4cf0'
  accent-ink-dark: '#8fa2ff'
typography:
  display:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 25px
    fontWeight: 680
    letterSpacing: -0.5px
  headline:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 20px
    fontWeight: 650
    letterSpacing: -0.3px
  title:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 14px
    fontWeight: 650
    letterSpacing: -0.1px
  body:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 14px
    fontWeight: 400
    lineHeight: 1.45
  label:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 11px
    fontWeight: 600
  mono:
    fontFamily: JetBrains Mono, Cascadia Code, ui-monospace, monospace
    fontSize: 11.5px
  site-display:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: clamp(36px, 5vw, 56px)
    fontWeight: 700
    lineHeight: 1.06
    letterSpacing: -0.035em
  site-headline:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: clamp(28px, 3.4vw, 38px)
    fontWeight: 700
    lineHeight: 1.15
    letterSpacing: -0.03em
  site-title:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 24px
    fontWeight: 700
    letterSpacing: -0.02em
  site-subtitle:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 21px
    fontWeight: 650
    letterSpacing: -0.015em
  site-lead:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 18px
    fontWeight: 400
    lineHeight: 1.6
  site-item:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 17px
    fontWeight: 650
  site-body:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 16px
    fontWeight: 400
    lineHeight: 1.6
  site-small:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 15px
    fontWeight: 400
  site-caption:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 14px
    fontWeight: 400
  site-label:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 13px
    fontWeight: 600
  site-micro:
    fontFamily: Inter, Cantarell, system-ui, -apple-system, Segoe UI, sans-serif
    fontSize: 12px
    fontWeight: 600
rounded:
  sm: 10px
  control: 11px
  md: 14px
  lg: 20px
  pill: 999px
  control-sm: 9px
  banner: 12px
  code: 6px
  brand: 8px
spacing:
  xs: 6px
  sm: 10px
  md: 14px
  lg: 20px
  xl: 28px
components:
  button:
    backgroundColor: '{colors.surface-2}'
    textColor: '{colors.text}'
    rounded: '{rounded.control}'
    padding: 0 14px
    height: 38px
  button-hover:
    backgroundColor: '{colors.surface-3}'
  button-primary:
    backgroundColor: '{colors.accent}'
    textColor: '#ffffff'
    rounded: '{rounded.control}'
    padding: 0 14px
    height: 38px
  button-ghost:
    backgroundColor: transparent
    textColor: '{colors.text}'
    rounded: '{rounded.control}'
    padding: 0 14px
    height: 38px
  button-small:
    rounded: 9px
    padding: 0 11px
    height: 32px
  input:
    backgroundColor: '{colors.surface}'
    textColor: '{colors.text}'
    rounded: '{rounded.control}'
    padding: 0 12px
    height: 38px
  card:
    backgroundColor: '{colors.surface}'
    rounded: '{rounded.lg}'
  badge-ok:
    backgroundColor: '{colors.ok-soft}'
    textColor: '{colors.ok}'
    typography: '{typography.label}'
    rounded: '{rounded.pill}'
    padding: 3px 8px
  banner-warn:
    backgroundColor: '{colors.warn-soft}'
    textColor: '{colors.warn}'
    rounded: 12px
    padding: 10px 12px
  nav-item-active:
    backgroundColor: '{colors.accent-soft}'
    textColor: '{colors.accent}'
    rounded: '{rounded.control}'
    padding: 10px 12px
  site-button-primary:
    backgroundColor: '{colors.cta-from}'
    textColor: '#ffffff'
    rounded: '{rounded.control}'
    padding: 0 18px
    height: 44px
  site-button-ghost:
    backgroundColor: transparent
    textColor: '{colors.text}'
    rounded: '{rounded.control}'
    padding: 0 18px
    height: 44px
  site-banner-neutral:
    backgroundColor: '{colors.surface-2}'
    textColor: '{colors.text-soft}'
    rounded: '{rounded.md}'
    padding: 16px 18px
  site-link:
    textColor: '{colors.accent-ink}'
---

# Design System: BrisaSync

## Overview

**Creative North Star: "A Brisa Tranquila"**

O BrisaSync é um app que passa a maior parte do tempo na bandeja. Quando a janela abre, ela deve parecer um lugar arejado e calmo: superfícies claras sobre um fundo levemente azulado (ou quase preto no tema escuro), muito espaço entre os blocos e nenhum elemento gritando. O status fica claro de longe, e quando está tudo bem, a interface praticamente some.

A cor forte é rara de propósito. Um único degradê, do azul-índigo para o violeta, marca o que importa: a ação principal, o interruptor ligado, a página em que você está. O resto é tinta suave sobre papel, com verde, âmbar e vermelho reservados para dizer em que estado as coisas estão. Os componentes são macios e confiantes: cantos generosos, sombras difusas que levantam os cartões sem desenhar bordas pesadas, e um botão principal que se destaca sem precisar ser grande.

A densidade é de ferramenta (texto base de 14 px, linhas de 12 px de respiro), mas sem aperto: é para quem é leigo usar sem medo. Tudo existe em tema claro e escuro, com os mesmos papéis de cor.

**Key Characteristics:**
- Fundo levemente azulado, superfícies brancas, texto quase preto (nunca preto puro).
- Um só degradê de acento (índigo → violeta), usado com parcimônia.
- Estados sempre em par: cor do estado + fundo suave da mesma cor.
- Cantos generosos (11 px nos controles, 20 px nos cartões) e sombras difusas.
- Temas claro e escuro com os mesmos papéis; respeita `prefers-reduced-motion`.

## Colors

Paleta fria e serena: neutros cinza-azulados, um acento índigo-violeta e três cores de estado, cada uma com sua versão suave.

### Primary
- **Índigo Brisa** (accent): ação principal, link, item ativo da navegação, anel de foco. Sempre a primeira cor do degradê.
- **Violeta Crepúsculo** (accent-2): só existe como fim do degradê do acento (botão principal, interruptor ligado, marcador da página ativa). Nunca aparece sozinha.
- **Névoa Índigo** (accent-soft): fundo do item ativo da navegação e anel de foco dos campos.

### Neutral
- **Manhã Nublada** (bg): fundo da janela, atrás de todos os cartões.
- **Papel** (surface): cartões, barra lateral, campos.
- **Papel Sombreado** (surface-2) e **Pedra Clara** (surface-3): fundo dos botões comuns e do hover; trilho do interruptor desligado.
- **Fio** (border) e **Fio Firme** (border-strong): bordas de cartões, divisões entre linhas, contorno dos campos.
- **Tinta** (text), **Tinta Suave** (text-soft) e **Cinza Névoa** (muted): título e texto principal, itens da navegação, descrições e textos de apoio.

### Status
- **Verde Sincronizado** (ok / ok-soft): conectado, em dia, concluído.
- **Âmbar Atenção** (warn / warn-soft): avisos, banners, algo pede uma decisão.
- **Vermelho Alerta** (danger / danger-soft): erro, ação destrutiva.

### Named Rules
**The One Gradient Rule.** O degradê índigo → violeta (135°) é a única cor forte da tela e aparece só em três lugares: o botão principal (versão `cta-from → cta-to`, que dá ≥4,5:1 com texto branco nos dois temas), o interruptor ligado e o marcador da página ativa. Se uma tela tem dois botões com degradê, um deles está errado. **Exceção única:** o banner de estado da Visão geral tem um degradê por estado (azul, verde, âmbar, vermelho); as paradas são escuras o bastante para texto branco passar de 4,5:1 em todo o degradê, e isso é conferido por teste (`contraste.test.ts`).

**The Soft Pair Rule.** Toda cor de estado aparece em par com sua versão suave: texto na cor cheia sobre fundo na cor suave. Nunca um fundo de estado cheio com texto branco, salvo o banner de estado da Visão geral (veja a exceção acima) e as bolinhas numeradas do onboarding (`ok-solid`).

**The Ink Rule.** Texto colorido sobre fundo claro usa a versão "-ink" da cor (`--accent-ink` #3d58d6, `--ok-ink` #0b7a3d, `--warn-ink` #8a5300, `--danger-ink` #b42b31). O Índigo Brisa puro como texto dá 3,98:1 sobre Manhã Nublada e não passa no AA; ele fica para preenchimentos, anéis de foco e ícones. No tema escuro as versões "-ink" coincidem com as cores cheias. O Cinza Névoa (`--muted`) já é a versão escura (#5f6878): não há um `muted-ink` separado. Links, selos, banners e itens ativos usam as variáveis "-ink" no CSS.

**The Two Themes Rule.** Toda cor nova precisa existir nos dois temas. No escuro, o acento clareia (#7f94ff) em vez de escurecer.

## Typography

**Display Font:** Inter (com Cantarell e a fonte do sistema como reserva)
**Body Font:** Inter (com Cantarell e a fonte do sistema como reserva)
**Label/Mono Font:** JetBrains Mono (com Cascadia Code e monospace do sistema)

**Character:** Uma única família sem serifa, neutra e legível, que deixa o conteúdo falar; a hierarquia vem do peso e do tamanho, não de fontes diferentes. A mono aparece só para caminhos, IDs e valores técnicos. A Inter variável vai embutida no app (veja Movimento e fontes); a Cantarell e a fonte do sistema só entram como reserva.

### Hierarchy
- **Display** (680, 25 px, -0.5 px): título do destaque da Visão geral.
- **Headline** (650, 20 px, -0.3 px): título de cada tela na barra superior; o subtítulo vem em 12,5 px, cinza.
- **Title** (650, 14 px, -0.1 px): título dos cartões.
- **Body** (400, 14 px, altura de linha 1,45): texto corrido; títulos de linha em 13 px e peso 550.
- **Label** (600, 11 px): selos (badges) e contadores.
- **Mono** (11,5 px): caminhos de pasta, client_id, valores copiáveis.

### Escala
Todo `font-size` do app usa os tokens `--fs-xs` 11, `--fs-sm` 12, `--fs-md` 13, `--fs-base` 14, `--fs-lg` 15, `--fs-xl` 16, `--fs-2xl` 20 e `--fs-3xl` 25 px (o teste barra valores soltos). `--fs-xs` (11 px) é só para contadores e a pílula beta; texto de leitura tem 12 px ou mais, e o teste confere.

### Named Rules
**The Weight Not Size Rule.** A diferença entre níveis vem primeiro do peso (550, 600, 650, 680) e só depois do tamanho. A tela nunca passa de 25 px.

## Layout

Janela em duas colunas: barra lateral fixa de 248 px e área principal que rola. A barra superior tem 20 px de respiro em cima e 28 px nas laterais; o conteúdo se organiza em cartões numa grade que ocupa a largura, e cartões de configuração avançada ocupam a linha inteira.

Há tokens de espaçamento (`--space-1` a `--space-5`: 6, 10, 14, 20 e 28 px), por ora usados só nos componentes novos (onboarding); o resto do CSS ainda usa os mesmos valores soltos. Dentro de um cartão, linhas de conteúdo têm 12 px em cima e embaixo, separadas por um fio.

O layout se ajusta em 1120 px, 900 px, 820 px e 560 px (grades viram uma coluna; títulos encolhem).

**The Hairline Row Rule.** Linhas dentro de um cartão se separam por um fio de 1 px (border-top), nunca por sombra ou fundo alternado.

## Elevation & Depth

Híbrido, com predominância tonal: o fundo azulado e as superfícies brancas já criam profundidade. A sombra é difusa e serve para levantar cartões e modais do fundo, não para desenhar contorno; os cartões ainda têm um fio de 1 px.

### Shadow Vocabulary
- **Respiro** (shadow-sm: 1 px de altura, 5% de opacidade): elementos pequenos.
- **Cartão** (shadow: 1 px nítido + 34 px difuso com espalhamento negativo): cartões e painéis.
- **Brilho do acento** (0 8px 20px -10px, índigo a 80%): só embaixo do botão principal.
- **Modal** (0 30px 80px -30px, preto a 55%): diálogos sobre o conteúdo.

### Named Rules
**The Diffuse Lift Rule.** Sombra sempre com espalhamento negativo e muito desfoque: levanta sem escurecer as bordas. No tema escuro, a sombra fica mais forte (até 85%) porque o fundo já é escuro.

## Shapes

Formas macias, todas em tokens (`--radius-code` 6, `--radius-brand` 8, `--radius-control-sm` 9, `--radius-sm` 10, `--radius-control` 11, `--radius-banner` 12, `--radius` 14, `--radius-lg` 20, `--radius-pill` 999; o teste `contraste.test.ts` barra valores soltos). Controles (botões, campos, itens da navegação, ícones de provedor) usam 11 px; botões pequenos, 9 px; banners, 12 px; cartões, 20 px. Selos, contadores e interruptores são pílulas (999 px). Os ícones de provedor são quadrados de 36 px com cantos de 11 px e o degradê da marca de cada nuvem.

## Components

### Buttons
Macios e confiantes: o principal tem presença sem tamanho.
- **Shape:** cantos de 11 px, 38 px de altura (pequeno: 32 px e 9 px de canto).
- **Primary:** degradê índigo → violeta a 135°, texto branco, brilho difuso do acento embaixo. No hover, clareia 5%.
- **Default:** fundo Papel Sombreado, texto Tinta; hover em Pedra Clara.
- **Ghost:** transparente com fio de 1 px.
- **Press:** todos afundam 1 px no clique. Transições de 0,15 s.

### Cards / Containers
- **Corner Style:** 20 px.
- **Background:** Papel.
- **Shadow Strategy:** sombra de Cartão (veja Elevation & Depth).
- **Border:** fio de 1 px.
- **Internal Padding:** cabeçalho com 16 px em cima e 20 px nas laterais.

### Inputs / Fields
- **Style:** 38 px de altura, fio de 1 px, cantos de 11 px, fundo Papel.
- **Focus:** a borda vira Índigo Brisa e ganha um anel de 4 px em Névoa Índigo.

### Abas, atalhos e menus

- **Abas** (Ajustes) são sublinhadas e navegam; **chips** em pílula só filtram ou escolhem uma opção (idioma, filtros da Atividade). Não misturar os dois.
- **Atalhos** de ir para uma tela são `Alt+1…7`; a paleta é `Ctrl K`. Nenhum atalho usa tecla de caractere único sem modificador (WCAG 2.1.4).
- **Menus** ("⋯" das pastas, "Pausar por…") usam `MenuAcoes`: `aria-haspopup`, foco no primeiro item, setas/Home/End, Esc devolve o foco ao botão.
- **Selects** nativos usam `.select` com seta própria, para não variar entre GTK, WebKitGTK e Windows.
- **Erros do motor** viram causa + o que fazer (`lib/erros.ts`). A causa vem do `lastErrorCode` que o backend grava (`monitor::texto::codigo_do_erro`); só erros antigos, sem código, são reconhecidos pelo texto. O texto bruto fica no tooltip. Erro de autorização leva à tela de Contas, não a uma ressincronização; a dica de rede só promete nova tentativa quando a repetição ou a sincronização automática está ligada.
- **Estado geral** (`estadoGeral`, igual na TopBar e na Visão geral): pausado, sincronizando, erro, e então "Nenhuma pasta", "Nenhuma pasta ativa" ou "Aguardando a primeira sincronização" (selo neutro, banner azul). "Tudo em dia" só aparece quando alguma pasta ativa já sincronizou.
- **Botões sobre o banner** (`.btn.on-hero`) usam fundo escuro translúcido; o teste confere ≥4,5:1 no ponto mais claro de cada degradê, em repouso e no hover.
- **Modais** nunca passam da janela: o corpo rola e o cabeçalho e os botões ficam à vista. A **paleta** é um combobox (foco no campo, opção ativa por `aria-activedescendant`), devolve o foco ao fechar e não abre por cima de outro diálogo.
- **Progresso** sem total conhecido é indeterminado ("Calculando o total…"), sem `0%`.

### Movimento

- Curvas e tempos são tokens: `--ease-out` (entradas e hover), `--ease-in-out`, `--dur-fast` 0,12 s, `--dur-base` 0,18 s, `--dur-slow` 0,28 s. Nada passa de 0,3 s, e `ease` solto não entra no CSS (o teste confere).
- Barras de progresso animam `transform: scaleX`, nunca `width`. Sem `backdrop-filter`.
- `prefers-reduced-motion` zera transições, limita animações a uma iteração e desliga a rolagem suave.
- Troca de tela e paleta (uso frequente) não têm entrada animada; só modais e avisos.
- A Inter variável (subconjunto latino, OFL) vem embutida em `src/assets/fonts`.

### Chips / Badges
- **Style:** pílula, 12 px, peso 600, sempre no par cor cheia + fundo suave (ok, warn, danger); o neutro usa Pedra Clara com texto Cinza Névoa.

### Navigation
- **Style:** barra lateral em Papel, com fio à direita. Itens com 10×12 px de respiro e cantos de 11 px, em Tinta Suave.
- **Hover:** fundo Papel Sombreado, texto Tinta.
- **Active:** fundo Névoa Índigo, texto Índigo Brisa, peso 600 e uma barrinha de 3 px com o degradê na borda esquerda.
- **Focus:** contorno de 2 px no acento.

### Switch
Pílula de 40×23 px. Desligado: trilho Pedra Clara com fio. Ligado: degradê do acento. A bolinha branca desliza em 0,18 s.

### Banner
Aviso em linha: fundo âmbar suave, texto âmbar, 12 px, peso 550, cantos de 12 px e ícone à esquerda.

### Provider Tile
Quadrado de 36 px, cantos de 11 px, ícone branco sobre o degradê da marca: Google Drive (azul → verde), OneDrive, Dropbox e Nextcloud (tons de azul). É o único lugar onde cores de terceiros entram no app.

## Do's and Don'ts

### Do:
- **Do** usar as variáveis de cor (`var(--accent)`, `var(--surface)` etc.) em vez de valores soltos, para os dois temas funcionarem sozinhos.
- **Do** reservar o degradê índigo → violeta para o botão principal, o interruptor ligado e o marcador da página ativa.
- **Do** mostrar estados com o par cor cheia + fundo suave (badges e banners).
- **Do** dar foco visível a todo controle: anel de 4 px em Névoa Índigo nos campos, contorno de 2 px no acento nos demais.
- **Do** conferir toda tela nova no tema escuro e com `prefers-reduced-motion`.

### Don't:
- **Don't** usar preto ou branco puros como texto ou fundo de tela; use Tinta e Manhã Nublada.
- **Don't** criar novas cores de acento; um único acento é a regra.
- **Don't** separar linhas dentro de cartões com sombra ou fundo alternado; use o fio de 1 px.
- **Don't** voltar à paleta antiga do site (azul-marinho #04152f, menta #2ce6c1, azul #0077cc): site e app são a mesma família visual.
- **Don't** usar o Índigo Brisa puro como cor de texto sobre fundo claro; use accent-ink.
- **Don't** usar as cores das marcas de nuvem fora do ícone de provedor.

## Site brisasync.com.br

O site segue o modelo do app Revamp: Bricolage Grotesque nos títulos, DM Sans no texto, Instrument Serif em itálico nos destaques e JetBrains Mono nos comandos e rótulos técnicos, todas embutidas (sem requisição a terceiros). O acento é o azul índigo do app (`--primary`, 229 82% 58%) e o hero é escuro; o resto da página é claro, e o site não tem tema escuro. Ele é gerado a partir de `site/` (React + Vite + Tailwind, em português e inglês) e publicado em `docs/` por `npm run publish`, executado dentro de `site/`; não se edita o HTML de `docs/` à mão. Os pacotes e a versão vêm de `site/src/lib/release.ts`. As capturas do app ficam em `site/public/assets/images/` (com `en/` para o inglês, e os WebP de 1240 e 820 px ao lado dos PNG) e são publicadas por `npm run publish`; o `app/scripts/capture-previews.mjs` grava os PNG nessa pasta (os WebP não são gerados por ele).

- **Contraste:** o degradê do botão do site é um pouco mais fundo (cta-from #4360e6 → cta-to #6a4cf0) para o texto branco passar de 5:1; links e textos coloridos usam as versões "-ink" (veja The Ink Rule).
- **Tipografia:** corpo de 16 px (altura 1,6), maior que o do app porque é leitura. Escala própria: site-display (título do início), site-headline (títulos de seção e de página), site-title, site-subtitle, site-lead, site-item, site-body, site-small, site-caption, site-label. A hierarquia entre títulos pequenos e texto continua vindo do peso (The Weight Not Size Rule).
- **Layout:** coluna de até 1120 px com 24 px de margem lateral; seções separadas por 88 px (64 px no celular). Texto corrido com até cerca de 62 a 64 caracteres de largura (`ch`) nos avisos e na privacidade.
- **Cabeçalho:** o mesmo em todas as páginas: Recursos, Baixar, Ajuda ▾ (sua própria chave do Google, seu próprio app do Dropbox, Privacidade), GitHub e o seletor PT-BR | EN. Abaixo de 860 px vira um botão de menu. Áreas de toque de pelo menos 44 px.
- **Idioma:** a escolha guardada (`brisasync_site_lang`), senão o do navegador. O texto-fonte das páginas é o português.
- **Imagens:** capturas reais do app em WebP (1240 e 820 px), no idioma da página. Nada de telas inventadas do app.
- **Download:** um cartão "Recomendado para você" com o único botão principal, escolhido pelo sistema de quem visita; os demais pacotes em linhas com botão comum e comando de terminal recolhido, com botão de copiar.
- **Guias:** passos numerados em cartões (número em Névoa Índigo, sem degradê), desenhos dos consoles dentro de uma moldura Papel Sombreado, textos dos desenhos traduzidos, e as telas do app desenhadas com as cores reais dele. Cada guia termina com "como saber que deu certo" e "Problemas comuns".

**The Real App Rule.** Toda imagem do BrisaSync no site é a captura real ou um desenho com os tokens do app. Uma tela inventada com outra paleta engana justamente quem está decidindo se confia no app.
