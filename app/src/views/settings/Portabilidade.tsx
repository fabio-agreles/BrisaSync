import { useState, type ReactNode } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Icon } from "../../components/Icons";
import { Modal } from "../../components/Modal";
import { api, errorCode, errorMessage, isDesktop } from "../../lib/bridge";
import { horaDoDia } from "../../lib/condicoes";
import { locale, useT } from "../../lib/i18n";
import { modoDaPasta } from "../../lib/modoDaPasta";
import type {
  AjusteQueViaja,
  ResultadoDaImportacao,
  ResumoDaImportacao,
  ValorDeAjuste,
} from "../../lib/types";

type Notify = (message: string, kind?: "info" | "ok" | "error") => void;
type Traduz = ReturnType<typeof useT>;

/** Os nomes que estes ajustes têm nas abas. */
export const NOME_DO_AJUSTE: Record<AjusteQueViaja, string> = {
  theme: "Tema",
  language: "Idioma",
  notifications: "Notificações",
  closeQuits: "Fechar a janela encerra o app",
  autoSync: "Sincronizar sozinho",
  syncIntervalMin: "Conferir a nuvem a cada",
  maxExclusoes: "Limite de exclusões de uma vez",
  janelaInicio: "Início do horário para sincronizar sozinho",
  janelaFim: "Fim do horário para sincronizar sozinho",
  pausarNaBateria: "Esperar a tomada com pouca bateria",
  pausarEmRedeLimitada: "Esperar em rede limitada",
  autoRetry: "Tentar de novo sozinho",
  conflictPolicy: "Em caso de conflito",
  bandwidthUp: "Limite de envio",
  bandwidthDown: "Limite de download",
  proxy: "Proxy",
  checkUpdates: "Procurar atualizações sozinho",
};

const OPCOES: Partial<Record<AjusteQueViaja, Record<string, string>>> = {
  theme: { light: "Claro", dark: "Escuro", system: "Sistema" },
  language: { pt: "Português (Brasil)", en: "Inglês" },
  conflictPolicy: { ask: "Perguntar", newer: "Mais recente", remote: "Nuvem", local: "Local" },
};

function textoDoValor(campo: AjusteQueViaja, valor: ValorDeAjuste, t: Traduz): string {
  if (valor === null) return t("desligado");
  if (typeof valor === "boolean") return valor ? t("ligado") : t("desligado");
  if (campo === "janelaInicio" || campo === "janelaFim") return horaDoDia(Number(valor), locale());
  if (campo === "pausarNaBateria") return t("abaixo de {n}%", { n: Number(valor) });
  if (campo === "syncIntervalMin") return t("{n} min", { n: Number(valor) });
  if (campo === "maxExclusoes") {
    return valor === 0 ? t("Só pela metade") : t("{n} arquivos", { n: Number(valor) });
  }
  if (valor === "") return campo === "proxy" ? t("do sistema") : t("sem limite");
  const opcao = OPCOES[campo]?.[String(valor)];
  return opcao ? t(opcao) : String(valor);
}

function nomeSugerido(): string {
  const hoje = new Date();
  const dois = (n: number) => String(n).padStart(2, "0");
  const data = `${hoje.getFullYear()}-${dois(hoje.getMonth() + 1)}-${dois(hoje.getDate())}`;
  return `BrisaSync-configuracoes-${data}.json`;
}

