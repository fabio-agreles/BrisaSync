import { describe, expect, it } from "vitest";

// O vitest não devolve o conteúdo de `?raw` para CSS; lê o arquivo direto do disco.
// (O projeto não tem @types/node, então o módulo vem por getBuiltinModule.)
const nodo = (globalThis as unknown as {
  process: {
    cwd: () => string;
    getBuiltinModule: (nome: string) => { readFileSync: (caminho: string, e: string) => string };
  };
}).process;
const css = nodo.getBuiltinModule("node:fs").readFileSync(`${nodo.cwd()}/src/styles.css`, "utf-8");

type RGBA = [number, number, number, number];

function bloco(seletor: string): string {
  const inicio = css.indexOf(`${seletor} {`);
  if (inicio < 0) throw new Error(`bloco não encontrado: ${seletor}`);
  return css.slice(inicio, css.indexOf("\n}", inicio));
}

function variaveis(seletor: string): Record<string, string> {
  const saida: Record<string, string> = {};
  for (const m of bloco(seletor).matchAll(/--([a-z0-9-]+):\s*([^;]+);/g)) saida[m[1]] = m[2].trim();
  return saida;
}

function cor(texto: string): RGBA {
  const hex = texto.match(/^#([0-9a-f]{6})$/i);
  if (hex) {
    const n = parseInt(hex[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255, 1];
  }
  const rgba = texto.match(/^rgba?\(([^)]+)\)$/);
  if (rgba) {
    const [r, g, b, a = "1"] = rgba[1].split(",").map((x) => x.trim());
    return [Number(r), Number(g), Number(b), Number(a)];
  }
  throw new Error(`cor não reconhecida: ${texto}`);
}

/** Cor `de` com a opacidade dela, composta sobre `base` opaca. */
function sobre(de: RGBA, base: RGBA): RGBA {
  const a = de[3];
  return [0, 1, 2].map((i) => Math.round(de[i] * a + base[i] * (1 - a))).concat(1) as RGBA;
}

function luminancia([r, g, b]: RGBA): number {
  const f = (c: number) => {
    const v = c / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
}

function razao(a: RGBA, b: RGBA): number {
  const [alto, baixo] = [luminancia(a), luminancia(b)].sort((x, y) => y - x);
  return (alto + 0.05) / (baixo + 0.05);
}

/** A variável de cor do fundo de um seletor. */
const corDe = (seletor: string) => bloco(seletor).match(/background: var\(--([a-z0-9-]+)\)/)![1];

const claro = variaveis(":root");
const escuro = { ...claro, ...variaveis(':root[data-theme="dark"]') };
const BRANCO: RGBA = [255, 255, 255, 1];

describe.each([
  ["claro", claro],
  ["escuro", escuro],
])("contraste AA no tema %s", (_nome, v) => {
  const t = (nome: string) => cor(v[nome]);
  const bg = t("bg");
  const superficie = t("surface");

  const pares: [string, RGBA, RGBA][] = [
    ["texto sobre fundo", t("text"), bg],
    ["texto sobre superfície", t("text"), superficie],
    ["texto suave sobre superfície", t("text-soft"), superficie],
    ["muted sobre fundo", t("muted"), bg],
    ["muted sobre superfície", t("muted"), superficie],
    ["muted sobre surface-3 (selo neutro)", t("muted"), t("surface-3")],
    ["link (accent-ink) sobre fundo", t("accent-ink"), bg],
    ["selo info", t("accent-ink"), sobre(t("accent-soft"), superficie)],
    ["selo ok", t("ok-ink"), sobre(t("ok-soft"), superficie)],
    ["selo warn", t("warn-ink"), sobre(t("warn-soft"), superficie)],
    ["selo danger", t("danger-ink"), sobre(t("danger-soft"), superficie)],
    ["item ativo da navegação", t("accent-ink"), sobre(t("accent-soft"), superficie)],
    ["botão primário (início do degradê)", BRANCO, t("cta-from")],
    ["botão primário (fim do degradê)", BRANCO, t("cta-to")],
    ["contador no item ativo da navegação", t("accent-ink"), cor(v[corDe(".nav-item.active .nav-count")])],
    ["número do passo atual do assistente", BRANCO, cor(v[corDe(".drive-etapas li.atual button")])],
    ["número do passo concluído (onboarding)", BRANCO, t("ok-solid")],
  ];

  it.each(pares)("%s ≥ 4,5:1", (_rotulo, texto, fundo) => {
    expect(razao(texto, fundo)).toBeGreaterThanOrEqual(4.5);
  });
});

describe("banner da Visão geral: texto branco em todo o degradê", () => {
  for (const seletor of [".hero", ".hero.idle", ".hero.paused", ".hero.error"]) {
    const paradas = [...bloco(seletor).matchAll(/linear-gradient\(125deg,([^;]+)\)/g)]
      .flatMap((m) => [...m[1].matchAll(/#[0-9a-f]{6}/gi)].map((x) => x[0]));

    it(`${seletor} tem paradas de cor`, () => expect(paradas.length).toBeGreaterThanOrEqual(3));

    it.each(paradas)(`${seletor}: branco, subtítulo e rótulos sobre %s`, (hex) => {
      const fundo = cor(hex);
      const alfa = (seletorTexto: string) =>
        Number(bloco(seletorTexto).match(/color: rgba\(255, 255, 255, ([0-9.]+)\)/)![1]);
      expect(razao(BRANCO, fundo)).toBeGreaterThanOrEqual(4.5);
      expect(razao(sobre([255, 255, 255, alfa(".hero-sub")], fundo), fundo)).toBeGreaterThanOrEqual(4.5);
      expect(razao(sobre([255, 255, 255, alfa(".hero-stat-label")], fundo), fundo)).toBeGreaterThanOrEqual(4.5);
    });
  }
});

describe("botões sobre o banner: branco ≥ 4,5:1 no pior ponto do fundo", () => {
  const alfaDoBotao = (seletor: string) =>
    Number(bloco(seletor).match(/background: rgba\(0, 0, 0, ([0-9.]+)\)/)![1]);

  for (const seletor of [".hero", ".hero.idle", ".hero.paused", ".hero.error"]) {
    const b = bloco(seletor);
    const paradas = [...b.matchAll(/linear-gradient\(125deg,([^;]+)\)/g)].flatMap((m) =>
      [...m[1].matchAll(/#[0-9a-f]{6}/gi)].map((x) => x[0]),
    );
    // Pior caso: todos os brilhos radiais somados sobre a parada mais clara.
    const brilho = [...b.matchAll(/radial-gradient\([^;]*?rgba\(255, 255, 255, ([0-9.]+)\)/g)].reduce(
      (soma, m) => soma + Number(m[1]),
      0,
    );

    it.each([".btn.on-hero", ".btn.on-hero:hover"])(`${seletor}: %s`, (botao) => {
      for (const hex of paradas) {
        const fundo = sobre([255, 255, 255, Math.min(brilho, 1)], cor(hex));
        const comBotao = sobre([0, 0, 0, alfaDoBotao(botao)], fundo);
        expect(razao(BRANCO, comBotao)).toBeGreaterThanOrEqual(4.5);
      }
    });
  }
});

describe("modal em janela baixa", () => {
  it("limita a altura à janela e rola só o corpo", () => {
    expect(bloco(".modal")).toMatch(/max-height:\s*100%/);
    expect(bloco(".modal")).toMatch(/flex-direction:\s*column/);
    expect(bloco(".modal-body")).toMatch(/overflow-y:\s*auto/);
    expect(bloco(".modal-body")).toMatch(/min-height:\s*0/);
    expect(bloco(".modal-head,\n.modal-foot")).toMatch(/flex:\s*none/);
  });

  it("o recuo do topo tem teto, para não roubar altura de janelas altas", () => {
    expect(bloco(".overlay")).toMatch(/padding:\s*min\(12vh,\s*72px\)/);
  });
});

describe("escala de tokens: nada de tamanho ou raio solto no CSS", () => {
  const linhas = css.split("\n");

  it("todo font-size usa a escala --fs-*", () => {
    const soltos = linhas.filter((l) => /^\s*font-size:/.test(l) && !/var\(--fs-(xs|sm|md|base|lg|xl|2xl|3xl)\)|inherit/.test(l));
    expect(soltos).toEqual([]);
  });

  it("todo border-radius usa token (exceto círculo 50% e cantos compostos)", () => {
    const soltos = linhas.filter(
      (l) =>
        /^\s*border-radius:/.test(l) &&
        !/var\(--radius/.test(l) &&
        !/inherit|50%/.test(l) &&
        !/^\s*border-radius: 0 3px 3px 0;/.test(l),
    );
    expect(soltos).toEqual([]);
  });

  it("o piso de 11px (--fs-xs) fica só nos contadores e na pílula beta", () => {
    const usos = [...css.matchAll(/([^{}]+)\{([^{}]*var\(--fs-xs\)[^{}]*)\}/g)].map((m) =>
      m[1].trim(),
    );
    expect(usos.sort()).toEqual([".badge-beta", ".nav-count"]);
  });

  it("os tokens da escala existem no :root", () => {
    for (const nome of ["fs-xs", "fs-sm", "fs-md", "fs-base", "fs-lg", "fs-xl", "fs-2xl", "fs-3xl"]) {
      expect(claro[nome]).toMatch(/^\d+px$/);
    }
  });
});

describe("movimento", () => {
  it("sem backdrop-filter (desfoque custa quadros em WebKitGTK)", () => {
    expect(css).not.toMatch(/backdrop-filter\s*:/);
  });

  it("transições e entradas usam as curvas dos tokens, não `ease` solto", () => {
    const soltas = [...css.matchAll(/^\s*(?:transition|animation)\s*:[^;]*\bease\b(?![-\w])[^;]*;/gm)].map(
      (m) => m[0].trim(),
    );
    expect(soltas).toEqual([]);
  });

  it("troca de tela e paleta (uso frequente) não têm entrada animada", () => {
    expect(css).not.toMatch(/\.content > \*\s*\{[^}]*animation/);
    expect(bloco(".palette")).not.toMatch(/animation/);
    expect(bloco(".overlay.palette-overlay")).toMatch(/animation:\s*none/);
  });

  it("as barras de progresso animam transform, não width", () => {
    expect(css).not.toMatch(/transition\s*:[^;]*\bwidth\b/);
  });

  it("prefers-reduced-motion encerra animações infinitas e rolagem suave", () => {
    const bloco = css.match(/@media \(prefers-reduced-motion: reduce\) \{\s*\*,[^}]*\}/)?.[0] ?? "";
    expect(bloco).toContain("animation-iteration-count: 1 !important");
    expect(bloco).toContain("scroll-behavior: auto !important");
  });
});

// Issue #8: um `absolute` sem ancestral posicionado escapa do `overflow` do
// .content e do .app e estica a página, que ganha uma segunda barra de rolagem.
// O jsdom não calcula layout; aqui fica o contrato que evita isso.
describe("só o .content rola", () => {
  it.each([
    [".app", "overflow", "hidden"],
    [".content", "position", "relative"],
    [".content", "overflow-y", "auto"],
    [".sr-only", "position", "absolute"],
  ])("%s mantém %s: %s", (seletor, propriedade, valor) => {
    const declaracoes = [...bloco(`\n${seletor}`).matchAll(/^\s*([a-z-]+):\s*([^;]+);/gm)]
      .filter((m) => m[1] === propriedade)
      .map((m) => m[2].trim());
    expect(declaracoes).toEqual([valor]);
  });
});
