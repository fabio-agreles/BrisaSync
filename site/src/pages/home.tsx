import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  motion,
  useScroll,
  useTransform,
  useReducedMotion,
  useSpring,
  AnimatePresence,
} from "framer-motion";
import {
  ArrowDown,
  ArrowUpRight,
  Download,
  ShieldCheck,
  EyeOff,
  ServerOff,
  FolderSync,
  AlertTriangle,
  GitCompare,
  Cloud,
  UploadCloud,
  PanelBottom,
  Power,
  Gauge,
  SunMoon,
  ArchiveRestore,
  ArrowRightLeft,
  History as HistoryIcon,
  ListChecks,
  Github,
  Menu,
  X,
  Check,
  Copy,
  ChevronDown,
  Folder,
  FileText,
  Bug,
  KeyRound,
} from "lucide-react";
import { Link } from "wouter";
import { usePageMeta } from "@/lib/page-meta";
import { useLang, useT } from "@/i18n";
import { homeDict } from "@/i18n/home";
import { IS_RC, PACKAGES, PKGBUILD_URL, VERSION, formatSize, type Pkg } from "@/lib/release";
import { EM_TESTE, ESTAVEIS, formatarData, type Versao } from "@/lib/historico";
import { LangSwitch } from "@/components/lang-switch";
import { SiGoogledrive, SiDropbox, SiNextcloud, SiLinux } from "react-icons/si";
import { FaWindows } from "react-icons/fa";
import { TbBrandOnedrive } from "react-icons/tb";

const BASE = import.meta.env.BASE_URL;
const LOGO = `${BASE}assets/images/brisasync.png`;
const GH = "https://github.com/fabio-agreles/BrisaSync";
const OAUTH_GUIDE = "/guia-oauth.html";
const PRIVACY = "/privacidade.html";
const PIX_KEY = "e4bf0532-8016-42bf-bf2a-fd81326b6621";
const PIX_BRCODE = "00020126580014br.gov.bcb.pix0136e4bf0532-8016-42bf-bf2a-fd81326b66215204000053039865802BR5921FABIO AGRELES BEZERRA6009SAO PAULO62070503***63044F7C";

const ease = [0.22, 1, 0.36, 1] as const;

function Reveal({ children, delay = 0, y = 28, className = "" }: { children: ReactNode; delay?: number; y?: number; className?: string }) {
  const reduce = useReducedMotion();
  return (
    <motion.div
      className={className}
      initial={reduce ? { opacity: 0 } : { opacity: 0, y, filter: "blur(6px)" }}
      whileInView={reduce ? { opacity: 1 } : { opacity: 1, y: 0, filter: "blur(0px)" }}
      viewport={{ once: true, margin: "-80px" }}
      transition={{ duration: 0.9, ease, delay }}
    >
      {children}
    </motion.div>
  );
}

function Eyebrow({ n, children, light }: { n: string; children: ReactNode; light?: boolean }) {
  return (
    <div className={`flex items-center gap-3 font-mono text-[11px] uppercase tracking-[0.22em] ${light ? "text-[hsl(174_72%_62%)]" : "text-[hsl(var(--primary))]"}`}>
      <span>{n}</span>
      <span className={`h-px w-10 ${light ? "bg-[hsl(174_72%_62%)]/50" : "bg-[hsl(var(--primary))]/40"}`} />
      <span>{children}</span>
    </div>
  );
}

/* ---------------- NAV ---------------- */
const NAV = [
  ["#privacidade", "nav_privacy"],
  ["#seguranca", "nav_safety"],
  ["#recursos", "nav_features"],
  ["#comecar", "nav_start"],
  ["#novidades", "nav_new"],
  ["#baixar", "nav_download"],
] as const;

function Nav() {
  const t = useT(homeDict);
  const [scrolled, setScrolled] = useState(false);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const on = () => setScrolled(window.scrollY > 24);
    on();
    window.addEventListener("scroll", on, { passive: true });
    return () => window.removeEventListener("scroll", on);
  }, []);
  return (
    <header className={`fixed inset-x-0 top-0 z-50 px-3 pt-3 sm:px-6 ${scrolled ? "" : "nav-over-hero"}`}>
      <nav
        aria-label={String(t.nav_label)}
        className={`mx-auto flex max-w-6xl items-center justify-between rounded-2xl px-3 py-2.5 transition-all duration-500 sm:px-4 ${
          scrolled ? "border border-[hsl(var(--border))] bg-[hsl(var(--background))]/80 shadow-[0_10px_40px_-20px_hsl(226_60%_20%/0.35)] backdrop-blur-xl" : "border border-transparent"
        }`}
      >
        <a href="#topo" className="flex shrink-0 items-center gap-2 sm:gap-2.5" data-testid="link-home">
          <img src={LOGO} alt="" className="h-8 w-8 rounded-lg" />
          <span className="font-display text-lg font-bold tracking-tight">BrisaSync</span>
        </a>
        <div className="hidden items-center gap-1 md:flex">
          {NAV.map(([h, k]) => (
            <a key={h} href={h} className="rounded-lg px-3 py-2 text-sm text-[hsl(var(--muted-foreground))] transition-colors hover:text-[hsl(var(--foreground))]" data-testid={`link-nav-${h.slice(1)}`}>
              {t[k]}
            </a>
          ))}
          <Link href="/ajuda" className="rounded-lg px-3 py-2 text-sm text-[hsl(var(--muted-foreground))] transition-colors hover:text-[hsl(var(--foreground))]" data-testid="link-nav-ajuda">
            {t.nav_help}
          </Link>
        </div>
        <div className="flex items-center gap-1.5 sm:gap-2">
          <LangSwitch />
          <a href={GH} target="_blank" rel="noreferrer" aria-label={String(t.nav_github_label)} className="hidden h-9 w-9 items-center justify-center rounded-lg text-[hsl(var(--muted-foreground))] transition hover:bg-[hsl(var(--muted))] hover:text-[hsl(var(--foreground))] sm:flex" data-testid="link-github-nav">
            <Github className="h-[18px] w-[18px]" />
          </a>
          <a href="#baixar" aria-label={String(t.nav_download)} className="group inline-flex items-center gap-2 whitespace-nowrap rounded-xl bg-[hsl(226_58%_12%)] px-3 py-2 text-sm sm:px-4 font-medium text-[hsl(205_45%_96%)] transition active:scale-[0.97] hover:bg-[hsl(229_82%_52%)]" data-testid="button-nav-download">
            <Download className="h-4 w-4 transition-transform group-hover:translate-y-0.5" /> <span className="hidden min-[440px]:inline">{t.nav_download}</span>
          </a>
          <button onClick={() => setOpen((o) => !o)} aria-expanded={open} aria-label={String(t.nav_menu_label)} className="flex h-9 w-9 items-center justify-center rounded-lg md:hidden" data-testid="button-menu">
            {open ? <X className="h-5 w-5" /> : <Menu className="h-5 w-5" />}
          </button>
        </div>
      </nav>
      <AnimatePresence>
        {open && (
          <motion.div
            initial={{ opacity: 0, y: -8 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -8 }}
            transition={{ duration: 0.25, ease }}
            className="mx-auto mt-2 max-w-6xl rounded-2xl border border-[hsl(var(--border))] bg-[hsl(var(--background))]/95 p-2 backdrop-blur-xl md:hidden"
          >
            {NAV.map(([h, k]) => (
              <a key={h} href={h} onClick={() => setOpen(false)} className="block rounded-xl px-4 py-3 text-base hover:bg-[hsl(var(--muted))]" data-testid={`link-mobile-${k}`}>
                {t[k]}
              </a>
            ))}
            <a href={GH} onClick={() => setOpen(false)} target="_blank" rel="noreferrer" className="block rounded-xl px-4 py-3 text-base hover:bg-[hsl(var(--muted))]" data-testid="link-mobile-github">
              GitHub
            </a>
            <Link href="/ajuda" onClick={() => setOpen(false)} className="block rounded-xl px-4 py-3 text-base hover:bg-[hsl(var(--muted))]" data-testid="link-mobile-ajuda">
              {t.nav_help}
            </Link>
          </motion.div>
        )}
      </AnimatePresence>
    </header>
  );
}

