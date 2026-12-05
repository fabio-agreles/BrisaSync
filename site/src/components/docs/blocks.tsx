import { useId, useState, type ReactNode } from "react";
import { Link } from "wouter";
import { AnimatePresence, motion } from "framer-motion";
import { AlertTriangle, ArrowRight, CheckCircle2, ChevronDown, Info, Lightbulb } from "lucide-react";
import { useT } from "@/i18n";
import { docsCommonDict } from "@/i18n/docs-common";
import { DocReveal } from "./doc-shell";

export function C({ children }: { children: ReactNode }) {
  return <code className="rounded-md border border-[hsl(var(--border))] bg-[hsl(var(--secondary))] px-1.5 py-0.5 font-mono text-[0.86em] text-[hsl(226_52%_22%)]">{children}</code>;
}

export function B({ children }: { children: ReactNode }) {
  return <strong className="font-semibold text-[hsl(var(--foreground))]">{children}</strong>;
}

const tones = {
  info: { I: Info, cls: "border-[hsl(229_82%_58%)]/30 bg-[hsl(229_82%_58%)]/[0.06]", ic: "text-[hsl(var(--primary))]" },
  tip: { I: Lightbulb, cls: "border-[hsl(174_72%_42%)]/35 bg-[hsl(174_72%_42%)]/[0.07]", ic: "text-[hsl(174_72%_32%)]" },
  warn: { I: AlertTriangle, cls: "border-[hsl(38_92%_55%)]/45 bg-[hsl(38_92%_55%)]/10", ic: "text-[hsl(38_85%_40%)]" },
  ok: { I: CheckCircle2, cls: "border-[hsl(174_72%_42%)]/35 bg-[hsl(174_72%_42%)]/[0.07]", ic: "text-[hsl(174_72%_32%)]" },
};

export function Callout({ tone = "info", title, children, testId }: { tone?: keyof typeof tones; title?: ReactNode; children: ReactNode; testId?: string }) {
  const t = tones[tone];
  return (
    <DocReveal>
      <div className={`my-6 flex gap-3.5 rounded-2xl border p-5 text-[15px] leading-relaxed ${t.cls}`} data-testid={testId}>
        <t.I className={`mt-0.5 h-5 w-5 shrink-0 ${t.ic}`} />
        <div className="text-[hsl(var(--foreground))]/85">
          {title && <p className="mb-1 font-semibold text-[hsl(var(--foreground))]">{title}</p>}
          {children}
        </div>
      </div>
    </DocReveal>
  );
}

export function Step({ n, id, title, children }: { n: number; id: string; title: ReactNode; children: ReactNode }) {
  const t = useT(docsCommonDict);
  return (
    <section id={id} className="relative scroll-mt-24 border-t border-[hsl(var(--border))] pb-4 pt-12 first:border-t-0 first:pt-0">
      <DocReveal>
        <div className="flex items-baseline gap-4">
          <span className="font-display text-5xl font-bold leading-none tracking-tight text-[hsl(var(--primary))]/25" aria-hidden="true">{String(n).padStart(2, "0")}</span>
          <h2 className="font-display text-2xl font-semibold tracking-tight sm:text-[1.7rem]">
            <span className="sr-only">{t.step_word} {n}: </span>{title}
          </h2>
        </div>
      </DocReveal>
      <div className="mt-5 text-[16.5px] leading-relaxed text-[hsl(var(--muted-foreground))]">{children}</div>
    </section>
  );
}

export function Steps({ items }: { items: ReactNode[] }) {
  return (
    <ul className="mt-4 space-y-3">
      {items.map((it, k) => (
        <li key={k} className="flex gap-3">
          <span className="mt-[0.6em] h-1.5 w-1.5 shrink-0 rounded-full bg-[hsl(var(--accent))]" aria-hidden="true" />
          <span>{it}</span>
        </li>
      ))}
    </ul>
  );
}

/** Illustrative, non-interactive mock of a provider/app screen. */
export function Mock({ label, children }: { label: string; children: ReactNode }) {
  const t = useT(docsCommonDict);
  return (
    <DocReveal>
      <figure className="mt-7 overflow-hidden rounded-2xl border border-[hsl(226_40%_22%)] bg-[hsl(226_55%_11%)] text-[13px] text-white/85 shadow-[0_30px_60px_-35px_hsl(226_60%_20%/0.6)]" aria-label={`${String(t.mock_illustration)}: ${label}`}>
        <div className="flex items-center gap-1.5 border-b border-white/10 px-4 py-2.5">
          <span className="h-2 w-2 rounded-full bg-white/15" /><span className="h-2 w-2 rounded-full bg-white/15" /><span className="h-2 w-2 rounded-full bg-white/15" />
          <span className="ml-2 font-mono text-[10px] uppercase tracking-[0.18em] text-white/45">{label}</span>
        </div>
        <div className="space-y-2.5 p-4 sm:p-5">{children}</div>
      </figure>
    </DocReveal>
  );
}

