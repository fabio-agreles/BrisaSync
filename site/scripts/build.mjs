// Build para publicação: gera dist-build/<timestamp> sem limpar nada.
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'vite';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const stamp = new Date().toISOString().replace(/[-:T]/g, '').slice(0, 14);
const outDir = path.join(root, 'dist-build', stamp);
await build({ root, build: { outDir, emptyOutDir: false } });
console.log(`build: ${outDir}`);
