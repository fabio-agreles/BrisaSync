# Site BrisaSync rc.1 no design do Replit: plano de implementação

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Publicar em `docs/` o site no design do app Replit "BrisaSync Revamp", em português e inglês, com os pacotes da 1.2.0-rc.1 (incluindo Arch).

**Architecture:** O código do Revamp (React + Vite + Tailwind 4 + wouter + framer-motion) é copiado para `site/` como projeto npm independente, sem os plugins e a configuração do Replit. Um dicionário PT/EN tipado por página, mais um `LangProvider`, traz o inglês. Um script de publicação gera o build estático e o copia para `docs/`, com uma cópia do `index.html` para cada rota, já que o GitHub Pages não tem fallback de SPA.

**Tech Stack:** React 19.1.0, Vite ^7.3.2, Tailwind ^4.1.14 (`@tailwindcss/vite`), wouter ^3.3.5, framer-motion ^12.23.24, lucide-react ^0.545.0, react-icons ^5.4.0, vitest + jsdom + @testing-library/react.

**Spec:** `docs/superpowers/specs/2026-12-05-site-rc1-replit-design.md`

**Fonte do código:** app Replit "BrisaSync Revamp", replId `1ffd64b6-c293-4856-a667-91c12fd403d3`, pasta `artifacts/brisasync/`. Os arquivos são lidos um a um com `mcp__Replit__read_app_file` e gravados em `site/` com `device_bash` (heredoc com delimitador entre aspas). Em `pnpm-workspace.yaml` as versões `catalog:` valem as listadas acima.

## Global Constraints

- Versão única: `1.2.0-rc.1`. A palavra "beta" não pode sobrar em nenhum texto do site.
- Nenhum `git commit`: o usuário revisa antes. Não há passos de commit neste plano.
- O app do Replit não é alterado.
- `docs/CNAME` e `docs/.nojekyll` ficam intactos; não se apaga nenhum arquivo de `docs/` (arquivos órfãos são apenas listados no fim).
- Caminhos públicos que já existem continuam funcionando: `/`, `/ajuda/`, `/guia-oauth.html`, `/guia-oauth-dropbox.html`, `/privacidade.html`, `/assets/images/...`, `/pix-qr.svg`.
- O site promete "sem telemetria": nenhuma requisição a terceiros (fontes, CDN, analytics). Fontes self-hosted, as mesmas de `docs/assets/fonts`.
- Chave de idioma no `localStorage`: `brisasync_site_lang` (a mesma do site atual). Valores: `pt` ou `en`.
- Tamanhos (MB): exe 23,6; deb 34,2; rpm 34,2; arch 26,5; flatpak 24,1; AppImage 109,1. PT usa vírgula e EN usa ponto.
- Textos PT e EN reaproveitados do `docs/index.html` atual (dicionários `PAGE_I18N`) sempre que existirem.

## Review Focus

- Requisição externa escondida (Google Fonts, CDN) no build: contradiz "sem telemetria".
- Recarregar ou abrir direto `/ajuda/`, `/guia-oauth.html` ou `/privacidade.html` no GitHub Pages dá 404, ou links antigos do app e dos READMEs quebram.
- Português vazando na versão em inglês (chave faltando, texto fixo no JSX) ou o idioma escolhido não persistir.
- Nome de arquivo de download diferente do asset real do release, ou "beta" esquecido em algum texto.
- Sem JavaScript a página fica em branco: precisa de um fallback com link para os downloads.

---

### Task 1: Projeto `site/` que compila

**Files:**
- Create: `site/package.json`, `site/vite.config.ts`, `site/tsconfig.json`, `site/index.html`, `site/src/**` (cópia do Revamp), `site/public/**`
- Modify: `.gitignore` (adicionar `/site/node_modules/` e `/site/dist/`)

**Interfaces:**
- Produces: `npm run build` → `site/dist/index.html`; `npm run typecheck`; `npm test` (vitest, ambiente jsdom). Alias `@` → `site/src`. `base: "/"`.

