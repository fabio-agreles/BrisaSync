import { useLang, type Lang } from "@/i18n";

const OPTIONS: { lang: Lang; label: string; short: string; name: string }[] = [
  { lang: "pt", label: "PT-BR", short: "PT", name: "Português (Brasil)" },
  { lang: "en", label: "EN", short: "EN", name: "English" },
];

export function LangSwitch({ className = "" }: { className?: string }) {
  const { lang, setLang } = useLang();
  return (
    <div role="group" aria-label="Idioma / Language" className={`inline-flex shrink-0 items-center whitespace-nowrap rounded-lg border border-[hsl(var(--border))] p-0.5 text-xs font-medium ${className}`}>
      {OPTIONS.map((o) => (
        <button
          key={o.lang}
          type="button"
          onClick={() => setLang(o.lang)}
          aria-pressed={lang === o.lang}
          aria-label={o.name}
          data-testid={`lang-${o.lang}`}
          className={`whitespace-nowrap rounded-md px-1.5 py-1 transition-colors sm:px-2 ${lang === o.lang ? "bg-[hsl(var(--primary))] text-white" : "text-[hsl(var(--muted-foreground))] hover:text-[hsl(var(--foreground))]"}`}
        >
          <span className="sm:hidden" aria-hidden="true">{o.short}</span>
          <span className="hidden sm:inline" aria-hidden="true">{o.label}</span>
        </button>
      ))}
    </div>
  );
}