/** Cartão de Ajustes → Geral: levar as configurações para outro computador. */
export function Portabilidade({
  notify,
  onImportado,
}: {
  notify: Notify;
  /** Pastas, ajustes ou regras mudaram: a tela precisa reler. */
  onImportado?: () => void;
}) {
  const t = useT();
  const [ocupado, setOcupado] = useState(false);
  const [aberto, setAberto] = useState<{ origem: string; resumo: ResumoDaImportacao } | null>(null);

  const comErro = async (acao: () => Promise<void>) => {
    setOcupado(true);
    try {
      await acao();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setOcupado(false);
    }
  };

  // Na demonstração não há janela de arquivo: vale o nome sugerido.
  const exportar = () =>
    comErro(async () => {
      const destino = isDesktop
        ? await save({ title: t("Exportar configurações"), defaultPath: nomeSugerido() })
        : nomeSugerido();
      if (!destino) return;
      await api.exportConfig(destino);
      notify(t("Configurações salvas em {caminho}", { caminho: destino }), "ok");
    });

  // Sem filtro por extensão: quem salvou sem `.json` ainda acha o arquivo.
  const escolher = () =>
    comErro(async () => {
      const origem = isDesktop
        ? await open({ title: t("Importar configurações"), multiple: false, directory: false })
        : nomeSugerido();
      if (typeof origem !== "string") return;
      setAberto({ origem, resumo: await api.inspectConfig(origem) });
    });

  return (
    <section className="card">
      <div className="card-head">
        <h2>{t("Exportar e importar")}</h2>
      </div>
      <div className="card-body" style={{ paddingTop: 8 }}>
        <div className="row">
          <div className="row-text">
            <div className="row-title">{t("Exportar configurações")}</div>
            <div className="row-desc">
              {t("Salva ajustes, regras e pastas em um arquivo. Senhas e acessos das contas não vão no arquivo.")}
            </div>
          </div>
          <div className="row-control">
            <button className="btn sm ghost" onClick={() => void exportar()} disabled={ocupado}>
              <Icon name="upload" size={14} />
              {t("Exportar")}
            </button>
          </div>
        </div>
        <div className="row">
          <div className="row-text">
            <div className="row-title">{t("Importar configurações")}</div>
            <div className="row-desc">
              {t(
                "Conecte as contas antes de importar. Você confere tudo antes, e as pastas entram desativadas.",
              )}
            </div>
          </div>
          <div className="row-control">
            <button className="btn sm ghost" onClick={() => void escolher()} disabled={ocupado}>
              <Icon name="download" size={14} />
              {t("Importar")}
            </button>
          </div>
        </div>
      </div>
      {aberto ? (
        <ImportarModal
          origem={aberto.origem}
          resumo={aberto.resumo}
          onClose={() => setAberto(null)}
          onImportado={onImportado}
          notify={notify}
        />
      ) : null}
    </section>
  );
}

