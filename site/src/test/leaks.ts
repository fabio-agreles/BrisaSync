/**
 * Shared PT x EN "leak" check: no visible EN text with more than 3 letters may be
 * identical to the PT text of the same page, unless it is on an explicit allow-list.
 */

/** Visible text nodes plus alt/aria-label/title attributes, trimmed and de-duplicated. */
export function visibleTexts(root: HTMLElement): Set<string> {
  const out = new Set<string>();
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const v = (n.textContent ?? "").trim();
    if (v) out.add(v);
  }
  root.querySelectorAll("[alt],[aria-label],[title]").forEach((el) => {
    for (const a of ["alt", "aria-label", "title"]) {
      const v = el.getAttribute(a)?.trim();
      if (v) out.add(v);
    }
  });
  return out;
}

/**
 * Texts allowed to be identical in PT and EN on every page: product and provider
 * brand names, the language switch labels. Each test can extend this with its own
 * entries (package names, commands, UI labels of third-party consoles that are
 * English in both languages) through the `extra` argument of `findLeaks`.
 */
export const SAME_IN_BOTH = new Set([
  "BrisaSync",
  "Google Drive",
  "OneDrive",
  "Dropbox",
  "Nextcloud",
  "GitHub",
  "Linux",
  "Windows",
  "Flatpak",
  "AppImage",
  "PT-BR",
  "Português (Brasil)",
  "English",
  "Idioma / Language",
]);

/** Versions, file names and shell commands are never translated. */
const NOT_UI_TEXT = /^(v?\d[\d.]*(-rc\.\d+)?|[~/$.\w-]+\.\w+|.*(sudo|makepkg|flatpak install|chmod) .*)$/;

/** EN texts that also appear verbatim in PT, minus brands/commands and the `extra` allow-list. */
export function findLeaks(ptTexts: Set<string>, enTexts: Set<string>, extra: Iterable<string> = []): string[] {
  const allowed = new Set([...SAME_IN_BOTH, ...extra]);
  return [...enTexts].filter((t) => {
    if (t.replace(/[^\p{L}]/gu, "").length <= 3) return false;
    if (allowed.has(t)) return false;
    if (NOT_UI_TEXT.test(t)) return false;
    return ptTexts.has(t);
  });
}
