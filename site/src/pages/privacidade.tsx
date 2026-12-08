import type { ReactNode } from "react";
import { DocPage, DocReveal, GH } from "@/components/docs/doc-shell";
import { DocTable, Ext, H2, P } from "@/components/docs/privacy-blocks";
import { usePageMeta } from "@/lib/page-meta";
import { useLang, useT } from "@/i18n";
import { privacidadeDict } from "@/i18n/privacidade";

function Bullets({ items }: { items: ReactNode[] }) {
  return (
    <ul className="mt-4 space-y-3 text-[16.5px] leading-relaxed text-[hsl(var(--muted-foreground))]">
      {items.map((it, k) => (
        <li key={k} className="flex gap-3"><span className="mt-[0.6em] h-1.5 w-1.5 shrink-0 rounded-full bg-[hsl(var(--accent))]" aria-hidden="true" /><span>{it}</span></li>
      ))}
    </ul>
  );
}

export default function Privacidade() {
  const { lang } = useLang();
  const t = useT(privacidadeDict);
  usePageMeta(String(t.meta_title), String(t.meta_desc), undefined, lang);
  const toc = [
    { id: "dados", label: String(t.toc_dados) },
    { id: "escopo-google", label: String(t.toc_escopo) },
    { id: "o-que-sai", label: String(t.toc_sai) },
    { id: "uso", label: String(t.toc_uso) },
    { id: "compartilhamento", label: String(t.toc_compartilhamento) },
    { id: "protecao", label: String(t.toc_protecao) },
    { id: "uso-limitado", label: String(t.toc_limitado) },
    { id: "diagnostico", label: String(t.toc_diagnostico) },
    { id: "retencao", label: String(t.toc_retencao) },
    { id: "contato", label: String(t.toc_contato) },
  ];
  return (
    <DocPage
      current="/privacidade.html"
      eyebrow={t.eyebrow}
      title={<>{t.title_a}<span className="font-serif-i font-normal text-[hsl(174_72%_62%)]">{t.title_i}</span></>}
      lead={
        <>
          <p className="font-mono text-xs uppercase tracking-[0.18em] text-white/50">{t.updated}</p>
          <p className="mt-4">{t.lead}</p>
        </>
      }
      toc={toc}
    >
      <article className="space-y-14">
        <section>
          <H2 id="dados">{t.dados_h}</H2>
          <DocTable
            head={[t.th_dado, t.th_para, t.th_onde]}
            rows={[
              [t.r1_a, t.r1_b, t.r1_c],
              [t.r2_a, t.r2_b, t.r2_c],
              [t.r3_a, t.r3_b, t.r3_c],
              [t.r5_a, t.r5_b, t.r5_c],
              [t.r6_a, t.r6_b, t.r6_c],
              [t.r4_a, t.r4_b, t.r4_c],
            ]}
          />
          <P>{t.dados_note}</P>
        </section>

        <section>
          <H2 id="escopo-google">{t.escopo_h}</H2>
          <P>{t.escopo_p}</P>
          <P>{t.escopo_ms}</P>
          <P>{t.escopo_dbx}</P>
          <P>{t.escopo_nc}</P>
        </section>

        <section>
          <H2 id="o-que-sai">{t.sai_h}</H2>
          <Bullets items={[t.sai_1, t.sai_2]} />
          <DocReveal>
            <p className="mt-6 rounded-2xl border border-[hsl(174_72%_42%)]/35 bg-[hsl(174_72%_42%)]/[0.07] p-5 font-medium">{t.sai_callout}</p>
          </DocReveal>
        </section>

        <section>
          <H2 id="uso">{t.uso_h}</H2>
          <P>{t.uso_p}</P>
        </section>

        <section>
          <H2 id="compartilhamento">{t.comp_h}</H2>
          <P>{t.comp_p}</P>
        </section>

        <section>
          <H2 id="protecao">{t.prot_h}</H2>
          <Bullets items={[t.prot_1, t.prot_2, t.prot_3, t.prot_4]} />
        </section>

        <section>
          <H2 id="uso-limitado">{t.lim_h}</H2>
          <P>{t.lim_p1}</P>
          <P>{t.lim_p2}</P>
        </section>

        <section>
          <H2 id="diagnostico">{t.diag_h}</H2>
          <P>{t.diag_p}</P>
        </section>

        <section>
          <H2 id="retencao">{t.ret_h}</H2>
          <P>{t.ret_p}</P>
          <P>{t.ret_lixeira}</P>
          <P>{t.ret_local}</P>
          <ol className="mt-6 space-y-4">
            {[
              t.ret_1,
              t.ret_2,
              <>
                {t.ret_3_a}
                <Ext href="https://myaccount.google.com/permissions">myaccount.google.com/permissions</Ext> {t.ret_3_google}
                <Ext href="https://account.live.com/consent/Manage">account.live.com/consent/Manage</Ext> {t.ret_3_ms}
                <Ext href="https://myapps.microsoft.com">myapps.microsoft.com</Ext>
                {t.ret_3_ms_fim}
                <Ext href="https://www.dropbox.com/account/connected_apps">dropbox.com/account/connected_apps</Ext> {t.ret_3_dbx}
              </>,
            ].map((it, k) => (
              <li key={k} className="flex gap-4 rounded-2xl border border-[hsl(var(--border))] bg-[hsl(var(--card))] p-5 text-[16px] leading-relaxed text-[hsl(var(--muted-foreground))]">
                <span className="font-display text-2xl font-bold leading-none text-[hsl(var(--primary))]/40">{k + 1}</span>
                <span>{it}</span>
              </li>
            ))}
          </ol>
        </section>

        <section>
          <H2 id="contato">{t.contato_h}</H2>
          <P>{t.contato_a}<Ext href={`${GH}/issues`}>github.com/fabio-agreles/BrisaSync/issues</Ext>.</P>
        </section>
      </article>
    </DocPage>
  );
}
