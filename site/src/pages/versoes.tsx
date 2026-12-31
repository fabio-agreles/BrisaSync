import { useMemo } from "react";
import { ArrowUpRight, Download } from "lucide-react";
import { Link } from "wouter";
import { CrossLink, Steps } from "@/components/docs/blocks";
import { DocPage, DocReveal, GH } from "@/components/docs/doc-shell";
import { useLang, useT } from "@/i18n";
import { versoesDict } from "@/i18n/versoes";
import { ESTAVEIS, formatarData } from "@/lib/historico";
import { usePageMeta } from "@/lib/page-meta";

const ancora = (versao: string) => `v${versao.replaceAll(".", "-")}`;

export default function Versoes() {
  const { lang } = useLang();
  const t = useT(versoesDict);
  usePageMeta(String(t.meta_title), String(t.meta_desc), undefined, lang);
  const toc = useMemo(() => ESTAVEIS.map((v) => ({ id: ancora(v.versao), label: v.versao })), []);
  return (
    <DocPage
      current="/versoes/"
      eyebrow={t.eyebrow}
      title={<>{t.title_a}<span className="font-serif-i font-normal text-[hsl(174_72%_62%)]">{t.title_i}</span></>}
      lead={<p>{t.lead}</p>}
      toc={toc}
    >
      {ESTAVEIS.map((v, k) => (
        <section key={v.versao} id={ancora(v.versao)} className="scroll-mt-28 border-t border-[hsl(var(--border))] pb-12 pt-12 first:border-t-0 first:pt-0" data-testid={`versao-${v.versao}`}>
          <DocReveal>
            <div className="flex flex-wrap items-baseline gap-x-4 gap-y-1">
              <h2 className="font-display text-3xl font-bold tracking-tight">{v.versao}</h2>
              <span className="text-[15px] text-[hsl(var(--muted-foreground))]">{formatarData(v.data, lang)}</span>
              {k === 0 && <span className="rounded-full bg-[hsl(var(--secondary))] px-3 py-1 text-[13px] font-medium text-[hsl(var(--primary))]">{t.current}</span>}
            </div>
            <p className="mt-4 text-[17px] leading-relaxed text-[hsl(var(--foreground))]">{v.texto[lang]}</p>
          </DocReveal>
          <div className="mt-6 text-[16px] leading-relaxed text-[hsl(var(--muted-foreground))]">
            <Steps items={v.itens.map((i) => i[lang])} />
          </div>
          <div className="mt-6 flex flex-wrap gap-x-6 gap-y-2 text-[15px] font-medium text-[hsl(var(--primary))]">
            {k === 0 && (
              <Link href="/#baixar" className="inline-flex items-center gap-1.5 underline-offset-4 hover:underline" data-testid="link-versao-baixar">
                <Download className="h-4 w-4" /> {t.download}
              </Link>
            )}
            <a href={`${GH}/releases/tag/v${v.versao}`} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1.5 underline-offset-4 hover:underline">
              {t.files} <ArrowUpRight className="h-3.5 w-3.5" />
            </a>
          </div>
        </section>
      ))}
      <CrossLink href="/recursos/" kicker={t.more_kicker} title={t.more_title} />
    </DocPage>
  );
}
