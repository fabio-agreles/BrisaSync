// Copia o build do site para o destino (padrão ../docs), por cima, sem nunca remover nada.
// Uso: node scripts/publish.mjs [--src <dir>] [--dest <dir>]
// Padrão de --src: o diretório mais recente de dist-build/.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const REPO_URL = 'https://github.com/fabio-agreles/BrisaSync/releases';
const SITE_URL = 'https://brisasync.com.br';
// Cópia do index.html por rota; o valor é a URL pública usada em canonical e og:url.
const ROUTE_COPIES = {
  'ajuda/index.html': `${SITE_URL}/ajuda/`,
  'recursos/index.html': `${SITE_URL}/recursos/`,
  'versoes/index.html': `${SITE_URL}/versoes/`,
  'guia-oauth.html': `${SITE_URL}/guia-oauth.html`,
  'guia-oauth-dropbox.html': `${SITE_URL}/guia-oauth-dropbox.html`,
  'privacidade.html': `${SITE_URL}/privacidade.html`,
  '404.html': `${SITE_URL}/`,
};
const ALLOWED_HOSTS = ['github.com', 'raw.githubusercontent.com', 'brisasync.com.br'];
// Apenas texto/identificadores, sem requisição: namespaces e escopo OAuth citado em texto.
// Links de documentação dos guias OAuth (só <a href> clicável, sem requisição automática)
// e redirecionamentos locais citados em texto.
const DOC_LINK_HOSTS = [
  'console.cloud.google.com', 'www.dropbox.com', 'developers.google.com',
  'myaccount.google.com', 'account.live.com', 'myapps.microsoft.com', 'localhost', '127.0.0.1',
];
const IGNORED_URL = /^https?:\/\/(www\.w3\.org\/|www\.googleapis\.com\/auth\/|react\.dev\/|reactjs\.org\/)/;

function fail(msg) {
  console.error(`publish: ${msg}`);
  process.exit(1);
}

function arg(name) {
  const i = process.argv.indexOf(name);
  return i >= 0 ? process.argv[i + 1] : undefined;
}

function latestBuild() {
  const base = path.join(root, 'dist-build');
  if (!fs.existsSync(base)) fail('dist-build/ não existe; rode o build primeiro');
  const dirs = fs.readdirSync(base, { withFileTypes: true })
    .filter((d) => d.isDirectory() && fs.existsSync(path.join(base, d.name, 'index.html')))
    .map((d) => d.name).sort();
  if (!dirs.length) fail('nenhum build em dist-build/');
  return path.join(base, dirs[dirs.length - 1]);
}

function* walk(dir) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) yield* walk(p);
    else yield p;
  }
}

function validate(src) {
  const indexPath = path.join(src, 'index.html');
  if (!fs.existsSync(indexPath)) fail(`${indexPath} não existe`);
  const html = fs.readFileSync(indexPath, 'utf8');
  const ns = html.match(/<noscript>[\s\S]*?<\/noscript>/i);
  if (!ns || !ns[0].includes(REPO_URL)) fail(`index.html sem <noscript> com link para ${REPO_URL}`);
  const bad = new Set();
  for (const f of walk(src)) {
    if (!/\.(html|css|js|mjs)$/.test(f)) continue;
    const text = fs.readFileSync(f, 'utf8');
    for (const m of text.matchAll(/https?:\/\/[^\s"'`)\\<>]+/g)) {
      const url = m[0];
      if (IGNORED_URL.test(url)) continue;
      let host;
      try { host = new URL(url).hostname; } catch { host = url; }
      if (!ALLOWED_HOSTS.concat(DOC_LINK_HOSTS).some((h) => host === h || host.endsWith(`.${h}`))) {
        bad.add(`${path.relative(src, f)}: ${url}`);
      }
    }
  }
  if (bad.size) fail(`URLs de terceiros no build:\n  ${[...bad].join('\n  ')}`);
  return html;
}

function copyOver(from, to) {
  fs.mkdirSync(to, { recursive: true });
  for (const e of fs.readdirSync(from, { withFileTypes: true })) {
    const s = path.join(from, e.name);
    const d = path.join(to, e.name);
    if (e.isDirectory()) copyOver(s, d);
    else fs.copyFileSync(s, d);
  }
}

const src = path.resolve(arg('--src') ?? latestBuild());
const dest = path.resolve(arg('--dest') ?? path.join(root, '..', 'docs'));
const html = validate(src);

copyOver(src, dest);
// Só canonical e og:url mudam por rota; título e descrição ficam por conta do usePageMeta no cliente.
function forRoute(source, url) {
  return source
    .replace(/(<link rel="canonical" href=")[^"]*(")/, `$1${url}$2`)
    .replace(/(<meta property="og:url" content=")[^"]*(")/, `$1${url}$2`);
}
for (const [rel, url] of Object.entries(ROUTE_COPIES)) {
  const p = path.join(dest, rel);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, forRoute(html, url));
}
console.log(`publish: ${src} -> ${dest}`);
