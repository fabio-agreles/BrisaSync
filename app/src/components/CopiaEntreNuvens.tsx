import type { CSSProperties } from "react";
import { Icon } from "./Icons";
import { textoDaCopia } from "../lib/erros";
import { formatBytes } from "../lib/format";
import { useT } from "../lib/i18n";
import type { FaseDaCopia, Local, Profile, ProgressoDaCopia, ResultadoDaCopia } from "../lib/types";

type Tr = ReturnType<typeof useT>;

const onde = (local: Local) => `${local.conta}:${local.caminho || "/"}`;

/** O andamento e o resultado da cópia entre nuvens, em qualquer aba. */
export function CopiaEntreNuvens({
  copia,
  profiles,
  onCancelar,
  onPular,
  onDispensar,
}: {
  copia: ProgressoDaCopia;
  profiles: Profile[];
  onCancelar: () => void;
  onPular: () => void;
  onDispensar: () => void;
}) {
  const t = useT();
  const { resultado } = copia;
  const esperam = profiles
    .filter((profile) => copia.pastas.includes(profile.id))
    .map((profile) => `${profile.account}:${profile.remotePath || "/"}`);
  const parte = quanto(copia);

  return (
    <section className="card copia-nuvens" aria-label={t("Cópia entre nuvens")}>
      <p className="sr-only" role="status">
        {resultado
          ? `${tituloDoFim(resultado, t)}. ${textoDosCopiados(resultado, t)}`
          : anuncioDaFase(copia, t)}
      </p>
      <div className="copia-topo">
        <Icon name="copy" size={16} />
        <div className="copia-titulo">
          <strong>{resultado ? tituloDoFim(resultado, t) : t("Copiando “{nome}”", { nome: copia.nome })}</strong>
          <span className="muted">
            {onde(copia.origem)} → {onde(copia.destino)}
          </span>
        </div>
        {resultado ? (
          <button className="btn small" onClick={onDispensar}>
            {t("Fechar")}
          </button>
        ) : copia.fase === "verificando" ? (
          <button className="btn small" onClick={onPular}>
            {t("Pular conferência")}
          </button>
        ) : (
          <button className="btn small" aria-disabled={copia.cancelando} onClick={copia.cancelando ? undefined : onCancelar}>
            {copia.cancelando ? t("Cancelando…") : t("Cancelar")}
          </button>
        )}
      </div>
      {resultado ? (
        <Resultado r={resultado} t={t} />
      ) : (
        <>
          <div
            className="progress"
            role="progressbar"
            aria-label={t("Andamento da cópia")}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={parte === null ? undefined : Math.round(parte * 100)}
          >
            <span className="active" style={{ "--p": parte ?? 0 } as CSSProperties} />
          </div>
          <p>{textoDaFase(copia, t)}</p>
          {copia.fase === "movendo" ? (
            <p className="muted">
              {t("Muitos arquivos pequenos demoram: vão ao lugar um a um.")}
            </p>
          ) : null}
          {esperam.length > 0 ? (
            <p className="muted">
              {esperam.length === 1
                ? t("{pasta} espera a cópia terminar para sincronizar.", { pasta: esperam[0] })
                : t("{pastas} esperam a cópia terminar para sincronizar.", {
                    pastas: esperam.join(", "),
                  })}
            </p>
          ) : null}
        </>
      )}
    </section>
  );
}

/** Que parte da fase já foi, de 0 a 1. `null` = não dá para dizer. */
function quanto({ fase, bytes, totalBytes, feitos, total }: ProgressoDaCopia): number | null {
  if (fase === "enviando") return totalBytes ? Math.min(1, bytes / totalBytes) : null;
  if (fase === "movendo") return total > 0 ? feitos / total : null;
  return null;
}

function textoDaFase(copia: ProgressoDaCopia, t: Tr): string {
  const textos: Record<FaseDaCopia, () => string> = {
    comparando: () => t("Vendo o que já existe no destino…"),
    enviando: () =>
      copia.totalBytes === null
        ? t("Enviando: {feito}", { feito: formatBytes(copia.bytes) })
        : t("Enviando: {feito} de {total}", {
            feito: formatBytes(copia.bytes),
            total: formatBytes(copia.totalBytes),
          }),
    conferindo: () => t("Conferindo o que chegou…"),
    movendo: () =>
      t("Pondo no lugar: {n} de {total}", { n: copia.feitos, total: copia.total }),
    verificando: () => t("Os arquivos já foram copiados. Conferindo com a origem…"),
    terminada: () => "",
  };
  return textos[copia.fase]();
}

/** Para o leitor de tela: muda com a fase, não com os números. */
function anuncioDaFase({ fase, nome }: ProgressoDaCopia, t: Tr): string {
  const textos: Record<FaseDaCopia, string> = {
    comparando: t("Copiando “{nome}”: vendo o que já existe no destino", { nome }),
    enviando: t("Copiando “{nome}”: enviando os arquivos", { nome }),
    conferindo: t("Copiando “{nome}”: conferindo o que chegou", { nome }),
    movendo: t("Copiando “{nome}”: pondo os arquivos no lugar", { nome }),
    verificando: t("Copiando “{nome}”: conferindo com a origem", { nome }),
    terminada: "",
  };
  return textos[fase];
}

function textoDosCopiados({ copiados }: ResultadoDaCopia, t: Tr): string {
  if (copiados === 0) return t("Nenhum arquivo copiado.");
  return t(copiados === 1 ? "1 arquivo copiado." : "{n} arquivos copiados.", { n: copiados });
}