/* ---------------- SYNC VISUAL ---------------- */
function SyncVisual() {
  const t = useT(homeDict);
  const FILES = [t.sync_file_1, t.sync_file_2, t.sync_file_3, t.sync_file_4, t.sync_file_5];
  const reduce = useReducedMotion();
  const [i, setI] = useState(0);
  useEffect(() => {
    if (reduce) return;
    const t = setInterval(() => setI((x) => x + 1), 2200);
    return () => clearInterval(t);
  }, [reduce]);
  const up = i % 2 === 0;
  const file = FILES[i % FILES.length];
  return (
    <div className="relative mx-auto w-full max-w-[560px]" aria-hidden="true">
      <div className="relative rounded-[28px] border border-white/10 bg-[hsl(226_55%_12%)]/90 p-5 shadow-[0_40px_120px_-40px_hsl(229_82%_40%/0.7)] sm:p-7">
        <div className="mb-5 flex items-center justify-between font-mono text-[10px] uppercase tracking-[0.2em] text-white/45">
          <span>{t.sync_demo}</span>
          <span className="flex items-center gap-1.5"><span className="h-1.5 w-1.5 animate-pulse rounded-full bg-[hsl(174_72%_52%)]" />{t.sync_ok}</span>
        </div>
        <div className="grid grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-2 sm:gap-3">
          <div className="rounded-2xl border border-white/10 bg-white/[0.04] p-3 sm:p-4">
            <Folder className="h-6 w-6 text-[hsl(205_80%_75%)]" />
            <div className="mt-3 text-sm font-medium text-white">{t.sync_this_pc}</div>
            <div className="font-mono text-[11px] text-white/45">{t.sync_pc_path}</div>
          </div>
          <svg width="96" height="60" viewBox="0 0 96 60" className="h-auto w-12 overflow-visible sm:w-24">
            <path d="M4 22 C 34 4, 62 4, 92 22" fill="none" stroke="hsl(229 82% 68%)" strokeWidth="1.5" className="dash-flow" />
            <path d="M92 38 C 62 56, 34 56, 4 38" fill="none" stroke="hsl(174 72% 52%)" strokeWidth="1.5" className="dash-flow" />
            {!reduce && (
              <motion.circle
                key={i}
                r="4"
                fill={up ? "hsl(229 82% 75%)" : "hsl(174 72% 60%)"}
                initial={{ offsetDistance: "0%" } as never}
                animate={{ offsetDistance: "100%" } as never}
                transition={{ duration: 1.6, ease: "easeInOut" }}
                style={{ offsetPath: `path('${up ? "M4 22 C 34 4, 62 4, 92 22" : "M92 38 C 62 56, 34 56, 4 38"}')` } as never}
              />
            )}
          </svg>
          <div className="rounded-2xl border border-white/10 bg-white/[0.04] p-3 sm:p-4">
            <Cloud className="h-6 w-6 text-[hsl(174_72%_62%)]" />
            <div className="mt-3 text-sm font-medium text-white">{t.sync_cloud}</div>
            <div className="font-mono text-[11px] text-white/45">{t.sync_cloud_path}</div>
          </div>
        </div>
        <div className="mt-5 h-12 overflow-hidden rounded-xl border border-white/10 bg-black/20 px-4">
          <AnimatePresence mode="wait">
            <motion.div
              key={i}
              initial={{ y: 18, opacity: 0 }}
              animate={{ y: 0, opacity: 1 }}
              exit={{ y: -18, opacity: 0 }}
              transition={{ duration: 0.45, ease }}
              className="flex h-12 items-center justify-between gap-3 text-sm"
            >
              <span className="flex min-w-0 items-center gap-2 text-white/85">
                <FileText className="h-4 w-4 shrink-0 text-white/40" />
                <span className="truncate">{file}</span>
              </span>
              <span className={`shrink-0 font-mono text-[11px] ${up ? "text-[hsl(229_82%_78%)]" : "text-[hsl(174_72%_62%)]"}`}>{up ? t.sync_up : t.sync_down}</span>
            </motion.div>
          </AnimatePresence>
        </div>
        <div className="mt-4 flex flex-wrap gap-2 font-mono text-[10px] text-white/50">
          <span className="rounded-full border border-white/10 px-2.5 py-1">{t.sync_tag_1}</span>
          <span className="rounded-full border border-white/10 px-2.5 py-1">{t.sync_tag_2}</span>
          <span className="rounded-full border border-white/10 px-2.5 py-1">{t.sync_tag_3}</span>
        </div>
      </div>
    </div>
  );
}

