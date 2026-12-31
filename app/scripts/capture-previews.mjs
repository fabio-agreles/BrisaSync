#!/usr/bin/env node
// Captura as prévias usadas nos READMEs, no metainfo do Flatpak e no site.
// Roda contra o build web em modo demonstração (dados simulados):
//   npm run build && npx vite preview --port 4173 &  node scripts/capture-previews.mjs
//
// Saída:
//   docs/previews/preview-*.png      em português (README.pt-BR, app/README, metainfo)
//   docs/previews/en/preview-*.png   em inglês (README.md)
//   site/public/assets/images/*.png e images/en/*.png  (chegam a docs/ por `npm run publish`, em site/)
//   site/public/assets/images/*.webp e *-820.webp (e em images/en/): as que a página
//     inicial do site mostra. Antes só os .png eram trocados e o site seguia com a
//     captura da rc.1.

import { mkdir, copyFile, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import process from "node:process";
import { pathToFileURL } from "node:url";

const BASE = process.env.PREVIEW_URL ?? "http://localhost:4173";
const OUT = process.env.PREVIEW_DIR ?? path.join("docs", "previews");
const SITE_IMAGES = path.resolve("..", "site", "public", "assets", "images");

/** Larguras dos WebP do site (`srcSet` de `site/src/pages/home.tsx`). */
const LARGURAS_WEBP = [
  { largura: 1240, sufixo: "" },
  { largura: 820, sufixo: "-820" },
];

// 1240x900 @2x = 2480x1800, o tamanho padrão do metainfo e da documentação.
const VIEWPORT = { width: 1240, height: 900 };
const SCALE = 2;

const TEXTOS = {
  pt: {
    visaoGeral: "Visão geral",
    arquivos: "Arquivos",
    pastas: "Pastas",
    atividade: "Atividade",
    conflitos: "Conflitos",
    lixeira: "Lixeira",
    ajustes: "Ajustes",
    adicionarPasta: "Adicionar pasta",
    limpar: "Limpar",
    avancado: "Avançado · Google Drive",
    abaContas: "Contas e Avançado",
    tema: /^Ativar tema (escuro|claro)$/,
  },
  en: {
    visaoGeral: "Overview",
    arquivos: "Files",
    pastas: "Folders",
    atividade: "Activity",
    conflitos: "Conflicts",
    lixeira: "Trash",
    ajustes: "Settings",
    adicionarPasta: "Add folder",
    limpar: "Clear",
    avancado: "Advanced · Google Drive",
    abaContas: "Accounts & Advanced",
    tema: /^Switch to (dark|light) theme$/,
  },
};

async function loadPlaywright() {
  const alvo = process.env.PLAYWRIGHT_CORE;
  if (alvo) {
    const mod = await import(pathToFileURL(path.resolve(alvo, "index.js")).href);
    return mod.default ?? mod;
  }
  for (const nome of ["playwright-core", "playwright"]) {
    try {
      const mod = await import(nome);
      return mod.default ?? mod;
    } catch {
      // tenta o próximo
    }
  }
  console.error("capture-previews: playwright-core não encontrado (ou defina PLAYWRIGHT_CORE).");
  process.exit(1);
}

async function main() {
  const { chromium } = await loadPlaywright();
  const browser = await chromium.launch({
    executablePath: process.env.CHROME_PATH || undefined,
    args: ["--no-sandbox", "--disable-setuid-sandbox"],
  });
  const context = await browser.newContext({ viewport: VIEWPORT, deviceScaleFactor: SCALE });
  const page = await context.newPage();

  const nav = async (label) => {
    await page.locator(".sidebar").getByRole("button", { name: new RegExp(`^${label}`) }).first().click();
    await page.evaluate(() => {
      document.querySelector(".content")?.scrollTo(0, 0);
      window.scrollTo(0, 0);
    });
    await page.waitForTimeout(400);
  };

  const conjunto = async (lang, dir) => {
    const T = TEXTOS[lang];
    await mkdir(dir, { recursive: true });
    const shot = async (nome) => {
      const arquivo = path.join(dir, `preview-${nome}.png`);
      await page.waitForTimeout(600);
      await page.screenshot({ path: arquivo });
      console.log(`✔ ${arquivo}`);
    };
    const modal = async (botao, nome) => {
      const alvo = page.getByRole("button", { name: botao, exact: true }).first();
      if (await alvo.count()) {
        await alvo.click();
        await page.waitForTimeout(500);
        await shot(nome);
        await page.keyboard.press("Escape");
        await page.waitForTimeout(300);
      } else {
        console.warn(`! botão "${botao}" não encontrado; pulei ${nome}`);
      }
    };

    await nav(T.visaoGeral);
    await shot("dashboard");
    await nav(T.pastas);
    await shot("folders");
    await modal(T.adicionarPasta, "add-folder");
    await nav(T.arquivos);
    await shot("files");
    await nav(T.atividade);
    await shot("activity");
    await modal(T.limpar, "activity-clear");
    await nav(T.conflitos);
    await shot("conflicts");
    await nav(T.lixeira);
    await shot("trash");
    await nav(T.ajustes);
    await shot("settings");
    await page.getByRole("tab", { name: T.abaContas }).first().click();
    await page.waitForTimeout(400);
    const adv = page.locator(`text=${T.avancado}`);
    if (await adv.count()) {
      await adv.first().scrollIntoViewIfNeeded();
      await page.waitForTimeout(400);
      await shot("settings-advanced");
    }
    await nav(T.visaoGeral);
    await page.keyboard.press("Control+k");
    await page.waitForTimeout(500);
    await shot("palette");
    await page.keyboard.press("Escape");
    await page.waitForTimeout(300);

    await page.getByRole("button", { name: T.tema }).first().click();
    await nav(T.visaoGeral);
    await shot("dark");
    await page.getByRole("button", { name: T.tema }).first().click(); // volta ao tema claro
    await page.waitForTimeout(300);
  };

  await page.goto(BASE, { waitUntil: "networkidle" });
  await page.waitForSelector("text=Visão geral");
  // Esconde o selo "Modo demonstração" das fotos.
  await page.addStyleTag({ content: ".sidebar .sidebar-card:last-child { display: none }" });

  await conjunto("pt", OUT);

  // Idioma em Ajustes → Geral (vale na hora).
  await nav(TEXTOS.pt.ajustes);
  await page.getByRole("button", { name: "English" }).first().click();
  await page.waitForTimeout(500);
  await conjunto("en", path.join(OUT, "en"));

  // Imagens do site (mesmos nomes de antes).
  const SITE_EN = path.join(SITE_IMAGES, "en");
  await mkdir(SITE_EN, { recursive: true });
  const mapa = {
    dashboard: "visao-geral.png",
    folders: "pastas.png",
    files: "arquivos.png",
    trash: "lixeira.png",
    settings: "ajustes.png",
    dark: "tema-escuro.png",
  };
  // WebP pelo próprio Chromium (canvas.toDataURL), sem dependência a mais.
  const paraWebp = async (png, destinoSemExtensao) => {
    const base64 = (await readFile(png)).toString("base64");
    for (const { largura, sufixo } of LARGURAS_WEBP) {
      const dataUrl = await page.evaluate(
        async ({ base64, largura }) => {
          const img = new Image();
          img.src = `data:image/png;base64,${base64}`;
          await img.decode();
          const canvas = document.createElement("canvas");
          canvas.width = largura;
          canvas.height = Math.round((img.naturalHeight * largura) / img.naturalWidth);
          const ctx = canvas.getContext("2d");
          ctx.imageSmoothingQuality = "high";
          ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
          return canvas.toDataURL("image/webp", 0.86);
        },
        { base64, largura },
      );
      const arquivo = `${destinoSemExtensao}${sufixo}.webp`;
      await writeFile(arquivo, Buffer.from(dataUrl.split(",")[1], "base64"));
      console.log(`✔ ${arquivo}`);
    }
  };
  for (const [origem, destino] of Object.entries(mapa)) {
    const pt = path.join(OUT, `preview-${origem}.png`);
    const en = path.join(OUT, "en", `preview-${origem}.png`);
    await copyFile(pt, path.join(SITE_IMAGES, destino));
    await copyFile(en, path.join(SITE_EN, destino));
    await paraWebp(pt, path.join(SITE_IMAGES, destino.replace(/\.png$/, "")));
    await paraWebp(en, path.join(SITE_EN, destino.replace(/\.png$/, "")));
  }
  console.log("✔ Imagens do site atualizadas (site/public/assets/images e images/en, .png e .webp).");

  await context.close();
  await browser.close();
}

main().catch((erro) => {
  console.error(erro);
  process.exit(1);
});