function tituloDoFim(r: ResultadoDaCopia, t: Tr): string {
  if (r.erro) return t("A cópia parou antes do fim");
  if (r.cancelada) return t("Cópia cancelada");
  if (r.falhas > 0) return t("Cópia concluída com falhas");
  if (r.conferencia && r.conferencia.divergem > 0) return t("Cópia concluída com diferenças");
  return t("Cópia concluída");
}

function Resultado({ r, t }: { r: ResultadoDaCopia; t: Tr }) {
  const conta = (n: number, um: string, varios: string) => t(n === 1 ? um : varios, { n });
  const c = r.conferencia;
  return (
    <ul className="copia-resultado">
      {r.erro ? <Linha tipo="erro" texto={textoDaCopia(r.erro)} /> : null}
      <Linha
        tipo="ok"
        texto={textoDosCopiados(r, t)}
      />
      {r.iguais > 0 ? (
        <Linha
          tipo="info"
          texto={
            r.iguaisSoNoTamanho
              ? conta(
                  r.iguais,
                  "1 já existia, com o mesmo tamanho.",
                  "{n} já existiam, com o mesmo tamanho.",
                )
              : conta(r.iguais, "1 já existia, igual.", "{n} já existiam, iguais.")
          }
        />
      ) : null}
      {r.diferentes > 0 ? (
        <Linha
          tipo="aviso"
          texto={conta(
            r.diferentes,
            "1 já existia com outro conteúdo e ficou como estava.",
            "{n} já existiam com outro conteúdo e ficaram como estavam.",
          )}
          nomes={lista(r.nomesDiferentes, r.diferentes, t)}
        />
      ) : null}
      {r.semComoSaber > 0 ? (
        <Linha
          tipo="aviso"
          texto={conta(
            r.semComoSaber,
            "1 já existia e não dá para saber se é igual; ficou como estava.",
            "{n} já existiam e não dá para saber se são iguais; ficaram como estavam.",
          )}
          nomes={lista(r.nomesSemComoSaber, r.semComoSaber, t)}
        />
      ) : null}
      {r.ocupados > 0 ? (
        <Linha
          tipo="aviso"
          texto={conta(
            r.ocupados,
            "1 não foi copiado porque apareceu um arquivo com o mesmo nome durante a cópia.",
            "{n} não foram copiados porque apareceram arquivos com o mesmo nome durante a cópia.",
          )}
          nomes={lista(r.nomesOcupados, r.ocupados, t)}
        />
      ) : null}
      {r.falhas > 0 ? (
        <Linha
          tipo="erro"
          texto={conta(r.falhas, "1 não foi copiado.", "{n} não foram copiados.")}
          nomes={lista(
            r.detalhesDasFalhas.map(({ nome, motivo }) => `${nome} (${textoDaCopia(motivo)})`),
            r.falhas,
            t,
          )}
        />
      ) : null}
      {c && c.divergem > 0 ? (
        <Linha
          tipo="erro"
          texto={conta(
            c.divergem,
            "Na conferência, 1 está diferente da origem ou falta no destino.",
            "Na conferência, {n} estão diferentes da origem ou faltam no destino.",
          )}
          nomes={lista(c.nomes, c.divergem, t)}
        />
      ) : null}
      {c && c.conferem > 0 ? (
        <Linha
          tipo="ok"
          texto={
            c.soTamanho
              ? conta(
                  c.conferem,
                  "Na conferência, 1 confere pelo tamanho. Estas nuvens não permitem comparar o conteúdo.",
                  "Na conferência, {n} conferem pelo tamanho. Estas nuvens não permitem comparar o conteúdo.",
                )
              : conta(
                  c.conferem,
                  "Na conferência, 1 está igual à origem.",
                  "Na conferência, {n} estão iguais à origem.",
                )
          }
        />
      ) : null}
      {c && c.semComoSaber > 0 ? (
        <Linha
          tipo="info"
          texto={conta(
            c.semComoSaber,
            "1 não deu para conferir: a nuvem não informa o tamanho ou não deixou ler.",
            "{n} não deu para conferir: a nuvem não informa o tamanho ou não deixou ler.",
          )}
        />
      ) : null}
      {r.conferenciaPulada ? (
        <Linha tipo="info" texto={t("A conferência final não foi feita.")} />
      ) : null}
      {r.sobrou ? (
        <Linha
          tipo="info"
          texto={t(
            "O que já tinha sido enviado ficou na lixeira na nuvem da conta de destino, ocupa espaço nela e sai sozinho em 30 dias. Repetir a cópia aproveita o que serve.",
          )}
        />
      ) : null}
    </ul>
  );
}

const ICONES = { ok: "check", info: "info", aviso: "alert", erro: "alert" } as const;

function Linha({
  tipo,
  texto,
  nomes,
}: {
  tipo: keyof typeof ICONES;
  texto: string;
  nomes?: string;
}) {
  return (
    <li className={tipo}>
      <Icon name={ICONES[tipo]} size={14} />
      <div>
        <span>{texto}</span>
        {nomes ? <span className="copia-nomes">{nomes}</span> : null}
      </div>
    </li>
  );
}

/** Os primeiros nomes e quantos faltam. */
function lista(nomes: string[], total: number, t: Tr): string {
  const MOSTRAR = 5;
  const vistos = nomes.slice(0, MOSTRAR).join(", ");
  const mais = total - Math.min(nomes.length, MOSTRAR);
  return mais > 0 ? t("{nomes} e mais {n}", { nomes: vistos, n: mais }) : vistos;
}