/* ---------------- HERO ---------------- */
function Hero() {
  const t = useT(homeDict);
  const ref = useRef<HTMLElement>(null);
  const reduce = useReducedMotion();
  const { scrollYProgress } = useScroll({ target: ref, offset: ["start start", "end start"] });
  const y1 = useTransform(scrollYProgress, [0, 1], [0, reduce ? 0 : 160]);
  const y2 = useTransform(scrollYProgress, [0, 1], [0, reduce ? 0 : -80]);
  const words = String(t.hero_title).split(" ");
  return (
    <section ref={ref} id="topo" className="tide-ink relative overflow-hidden pb-24 pt-32 sm:pt-40">
      <motion.div style={{ y: y1 }} className="pointer-events-none absolute -left-40 -top-40 h-[620px] w-[620px] rounded-full bg-[radial-gradient(circle,hsl(229_82%_55%/0.45),transparent_65%)]" />
      <motion.div style={{ y: y2 }} className="pointer-events-none absolute -right-40 top-40 h-[560px] w-[560px] rounded-full bg-[radial-gradient(circle,hsl(174_72%_45%/0.28),transparent_65%)]" />
      <svg className="pointer-events-none absolute inset-x-0 bottom-0 w-full opacity-40" viewBox="0 0 1440 220" preserveAspectRatio="none" aria-hidden="true">
        {[0, 1, 2, 3].map((k) => (
          <path key={k} d={`M0 ${120 + k * 22} C 360 ${60 + k * 22}, 720 ${190 + k * 18}, 1440 ${100 + k * 24}`} fill="none" stroke={k % 2 ? "hsl(174 72% 52%)" : "hsl(229 82% 68%)"} strokeOpacity={0.5 - k * 0.1} strokeWidth="1" />
        ))}
      </svg>
      <div className="relative mx-auto grid max-w-6xl grid-cols-1 items-center gap-14 px-5 sm:px-8 lg:grid-cols-[1.1fr_1fr]">
        <div>
          <motion.a
            href={`${GH}/releases`}
            target="_blank"
            rel="noreferrer"
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.7, ease }}
            className="inline-flex items-center gap-2 rounded-full border border-white/15 bg-white/[0.05] py-1 pl-1 pr-3 text-xs text-white/75 transition hover:border-white/30"
            data-testid="link-release-badge"
          >
            {IS_RC && (
              <span className="rounded-full bg-[hsl(38_92%_58%)] px-2 py-0.5 font-mono text-[10px] font-semibold text-[hsl(226_58%_12%)]">RC</span>
            )}
            v{VERSION} · {t.hero_badge}
            <ArrowUpRight className="h-3 w-3" />
          </motion.a>
          <h1 className="font-display mt-7 text-[clamp(2.9rem,7.4vw,6rem)] font-bold leading-[0.92] tracking-[-0.045em]">
            {words.map((w, k) => (
              <motion.span key={k} className="mr-[0.22em] inline-block" initial={{ opacity: 0, y: reduce ? 0 : 40 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 1, ease, delay: 0.1 + k * 0.09 }}>
                {w}
              </motion.span>
            ))}
            <br />
            <motion.span initial={{ opacity: 0, y: reduce ? 0 : 40 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 1, ease, delay: 0.4 }} className="font-serif-i inline-block bg-gradient-to-r from-[hsl(205_90%_78%)] to-[hsl(174_72%_58%)] bg-clip-text pb-[0.12em] pr-2 font-normal tracking-[-0.02em] text-transparent">
              {t.hero_title_i}
            </motion.span>
          </h1>
          <motion.p initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ duration: 1, delay: 0.6 }} className="mt-7 max-w-[34rem] text-lg leading-relaxed text-white/70">
            {t.hero_lead}
          </motion.p>
          <motion.div initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.8, ease, delay: 0.75 }} className="mt-9 flex flex-wrap items-center gap-3">
            <a href="#baixar" className="group inline-flex items-center gap-2.5 rounded-2xl bg-[hsl(205_45%_96%)] px-6 py-3.5 font-medium text-[hsl(226_58%_12%)] shadow-[0_12px_40px_-12px_hsl(174_72%_50%/0.6)] transition hover:-translate-y-0.5 active:translate-y-0 active:scale-[0.98]" data-testid="button-hero-download">
              <Download className="h-[18px] w-[18px] transition-transform group-hover:translate-y-0.5" />
              {t.hero_cta}
            </a>
            <a href={GH} target="_blank" rel="noreferrer" className="inline-flex items-center gap-2.5 rounded-2xl border border-white/15 px-6 py-3.5 font-medium text-white/85 transition hover:border-white/35 hover:bg-white/[0.04] active:scale-[0.98]" data-testid="link-hero-github">
              <Github className="h-[18px] w-[18px]" /> {t.hero_code}
            </a>
          </motion.div>
          <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ delay: 1 }} className="mt-8 flex items-center gap-5 text-sm text-white/50">
            <span className="flex items-center gap-2"><SiLinux className="h-4 w-4" /> Linux</span>
            <span className="flex items-center gap-2"><FaWindows className="h-4 w-4" /> Windows</span>
          </motion.div>
        </div>
        <motion.div initial={{ opacity: 0, scale: 0.94, y: 30 }} animate={{ opacity: 1, scale: 1, y: 0 }} transition={{ duration: 1.2, ease, delay: 0.3 }} className="drift">
          <SyncVisual />
        </motion.div>
      </div>
      <a href="#provedores" className="relative mx-auto mt-16 flex w-fit flex-col items-center gap-2 font-mono text-[10px] uppercase tracking-[0.25em] text-white/40 hover:text-white/70" data-testid="link-scroll">
        {t.hero_scroll} <ArrowDown className="h-4 w-4 animate-bounce motion-reduce:animate-none" />
      </a>
    </section>
  );
}

/* ---------------- PROVIDERS ---------------- */
const PROVIDERS = [
  { n: "Google Drive", I: SiGoogledrive },
  { n: "OneDrive", I: TbBrandOnedrive },
  { n: "Dropbox", I: SiDropbox },
  { n: "Nextcloud", I: SiNextcloud },
];
function Providers() {
  const t = useT(homeDict);
  const row = [...PROVIDERS, ...PROVIDERS, ...PROVIDERS];
  return (
    <section id="provedores" className="border-b border-[hsl(var(--border))] py-10">
      <p className="mb-6 text-center font-mono text-[11px] uppercase tracking-[0.22em] text-[hsl(var(--muted-foreground))]">{t.providers_label}</p>
      <div className="overflow-hidden [mask-image:linear-gradient(90deg,transparent,black_15%,black_85%,transparent)]">
        <div className="marquee flex w-max gap-16 pr-16">
          {[...row, ...row].map((p, k) => (
            <span key={k} className="flex items-center gap-3 whitespace-nowrap font-display text-2xl font-semibold tracking-tight text-[hsl(var(--foreground))]/70">
              <p.I className="h-7 w-7" /> {p.n}
            </span>
          ))}
        </div>
      </div>
    </section>
  );
}

/* ---------------- PRIVACY ---------------- */
function Privacy() {
  const t = useT(homeDict);
  const items = [
    { I: ServerOff, t: t.privacy_1_t, d: t.privacy_1_d },
    { I: EyeOff, t: t.privacy_2_t, d: t.privacy_2_d },
    { I: ShieldCheck, t: t.privacy_3_t, d: t.privacy_3_d },
  ];
  return (
    <section id="privacidade" className="relative mx-auto max-w-6xl px-5 py-28 sm:px-8 sm:py-36">
      <div className="grid gap-16 lg:grid-cols-[1fr_1.2fr]">
        <div className="lg:sticky lg:top-32 lg:self-start">
          <Reveal><Eyebrow n="01">{t.privacy_eyebrow}</Eyebrow></Reveal>
          <Reveal delay={0.05}>
            <h2 className="font-display mt-6 text-[clamp(2.2rem,4.6vw,3.8rem)] font-bold leading-[0.98] tracking-[-0.035em]">
              {t.privacy_title} <span className="font-serif-i font-normal text-[hsl(var(--primary))]">{t.privacy_title_i}</span>
            </h2>
          </Reveal>
          <Reveal delay={0.1}>
            <p className="mt-6 max-w-md text-lg leading-relaxed text-[hsl(var(--muted-foreground))]">
              {t.privacy_lead}
            </p>
            <Link href={PRIVACY} className="mt-6 inline-flex items-center gap-1.5 text-sm font-medium text-[hsl(var(--primary))] underline-offset-4 hover:underline" data-testid="link-privacy-policy">
              {t.privacy_policy} <ArrowUpRight className="h-3.5 w-3.5" />
            </Link>
          </Reveal>
        </div>
        <div className="space-y-4">
          {items.map((it, k) => (
            <Reveal key={k} delay={k * 0.08}>
              <div className="group relative overflow-hidden rounded-3xl border border-[hsl(var(--border))] bg-[hsl(var(--card))] p-7 transition duration-500 hover:-translate-y-1 hover:shadow-[0_30px_60px_-30px_hsl(229_60%_30%/0.35)] sm:p-9">
                <div className="absolute inset-y-0 left-0 w-1 origin-top scale-y-0 bg-gradient-to-b from-[hsl(var(--primary))] to-[hsl(var(--accent))] transition-transform duration-500 group-hover:scale-y-100" />
                <div className="flex items-start gap-5">
                  <span className="flex h-12 w-12 shrink-0 items-center justify-center rounded-2xl bg-[hsl(var(--secondary))] text-[hsl(var(--primary))] transition-transform duration-500 group-hover:rotate-[-6deg] group-hover:scale-110">
                    <it.I className="h-5 w-5" />
                  </span>
                  <div>
                    <h3 className="font-display text-xl font-semibold tracking-tight">{it.t}</h3>
                    <p className="mt-2 leading-relaxed text-[hsl(var(--muted-foreground))]">{it.d}</p>
                  </div>
                </div>
              </div>
            </Reveal>
          ))}
        </div>
      </div>
    </section>
  );
}