- [ ] **Step 1:** Copiar de `artifacts/brisasync/` apenas o que `main.tsx` alcança por imports: `src/{main,App}.tsx`, `index.css`, `pages/*`, `components/{error-boundary,docs/*}.tsx`, os `ui/*` realmente importados (toaster, toast, tooltip e o que eles puxam), `hooks/*` usados e `lib/*`. Copiar também `index.html`, `tsconfig.json` e `components.json`.
- [ ] **Step 2:** Escrever `site/package.json` com as versões do catálogo substituídas por números reais. Remover `@workspace/*`, todos os `@replit/*` e as dependências Radix, de formulário e de gráfico que nenhum arquivo copiado importa. Scripts: `dev`, `build`, `typecheck`, `test` (`vitest run`).
- [ ] **Step 3:** Escrever `site/vite.config.ts` sem `PORT`, sem `BASE_PATH`, sem o alias `@assets` e sem plugins do Replit: só `react()`, `tailwindcss()` e o alias `@`.
- [ ] **Step 4:** Descobrir como o Revamp carrega as fontes (`site/index.html` e `src/index.css`). Se houver `fonts.googleapis`, trocar por `@font-face` apontando para `/assets/fonts/*.woff2`, e copiar `docs/assets/fonts` e `docs/assets/images` (incluindo `en/`) para `site/public/assets/`, além de `docs/pix-qr.svg`. Ajustar `BASE`, `LOGO` e `SHOT` em `home.tsx` para esses caminhos.
- [ ] **Step 5:** Verificar: `cd site && npm install && npm run typecheck && npm run build`. Esperado: sem erros e `dist/index.html` existente.

### Task 2: Dados do release

**Files:**
- Create: `site/src/lib/release.ts`
- Test: `site/src/lib/release.test.ts`

**Interfaces:**
- Produces:
  - `export const VERSION = "1.2.0-rc.1"`
  - `export const RELEASE_BASE: string` (`https://github.com/fabio-agreles/BrisaSync/releases/download/v${VERSION}/`)
  - `export function rpmVersion(v: string): string`
  - `export function formatSize(mb: number, lang: "pt" | "en"): string`
  - `export type Pkg = { id: "exe" | "deb" | "rpm" | "arch" | "flatpak" | "appimage"; os: "windows" | "linux"; file: string; href: string; sizeMB: number; cmd: string | null }`
  - `export const PACKAGES: Pkg[]`, nesta ordem: exe, deb, rpm, arch, flatpak, appimage.

- [ ] **Step 1:** Escrever os testes com os valores exatos:
  - `rpmVersion("1.2.0-rc.1") === "1.2.0-0.rc.1"`
  - `formatSize(34.2, "pt") === "34,2 MB"` e `formatSize(34.2, "en") === "34.2 MB"`
  - Arquivos: `BrisaSync_1.2.0-rc.1_x64-setup.exe`, `BrisaSync_1.2.0-rc.1_amd64.deb`, `BrisaSync-1.2.0-0.rc.1.x86_64.rpm`, `BrisaSync-v1.2.0-rc.1-x86_64.flatpak`, `BrisaSync_1.2.0-rc.1_amd64.AppImage`
  - O pacote `arch` tem `href` igual a `https://github.com/fabio-agreles/BrisaSync/blob/main/packaging/arch/PKGBUILD` e `cmd` contendo `makepkg -si`.
  - Os `href` dos outros cinco começam por `RELEASE_BASE`.
  - Nenhum campo de nenhum pacote contém a palavra "beta".
- [ ] **Step 2:** `npm test -- release` e ver falhar.
- [ ] **Step 3:** Implementar `release.ts`. Os comandos de terminal são os do `docs/index.html` atual (`sudo apt install ./…deb`, `sudo dnf install ./…rpm`, `flatpak install …`, `chmod +x … && ./…AppImage`; o exe não tem comando).
- [ ] **Step 4:** `npm test -- release` e ver passar.

### Task 3: Núcleo de idioma

**Files:**
- Create: `site/src/i18n/index.tsx`, `site/src/components/lang-switch.tsx`
- Modify: `site/src/lib/page-meta.ts` (recebe o idioma e define `document.documentElement.lang` como `pt-BR` ou `en`), `site/src/App.tsx` (envolve tudo em `LangProvider`)
- Test: `site/src/i18n/index.test.tsx`

**Interfaces:**
- Produces:
  - `export type Lang = "pt" | "en"`
  - `export const LANG_KEY = "brisasync_site_lang"`
  - `export function detectLang(stored: string | null, navLangs: readonly string[]): Lang`
  - `export function LangProvider(props: { children: ReactNode }): JSX.Element`
  - `export function useLang(): { lang: Lang; setLang: (l: Lang) => void }`
  - `export function defineDict<T extends Record<string, ReactNode>>(pt: T, en: Record<keyof T, ReactNode>): Record<Lang, Record<keyof T, ReactNode>>`
  - `export function useT<K extends string>(d: Record<Lang, Record<K, ReactNode>>): Record<K, ReactNode>`
  - `LangSwitch`: dois botões "PT-BR" e "EN" em um grupo com `aria-label`, `aria-pressed` e `data-testid="lang-pt"` e `"lang-en"`.

