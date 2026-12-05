import type { ReactNode } from "react";
import { DocPage, SupportCard } from "@/components/docs/doc-shell";
import { C, Callout, CrossLink, Faq, Mock, MockBtn, MockRow, Step, Steps } from "@/components/docs/blocks";
import { usePageMeta } from "@/lib/page-meta";
import { useLang, useT } from "@/i18n";
import { guiaOauthDropboxDict } from "@/i18n/guia-oauth-dropbox";

export default function GuiaOauthDropbox() {
  const { lang } = useLang();
  const t = useT(guiaOauthDropboxDict);
  usePageMeta(String(t.meta_title), String(t.meta_desc), undefined, lang);
  const toc = [
    { id: "passo-1", label: String(t.toc_1) },
    { id: "passo-2", label: String(t.toc_2) },
    { id: "passo-3", label: String(t.toc_3) },
    { id: "passo-4", label: String(t.toc_4) },
    { id: "passo-5", label: String(t.toc_5) },
    { id: "problemas", label: String(t.toc_faq) },
  ];
  const perms: [string[], ReactNode][] = [
    [["account_info.read"], t.perm_1],
    [["files.metadata.read", "files.metadata.write"], t.perm_2],
    [["files.content.read", "files.content.write"], t.perm_3],
    [["sharing.read", "sharing.write"], t.perm_4],
  ];
  return (
    <DocPage
      current="/guia-oauth-dropbox.html"
      eyebrow={t.eyebrow}
      title={<>{t.title_a}<span className="font-serif-i font-normal text-[hsl(174_72%_62%)]">{t.title_i}</span>{t.title_b}</>}
      lead={<p>{t.lead}</p>}
      toc={toc}
      aside={<SupportCard />}
    >
      <Callout tone="info" title={t.where_title} testId="callout-dropbox-where">
        {t.where_body}
      </Callout>
      <Callout tone="tip" title={t.why_title} testId="callout-dropbox-why">
        {t.why_body}
      </Callout>

      <div className="mt-12">
        <Step n={1} id="passo-1" title={t.s1_title}>
          <p>{t.s1_p}</p>
          <Steps items={[t.s1_l1, t.s1_l2, t.s1_l3, t.s1_l4]} />
          <Mock label={String(t.s1_mock)}>
            <MockRow k="API" v="Scoped access" hl />
            <div className="grid grid-cols-2 gap-2">
              <MockRow v={<span><b>App folder</b><br /><span className="font-mono text-[11px] text-white/50">/Apps/BrisaSync Personal</span></span>} />
              <MockRow v={<span><b>Full Dropbox</b><br /><span className="text-white/50">{t.s1_m_all}</span></span>} />
            </div>
            <MockRow k={String(t.s1_m_name)} v="BrisaSync Personal" />
            <div className="text-right"><MockBtn>Create app</MockBtn></div>
          </Mock>
        </Step>

        <Step n={2} id="passo-2" title={t.s2_title}>
          <p>{t.s2_p}</p>
          <div className="mt-5 overflow-hidden rounded-2xl border border-[hsl(var(--border))] bg-[hsl(var(--card))]">
            {perms.map(([scopes, d]) => (
              <div key={scopes[0]} className="grid gap-1 border-b border-[hsl(var(--border))] px-5 py-3.5 last:border-b-0 sm:grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)] sm:gap-4">
                <span className="flex flex-wrap items-center gap-1.5">
                  {scopes.map((s, k) => (
                    <span key={s} className="contents">
                      {k > 0 && <span className="sr-only">{t.perm_and}</span>}
                      <C>{s}</C>
                    </span>
                  ))}
                </span>
                <span className="text-[15px]">{d}</span>
              </div>
            ))}
          </div>
          <Callout tone="warn" title={t.s2_warn_title} testId="callout-dropbox-perms">
            {t.s2_warn_body}
          </Callout>
        </Step>

        <Step n={3} id="passo-3" title={t.s3_title}>
          <p>{t.s3_p}</p>
          <div className="mt-5 space-y-2">
            {["http://localhost:53682/", "http://127.0.0.1:53682/"].map((u) => (
              <div key={u} className="rounded-xl border border-[hsl(var(--border))] bg-[hsl(226_55%_11%)] px-4 py-3 font-mono text-sm text-[hsl(174_72%_68%)]" data-testid={`text-redirect-${u.includes("localhost") ? "localhost" : "ip"}`}>{u}</div>
            ))}
          </div>
          <p className="mt-5">{t.s3_p2}</p>
          <Callout tone="warn" testId="callout-dropbox-exact">
            {t.s3_warn}
          </Callout>
        </Step>

        <Step n={4} id="passo-4" title={t.s4_title}>
          <p>{t.s4_p}</p>
          <Steps items={[t.s4_l1, t.s4_l2]} />
          <Mock label={String(t.s4_mock)}>
            <MockRow k="App key" v="your_app_key_here" mono />
            <MockRow k="App secret" v="••••••••••••••••  Show" mono />
          </Mock>
          <Callout tone="warn" title={t.s4_warn_title} testId="callout-dropbox-secret">
            {t.s4_warn_body}
          </Callout>
        </Step>

        <Step n={5} id="passo-5" title={t.s5_title}>
          <p>{t.s5_p}</p>
          <Steps items={[t.s5_l1, t.s5_l2, t.s5_l3]} />
          <Mock label={String(t.s5_mock)}>
            <MockRow k="App key" v="your_app_key_here" mono />
            <MockRow k="App secret" v="••••••••••••••••" mono />
            <div className="text-right"><MockBtn>{t.s5_m_btn}</MockBtn></div>
          </Mock>
          <Callout tone="ok" title={t.ok_title} testId="callout-dropbox-ok">
            {t.ok_body}
          </Callout>
        </Step>
      </div>

      <div className="mt-8">
        <Faq id="problemas" items={[
          { id: "redirect", q: <C>redirect_uri_mismatch</C>, a: t.faq1_a },
          { id: "app-folder", q: t.faq2_q, a: t.faq2_a },
          { id: "400", q: t.faq3_q, a: t.faq3_a },
          { id: "delete", q: t.faq4_q, a: t.faq4_a },
        ]} />
      </div>

      <CrossLink href="/guia-oauth.html" kicker={t.next_kicker} title={t.next_title} />
    </DocPage>
  );
}
