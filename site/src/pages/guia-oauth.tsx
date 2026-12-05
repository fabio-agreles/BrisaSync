import { DocPage, SupportCard } from "@/components/docs/doc-shell";
import { C, Callout, CrossLink, Faq, Mock, MockBtn, MockRow, Step, Steps } from "@/components/docs/blocks";
import { usePageMeta } from "@/lib/page-meta";
import { useLang, useT } from "@/i18n";
import { guiaOauthDict } from "@/i18n/guia-oauth";

export default function GuiaOauth() {
  const { lang } = useLang();
  const t = useT(guiaOauthDict);
  usePageMeta(String(t.meta_title), String(t.meta_desc), undefined, lang);
  const toc = [
    { id: "passo-1", label: String(t.toc_1) },
    { id: "passo-2", label: String(t.toc_2) },
    { id: "passo-3", label: String(t.toc_3) },
    { id: "passo-4", label: String(t.toc_4) },
    { id: "passo-5", label: String(t.toc_5) },
    { id: "problemas", label: String(t.toc_faq) },
  ];
  return (
    <DocPage
      current="/guia-oauth.html"
      eyebrow={t.eyebrow}
      title={<>{t.title_a}<span className="font-serif-i font-normal text-[hsl(174_72%_62%)]">{t.title_i}</span>{t.title_b}</>}
      lead={<p>{t.lead}</p>}
      toc={toc}
      aside={<SupportCard />}
    >
      <Callout tone="info" title={t.needs_title} testId="callout-google-needs">
        {t.needs_body}
      </Callout>

      <div className="mt-12">
        <Step n={1} id="passo-1" title={t.s1_title}>
          <p>{t.s1_p}</p>
          <Steps items={[t.s1_l1, t.s1_l2, t.s1_l3]} />
          <Mock label={String(t.s1_mock)}>
            <MockRow k={String(t.s1_m_project)} v="BrisaSync Personal ▾" />
            <MockRow k={String(t.s1_m_new)} v="BrisaSync Personal" hl />
            <div className="text-right"><MockBtn>{t.s1_m_btn}</MockBtn></div>
          </Mock>
        </Step>

        <Step n={2} id="passo-2" title={t.s2_title}>
          <p>{t.s2_p}</p>
          <Steps items={[t.s2_l1, t.s2_l2, t.s2_l3]} />
          <Mock label={String(t.s2_mock)}>
            <MockRow v={<span><span className="font-medium text-white">Google Drive API</span> <span className="text-white/45">· Google Enterprise API</span></span>} />
            <div><MockBtn>{t.s2_m_btn}</MockBtn></div>
          </Mock>
        </Step>

        <Step n={3} id="passo-3" title={t.s3_title}>
          <p>{t.s3_p}</p>
          <Steps items={[t.s3_l1, t.s3_l2, t.s3_l3, t.s3_l4]} />
          <Mock label={String(t.s3_mock)}>
            <div className="grid grid-cols-2 gap-2">
              <MockRow v={<span><b>{t.s3_m_ext}</b><br /><span className="text-white/50">{t.s3_m_ext_d}</span></span>} hl />
              <MockRow v={<span><b>{t.s3_m_int}</b><br /><span className="text-white/50">{t.s3_m_int_d}</span></span>} />
            </div>
            <MockRow k={String(t.s3_m_test)} v={t.s3_m_test_v} mono />
          </Mock>
          <Callout tone="warn" title={t.s3_warn_title} testId="callout-google-7days">
            {t.s3_warn_body}
          </Callout>
        </Step>

        <Step n={4} id="passo-4" title={t.s4_title}>
          <p>{t.s4_p}</p>
          <Steps items={[t.s4_l1, t.s4_l2, t.s4_l3, t.s4_l4]} />
          <Mock label={String(t.s4_mock)}>
            <MockRow k={String(t.s4_m_type)} v={t.s4_m_type_v} />
            <MockRow k="Client ID" v="123456789-abc.apps.googleusercontent.com" mono hl />
            <MockRow k="Client Secret" v="GOCSPX-xxxxxxxxxxxxxxxxxxxx" mono hl />
          </Mock>
          <p className="mt-4 text-sm">{t.s4_example}</p>
        </Step>

        <Step n={5} id="passo-5" title={t.s5_title}>
          <p>{t.s5_p}</p>
          <Steps items={[t.s5_l1, t.s5_l2, t.s5_l3, t.s5_l4]} />
          <Mock label={String(t.s5_mock)}>
            <MockRow k="client_id" v="123456789-abc.apps.googleusercontent.com" mono />
            <MockRow k="client_secret" v="GOCSPX-••••••••••••••••••••" mono />
            <div className="text-right"><MockBtn>{t.s5_m_btn}</MockBtn></div>
          </Mock>
          <Callout tone="ok" title={t.ok_title} testId="callout-google-ok">
            {t.ok_body}
          </Callout>
        </Step>
      </div>

      <div className="mt-8">
        <Faq id="problemas" items={[
          { id: "nao-verificado", q: t.faq1_q, a: t.faq1_a },
          { id: "403", q: <>{t.faq2_q_pre}<C>access_denied</C></>, a: t.faq2_a },
          { id: "toda-semana", q: t.faq3_q, a: t.faq3_a },
          { id: "selo", q: t.faq4_q, a: t.faq4_a },
        ]} />
      </div>

      <CrossLink href="/guia-oauth-dropbox.html" kicker={t.next_kicker} title={t.next_title} />
    </DocPage>
  );
}