- [ ] **Step 1:** Escrever os testes: `detectLang("en", ["pt-BR"]) === "en"`; `detectLang(null, ["en-US"]) === "en"`; `detectLang(null, ["pt-BR", "en"]) === "pt"`; `detectLang("xx", [])  === "pt"`. Teste de render: com `LangProvider`, clicar em `lang-en` grava `localStorage[LANG_KEY] === "en"`, troca `document.documentElement.lang` para `en` e `useT` devolve o texto em inglês.
- [ ] **Step 2:** Rodar e ver falhar.
- [ ] **Step 3:** Implementar. Estado inicial lido de `localStorage` dentro de `try/catch` e de `navigator.languages`. `defineDict` só repassa os dois objetos; a paridade de chaves é garantida pelo tipo.
- [ ] **Step 4:** Colocar `LangSwitch` no `Nav` de `home.tsx` e no cabeçalho dos `doc-shell`.
- [ ] **Step 5:** Rodar os testes e `npm run typecheck`; ambos devem passar.

### Task 4: Página inicial em PT e EN, com a rc.1

**Files:**
- Create: `site/src/i18n/home.tsx`
- Modify: `site/src/pages/home.tsx`
- Test: `site/src/pages/home.test.tsx`

**Interfaces:**
- Consumes: `PACKAGES`, `VERSION`, `formatSize` (Task 2); `useT`, `defineDict`, `useLang` (Task 3).
- Produces: `homeDict = defineDict({...pt}, {...en})` com todas as strings da página.

- [ ] **Step 1:** Escrever o teste de render da `Home` nos dois idiomas:
  - Em PT, o texto contém `1.2.0-rc.1`, não contém `beta` (sem diferenciar maiúsculas) e mostra a linha "Arch, Manjaro, EndeavourOS" com o comando `makepkg -si`.
  - Em EN, o texto não contém nenhum destes marcadores de português: ` você `, `Baixar`, `Privacidade`, ` não `, `Novidades`.
  - Em ambos, o botão de download selecionado aponta para o `href` do pacote escolhido.
- [ ] **Step 2:** Rodar e ver falhar.
- [ ] **Step 3:** Mover todos os textos fixos de `home.tsx` para `homeDict`. O PT é o texto do Revamp. O EN vem de `PAGE_I18N.en` do `docs/index.html` quando houver correspondência, e é escrito por mim onde não houver. Valores com `<strong>`, `<em>` ou `Link` são JSX no `.tsx`.
- [ ] **Step 4:** Trocar as constantes de download (`LINUX`, `WIN`, `VERSION`) por `PACKAGES`. A linha do Arch mostra "Ver PKGBUILD" em vez de "Baixar", porque o link é o PKGBUILD.
- [ ] **Step 5:** Textos da versão candidata:
  - O selo "BETA" vira "RC".
  - O aviso amarelo de beta é substituído pelo `version_note` do `docs/index.html` (PT e EN), com o link para issues.
  - Adicionar a seção "Novidades da 1.2.0-rc.1" (`#novidades`, 8 itens `new_1_*` a `new_8_*` do `docs/index.html`), com entrada no menu.
  - Portar o bloco "Apoie o projeto" (Pix, só em PT) e o bloco em inglês correspondente (`data-lang-block="en"`, `docs/index.html` linha ~670), com `pix-qr.svg` e o código copiável.
- [ ] **Step 6:** A captura de tela da aba "O aplicativo" usa `/assets/images/en/visao-geral.webp` em EN e `/assets/images/visao-geral.webp` em PT (com `srcset` de 820 w).
- [ ] **Step 7:** Rodar os testes e `npm run typecheck`; ambos devem passar.

### Task 5: Guias OAuth (Google e Dropbox) em PT e EN

**Files:**
- Create: `site/src/i18n/guia-oauth.tsx`, `site/src/i18n/guia-oauth-dropbox.tsx`
- Modify: `site/src/pages/guia-oauth.tsx`, `site/src/pages/guia-oauth-dropbox.tsx`
- Test: `site/src/pages/guias.test.tsx`

**Interfaces:**
- Consumes: `defineDict`, `useT`, `useLang`.
- Produces: `guiaOauthDict`, `guiaOauthDropboxDict`.

- [ ] **Step 1:** Escrever o teste: renderizar cada guia em EN, sem os marcadores de português da Task 4 e com `document.documentElement.lang === "en"`; em PT, com `pt-BR`.
- [ ] **Step 2:** Rodar e ver falhar.
- [ ] **Step 3:** Extrair os textos PT do Revamp. O EN vem de `PAGE_I18N.en` em `docs/guia-oauth.html` (67 chaves) e `docs/guia-oauth-dropbox.html` (68 chaves). Onde o texto do Revamp divergir do HTML antigo, manter o do Revamp em PT e reescrever o EN no mesmo sentido.
- [ ] **Step 4:** Rodar os testes e `npm run typecheck`; ambos devem passar.