/* ---------------- SAFETY ---------------- */
function GuardEmpty() {
  const t = useT(homeDict);
  return (
    <div className="space-y-2 font-mono text-[12px]">
      <div className="flex justify-between rounded-lg bg-white/5 px-3 py-2"><span>{t.guard_local_path}</span><span className="text-white/50">{t.guard_empty_files}</span></div>
      <div className="flex justify-between rounded-lg bg-white/5 px-3 py-2"><span>{t.guard_cloud_path}</span><span className="text-white/50">{t.guard_cloud_files}</span></div>
      <div className="flex items-center gap-2 rounded-lg border border-[hsl(38_92%_58%)]/40 bg-[hsl(38_92%_58%)]/10 px-3 py-2 text-[hsl(38_92%_70%)]">
        <AlertTriangle className="h-3.5 w-3.5" /> {t.guard_paused}
      </div>
    </div>
  );
}
function GuardMass() {
  const t = useT(homeDict);
  const [ans, setAns] = useState<null | "ok" | "no">(null);
  return (
    <div className="rounded-xl border border-white/10 bg-white/5 p-4 text-[13px]">
      <p className="text-white/85">{t.guard_mass}</p>
      <div className="mt-3 flex gap-2">
        <button onClick={() => setAns("no")} className="rounded-lg bg-white/90 px-3 py-1.5 font-medium text-[hsl(226_58%_12%)] transition active:scale-95" data-testid="button-demo-cancel">{t.guard_cancel}</button>
        <button onClick={() => setAns("ok")} className="rounded-lg border border-white/20 px-3 py-1.5 text-white/75 transition hover:border-white/40 active:scale-95" data-testid="button-demo-confirm">{t.guard_confirm}</button>
      </div>
      <AnimatePresence mode="wait">
        {ans && (
          <motion.p key={ans} initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} className="mt-3 font-mono text-[11px] text-[hsl(174_72%_62%)]">
            {ans === "no" ? t.guard_no : t.guard_ok}
          </motion.p>
        )}
      </AnimatePresence>
    </div>
  );
}
function GuardConflict() {
  const t = useT(homeDict);
  const [pick, setPick] = useState<0 | 1 | null>(null);
  const sides = [
    { l: t.guard_side_pc, m: t.guard_side_pc_meta },
    { l: t.guard_side_cloud, m: t.guard_side_cloud_meta },
  ];
  return (
    <div className="grid grid-cols-2 gap-2 text-[12px]">
      {sides.map((s, k) => (
        <button
          key={k}
          onClick={() => setPick(k as 0 | 1)}
          aria-pressed={pick === k}
          className={`rounded-xl border p-3 text-left transition active:scale-[0.97] ${pick === k ? "border-[hsl(174_72%_52%)] bg-[hsl(174_72%_52%)]/10" : "border-white/10 bg-white/5 hover:border-white/25"}`}
          data-testid={`button-demo-conflict-${k}`}
        >
          <div className="flex items-center justify-between font-medium text-white/90">{s.l}{pick === k && <Check className="h-3.5 w-3.5 text-[hsl(174_72%_62%)]" />}</div>
          <div className="mt-1 font-mono text-[10px] text-white/45">{t.guard_file}</div>
          <div className="font-mono text-[10px] text-white/45">{s.m}</div>
        </button>
      ))}
    </div>
  );
}

function Safety() {
  const t = useT(homeDict);
  const cards = [
    { I: FolderSync, t: t.safety_1_t, d: t.safety_1_d, demo: <GuardEmpty /> },
    { I: AlertTriangle, t: t.safety_2_t, d: t.safety_2_d, demo: <GuardMass /> },
    { I: GitCompare, t: t.safety_3_t, d: t.safety_3_d, demo: <GuardConflict /> },
  ];
  return (
    <section id="seguranca" className="tide-ink relative overflow-hidden py-28 sm:py-36">
      <div className="pointer-events-none absolute left-1/2 top-0 h-[500px] w-[900px] -translate-x-1/2 rounded-full bg-[radial-gradient(ellipse,hsl(229_82%_50%/0.25),transparent_70%)]" />
      <div className="relative mx-auto max-w-6xl px-5 sm:px-8">
        <Reveal><Eyebrow n="02" light>{t.safety_eyebrow}</Eyebrow></Reveal>
        <div className="mt-6 grid items-end gap-8 lg:grid-cols-2">
          <Reveal delay={0.05}>
            <h2 className="font-display text-[clamp(2.2rem,4.6vw,3.8rem)] font-bold leading-[0.98] tracking-[-0.035em]">
              {t.safety_title} <span className="font-serif-i font-normal text-[hsl(174_72%_62%)]">{t.safety_title_i}</span> {t.safety_title_end}
            </h2>
          </Reveal>
          <Reveal delay={0.1}>
            <p className="max-w-md text-lg leading-relaxed text-white/65 lg:justify-self-end">
              {t.safety_lead}
            </p>
          </Reveal>
        </div>
        <div className="mt-16 grid gap-5 lg:grid-cols-3">
          {cards.map((c, k) => (
            <Reveal key={k} delay={k * 0.1} className="h-full">
              <div className="flex h-full flex-col rounded-3xl border border-white/10 bg-white/[0.035] p-7 transition duration-500 hover:border-white/20 hover:bg-white/[0.06]">
                <c.I className="h-6 w-6 text-[hsl(174_72%_62%)]" />
                <h3 className="font-display mt-5 text-xl font-semibold leading-tight tracking-tight">{c.t}</h3>
                <p className="mt-3 flex-1 text-[15px] leading-relaxed text-white/60">{c.d}</p>
                <div className="mt-7 text-white">{c.demo}</div>
              </div>
            </Reveal>
          ))}
        </div>
      </div>
    </section>
  );
}

