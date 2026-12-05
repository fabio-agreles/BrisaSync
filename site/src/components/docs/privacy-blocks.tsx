import type { ReactNode } from "react";
import { DocReveal } from "./doc-shell";
export { B, C, Ext, H2, P } from "./blocks";

export function DocTable({ head, rows }: { head: ReactNode[]; rows: ReactNode[][] }) {
  return (
    <DocReveal>
      <div className="mt-6 overflow-hidden rounded-2xl border border-[hsl(var(--border))] bg-[hsl(var(--card))]">
        <table className="hidden w-full text-left text-[15px] md:table">
          <thead className="bg-[hsl(var(--secondary))] font-mono text-[11px] uppercase tracking-[0.16em] text-[hsl(var(--muted-foreground))]">
            <tr>{head.map((h, i) => <th key={i} scope="col" className="px-5 py-3 font-medium">{h}</th>)}</tr>
          </thead>
          <tbody>
            {rows.map((r, k) => (
              <tr key={k} className="border-t border-[hsl(var(--border))] align-top">
                {r.map((c, j) => <td key={j} className={`px-5 py-4 leading-relaxed ${j === 0 ? "font-medium text-[hsl(var(--foreground))]" : "text-[hsl(var(--muted-foreground))]"}`}>{c}</td>)}
              </tr>
            ))}
          </tbody>
        </table>
        <dl className="md:hidden">
          {rows.map((r, k) => (
            <div key={k} className="border-b border-[hsl(var(--border))] p-5 last:border-b-0">
              <dt className="font-medium">{r[0]}</dt>
              {r.slice(1).map((c, j) => (
                <dd key={j} className="mt-2 text-[15px] text-[hsl(var(--muted-foreground))]">
                  <span className="mr-2 font-mono text-[10px] uppercase tracking-[0.16em]">{head[j + 1]}</span>{c}
                </dd>
              ))}
            </div>
          ))}
        </dl>
      </div>
    </DocReveal>
  );
}