function ImportarModal({
  origem,
  resumo,
  onClose,
  onImportado,
  notify,
}: {
  origem: string;
  resumo: ResumoDaImportacao;
  onClose: () => void;
  onImportado?: () => void;
  notify: Notify;
}) {
  const t = useT();
  const entram = resumo.pastas.filter((pasta) => pasta.motivo === null);
  const deFora = resumo.pastas.filter((pasta) => pasta.motivo !== null);
  const ha = {
    pastas: entram.length > 0,
    ajustes: resumo.ajustes.length > 0,
    regras: resumo.regras.length > 0,
  };
  // Quem já usa o app neste computador só troca ajustes e regras se pedir.
  const [marcados, setMarcados] = useState({
    pastas: ha.pastas,
    ajustes: ha.ajustes && !resumo.haPastas,
    regras: ha.regras && !resumo.haPastas,
  });
  const [importando, setImportando] = useState(false);
  const [erro, setErro] = useState<string | null>(null);

  const tituloDeFora =
    deFora.length === 1
      ? t("1 pasta fica de fora")
      : t("{n} pastas ficam de fora", { n: deFora.length });
  const haAlgo = ha.pastas || ha.ajustes || ha.regras;
  const algumMarcado = marcados.pastas || marcados.ajustes || marcados.regras;

  const importar = async () => {
    setImportando(true);
    setErro(null);
    try {
      const resultado = await api.importConfig(origem, {
        ...marcados,
        conferencia: resumo.conferencia,
      });
      onClose();
      const entrou = textoDoResultado(resultado, t);
      if (resultado.falha) {
        notify(
          t("Importado: {itens}. O resto não pôde ser gravado: {erro}", {
            itens: entrou,
            erro: resultado.falha,
          }),
          "error",
        );
      } else {
        notify(t("Importado: {itens}.", { itens: entrou }), "ok");
      }
      onImportado?.();
    } catch (cause) {
      // O resumo na tela não vale mais: só escolhendo o arquivo de novo.
      if (errorCode(cause) === "conferir_de_novo") {
        onClose();
        notify(errorMessage(cause), "error");
        return;
      }
      setErro(errorMessage(cause));
      setImportando(false);
    }
  };

  const grupo = (
    id: keyof typeof marcados,
    titulo: string,
    conteudo: (titulo: string) => ReactNode,
  ) => (
    <div className="previa-grupo">
      <label className="importar-opcao">
        <input
          type="checkbox"
          checked={marcados[id]}
          disabled={importando}
          onChange={(event) => setMarcados({ ...marcados, [id]: event.target.checked })}
        />
        {titulo}
      </label>
      {conteudo(titulo)}
    </div>
  );

  return (
    <Modal
      wide
      title={t("Importar configurações")}
      onClose={() => {
        if (!importando) onClose();
      }}
      footer={
        haAlgo ? (
          <>
            <button className="btn ghost" onClick={onClose} disabled={importando}>
              {t("Cancelar")}
            </button>
            <button
              className="btn primary"
              onClick={() => void importar()}
              disabled={importando || !algumMarcado}
            >
              {importando ? t("Importando…") : t("Importar")}
            </button>
          </>
        ) : (
          <button className="btn ghost" onClick={onClose}>
            {t("Fechar")}
          </button>
        )
      }
    >
      {haAlgo ? (
        <div className="banner info" style={{ marginBottom: 10 }}>
          <Icon name="info" size={16} />
          <span>
            {t(
              "Nenhuma pasta que já está aqui é alterada. As pastas entram desativadas: ligue cada uma em Pastas quando quiser. Senhas e acessos das contas não vêm no arquivo.",
            )}
          </span>
        </div>
      ) : (
        <p>{t("Nada a importar: não há nada novo neste arquivo para este computador.")}</p>
      )}

      {ha.pastas
        ? grupo(
            "pastas",
            entram.length === 1
              ? t("Adicionar 1 pasta, desativada")
              : t("Adicionar {n} pastas, desativadas", { n: entram.length }),
            (titulo) => <ListaDePastas titulo={titulo} pastas={entram} />,
          )
        : null}
      {ha.ajustes
        ? grupo(
            "ajustes",
            resumo.ajustes.length === 1
              ? t("Trocar 1 ajuste deste computador")
              : t("Trocar {n} ajustes deste computador", { n: resumo.ajustes.length }),
            (titulo) => <Lista titulo={titulo}>
              {resumo.ajustes.map(({ campo, de, para }) => (
                <li key={campo}>
                  {t(NOME_DO_AJUSTE[campo])}: {textoDoValor(campo, de, t)} →{" "}
                  <strong>{textoDoValor(campo, para, t)}</strong>
                </li>
              ))}
            </Lista>,
          )
        : null}
      {ha.regras
        ? grupo(
            "regras",
            resumo.regras.length === 1
              ? t("Acrescentar 1 regra de ignorar")
              : t("Acrescentar {n} regras de ignorar", { n: resumo.regras.length }),
            (titulo) => <>
              <Lista titulo={titulo}>
                {resumo.regras.map((regra) => (
                  <li key={regra}>{regra}</li>
                ))}
              </Lista>
              <p className="row-desc">
                {t(
                  "As regras que já existem continuam. Valem para todas as pastas: na próxima sincronização, cada uma confere tudo de novo — pode demorar mais que o normal.",
                )}
              </p>
            </>,
          )
        : null}

      {deFora.length > 0 ? (
        <div className="previa-grupo">
          <div className="field-titulo">{tituloDeFora}</div>
          <ListaDePastas titulo={tituloDeFora} pastas={deFora} />
        </div>
      ) : null}
      {resumo.ajustesRecusados.length > 0 ? (
        <div className="previa-grupo">
          <div className="field-titulo">{t("Ajustes que ficam como estão")}</div>
          <p className="row-desc">
            {resumo.ajustesRecusados.map((campo) => t(NOME_DO_AJUSTE[campo])).join(", ")}.{" "}
            {t("O valor do arquivo não serve aqui, ou apagaria uma senha deste computador.")}
          </p>
        </div>
      ) : null}
      {resumo.regrasRecusadas.length > 0 ? (
        <div className="previa-grupo">
          <div className="field-titulo">{t("Regras que ficam de fora")}</div>
          <Lista titulo={t("Regras que ficam de fora")}>
            {resumo.regrasRecusadas.map((regra, indice) => (
              <li key={indice}>{regra}</li>
            ))}
          </Lista>
          <p className="row-desc">
            {t("O BrisaSync não conseguiu conferir estas regras. Se precisar, adicione-as em Sincronização.")}
          </p>
        </div>
      ) : null}

      {erro !== null ? (
        <div className="banner danger" role="alert" style={{ marginTop: 10 }}>
          <Icon name="alert" size={16} />
          <span>{erro}</span>
        </div>
      ) : null}
    </Modal>
  );
}

