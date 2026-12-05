// Rodar: node --test scripts/publish.test.mjs   (dentro de site/)
// Usa apenas diretórios temporários; nunca toca em ../docs.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const script = path.join(here, 'publish.mjs');
const REPO_URL = 'https://github.com/fabio-agreles/BrisaSync/releases';
const sha = (p) => createHash('sha256').update(fs.readFileSync(p)).digest('hex');
const SITE = 'https://brisasync.com.br';
const ROUTE_URLS = {
  'index.html': `${SITE}/`,
  'ajuda/index.html': `${SITE}/ajuda/`,
  'guia-oauth.html': `${SITE}/guia-oauth.html`,
  'guia-oauth-dropbox.html': `${SITE}/guia-oauth-dropbox.html`,
  'privacidade.html': `${SITE}/privacidade.html`,
  '404.html': `${SITE}/`,
};
const withUrl = (html, url) =>
  html.replace('rel="canonical" href="https://brisasync.com.br/"', `rel="canonical" href="${url}"`)
    .replace('property="og:url" content="https://brisasync.com.br/"', `property="og:url" content="${url}"`);
const ROUTES = [
  'index.html', 'ajuda/index.html', 'guia-oauth.html',
  'guia-oauth-dropbox.html', 'privacidade.html', '404.html',
];

function mk(prefix) {
  return fs.mkdtempSync(path.join(os.tmpdir(), prefix));
}
function write(root, rel, content) {
  const p = path.join(root, rel);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, content);
}
function fixtureSrc(extra = {}) {
  const src = mk('bs-src-');
  const html = `<!doctype html><html><head><link rel="canonical" href="https://brisasync.com.br/" /><meta property="og:url" content="https://brisasync.com.br/" /></head><body><noscript><a href="${REPO_URL}">releases</a></noscript><div id="root"></div><script type="module" src="/assets/index-abc.js"></script></body></html>`;
  write(src, 'index.html', html);
  write(src, 'assets/index-abc.js', 'console.log("ok")');
  write(src, 'assets/index-abc.css', 'body{color:red}');
  write(src, 'robots.txt', 'User-agent: *');
  for (const [k, v] of Object.entries(extra)) write(src, k, v);
  return { src, html };
}
function fixtureDest() {
  const dest = mk('bs-dest-');
  write(dest, 'CNAME', 'brisasync.com.br\n');
  write(dest, '.nojekyll', '');
  write(dest, 'site.css', 'orfao{}');
  write(dest, 'privacidade.html', 'ANTIGO');
  return dest;
}
const run = (src, dest) =>
  spawnSync(process.execPath, [script, '--src', src, '--dest', dest], { encoding: 'utf8' });

test('copia dist e cria index.html por rota (idênticas, exceto canonical e og:url), sem remover nada', () => {
  const { src, html } = fixtureSrc();
  const dest = fixtureDest();
  const before = fs.readdirSync(dest);
  const r = run(src, dest);
  assert.equal(r.status, 0, r.stderr + r.stdout);
  for (const rel of ROUTES) {
    assert.equal(fs.readFileSync(path.join(dest, rel), 'utf8'), withUrl(html, ROUTE_URLS[rel]), rel);
  }
  assert.ok(fs.existsSync(path.join(dest, 'assets/index-abc.js')));
  assert.ok(fs.existsSync(path.join(dest, 'assets/index-abc.css')));
  for (const f of before) assert.ok(fs.existsSync(path.join(dest, f)), `removido: ${f}`);
  assert.equal(fs.readFileSync(path.join(dest, 'site.css'), 'utf8'), 'orfao{}');
});

test('CNAME e .nojekyll mantêm o mesmo hash', () => {
  const { src } = fixtureSrc();
  const dest = fixtureDest();
  const a = [sha(path.join(dest, 'CNAME')), sha(path.join(dest, '.nojekyll'))];
  assert.equal(run(src, dest).status, 0);
  assert.deepEqual([sha(path.join(dest, 'CNAME')), sha(path.join(dest, '.nojekyll'))], a);
});

test('recusa src com https:// fora da lista (fonts.googleapis)', () => {
  const { src } = fixtureSrc({ 'assets/x.css': '@import url(https://fonts.googleapis.com/css2?family=X);' });
  const dest = fixtureDest();
  const r = run(src, dest);
  assert.notEqual(r.status, 0);
  assert.match(r.stderr, /fonts\.googleapis/);
  assert.equal(fs.readFileSync(path.join(dest, 'privacidade.html'), 'utf8'), 'ANTIGO');
});

test('recusa index.html sem <noscript> com link de releases', () => {
  const { src } = fixtureSrc({ 'index.html': '<html><body><div id="root"></div></body></html>' });
  const r = run(src, fixtureDest());
  assert.notEqual(r.status, 0);
  assert.match(r.stderr, /noscript/i);
});

test('site/index.html tem <noscript> com o link de releases e sem terceiros', () => {
  const html = fs.readFileSync(path.join(here, '..', 'index.html'), 'utf8');
  assert.match(html, /<noscript>[\s\S]*https:\/\/github\.com\/fabio-agreles\/BrisaSync\/releases[\s\S]*<\/noscript>/);
  assert.match(html, /rel="canonical" href="https:\/\/brisasync\.com\.br\/"/);
});

test('canonical e og:url de cada rota apontam para a própria URL', () => {
  const { src } = fixtureSrc();
  const dest = fixtureDest();
  assert.equal(run(src, dest).status, 0);
  for (const [rel, url] of Object.entries(ROUTE_URLS)) {
    const out = fs.readFileSync(path.join(dest, rel), 'utf8');
    assert.ok(out.includes(`<link rel="canonical" href="${url}" />`), `canonical ${rel}`);
    assert.ok(out.includes(`<meta property="og:url" content="${url}" />`), `og:url ${rel}`);
  }
  assert.ok(fs.readFileSync(path.join(dest, 'privacidade.html'), 'utf8').includes(`${SITE}/privacidade.html`));
});
