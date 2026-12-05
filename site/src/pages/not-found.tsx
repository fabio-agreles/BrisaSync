import { Link } from "wouter";
import { Card, CardContent } from "@/components/ui/card";
import { AlertCircle } from "lucide-react";
import { usePageMeta } from "@/lib/page-meta";
import { defineDict, useLang, useT } from "@/i18n";

const notFoundDict = defineDict(
  {
    meta_title: "Página não encontrada — BrisaSync",
    meta_desc: "A página que você procura não existe. Volte para o início do site do BrisaSync.",
    title: "404 Página não encontrada",
    body: "Não encontramos o endereço que você abriu.",
    home: "Ir para o início",
  },
  {
    meta_title: "Page not found — BrisaSync",
    meta_desc: "The page you are looking for does not exist. Go back to the BrisaSync website home.",
    title: "404 Page not found",
    body: "We could not find the address you opened.",
    home: "Go to the home page",
  },
);

export default function NotFound() {
  const { lang } = useLang();
  const t = useT(notFoundDict);
  usePageMeta(String(t.meta_title), String(t.meta_desc), undefined, lang);
  return (
    <div className="min-h-screen w-full flex items-center justify-center bg-gray-50">
      <Card className="w-full max-w-md mx-4">
        <CardContent className="pt-6">
          <div className="flex mb-4 gap-2">
            <AlertCircle className="h-8 w-8 text-red-500" />
            <h1 className="text-2xl font-bold text-gray-900">{t.title}</h1>
          </div>

          <p className="mt-4 text-sm text-gray-600">{t.body}</p>
          <Link href="/" className="mt-4 inline-block text-sm font-medium text-blue-700 underline underline-offset-4">
            {t.home}
          </Link>
        </CardContent>
      </Card>
    </div>
  );
}
