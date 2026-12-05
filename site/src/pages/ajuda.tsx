import { Link } from "wouter";
import { ArrowRight, ArrowUpRight, Bug, KeyRound, ShieldCheck, Lock, Box } from "lucide-react";
import { DocPage, DocReveal, GH, SECURITY } from "@/components/docs/doc-shell";
import { usePageMeta } from "@/lib/page-meta";
import { useLang, useT } from "@/i18n";
import { ajudaCardKeys, ajudaDict } from "@/i18n/ajuda";

const GUIDES = [
  { ...ajudaCardKeys[0], I: KeyRound },
  { ...ajudaCardKeys[1], I: Box },
  { ...ajudaCardKeys[2], I: ShieldCheck },
];

export default function Ajuda() {
  const { lang } = useLang();
  const t = useT(ajudaDict);
  usePageMeta(String(t.meta_title), String(t.meta_desc), undefined, lang);
  return (
    <DocPage
      current="/ajuda"
      eyebrow={t.eyebrow}
      title={<>{t.title_a}<span className="font-serif-i font-normal text-[hsl(174_72%_62%)]">{t.title_i}</span></>}
      lead={<p>{t.lead}</p>}
    >
      <div className="space-y-4">
        {GUIDES.map((g, k) => (
          <DocReveal key={g.href} delay={k * 0.06}>
            <Link href={g.href} className="group flex gap-5 rounded-3xl border border-[hsl(var(--border))] bg-[hsl(var(--card))] p-6 transition duration-500 hover:-translate-y-0.5 hover:border-[hsl(var(--primary))]/40 hover:shadow-[0_30px_60px_-35px_hsl(229_60%_30%/0.35)] sm:p-7" data-testid={`card-help-${k}`}>
              <span className="flex h-12 w-12 shrink-0 items-center justify-center rounded-2xl bg-[hsl(var(--secondary))] text-[hsl(var(--primary))]"><g.I className="h-5 w-5" /></span>
              <span className="min-w-0 flex-1">
                <span className="font-mono text-[10px] uppercase tracking-[0.2em] text-[hsl(var(--muted-foreground))]">{t[g.k]}</span>
                <span className="font-display mt-1 block text-xl font-semibold tracking-tight">{t[g.t]}</span>
                <span className="mt-2 block leading-relaxed text-[hsl(var(--muted-foreground))]">{t[g.d]}</span>
              </span>
              <ArrowRight className="mt-1 h-5 w-5 shrink-0 text-[hsl(var(--primary))] transition-transform group-hover:translate-x-1" />
            </Link>
          </DocReveal>
        ))}
      </div>

      <DocReveal delay={0.1}>
        <h2 className="font-display mt-16 text-2xl font-semibold tracking-tight">{t.doubt}</h2>
      </DocReveal>
      <div className="mt-6 grid gap-4 sm:grid-cols-2">
        <DocReveal>
          <a href={`${GH}/issues`} target="_blank" rel="noreferrer" className="flex h-full flex-col rounded-2xl border border-[hsl(var(--border))] p-6 transition hover:border-[hsl(var(--primary))]/40" data-testid="link-help-issues">
            <Bug className="h-5 w-5 text-[hsl(var(--accent))]" />
            <span className="mt-4 flex items-center gap-1.5 font-semibold">{t.issues_t} <ArrowUpRight className="h-3.5 w-3.5" /></span>
            <span className="mt-1.5 text-[15px] leading-relaxed text-[hsl(var(--muted-foreground))]">{t.issues_d}</span>
          </a>
        </DocReveal>
        <DocReveal delay={0.05}>
          <a href={SECURITY} target="_blank" rel="noreferrer" className="flex h-full flex-col rounded-2xl border border-[hsl(var(--border))] p-6 transition hover:border-[hsl(var(--primary))]/40" data-testid="link-help-security">
            <Lock className="h-5 w-5 text-[hsl(var(--accent))]" />
            <span className="mt-4 flex items-center gap-1.5 font-semibold">{t.security_t} <ArrowUpRight className="h-3.5 w-3.5" /></span>
            <span className="mt-1.5 text-[15px] leading-relaxed text-[hsl(var(--muted-foreground))]">{t.security_d}</span>
          </a>
        </DocReveal>
      </div>
    </DocPage>
  );
}