export function MockRow({ k, v, mono, hl }: { k?: string; v: ReactNode; mono?: boolean; hl?: boolean }) {
  return (
    <div className={`flex flex-wrap items-center justify-between gap-2 rounded-lg px-3 py-2 ${hl ? "border border-[hsl(174_72%_52%)]/50 bg-[hsl(174_72%_52%)]/10" : "bg-white/[0.05]"}`}>
      {k && <span className="text-white/50">{k}</span>}
      <span className={`${mono ? "break-all font-mono text-[12px]" : ""}`}>{v}</span>
    </div>
  );
}

export function MockBtn({ children }: { children: ReactNode }) {
  return <span className="inline-block rounded-lg bg-[hsl(229_82%_58%)] px-3 py-1.5 text-[12px] font-medium text-white">{children}</span>;
}

export type FaqItem = { q: ReactNode; a: ReactNode; id: string };

function FaqRow({ item }: { item: FaqItem }) {
  const [open, setOpen] = useState(false);
  const uid = useId();
  return (
    <div className="border-b border-[hsl(var(--border))] last:border-b-0">
      <h3>
        <button
          onClick={() => setOpen((o) => !o)}
          aria-expanded={open}
          aria-controls={`${uid}-p`}
          id={`${uid}-b`}
          className="flex w-full items-center gap-4 px-5 py-4 text-left font-medium transition-colors hover:bg-[hsl(var(--muted))]/50"
          data-testid={`button-faq-${item.id}`}
        >
          <span className="flex-1">{item.q}</span>
          <ChevronDown className={`h-4 w-4 shrink-0 text-[hsl(var(--muted-foreground))] transition-transform duration-300 ${open ? "rotate-180" : ""}`} />
        </button>
      </h3>
      <AnimatePresence initial={false}>
        {open && (
          <motion.div
            id={`${uid}-p`}
            role="region"
            aria-labelledby={`${uid}-b`}
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.3, ease: [0.22, 1, 0.36, 1] }}
            className="overflow-hidden"
          >
            <div className="px-5 pb-5 text-[15px] leading-relaxed text-[hsl(var(--muted-foreground))]">{item.a}</div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

export function Faq({ id, items }: { id: string; items: FaqItem[] }) {
  const t = useT(docsCommonDict);
  return (
    <section id={id} className="scroll-mt-24 border-t border-[hsl(var(--border))] pt-12">
      <DocReveal>
        <h2 className="font-display text-2xl font-semibold tracking-tight sm:text-[1.7rem]">{t.faq_title}</h2>
      </DocReveal>
      <DocReveal delay={0.05}>
        <div className="mt-6 overflow-hidden rounded-2xl border border-[hsl(var(--border))] bg-[hsl(var(--card))]">
          {items.map((it) => <FaqRow key={it.id} item={it} />)}
        </div>
      </DocReveal>
    </section>
  );
}

export function CrossLink({ href, kicker, title }: { href: string; kicker: ReactNode; title: ReactNode }) {
  return (
    <DocReveal>
      <Link href={href} className="group mt-14 flex items-center justify-between gap-4 rounded-2xl border border-[hsl(var(--border))] bg-[hsl(var(--card))] p-6 transition hover:-translate-y-0.5 hover:border-[hsl(var(--primary))]/40" data-testid={`link-cross-${href}`}>
        <span>
          <span className="block text-sm text-[hsl(var(--muted-foreground))]">{kicker}</span>
          <span className="font-display mt-1 block text-xl font-semibold tracking-tight">{title}</span>
        </span>
        <ArrowRight className="h-5 w-5 shrink-0 text-[hsl(var(--primary))] transition-transform group-hover:translate-x-1" />
      </Link>
    </DocReveal>
  );
}

export function H2({ id, children }: { id: string; children: ReactNode }) {
  return (
    <DocReveal>
      <h2 id={id} className="font-display scroll-mt-24 border-t border-[hsl(var(--border))] pt-12 text-2xl font-semibold tracking-tight first:border-t-0 first:pt-0 sm:text-[1.7rem]">{children}</h2>
    </DocReveal>
  );
}

export function P({ children }: { children: ReactNode }) {
  return <p className="mt-4 text-[16.5px] leading-relaxed text-[hsl(var(--muted-foreground))]">{children}</p>;
}

export function Ext({ href, children }: { href: string; children: ReactNode }) {
  return <a href={href} target="_blank" rel="noreferrer" className="font-medium text-[hsl(var(--primary))] underline decoration-[hsl(var(--primary))]/30 underline-offset-4 hover:decoration-[hsl(var(--primary))]">{children}</a>;
}
