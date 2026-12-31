import { useEffect, useState, type ReactNode } from "react";
import { Link } from "wouter";
import { motion, useReducedMotion, useScroll, useSpring } from "framer-motion";
import { LangSwitch } from "@/components/lang-switch";
import { useT } from "@/i18n";
import { docsCommonDict } from "@/i18n/docs-common";
import { ArrowLeft, ArrowUpRight, Github, LifeBuoy } from "lucide-react";

const BASE = import.meta.env.BASE_URL;
export const LOGO = `${BASE}assets/images/brisasync.png`;
export const GH = "https://github.com/fabio-agreles/BrisaSync";
export const SECURITY = `${GH}/blob/main/SECURITY.md`;
const ease = [0.22, 1, 0.36, 1] as const;

export function DocReveal({ children, delay = 0, className = "" }: { children: ReactNode; delay?: number; className?: string }) {
  const reduce = useReducedMotion();
  return (
    <motion.div
      className={className}
      initial={reduce ? { opacity: 1 } : { opacity: 0, y: 16 }}
      whileInView={{ opacity: 1, y: 0 }}
      viewport={{ once: true, margin: "-60px" }}
      transition={{ duration: 0.6, ease, delay }}
    >
      {children}
    </motion.div>
  );
}

export type TocItem = { id: string; label: string };

function Toc({ items }: { items: TocItem[] }) {
  const t = useT(docsCommonDict);
  const [active, setActive] = useState(items[0]?.id);
  useEffect(() => {
    const els = items.map((i) => document.getElementById(i.id)).filter(Boolean) as HTMLElement[];
    const io = new IntersectionObserver(
      (entries) => {
        const vis = entries.filter((e) => e.isIntersecting).sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top);
        if (vis[0]) setActive(vis[0].target.id);
      },
      { rootMargin: "-90px 0px -60% 0px" },
    );
    els.forEach((el) => io.observe(el));
    return () => io.disconnect();
  }, [items]);
  return (
    <nav aria-label={String(t.toc_label)} className="text-sm">
      <div className="mb-3 font-mono text-[10px] uppercase tracking-[0.22em] text-[hsl(var(--muted-foreground))]">{t.toc_title}</div>
      <ol className="space-y-0.5 border-l border-[hsl(var(--border))]">
        {items.map((i) => (
          <li key={i.id}>
            <a
              href={`#${i.id}`}
              aria-current={active === i.id ? "location" : undefined}
              className={`-ml-px block border-l-2 py-1.5 pl-4 leading-snug transition-colors ${active === i.id ? "border-[hsl(var(--primary))] font-medium text-[hsl(var(--foreground))]" : "border-transparent text-[hsl(var(--muted-foreground))] hover:text-[hsl(var(--foreground))]"}`}
              data-testid={`link-toc-${i.id}`}
            >
              {i.label}
            </a>
          </li>
        ))}
      </ol>
    </nav>
  );
}

function ProgressBar() {
  const { scrollYProgress } = useScroll();
  const x = useSpring(scrollYProgress, { stiffness: 120, damping: 30 });
  return <motion.div style={{ scaleX: x }} className="fixed inset-x-0 top-0 z-[70] h-[2px] origin-left bg-gradient-to-r from-[hsl(var(--primary))] to-[hsl(var(--accent))]" />;
}

/** `label` is the stable PT name used in data-testid; the visible text comes from `key`. */
export const NAV_DOCS = [
  { href: "/recursos/", label: "Recursos", key: "nav_features" },
  { href: "/versoes/", label: "Versões", key: "nav_releases" },
  { href: "/ajuda", label: "Ajuda", key: "nav_help" },
  { href: "/guia-oauth.html", label: "Chave Google", key: "nav_google" },
  { href: "/guia-oauth-dropbox.html", label: "App Dropbox", key: "nav_dropbox" },
  { href: "/privacidade.html", label: "Privacidade", key: "nav_privacy" },
] as const;

