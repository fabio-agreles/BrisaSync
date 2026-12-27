import { useState, type CSSProperties, type KeyboardEvent } from "react";
import { Icon } from "./Icons";
import { formatBytes } from "../lib/format";
import { locale, useT } from "../lib/i18n";
import type { DiaDeVolume } from "../lib/types";
import { dataDoDia, resumirVolume } from "../lib/volume";

const PERIODOS = [7, 30];
const LEMBRAR = "brisasync.volumeAberto";

/// Quantos dados o app copiou em cada dia. O valor de um dia se lê escolhendo-o com
/// as setas ou o toque, ou passando o mouse; a tabela, invisível, diz tudo de uma vez
/// a quem usa leitor de tela. Vem recolhido; a escolha de abrir fica lembrada.
export function VolumePorDia({
  historico,
  hoje = new Date(),
}: {
  historico: DiaDeVolume[];
  hoje?: Date;
}) {
  const t = useT();
  const [aberto, setAberto] = useState(() => localStorage.getItem(LEMBRAR) === "1");
  const [periodo, setPeriodo] = useState(PERIODOS[0]);
  // Quantos dias atrás; o do mouse vale enquanto ele está sobre a barra.
  const [escolhido, setEscolhido] = useState(0);
  const [apontado, setApontado] = useState<number | null>(null);
  const { dias, total, contas, maior } = resumirVolume(historico, periodo, hoje);
  const numero = (n: number) => n.toLocaleString(locale());
  const data = (dia: string, opcoes: Intl.DateTimeFormatOptions) =>
    dataDoDia(dia).toLocaleDateString(locale(), opcoes);
  const curta = (dia: string) => data(dia, { day: "2-digit", month: "2-digit" });
  const porExtenso = (dia: string) => data(dia, { day: "numeric", month: "long" });
  const titulo = t("Dados copiados por dia");
  const ultimo = periodo - 1;
  const lido = dias[ultimo - (apontado ?? escolhido)];
  const naSelecao = dias[ultimo - escolhido];

  const aoTeclar = (evento: KeyboardEvent) => {
    const novo = {
      ArrowLeft: escolhido + 1,
      ArrowDown: escolhido + 1,
      ArrowRight: escolhido - 1,
      ArrowUp: escolhido - 1,
      Home: ultimo,
      End: 0,
    }[evento.key];
    if (novo === undefined) return;
    evento.preventDefault();
    setApontado(null);
    setEscolhido(Math.min(ultimo, Math.max(0, novo)));
  };

  return (
    <section className="card volume" aria-label={titulo}>
      <div className="card-head">
        <h2>
          <button
            className="volume-abrir"
            aria-expanded={aberto}
            onClick={() => {
              localStorage.setItem(LEMBRAR, aberto ? "0" : "1");
              setAberto(!aberto);
            }}
          >
            <Icon name={aberto ? "chevron-down" : "chevron-right"} size={15} />
            {titulo}
          </button>
        </h2>
        <span className="spacer" />
        {aberto && historico.length > 0
          ? PERIODOS.map((n) => (
              <button
                key={n}
                className={`chip ${periodo === n ? "active" : ""}`}
                aria-pressed={periodo === n}
                onClick={() => {
                  setPeriodo(n);
                  setEscolhido(0);
                }}
              >
                {t("{n} dias", { n })}
              </button>
            ))
          : null}
      </div>
      {aberto ? (
        <div className="card-body">
          {historico.length === 0 ? (
            <p className="muted volume-vazio">
              {t("A contagem começa nesta versão do BrisaSync. Os números aparecem depois da próxima cópia.")}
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
              <p className="volume-leitura" aria-hidden="true">
                {curta(lido.dia)}: {formatBytes(lido.bytes)}
              </p>
              <div
                className="volume-barras"
                role="slider"
                tabIndex={0}
                aria-label={t("Dia")}
                aria-valuemin={1}
                aria-valuemax={periodo}
                aria-valuenow={periodo - escolhido}
                aria-valuetext={`${porExtenso(naSelecao.dia)}: ${formatBytes(naSelecao.bytes)}`}
                onKeyDown={aoTeclar}
                onMouseLeave={() => setApontado(null)}
              >
                {dias.map((dia, n) => (
                  <div
                    className={`volume-dia ${dia === lido ? "lido" : ""}`}
                    key={dia.dia}
                    onClick={() => setEscolhido(ultimo - n)}
                    onMouseEnter={() => setApontado(ultimo - n)}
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
                        <th scope="row">{porExtenso(dia.dia)}</th>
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
      ) : null}
    </section>
  );
}
