import type { ReactNode } from "react";
import { Fragment } from "react";
import { DocReveal } from "./doc-shell";
import { C } from "./blocks";
export { B, C, Ext, H2, P } from "./blocks";

/** Caminho de arquivo que quebra a linha depois de "/", "\\" e ".", e não no meio de um nome. */
export function Caminho({ children }: { children: string }) {
  const partes = children.split(/(?<=[/\\.])/);
  return (
    <C>
      {partes.map((parte, i) => (
        <Fragment key={i}>
          {parte}
          {i < partes.length - 1 && <wbr />}
        </Fragment>
      ))}
    </C>
  );
}

/**
 * Tabela de documento: colunas com largura fixa (`widths`, em %) e quebra em
 * qualquer ponto para caminhos longos; no celular vira uma lista.
 */
export function DocTable({ head, rows, widths }: { head: ReactNode[]; rows: ReactNode[][]; widths?: number[] }) {
  return (
    <DocReveal>
      <div className="mt-6 overflow-hidden rounded-2xl border border-[hsl(var(--border))] bg-[hsl(var(--card))]">
        <table className="hidden w-full table-fixed text-left text-[15px] md:table">
          {widths && (
            <colgroup>
              {widths.map((w, i) => <col key={i} style={{ width: `${w}%` }} />)}
            </colgroup>
          )}
          <thead className="bg-[hsl(var(--secondary))] font-mono text-[11px] uppercase tracking-[0.16em] text-[hsl(var(--muted-foreground))]">
            <tr>{head.map((h, i) => <th key={i} scope="col" className="px-5 py-3 font-medium">{h}</th>)}</tr>
          </thead>
          <tbody>
            {rows.map((r, k) => (
              <tr key={k} className="border-t border-[hsl(var(--border))] align-top">
                {r.map((c, j) => <td key={j} className={`px-5 py-4 leading-relaxed [overflow-wrap:anywhere] ${j === 0 ? "font-medium text-[hsl(var(--foreground))]" : "text-[hsl(var(--muted-foreground))]"}`}>{c}</td>)}
              </tr>
            ))}
          </tbody>
        </table>
        <dl className="md:hidden">
          {rows.map((r, k) => (
            <div key={k} className="border-b border-[hsl(var(--border))] p-5 last:border-b-0">
              <dt className="font-medium">{r[0]}</dt>
              {r.slice(1).map((c, j) => (
                <dd key={j} className="mt-2 text-[15px] text-[hsl(var(--muted-foreground))] [overflow-wrap:anywhere]">
                  <span className="mb-1 block font-mono text-[10px] uppercase tracking-[0.16em]">{head[j + 1]}</span>{c}
                </dd>
              ))}
            </div>
          ))}
        </dl>
      </div>
    </DocReveal>
  );
}