/* ---------------- SCREENSHOT ---------------- */
function Showcase() {
  const { lang } = useLang();
  const t = useT(homeDict);
  const shot = `${BASE}assets/images/${lang === "en" ? "en/" : ""}visao-geral`;
  const ref = useRef<HTMLDivElement>(null);
  const reduce = useReducedMotion();
  const { scrollYProgress } = useScroll({ target: ref, offset: ["start end", "center center"] });
  const rot = useSpring(useTransform(scrollYProgress, [0, 1], [reduce ? 0 : 18, 0]), { stiffness: 80, damping: 20 });
  const scale = useSpring(useTransform(scrollYProgress, [0, 1], [reduce ? 1 : 0.88, 1]), { stiffness: 80, damping: 20 });
  return (
    <section className="relative overflow-hidden py-28 sm:py-36">
      <div className="mx-auto max-w-6xl px-5 text-center sm:px-8">
        <Reveal><div className="flex justify-center"><Eyebrow n="03">{t.shot_eyebrow}</Eyebrow></div></Reveal>
        <Reveal delay={0.05}>
          <h2 className="font-display mx-auto mt-6 max-w-3xl text-[clamp(2.2rem,4.6vw,3.8rem)] font-bold leading-[0.98] tracking-[-0.035em]">
            {t.shot_title} <span className="font-serif-i font-normal text-[hsl(var(--primary))]">{t.shot_title_i}</span>
          </h2>
        </Reveal>
      </div>
      <div ref={ref} className="mx-auto mt-16 max-w-5xl px-4 [perspective:1600px] sm:px-8">
        <motion.figure style={{ rotateX: rot, scale }} className="relative origin-bottom">
          <div className="absolute -inset-8 -z-10 rounded-[40px] bg-gradient-to-br from-[hsl(229_82%_60%/0.35)] via-[hsl(258_90%_68%/0.2)] to-[hsl(174_72%_45%/0.3)] blur-3xl" />
          <div className="overflow-hidden rounded-2xl border border-[hsl(var(--border))] bg-[hsl(var(--card))] shadow-[0_50px_100px_-40px_hsl(226_60%_20%/0.55)]">
            <div className="flex items-center gap-1.5 border-b border-[hsl(var(--border))] px-4 py-3">
              <span className="h-2.5 w-2.5 rounded-full bg-[hsl(var(--border))]" />
              <span className="h-2.5 w-2.5 rounded-full bg-[hsl(var(--border))]" />
              <span className="h-2.5 w-2.5 rounded-full bg-[hsl(var(--border))]" />
              <span className="ml-3 font-mono text-[11px] text-[hsl(var(--muted-foreground))]">{t.shot_window}</span>
            </div>
            <img src={`${shot}.webp`} srcSet={`${shot}-820.webp 820w, ${shot}.webp 1240w`} sizes="(min-width: 1024px) 960px, 100vw" width={1240} height={900} alt={String(t.shot_alt)} className="block h-auto w-full" loading="lazy" data-testid="img-screenshot" />
          </div>
          <figcaption className="mt-5 text-center font-mono text-[11px] text-[hsl(var(--muted-foreground))]">{t.shot_caption}</figcaption>
        </motion.figure>
      </div>
    </section>
  );
}

/* ---------------- FEATURES ---------------- */
function Features() {
  const t = useT(homeDict);
  const f = [
    { I: ArchiveRestore, t: t.feat_1_t, d: t.feat_1_d, span: "md:col-span-2" },
    { I: ListChecks, t: t.feat_2_t, d: t.feat_2_d, span: "" },
    { I: HistoryIcon, t: t.feat_3_t, d: t.feat_3_d, span: "" },
    { I: Cloud, t: t.feat_4_t, d: t.feat_4_d, span: "" },
    { I: UploadCloud, t: t.feat_5_t, d: t.feat_5_d, span: "" },
    { I: ArrowRightLeft, t: t.feat_6_t, d: t.feat_6_d, span: "md:col-span-2" },
    { I: PanelBottom, t: t.feat_7_t, d: t.feat_7_d, span: "" },
    { I: Power, t: t.feat_8_t, d: t.feat_8_d, span: "" },
    { I: Gauge, t: t.feat_9_t, d: t.feat_9_d, span: "" },
    { I: SunMoon, t: t.feat_10_t, d: t.feat_10_d, span: "" },
  ];
  return (
    <section id="recursos" className="mx-auto max-w-6xl px-5 pb-28 sm:px-8 sm:pb-36">
      <div className="grid gap-8 lg:grid-cols-2 lg:items-end">
        <Reveal><Eyebrow n="04">{t.feat_eyebrow}</Eyebrow>
          <h2 className="font-display mt-6 text-[clamp(2.2rem,4.6vw,3.8rem)] font-bold leading-[0.98] tracking-[-0.035em]">{t.feat_title} <span className="font-serif-i font-normal text-[hsl(var(--primary))]">{t.feat_title_i}</span></h2>
        </Reveal>
      </div>
      <div className="mt-14 grid gap-4 md:grid-cols-3 lg:grid-cols-4">
        {f.map((x, k) => (
          <Reveal key={k} delay={(k % 4) * 0.06} className={x.span}>
            <div className="group h-full rounded-3xl border border-[hsl(var(--border))] bg-[hsl(var(--card))] p-6 transition duration-500 hover:-translate-y-1 hover:border-[hsl(var(--primary))]/40">
              <x.I className="h-5 w-5 text-[hsl(var(--primary))] transition-transform duration-500 group-hover:-translate-y-0.5 group-hover:scale-110" />
              <h3 className="font-display mt-8 text-lg font-semibold tracking-tight">{x.t}</h3>
              <p className="mt-1.5 text-[15px] leading-relaxed text-[hsl(var(--muted-foreground))]">{x.d}</p>
            </div>
          </Reveal>
        ))}
      </div>
      <Reveal>
        <Link href="/recursos/" className="mt-8 inline-flex items-center gap-1.5 font-medium text-[hsl(var(--primary))] underline-offset-4 hover:underline" data-testid="link-recursos">
          {t.feat_all} <ArrowUpRight className="h-4 w-4" />
        </Link>
      </Reveal>
    </section>
  );
}

/* ---------------- STEPS ---------------- */
function Steps() {
  const t = useT(homeDict);
  const ref = useRef<HTMLDivElement>(null);
  const { scrollYProgress } = useScroll({ target: ref, offset: ["start 75%", "end 60%"] });
  const line = useSpring(scrollYProgress, { stiffness: 90, damping: 25 });
  const steps = [
    { t: t.step_1_t, d: t.step_1_d },
    { t: t.step_2_t, d: t.step_2_d },
    { t: t.step_3_t, d: t.step_3_d },
  ];
  return (
    <section id="comecar" className="bg-[hsl(var(--secondary))]/60 py-28 sm:py-36">
      <div className="mx-auto grid max-w-6xl gap-16 px-5 sm:px-8 lg:grid-cols-[1fr_1.3fr]">
        <Reveal>
          <Eyebrow n="05">{t.steps_eyebrow}</Eyebrow>
          <h2 className="font-display mt-6 text-[clamp(2.2rem,4.6vw,3.8rem)] font-bold leading-[0.98] tracking-[-0.035em]">{t.steps_title} <span className="font-serif-i font-normal text-[hsl(var(--primary))]">{t.steps_title_i}</span></h2>
        </Reveal>
        <div ref={ref} className="relative pl-10">
          <div className="absolute bottom-2 left-[15px] top-2 w-px bg-[hsl(var(--border))]" />
          <motion.div style={{ scaleY: line }} className="absolute bottom-2 left-[15px] top-2 w-px origin-top bg-gradient-to-b from-[hsl(var(--primary))] to-[hsl(var(--accent))]" />
          {steps.map((s, k) => (
            <Reveal key={k} delay={k * 0.1} className="relative pb-14 last:pb-0">
              <span className="absolute -left-10 top-0 flex h-8 w-8 items-center justify-center rounded-full border border-[hsl(var(--border))] bg-[hsl(var(--background))] font-mono text-xs text-[hsl(var(--primary))]">{k + 1}</span>
              <h3 className="font-display text-2xl font-semibold tracking-tight">{s.t}</h3>
              <p className="mt-2 max-w-md text-lg leading-relaxed text-[hsl(var(--muted-foreground))]">{s.d}</p>
            </Reveal>
          ))}
        </div>
      </div>
    </section>
  );
}

