import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";

export type Lang = "pt" | "en";
export const LANG_KEY = "brisasync_site_lang";

/** Stored choice wins; otherwise the first browser language decides; default pt. */
export function detectLang(stored: string | null, navLangs: readonly string[]): Lang {
  if (stored === "pt" || stored === "en") return stored;
  const first = navLangs[0]?.toLowerCase() ?? "";
  if (first.startsWith("en")) return "en";
  return "pt";
}

function initialLang(): Lang {
  let stored: string | null = null;
  try {
    stored = window.localStorage.getItem(LANG_KEY);
  } catch {
    stored = null;
  }
  const navLangs =
    typeof navigator !== "undefined" ? (navigator.languages?.length ? navigator.languages : [navigator.language ?? ""]) : [];
  return detectLang(stored, navLangs);
}

type LangCtx = { lang: Lang; setLang: (l: Lang) => void };
const Ctx = createContext<LangCtx | null>(null);

export function LangProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<Lang>(initialLang);
  const setLang = useCallback((l: Lang) => {
    setLangState(l);
    try {
      window.localStorage.setItem(LANG_KEY, l);
    } catch {
      /* storage unavailable: keep in memory only */
    }
    document.documentElement.lang = l === "en" ? "en" : "pt-BR";
  }, []);
  // Keep <html lang> in step with the active language, including the first render.
  useEffect(() => {
    document.documentElement.lang = lang === "en" ? "en" : "pt-BR";
  }, [lang]);
  const value = useMemo(() => ({ lang, setLang }), [lang, setLang]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useLang(): LangCtx {
  const c = useContext(Ctx);
  if (!c) throw new Error("useLang must be used inside <LangProvider>");
  return c;
}

/** Key parity between pt and en is enforced by the type. */
export function defineDict<T extends Record<string, ReactNode>>(
  pt: T,
  en: Record<keyof T, ReactNode>,
): Record<Lang, Record<keyof T, ReactNode>> {
  return { pt, en };
}

export function useT<K extends string>(d: Record<Lang, Record<K, ReactNode>>): Record<K, ReactNode> {
  return d[useLang().lang];
}