### Task 6: Privacidade e Ajuda em PT e EN

**Files:**
- Create: `site/src/i18n/privacidade.tsx`, `site/src/i18n/ajuda.tsx`
- Modify: `site/src/pages/privacidade.tsx`, `site/src/pages/ajuda.tsx`, `site/src/components/docs/privacy-blocks.tsx`
- Test: `site/src/pages/privacidade-ajuda.test.tsx`

**Interfaces:**
- Consumes: igual à Task 5.
- Produces: `privacidadeDict`, `ajudaDict`.

- [ ] **Step 1:** Mesmo teste da Task 5, para `Privacidade` e `Ajuda`.
- [ ] **Step 2:** Rodar e ver falhar.
- [ ] **Step 3:** `privacidade`: EN a partir de `PAGE_I18N.en` em `docs/privacidade.html` (16 chaves), cuidando para que o conteúdo jurídico continue idêntico ao de `PRIVACIDADE.md`. `ajuda` não existe no site atual: EN escrito por mim, fiel ao PT do Revamp, sem acrescentar afirmações novas.
- [ ] **Step 4:** Rodar os testes e `npm run typecheck`; ambos devem passar.

### Task 7: Publicação em `docs/`

**Files:**
- Create: `site/scripts/publish.mjs`, `site/scripts/publish.test.mjs`
- Modify: `site/index.html` (meta, canonical `https://brisasync.com.br/`, og e `<noscript>`), `site/package.json` (script `publish`: `vite build && node scripts/publish.mjs`)

**Interfaces:**
- Consumes: `site/dist/` gerado pelo build.
- Produces: `node scripts/publish.mjs [--dest <dir>]` (padrão `../docs`).

- [ ] **Step 1:** Escrever o teste com um destino temporário. Após a publicação:
  - existem `index.html`, `ajuda/index.html`, `guia-oauth.html`, `guia-oauth-dropbox.html`, `privacidade.html` e `404.html`, todos com o mesmo conteúdo do `dist/index.html`;
  - `CNAME` e `.nojekyll` do destino têm o mesmo hash de antes;
  - nenhum arquivo preexistente foi removido;
  - nenhum arquivo de `dist` (HTML, CSS, JS) contém `fonts.googleapis`, `fonts.gstatic` ou outro `https://` que não seja `github.com`, `raw.githubusercontent.com` ou `brisasync.com.br`;
  - o `index.html` contém um `<noscript>` com link para `https://github.com/fabio-agreles/BrisaSync/releases`.
- [ ] **Step 2:** Rodar e ver falhar.
- [ ] **Step 3:** Implementar `publish.mjs`: copia `dist/` por cima do destino (sobrescreve, nunca apaga) e depois cria as cópias do `index.html` por rota. Depende só de módulos nativos do Node.
- [ ] **Step 4:** Rodar o teste e ver passar. Depois rodar `npm run publish` de verdade, apontando para `../docs`.

### Task 8: Referências do repositório e verificação final

**Files:**
- Modify: o que o `grep` achar (scripts de release, CI, READMEs)

- [ ] **Step 1:** `grep -rn "docs/index.html\|docs/site\.\|guia-oauth\|privacidade.html" --exclude-dir=node_modules --exclude-dir=.git --exclude-dir=docs .` (inclui `.github/workflows`, `scripts/`, `app/scripts/`, `README*.md`). Cada referência que dependa do HTML antigo (por exemplo um script que troca a versão no `docs/index.html`) é ajustada para apontar para `site/src/lib/release.ts`. Links públicos continuam iguais.
- [ ] **Step 2:** Servir `docs/` (`npx vite preview --outDir ../docs` ou `python3 -m http.server`) e abrir no navegador a home e cada página, em PT e EN, em largura de celular e de desktop. Conferir a troca de idioma, a persistência após recarregar, o tema escuro, o seletor de pacotes (incluindo Arch), as seções Novidades e Pix e a ausência de erros no console.
- [ ] **Step 3:** Conferir os links de download: para cada `href` de `PACKAGES` que não seja o PKGBUILD, `curl -sIL -o /dev/null -w "%{http_code}" <url>` deve devolver `200`. Se o shell do computador não alcançar o GitHub, rodar este passo no ambiente em nuvem e dizer isso no relatório.
- [ ] **Step 4:** `grep -ril beta docs/index.html docs/assets/*.js` não deve achar a palavra em textos visíveis (comentários de código do bundle não contam).
- [ ] **Step 5:** `graphify update .` (se o comando não existir, informar que o grafo continua defasado). Rodar `git status --short` e listar para o usuário os arquivos órfãos de `docs/` (`site.css`, `site.js`) para decidir se apaga.
