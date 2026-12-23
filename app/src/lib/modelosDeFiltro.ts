/** Modelos prontos de regras de ignorar. Só adicionam ou removem regras visíveis
 *  em `settings.ignoreRules`. O teste `modelos_prontos_valem_como_regras`, em
 *  src-tauri/src/filtro.rs, repete estes valores: mude os dois juntos.
 *
 *  `build/`, `dist/` e `target/` ficam de fora de propósito: são nomes comuns de
 *  pastas de pessoas. */
export const MODELOS: { id: "temporarios" | "programacao" | "office"; regras: string[] }[] = [
  {
    id: "temporarios",
    regras: ["*.tmp", "*.temp", "*.part", "*.crdownload", "Thumbs.db", "desktop.ini", ".DS_Store"],
  },
  {
    id: "programacao",
    regras: [".git/", "node_modules/", "__pycache__/", ".venv/", ".gradle/"],
  },
  { id: "office", regras: ["~$*", ".~lock.*#"] },
];

export type Modelo = (typeof MODELOS)[number];

/** Quantas regras do modelo já estão na lista. */
export function estadoDoModelo(regras: string[], modelo: Modelo): "todas" | "algumas" | "nenhuma" {
  const presentes = modelo.regras.filter((regra) => regras.includes(regra)).length;
  if (presentes === 0) return "nenhuma";
  return presentes === modelo.regras.length ? "todas" : "algumas";
}

/** Nova lista de regras: ligar acrescenta no fim o que falta; desligar tira as
 *  do modelo. As demais ficam como estavam, na mesma ordem. */
export function aplicarModelo(regras: string[], modelo: Modelo, ligar: boolean): string[] {
  if (!ligar) return regras.filter((regra) => !modelo.regras.includes(regra));
  return [...regras, ...modelo.regras.filter((regra) => !regras.includes(regra))];
}
