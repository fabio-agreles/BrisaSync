import { useMemo } from "react";
import { CrossLink, H2, Steps } from "@/components/docs/blocks";
import { DocPage, DocReveal } from "@/components/docs/doc-shell";
import { useLang, useT } from "@/i18n";
import { GRUPOS, LIMITES, recursosDict, type Grupo } from "@/i18n/recursos";
import { usePageMeta } from "@/lib/page-meta";

function Captura({ nome, alt, legenda }: { nome: string; alt: string; legenda: string }) {
  const { lang } = useLang();
  const base = `${import.meta.env.BASE_URL}assets/images/${lang === "en" ? "en/" : ""}${nome}`;
  return (
    <DocReveal>
      <figure className="mt-8">
        <img
          src={`${base}.webp`}
          srcSet={`${base}-820.webp 820w, ${base}.webp 1240w`}
          sizes="(min-width: 1024px) 768px, 100vw"
          width={1240}
          height={900}
          alt={alt}
          loading="lazy"
          className="block h-auto w-full rounded-2xl border border-[hsl(var(--border))]"
        />
        <figcaption className="mt-3 text-[13px] text-[hsl(var(--muted-foreground))]">{legenda}</figcaption>
      </figure>
    </DocReveal>
  );
}

export default function Recursos() {
  const { lang } = useLang();
  const t = useT(recursosDict);
  usePageMeta(String(t.meta_title), String(t.meta_desc), undefined, lang);
  const toc = useMemo(() => [...GRUPOS, LIMITES].map((g) => ({ id: g.id, label: g.titulo[lang] })), [lang]);
  const capturas: Record<Grupo["id"], { nome: string; alt: string }> = {
    recuperar: { nome: "lixeira", alt: String(t.shot_trash) },
    arquivos: { nome: "arquivos", alt: String(t.shot_files) },
  };
  return (
    <DocPage
      current="/recursos/"
      eyebrow={t.eyebrow}
      title={<>{t.title_a}<span className="font-serif-i font-normal text-[hsl(174_72%_62%)]">{t.title_i}</span></>}
      lead={<p>{t.lead}</p>}
      toc={toc}
    >
      {GRUPOS.map((g) => (
        <section key={g.id} className="pb-14">
          <H2 id={g.id}>{g.titulo[lang]}</H2>
          <dl className="mt-6 grid gap-x-10 gap-y-7 sm:grid-cols-2">
            {g.recursos.map((r) => (
              <div key={r.nome.pt}>
                <dt className="font-semibold text-[hsl(var(--foreground))]">{r.nome[lang]}</dt>
                <dd className="mt-1.5 text-[15.5px] leading-relaxed text-[hsl(var(--muted-foreground))]">{r.texto[lang]}</dd>
              </div>
            ))}
          </dl>
          {capturas[g.id] && <Captura {...capturas[g.id]} legenda={String(t.shot_caption)} />}
        </section>
      ))}
      <section data-testid="limites">
        <H2 id={LIMITES.id}>{LIMITES.titulo[lang]}</H2>
        <div className="mt-2 text-[16px] leading-relaxed text-[hsl(var(--muted-foreground))]">
          <Steps items={LIMITES.itens.map((i) => i[lang])} />
        </div>
      </section>
      <CrossLink href="/versoes/" kicker={t.more_kicker} title={t.more_title} />
    </DocPage>
  );
}