/* ---------------- WHAT'S NEW ---------------- */
function Novelties() {
  const t = useT(homeDict);
  const items = [
    [t.new_1_t, t.new_1_p],
    [t.new_2_t, t.new_2_p],
    [t.new_3_t, t.new_3_p],
    [t.new_4_t, t.new_4_p],
    [t.new_5_t, t.new_5_p],
    [t.new_6_t, t.new_6_p],
    [t.new_7_t, t.new_7_p],
    [t.new_8_t, t.new_8_p],
  ];
  return (
    <section id="novidades" className="mx-auto max-w-6xl px-5 pb-8 pt-28 sm:px-8 sm:pt-36">
      <Reveal><Eyebrow n="06">{t.new_eyebrow}</Eyebrow></Reveal>
      <Reveal delay={0.05}>
        <h2 className="font-display mt-6 text-[clamp(2.2rem,4.6vw,3.8rem)] font-bold leading-[0.98] tracking-[-0.035em]">{t.new_title}</h2>
      </Reveal>
      <div className="mt-14 grid gap-4 md:grid-cols-2">
        {items.map(([title, text], k) => (
          <Reveal key={k} delay={(k % 2) * 0.06} className="h-full">
            <div className="h-full rounded-3xl border border-[hsl(var(--border))] bg-[hsl(var(--card))] p-6 transition duration-500 hover:-translate-y-1 hover:border-[hsl(var(--primary))]/40">
              <h3 className="font-display text-lg font-semibold tracking-tight">{title}</h3>
              <p className="mt-1.5 text-[15px] leading-relaxed text-[hsl(var(--muted-foreground))]">{text}</p>
            </div>
          </Reveal>
        ))}
      </div>
      <History />
    </section>
  );
}

/* Histórico curto: as candidatas da versão em teste e as versões estáveis. */
function History() {
  const { lang } = useLang();
  const t = useT(homeDict);
  const linha = (v: Versao) => (
    <li key={v.versao} className="grid gap-1 py-3 sm:grid-cols-[13rem_1fr] sm:gap-6">
      <div className="font-mono text-[13px]">
        <span className="font-semibold">{v.versao}</span>{" "}
        <span className="text-[hsl(var(--muted-foreground))]">· {formatarData(v.data, lang)}</span>
      </div>
      <p className="text-[15px] leading-relaxed text-[hsl(var(--muted-foreground))]">{v.texto[lang]}</p>
    </li>
  );
  return (
    <Reveal>
      <div className="mt-16" data-testid="historico">
        <h3 className="font-display text-xl font-semibold tracking-tight">{t.hist_title}</h3>
        {EM_TESTE && (
          <div className="mt-6">
            <div className="text-[13px] font-semibold uppercase tracking-[0.08em] text-[hsl(var(--primary))]">
              {EM_TESTE.versao} · {t.hist_testing}
            </div>
            <ul className="mt-1 divide-y divide-[hsl(var(--border))]">{EM_TESTE.candidatas.map(linha)}</ul>
          </div>
        )}
        <ul className="mt-4 divide-y divide-[hsl(var(--border))] border-t border-[hsl(var(--border))]">{ESTAVEIS.map(linha)}</ul>
        <Link
          href="/versoes/"
          className="mt-4 inline-block text-[15px] font-medium text-[hsl(var(--primary))] underline-offset-4 hover:underline"
          data-testid="link-historico"
        >
          {t.hist_all}
        </Link>
      </div>
    </Reveal>
  );
}

/* ---------------- DOWNLOADS ---------------- */
function CopyCmd({ cmd }: { cmd: string }) {
  const t = useT(homeDict);
  const [ok, setOk] = useState(false);
  return (
    <div className="mt-4 flex items-center gap-2 rounded-xl bg-[hsl(226_58%_10%)] px-4 py-3 font-mono text-[12px] text-white/80">
      <span className="select-none text-[hsl(174_72%_55%)]">$</span>
      <code className="min-w-0 flex-1 overflow-x-auto whitespace-nowrap">{cmd}</code>
      <button
        onClick={() => { navigator.clipboard?.writeText(cmd).then(() => { setOk(true); setTimeout(() => setOk(false), 1600); }).catch(() => undefined); }}
        aria-label={String(t.dl_copy_cmd)}
        className="shrink-0 rounded-md p-1 text-white/60 transition hover:text-white active:scale-90"
        data-testid="button-copy-cmd"
      >
        {ok ? <Check className="h-4 w-4 text-[hsl(174_72%_60%)]" /> : <Copy className="h-4 w-4" />}
      </button>
    </div>
  );
}

