import { useEffect } from "react";
import type { Lang } from "@/i18n";

function setMeta(attr: "name" | "property", key: string, value: string) {
  let el = document.head.querySelector<HTMLMetaElement>(`meta[${attr}="${key}"]`);
  if (!el) {
    el = document.createElement("meta");
    el.setAttribute(attr, key);
    document.head.appendChild(el);
  }
  el.setAttribute("content", value);
}

/** Sets title, description and OG/Twitter text for the current page. */
export function usePageMeta(title: string, description: string, ogTitle: string | undefined, lang: Lang) {
  useEffect(() => {
    document.documentElement.lang = lang === "en" ? "en" : "pt-BR";
    document.title = title;
    setMeta("name", "description", description);
    setMeta("property", "og:title", ogTitle ?? title);
    setMeta("property", "og:description", description);
    setMeta("name", "twitter:title", ogTitle ?? title);
    setMeta("name", "twitter:description", description);
  }, [title, description, ogTitle, lang]);
}
