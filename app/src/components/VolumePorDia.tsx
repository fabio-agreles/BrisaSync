import { useState, type CSSProperties } from "react";
import { formatBytes } from "../lib/format";
import { locale, useT } from "../lib/i18n";
import type { DiaDeVolume } from "../lib/types";
import { dataDoDia, resumirVolume } from "../lib/volume";

const PERIODOS = [7, 30];

/// Quantos dados o app copiou em cada dia. As barras são só para os olhos: a
/// tabela, invisível, diz o mesmo a quem usa leitor de tela.
export function VolumePorDia({
  historico,
  hoje = new Date(),
}: {
  historico: DiaDeVolume[];
  hoje?: Date;
}) {
  const t = useT();
  const [periodo, setPeriodo] = useState(PERIODOS[0]);
  const { dias, total, contas, maior } = resumirVolume(historico, periodo, hoje);
  const numero = (n: number) => n.toLocaleString(locale());
  const data = (dia: string, opcoes: Intl.DateTimeFormatOptions) =>
    dataDoDia(dia).toLocaleDateString(locale(), opcoes);
  const curta = (dia: string) => data(dia, { day: "2-digit", month: "2-digit" });
  const titulo = t("Dados copiados por dia");

  return (
    <section className="card volume" aria-label={titulo}>
      <div className="card-head">
        <h2>{titulo}</h2>
        <span className="spacer" />
        {historico.length > 0
          ? PERIODOS.map((n) => (
              <button
                key={n}
                className={`chip ${periodo === n ? "active" : ""}`}
                aria-pressed={periodo === n}
                onClick={() => setPeriodo(n)}
              >
                {t("{n} dias", { n })}
              </button>
            ))
          : null}
      </div>
      <div className="card-body">
        {historico.length === 0 ? (
          <p className="muted volume-vazio">
            {t("Nada copiado ainda. Os números aparecem depois da primeira cópia.")}
          </p>
        ) : (
          <>
            <dl className="volume-totais">
              <div>
                <dt>{t("Total")}</dt>
                <dd>{formatBytes(total.bytes)}</dd>
              </div>
              <div>
                <dt>{t("Arquivos enviados")}</dt>
                <dd>{numero(total.enviados)}</dd>
              </div>
              <div>
                <dt>{t("Arquivos recebidos")}</dt>
                <dd>{numero(total.recebidos)}</dd>
              </div>
            </dl>
            <div className="volume-barras" aria-hidden="true">
              {dias.map((dia) => (
                <div
                  className="volume-dia"
                  key={dia.dia}
                  data-dica={`${curta(dia.dia)} · ${formatBytes(dia.bytes)}`}
                >
                  <span
                    className={dia.bytes > 0 ? "tem" : undefined}
                    style={{ "--h": maior > 0 ? dia.bytes / maior : 0 } as CSSProperties}
                  />
                </div>
              ))}
            </div>
            <div className={`volume-datas ${periodo === 7 ? "cada-dia" : ""}`} aria-hidden="true">
              {periodo === 7 ? (
                dias.map((dia) => <span key={dia.dia}>{curta(dia.dia)}</span>)
              ) : (
                <>
                  <span>{curta(dias[0].dia)}</span>
                  <span>{t("Hoje")}</span>
                </>
              )}
            </div>
            <div className="sr-only">
              <table>
                <caption>{t("Dados copiados nos últimos {n} dias", { n: periodo })}</caption>
                <thead>
                  <tr>
                    <th scope="col">{t("Dia")}</th>
                    <th scope="col">{t("Dados")}</th>
                    <th scope="col">{t("Arquivos enviados")}</th>
                    <th scope="col">{t("Arquivos recebidos")}</th>
                  </tr>
                </thead>
                <tbody>
                  {dias.map((dia) => (
                    <tr key={dia.dia}>
                      <th scope="row">{data(dia.dia, { day: "numeric", month: "long" })}</th>
                      <td>{formatBytes(dia.bytes)}</td>
                      <td>{numero(dia.enviados)}</td>
                      <td>{numero(dia.recebidos)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            {contas.length > 1 ? (
              <p className="volume-contas">
                {contas.map(({ conta, bytes }) => (
                  <span key={conta}>
                    {conta}: {formatBytes(bytes)}
                  </span>
                ))}
              </p>
            ) : null}
            <p className="volume-nota">
              {t("Soma sincronização, backup e cópias pela aba Arquivos, mesmo as interrompidas.")}
            </p>
          </>
        )}
      </div>
    </section>
  );
}