export function DocHeader({ current }: { current: string }) {
  const t = useT(docsCommonDict);
  return (
    <header className="sticky top-0 z-50 border-b border-[hsl(var(--border))] bg-[hsl(var(--background))]/85 backdrop-blur-xl">
      <div className="mx-auto flex max-w-6xl items-center justify-between gap-3 px-5 py-3 sm:px-8">
        <Link href="/" className="flex items-center gap-2.5" data-testid="link-doc-home">
          <img src={LOGO} alt="" className="h-8 w-8 rounded-lg" />
          <span className="font-display text-lg font-bold tracking-tight">BrisaSync</span>
        </Link>
        <nav aria-label={String(t.nav_help_label)} className="flex items-center gap-1 overflow-x-auto">
          {NAV_DOCS.map((n) => (
            <Link
              key={n.href}
              href={n.href}
              aria-current={current === n.href ? "page" : undefined}
              className={`hidden whitespace-nowrap rounded-lg px-3 py-2 text-sm transition-colors lg:block ${current === n.href ? "bg-[hsl(var(--secondary))] font-medium text-[hsl(var(--foreground))]" : "text-[hsl(var(--muted-foreground))] hover:text-[hsl(var(--foreground))]"}`}
              data-testid={`link-docnav-${n.label}`}
            >
              {t[n.key]}
            </Link>
          ))}
          <LangSwitch className="ml-1" />
          <Link href="/" className="ml-1 inline-flex items-center gap-1.5 whitespace-nowrap rounded-xl bg-[hsl(226_58%_12%)] px-3.5 py-2 text-sm font-medium text-[hsl(205_45%_96%)] transition hover:bg-[hsl(229_82%_52%)]" data-testid="link-doc-back">
            <ArrowLeft className="h-4 w-4" /> {t.back_site}
          </Link>
        </nav>
      </div>
      <nav aria-label={String(t.nav_help_mobile_label)} className="flex gap-1 overflow-x-auto px-4 pb-2 lg:hidden">
        {NAV_DOCS.map((n) => (
          <Link
            key={n.href}
            href={n.href}
            aria-current={current === n.href ? "page" : undefined}
            className={`whitespace-nowrap rounded-full border px-3 py-1 text-xs ${current === n.href ? "border-[hsl(var(--primary))] text-[hsl(var(--primary))]" : "border-[hsl(var(--border))] text-[hsl(var(--muted-foreground))]"}`}
            data-testid={`link-docnav-mobile-${n.label}`}
          >
            {t[n.key]}
          </Link>
        ))}
      </nav>
    </header>
  );
}

export function DocFooter() {
  const t = useT(docsCommonDict);
  return (
    <footer className="border-t border-[hsl(var(--border))] bg-[hsl(var(--secondary))]/50">
      <div className="mx-auto flex max-w-6xl flex-col gap-6 px-5 py-10 text-sm text-[hsl(var(--muted-foreground))] sm:px-8 md:flex-row md:items-center md:justify-between">
        <span className="flex items-center gap-2"><img src={LOGO} alt="" className="h-5 w-5 rounded" /> {t.footer_free}</span>
        <nav aria-label={String(t.footer_label)} className="flex flex-wrap gap-x-5 gap-y-2">
          <Link href="/" className="hover:text-[hsl(var(--foreground))]" data-testid="link-docfooter-home">{t.footer_home}</Link>
          {NAV_DOCS.map((n) => (
            <Link key={n.href} href={n.href} className="hover:text-[hsl(var(--foreground))]" data-testid={`link-docfooter-${n.label}`}>{t[n.key]}</Link>
          ))}
          <a href={`${GH}/issues`} target="_blank" rel="noreferrer" className="hover:text-[hsl(var(--foreground))]" data-testid="link-docfooter-issues">{t.footer_support}</a>
          <a href={SECURITY} target="_blank" rel="noreferrer" className="hover:text-[hsl(var(--foreground))]" data-testid="link-docfooter-security">{t.footer_security}</a>
        </nav>
      </div>
    </footer>
  );
}