/** Uma lista comprida tem rolagem própria: com foco, ela rola pelo teclado. */
function Lista({ titulo, children }: { titulo: string; children: ReactNode }) {
  return (
    <ul tabIndex={0} aria-label={titulo}>
      {children}
    </ul>
  );
}

function ListaDePastas({
  titulo,
  pastas,
}: {
  titulo: string;
  pastas: ResumoDaImportacao["pastas"];
}) {
  const t = useT();
  return (
    <Lista titulo={titulo}>
      {pastas.map(({ conta, nuvem, local, modo, excluidas, intervaloMin, motivo }, indice) => {
        // Sem modo = um que esta versão não conhece; o motivo já diz isso.
        const conhecido = modo ? modoDaPasta({ modo }) : undefined;
        const nomes = excluidas.join(", ");
        // `bdi`: um nome escrito da direita para a esquerda não arrasta os vizinhos.
        return (
          <li key={indice}>
            <bdi>{`${conta}:${nuvem}`}</bdi> {conhecido?.seta ?? "·"} <bdi>{local}</bdi>
            {motivo !== null ? (
              <div className="importar-nota">{motivo}</div>
            ) : conhecido ? (
              <span className="muted"> · {t(conhecido.curto)}</span>
            ) : null}
            {excluidas.length > 0 ? (
              <div className="importar-nota">
                {excluidas.length === 1
                  ? t("1 subpasta de fora: {nomes}", { nomes })
                  : t("{n} subpastas de fora: {nomes}", { n: excluidas.length, nomes })}
              </div>
            ) : null}
            {intervaloMin !== null ? (
              <div className="importar-nota">{t("Intervalo próprio: {n} min", { n: intervaloMin })}</div>
            ) : null}
          </li>
        );
      })}
    </Lista>
  );
}

function textoDoResultado({ pastas, ajustes, regras }: ResultadoDaImportacao, t: Traduz): string {
  return [
    pastas === 1 ? t("1 pasta") : pastas > 1 ? t("{n} pastas", { n: pastas }) : null,
    ajustes === 1 ? t("1 ajuste") : ajustes > 1 ? t("{n} ajustes", { n: ajustes }) : null,
    regras === 1 ? t("1 regra") : regras > 1 ? t("{n} regras", { n: regras }) : null,
  ]
    .filter(Boolean)
    .join(", ");
}