function Caveat({ I, title, children, id }: { I: typeof Bug; title: string; children: ReactNode; id: string }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="rounded-2xl border border-[hsl(var(--border))] bg-[hsl(var(--card))]">
      <button onClick={() => setOpen((o) => !o)} aria-expanded={open} aria-controls={`cv-${id}`} className="flex w-full items-center gap-3 px-5 py-4 text-left" data-testid={`button-caveat-${id}`}>
        <I className="h-4 w-4 shrink-0 text-[hsl(38_85%_45%)]" />
        <span className="flex-1 font-medium">{title}</span>
        <ChevronDown className={`h-4 w-4 text-[hsl(var(--muted-foreground))] transition-transform duration-300 ${open ? "rotate-180" : ""}`} />
      </button>
      <AnimatePresence initial={false}>
        {open && (
          <motion.div id={`cv-${id}`} initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ duration: 0.35, ease }} className="overflow-hidden">
            <div className="px-5 pb-5 pl-12 text-[15px] leading-relaxed text-[hsl(var(--muted-foreground))]">{children}</div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

function Downloads() {
  const { lang } = useLang();
  const t = useT(homeDict);
  const [os, setOs] = useState<"linux" | "windows">("linux");
  const [sel, setSel] = useState(0);
  useEffect(() => {
    if (/Windows/i.test(navigator.userAgent)) setOs("windows");
  }, []);
  const txt = {
    exe: { label: t.pkg_exe_label, hint: t.pkg_exe_hint },
    deb: { label: t.pkg_deb_label, hint: t.pkg_deb_hint },
    rpm: { label: t.pkg_rpm_label, hint: t.pkg_rpm_hint },
    arch: { label: t.pkg_arch_label, hint: t.pkg_arch_hint },
    flatpak: { label: t.pkg_flatpak_label, hint: t.pkg_flatpak_hint },
    appimage: { label: t.pkg_appimage_label, hint: t.pkg_appimage_hint },
  } satisfies Record<Pkg["id"], { label: ReactNode; hint: ReactNode }>;
  const list = PACKAGES.filter((p) => p.os === os);
  const pkg = list[Math.min(sel, list.length - 1)];
  const isArch = pkg.id === "arch";
  return (
    <section id="baixar" className="relative mx-auto max-w-6xl px-5 py-28 sm:px-8 sm:py-36">
      <Reveal><Eyebrow n="07">{t.dl_eyebrow}</Eyebrow></Reveal>
      <div className="mt-6 grid gap-6 lg:grid-cols-2 lg:items-end">
        <Reveal delay={0.05}>
          <h2 className="font-display text-[clamp(2.2rem,4.6vw,3.8rem)] font-bold leading-[0.98] tracking-[-0.035em]">{t.dl_title} <span className="font-serif-i font-normal text-[hsl(var(--primary))]">{t.dl_title_i}</span></h2>
        </Reveal>
        <Reveal delay={0.1}>
          <div className="flex items-start gap-3 rounded-2xl border border-[hsl(38_92%_55%)]/40 bg-[hsl(38_92%_55%)]/10 p-4 text-[15px] leading-relaxed lg:ml-auto lg:max-w-md" data-testid="version-note">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-[hsl(38_85%_42%)]" />
            {t.version_note}
          </div>
        </Reveal>
      </div>

      <Reveal delay={0.1}>
        <div className="mt-12 overflow-hidden rounded-[28px] border border-[hsl(var(--border))] bg-[hsl(var(--card))] shadow-[0_40px_80px_-50px_hsl(226_60%_20%/0.45)]">
          <div role="tablist" aria-label={String(t.dl_os_label)} className="flex border-b border-[hsl(var(--border))] p-2">
            {([["linux", "Linux", SiLinux], ["windows", "Windows", FaWindows]] as const).map(([k, l, I]) => (
              <button
                key={k}
                role="tab"
                aria-selected={os === k}
                onClick={() => { setOs(k); setSel(0); }}
                className={`relative flex flex-1 items-center justify-center gap-2 rounded-2xl px-4 py-3 text-sm font-medium transition ${os === k ? "text-[hsl(205_45%_96%)]" : "text-[hsl(var(--muted-foreground))] hover:text-[hsl(var(--foreground))]"}`}
                data-testid={`tab-os-${k}`}
              >
                {os === k && <motion.span layoutId="ostab" className="absolute inset-0 rounded-2xl bg-[hsl(226_58%_12%)]" transition={{ type: "spring", stiffness: 380, damping: 32 }} />}
                <I className="relative h-4 w-4" /><span className="relative">{l}</span>
              </button>
            ))}
          </div>
          <div className="grid grid-cols-1 gap-0 md:grid-cols-[1fr_1.15fr]">
            <div className="min-w-0 border-b border-[hsl(var(--border))] p-3 md:border-b-0 md:border-r">
              {list.map((p, k) => (
                <button
                  key={p.id}
                  onClick={() => setSel(k)}
                  aria-pressed={pkg.id === p.id}
                  className={`flex w-full items-center justify-between rounded-xl px-4 py-3.5 text-left transition ${pkg.id === p.id ? "bg-[hsl(var(--secondary))]" : "hover:bg-[hsl(var(--muted))]/60"}`}
                  data-testid={`button-pkg-${p.id}`}
                >
                  <span>
                    <span className="block font-medium">{txt[p.id].label}</span>
                    <span className="block text-sm text-[hsl(var(--muted-foreground))]">{txt[p.id].hint}</span>
                  </span>
                  <span className="ml-3 shrink-0 whitespace-nowrap font-mono text-xs text-[hsl(var(--muted-foreground))]">{formatSize(p.sizeMB, lang)}</span>
                </button>
              ))}
            </div>
            <div className="min-w-0 p-6 sm:p-8">
              <AnimatePresence mode="wait">
                <motion.div key={pkg.id} initial={{ opacity: 0, x: 12 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: -12 }} transition={{ duration: 0.3, ease }}>
                  <div className="font-mono text-[11px] uppercase tracking-[0.2em] text-[hsl(var(--muted-foreground))]">{t.dl_file}</div>
                  <div className="mt-2 break-all font-mono text-sm" data-testid="text-filename">{pkg.file}</div>
                  <div className="mt-1 text-sm text-[hsl(var(--muted-foreground))]">{`${formatSize(pkg.sizeMB, lang)} · x86_64`}</div>
                  <a href={pkg.href} className="group mt-6 inline-flex w-full items-center justify-center gap-2.5 rounded-2xl bg-[hsl(var(--primary))] px-6 py-4 font-medium text-[hsl(var(--primary-foreground))] shadow-[0_16px_40px_-16px_hsl(229_82%_50%/0.8)] transition hover:-translate-y-0.5 hover:bg-[hsl(229_82%_52%)] active:translate-y-0 active:scale-[0.98]" data-testid="button-download-file">
                    <Download className="h-[18px] w-[18px] transition-transform group-hover:translate-y-0.5" /> <>{t.dl_btn} {isArch ? ".pkg.tar.zst" : txt[pkg.id].label}</>
                  </a>
                  {pkg.cmd && <CopyCmd cmd={pkg.cmd} />}
                  {isArch && (
                    <a href={PKGBUILD_URL} target="_blank" rel="noopener noreferrer" className="mt-4 flex w-fit items-center gap-1.5 text-sm text-[hsl(var(--muted-foreground))] underline-offset-4 hover:text-[hsl(var(--foreground))] hover:underline" data-testid="link-pkgbuild">
                      {t.dl_view_pkgbuild} <ArrowUpRight className="h-3.5 w-3.5" />
                    </a>
                  )}
                  <a href={`${GH}/releases`} target="_blank" rel="noreferrer" className="mt-5 inline-flex items-center gap-1.5 text-sm text-[hsl(var(--muted-foreground))] hover:text-[hsl(var(--foreground))]" data-testid="link-all-releases">
                    {t.dl_all} <ArrowUpRight className="h-3.5 w-3.5" />
                  </a>
                </motion.div>
              </AnimatePresence>
            </div>
          </div>
        </div>
      </Reveal>

      <div className="mt-8 grid gap-3 md:grid-cols-2">
        <Reveal delay={0.05}>
          <Caveat I={FaWindows as unknown as typeof Bug} id="windows" title={String(t.caveat_win_t)}>
            {t.caveat_win}
          </Caveat>
        </Reveal>
        <Reveal delay={0.1}>
          <Caveat I={KeyRound} id="google" title={String(t.caveat_google_t)}>
            {t.caveat_google_pre}
            <Link href={OAUTH_GUIDE} className="font-medium text-[hsl(var(--primary))] underline underline-offset-4" data-testid="link-oauth-guide">{t.caveat_google_link}</Link>.
          </Caveat>
        </Reveal>
      </div>
    </section>
  );
}

/* ---------------- SUPPORT ---------------- */
function Support() {
  const { lang } = useLang();
  const t = useT(homeDict);
  const [msg, setMsg] = useState("");
  const copy = (text: string, done: string) => {
    const fail = () => setMsg(text);
    if (!navigator.clipboard) return fail();
    navigator.clipboard.writeText(text).then(() => setMsg(done), fail);
  };
  if (lang === "en") {
    return (
      <section className="mx-auto max-w-6xl px-5 pb-28 sm:px-8 sm:pb-36" data-testid="support-en">
        <div className="flex flex-col items-start justify-between gap-6 rounded-3xl border border-[hsl(var(--border))] bg-[hsl(var(--card))] p-7 sm:flex-row sm:items-center sm:p-9">
          <div>
            <h2 className="font-display text-2xl font-semibold tracking-tight">{t.star_title}</h2>
            <p className="mt-2 leading-relaxed text-[hsl(var(--muted-foreground))]">{t.star_text}</p>
          </div>
          <a href={GH} target="_blank" rel="noreferrer" className="inline-flex shrink-0 items-center gap-2 rounded-2xl border border-[hsl(var(--border))] px-6 py-3.5 font-medium transition hover:border-[hsl(var(--primary))]/50 active:scale-[0.98]" data-testid="link-star-github">
            <Github className="h-[18px] w-[18px]" /> {t.star_btn}
          </a>
        </div>
      </section>
    );
  }
  return (
    <section id="apoie" className="mx-auto max-w-6xl px-5 pb-28 sm:px-8 sm:pb-36" data-testid="support-pt">
      <Reveal>
        <h2 className="font-display text-[clamp(1.8rem,3.6vw,2.8rem)] font-bold leading-[1] tracking-[-0.03em]">{t.pix_title}</h2>
        <p className="mt-4 max-w-2xl text-lg leading-relaxed text-[hsl(var(--muted-foreground))]">{t.pix_lead}</p>
        <div className="mt-8 grid items-center gap-8 rounded-3xl border border-[hsl(var(--border))] bg-[hsl(var(--card))] p-7 sm:grid-cols-[auto_1fr] sm:p-9">
          <div className="w-fit rounded-2xl bg-white p-3">
            <img src={`${BASE}pix-qr.svg`} width={176} height={176} alt={String(t.pix_qr_alt)} className="block h-44 w-44" data-testid="img-pix-qr" />
          </div>
          <div>
            <h3 className="font-display text-xl font-semibold tracking-tight">{t.pix_sub}</h3>
            <p className="mt-2 leading-relaxed text-[hsl(var(--muted-foreground))]">{t.pix_desc}</p>
            <div className="mt-4 break-all rounded-xl bg-[hsl(var(--muted))] px-4 py-3 font-mono text-[12px]" data-testid="text-pix-key">{PIX_KEY}</div>
            <div className="mt-4 flex flex-wrap items-center gap-3">
              <button type="button" onClick={() => copy(PIX_BRCODE, String(t.pix_copied_code))} className="rounded-xl bg-[hsl(var(--primary))] px-5 py-3 text-sm font-medium text-[hsl(var(--primary-foreground))] transition active:scale-[0.97]" data-testid="button-copy-brcode">{t.pix_btn_code}</button>
              <button type="button" onClick={() => copy(PIX_KEY, String(t.pix_copied_key))} className="rounded-xl border border-[hsl(var(--border))] px-5 py-3 text-sm font-medium transition hover:border-[hsl(var(--primary))]/50 active:scale-[0.97]" data-testid="button-copy-pixkey">{t.pix_btn_key}</button>
              <span role="status" aria-live="polite" className="break-all font-mono text-[12px] text-[hsl(var(--muted-foreground))]">{msg}</span>
            </div>
          </div>
        </div>
      </Reveal>
    </section>
  );
}

/* ---------------- CTA + FOOTER ---------------- */
function Closing() {
  const t = useT(homeDict);
  return (
    <section className="px-3 pb-3 sm:px-6 sm:pb-6">
      <div className="tide-ink relative mx-auto max-w-7xl overflow-hidden rounded-[32px] px-6 py-24 text-center sm:py-32">
        <div className="pointer-events-none absolute inset-0 bg-[radial-gradient(ellipse_at_50%_120%,hsl(174_72%_45%/0.35),transparent_60%)]" />
        <Reveal>
          <img src={LOGO} alt="" className="drift mx-auto h-20 w-20 rounded-2xl shadow-[0_20px_60px_-10px_hsl(229_82%_50%/0.6)]" />
          <h2 className="font-display mx-auto mt-8 max-w-3xl text-[clamp(2.4rem,5.5vw,4.6rem)] font-bold leading-[0.95] tracking-[-0.04em]">
            {t.closing_title} <span className="font-serif-i font-normal text-[hsl(174_72%_62%)]">{t.closing_title_i}</span>
          </h2>
          <div className="mt-10 flex flex-wrap justify-center gap-3">
            <a href="#baixar" className="inline-flex items-center gap-2 rounded-2xl bg-[hsl(205_45%_96%)] px-6 py-3.5 font-medium text-[hsl(226_58%_12%)] transition hover:-translate-y-0.5 active:scale-[0.98]" data-testid="button-closing-download"><Download className="h-4 w-4" /> {t.closing_download}</a>
            <a href={`${GH}/issues`} target="_blank" rel="noreferrer" className="inline-flex items-center gap-2 rounded-2xl border border-white/15 px-6 py-3.5 font-medium text-white/85 transition hover:border-white/35 active:scale-[0.98]" data-testid="link-closing-issues"><Bug className="h-4 w-4" /> {t.closing_issue}</a>
          </div>
        </Reveal>
        <footer className="relative mt-24 flex flex-col items-center justify-between gap-6 border-t border-white/10 pt-8 text-sm text-white/50 md:flex-row">
          <span className="flex items-center gap-2"><img src={LOGO} alt="" className="h-5 w-5 rounded" /> {t.footer_copy}</span>
          <nav aria-label={String(t.footer_label)} className="flex flex-wrap justify-center gap-x-6 gap-y-2">
            <a href={GH} target="_blank" rel="noreferrer" className="hover:text-white" data-testid="link-footer-github">GitHub</a>
            <Link href="/recursos/" className="hover:text-white" data-testid="link-footer-features">{t.footer_features}</Link>
            <Link href="/versoes/" className="hover:text-white" data-testid="link-footer-releases">{t.footer_releases}</Link>
            <a href={`${GH}/issues`} target="_blank" rel="noreferrer" className="hover:text-white" data-testid="link-footer-issues">{t.footer_support}</a>
            <a href="https://github.com/fabio-agreles/BrisaSync/blob/main/SECURITY.md" target="_blank" rel="noreferrer" className="hover:text-white" data-testid="link-footer-security">{t.footer_security}</a>
            <Link href="/ajuda" className="hover:text-white" data-testid="link-footer-help">{t.footer_help}</Link>
            <Link href={PRIVACY} className="hover:text-white" data-testid="link-footer-privacy">{t.footer_privacy}</Link>
            <Link href={OAUTH_GUIDE} className="hover:text-white" data-testid="link-footer-oauth">{t.footer_google}</Link>
            <Link href="/guia-oauth-dropbox.html" className="hover:text-white" data-testid="link-footer-oauth-dropbox">{t.footer_dropbox}</Link>
          </nav>
        </footer>
      </div>
    </section>
  );
}

function ScrollBar() {
  const { scrollYProgress } = useScroll();
  const x = useSpring(scrollYProgress, { stiffness: 120, damping: 30 });
  return <motion.div style={{ scaleX: x }} className="fixed inset-x-0 top-0 z-[70] h-[2px] origin-left bg-gradient-to-r from-[hsl(var(--primary))] to-[hsl(var(--accent))]" />;
}

export default function Home() {
  const { lang } = useLang();
  const t = useT(homeDict);
  usePageMeta(String(t.meta_title), String(t.meta_desc), String(t.meta_og), lang);
  return (
    <div className="grain min-h-[100dvh] overflow-x-clip bg-[hsl(var(--background))]">
      <a href="#conteudo" className="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-[80] focus:rounded-lg focus:bg-[hsl(var(--card))] focus:px-4 focus:py-2">{t.skip}</a>
      <ScrollBar />
      <Nav />
      <main id="conteudo">
        <Hero />
        <Providers />
        <Privacy />
        <Safety />
        <Showcase />
        <Features />
        <Steps />
        <Novelties />
        <Downloads />
        <Support />
      </main>
      <Closing />
    </div>
  );
}