export function DocPage({
  current, eyebrow, title, lead, toc, children, aside,
}: {
  current: string; eyebrow: ReactNode; title: ReactNode; lead: ReactNode; toc?: TocItem[]; children: ReactNode; aside?: ReactNode;
}) {
  const t = useT(docsCommonDict);
  return (
    <div className="grain min-h-[100dvh] bg-[hsl(var(--background))]">
      <a href="#conteudo" className="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-[80] focus:rounded-lg focus:bg-[hsl(var(--card))] focus:px-4 focus:py-2">{t.skip}</a>
      <ProgressBar />
      <DocHeader current={current} />
      <div className="tide-ink relative overflow-hidden">
        <div className="pointer-events-none absolute -left-32 -top-40 h-[480px] w-[480px] rounded-full bg-[radial-gradient(circle,hsl(229_82%_55%/0.4),transparent_65%)]" />
        <div className="pointer-events-none absolute -right-32 top-10 h-[420px] w-[420px] rounded-full bg-[radial-gradient(circle,hsl(174_72%_45%/0.25),transparent_65%)]" />
        <div className="relative mx-auto max-w-6xl px-5 pb-16 pt-14 sm:px-8 sm:pb-20 sm:pt-20">
          <nav aria-label={String(t.crumb_label)} className="mb-6 flex items-center gap-2 font-mono text-[11px] uppercase tracking-[0.18em] text-white/50">
            <Link href="/" className="hover:text-white" data-testid="link-crumb-home">{t.crumb_home}</Link>
            <span aria-hidden="true">/</span>
            {!["/ajuda", "/recursos/", "/versoes/"].includes(current) ? (<><Link href="/ajuda" className="hover:text-white" data-testid="link-crumb-help">{t.nav_help}</Link><span aria-hidden="true">/</span></>) : null}
            <span className="text-[hsl(174_72%_62%)]">{eyebrow}</span>
          </nav>
          <DocReveal>
            <h1 className="font-display max-w-3xl text-[clamp(2.2rem,5.4vw,4.2rem)] font-bold leading-[0.98] tracking-[-0.04em]">{title}</h1>
          </DocReveal>
          <DocReveal delay={0.08}>
            <div className="mt-6 max-w-2xl text-lg leading-relaxed text-white/70">{lead}</div>
          </DocReveal>
        </div>
      </div>
      <div className="mx-auto grid max-w-6xl gap-12 px-5 py-14 sm:px-8 lg:grid-cols-[220px_minmax(0,1fr)] lg:py-20">
        {toc ? (
          <aside className="hidden lg:block">
            <div className="sticky top-24 space-y-8">
              <Toc items={toc} />
              {aside}
            </div>
          </aside>
        ) : <div className="hidden lg:block" />}
        <main id="conteudo" className="min-w-0 max-w-3xl">{children}</main>
      </div>
      <DocFooter />
    </div>
  );
}

export function SupportCard() {
  const t = useT(docsCommonDict);
  return (
    <div className="rounded-2xl border border-[hsl(var(--border))] bg-[hsl(var(--card))] p-4 text-sm">
      <LifeBuoy className="h-4 w-4 text-[hsl(var(--accent))]" />
      <p className="mt-2 text-[hsl(var(--muted-foreground))]">{t.support_stuck}</p>
      <a href={`${GH}/issues`} target="_blank" rel="noreferrer" className="mt-2 inline-flex items-center gap-1 font-medium text-[hsl(var(--primary))] hover:underline" data-testid="link-aside-issues">
        <Github className="h-3.5 w-3.5" /> {t.support_issue} <ArrowUpRight className="h-3 w-3" />
      </a>
    </div>
  );
}
