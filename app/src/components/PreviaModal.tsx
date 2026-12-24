import { useEffect, useRef, useState } from "react";
import { Icon } from "./Icons";
import { Modal } from "./Modal";
import { api, errorCode, errorMessage } from "../lib/bridge";
import { causaDoErro } from "../lib/erros";
import { dicaDaFila, esperaDecisao } from "../lib/estadoDaPasta";
import { clock, formatBytes } from "../lib/format";
import { useT } from "../lib/i18n";
import { eBackup } from "../lib/modoDaPasta";
import type { GrupoDaPrevia, Previa, Profile } from "../lib/types";

/// Reaberta logo depois de fechar, a pasta ainda pode estar presa à prévia
/// anterior: por quanto tempo insistir antes de dizer que ela está em uso.
const INSISTIR_POR_MS = 5000;
const ENTRE_TENTATIVAS_MS = 400;

let ultimoPedido = 0;

/// Número que não se repete, nem depois de recarregar a janela.
function novoPedido(): number {
  ultimoPedido = Math.max(Date.now(), ultimoPedido + 1);
  return ultimoPedido;
}

/// O que a próxima sincronização da pasta faria. A prévia não altera nada;
/// fechar a janela no meio a cancela.
export function PreviaModal({
  profile,
  nova = false,
  profiles,
  runningProfiles,
  onClose,
  onSairSemEscolher,
  onSync,
  onDelete,
}: {
  profile: Profile;
  /** Acabou de ser adicionada, desativada: a janela pergunta o que fazer com ela. */
  nova?: boolean;
  profiles: Profile[];
  /** Pastas com rodada em andamento, de `snapshot.runningProfiles`. */
  runningProfiles?: string[];
  onClose: () => void;
  /** Pasta nova e a janela fechada pelo X, Esc ou clique fora. */
  onSairSemEscolher?: () => void;
  /** `insistir`: fazer o backup mesmo com um dos lados vazio. */
  onSync: (insistir: boolean) => Promise<void>;
  onDelete: () => Promise<void>;
}) {
  const t = useT();
  const id = profile.id;
  const [previa, setPrevia] = useState<Previa | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  // O erro é um lado vazio do backup: a pessoa pode mandar continuar.
  const [insistir, setInsistir] = useState<string | null>(null);
  const [tentativa, setTentativa] = useState(0);
  const [ocupado, setOcupado] = useState(false);
  // O pedido de prévia em curso, para cancelar só ele.
  const emCurso = useRef<number | null>(null);

  const cancelar = async () => {
    const pedido = emCurso.current;
    if (pedido === null) return;
    emCurso.current = null;
    await api.cancelPreview(id, pedido).catch(() => undefined);
  };

  useEffect(() => {
    let vivo = true;
    setPrevia(null);
    setErro(null);
    setInsistir(null);
    // No próximo tique: o modo estrito do React monta, desmonta e monta de novo,
    // e a segunda prévia encontraria a pasta ocupada pela primeira.
    const inicio = setTimeout(() => {
      const pedido = novoPedido();
      emCurso.current = pedido;
      const vale = () => vivo && emCurso.current === pedido;
      const limite = Date.now() + INSISTIR_POR_MS;
      const pedir = async () => {
        while (vale()) {
          try {
            const resultado = await api.previewSync(id, pedido);
            if (vale()) setPrevia(resultado);
          } catch (cause) {
            if (errorCode(cause) === "pasta_sincronizando" && Date.now() < limite) {
              await new Promise((resolve) => setTimeout(resolve, ENTRE_TENTATIVAS_MS));
              continue;
            }
            if (!vale()) return;
            const texto = errorMessage(cause);
            const causa = causaDoErro(texto, errorCode(cause));
            setInsistir(causa?.insistir ?? null);
            setErro(causa ? `${t(causa.titulo)}. ${t(causa.acao)}` : texto);
          }
          if (vale()) emCurso.current = null;
          return;
        }
      };
      void pedir();
    }, 0);
    return () => {
      vivo = false;
      clearTimeout(inicio);
      void cancelar();
    };
    // `t` muda só com o idioma, que não refaz a prévia.
  }, [id, tentativa]);

  // Sincronizar e remover esperam a prévia soltar a pasta.
  const encerrarCom = async (acao: () => Promise<void>) => {
    setOcupado(true);
    await cancelar();
    onClose();
    await acao();
  };

  const carregando = previa === null && erro === null;
  const naFrente = (runningProfiles ?? []).filter((outra) => outra !== id);
  // Nestas a sincronização comum é recusada: a escolha é feita no aviso da pasta.
  const esperaEscolha = esperaDecisao(profile);
  const backup = eBackup(profile);
  const podeSincronizar = nova || (previa !== null && profile.enabled && !esperaEscolha);

  return (
    <Modal
      wide
      title={t("O que vai mudar em {pasta}", { pasta: profile.remotePath || profile.account })}
      onClose={() => {
        onClose();
        if (nova && !ocupado) onSairSemEscolher?.();
      }}
      footer={
        <>
          {nova ? (
            <button
              className="btn ghost"
              onClick={() => void encerrarCom(onDelete)}
              disabled={ocupado}
            >
              {t("Remover pasta")}
            </button>
          ) : null}
          <button className="btn ghost" onClick={onClose} disabled={ocupado}>
            {nova ? t("Deixar desativada") : carregando ? t("Cancelar") : t("Fechar")}
          </button>
          {erro !== null ? (
            <button className="btn" onClick={() => setTentativa((n) => n + 1)} disabled={ocupado}>
              {t("Tentar de novo")}
            </button>
          ) : null}
          {insistir !== null && (nova || profile.enabled) ? (
            <button
              className="btn"
              onClick={() => void encerrarCom(() => onSync(true))}
              disabled={ocupado}
            >
              {t("Fazer o backup mesmo assim")}
            </button>
          ) : null}
          {podeSincronizar && insistir === null ? (
            <button
              className="btn primary"
              onClick={() => void encerrarCom(() => onSync(false))}
              disabled={ocupado}
            >
              <Icon name="refresh" size={15} />
              {backup ? t("Fazer backup agora") : t("Sincronizar agora")}
            </button>
          ) : null}
        </>
      }
    >
      <div aria-live="polite">
        {carregando ? (
          <p className="muted">
            <Icon name="refresh" size={15} className="spin" />{" "}
            {naFrente.length > 0
              ? `${t("Na fila.")} ${dicaDaFila(profiles, naFrente, t)}`
              : t("Comparando os dois lados. Nenhum arquivo é alterado.")}
          </p>
        ) : null}
        {erro !== null ? (
          <div className="banner danger">
            <Icon name="alert" size={16} />
            <span>
              {t("Não foi possível fazer a prévia")}: {erro}
              {insistir !== null ? ` ${t(insistir)}` : null}
            </span>
          </div>
        ) : null}
        {previa ? <Resultado previa={previa} esperaEscolha={esperaEscolha} backup={backup} /> : null}
      </div>
    </Modal>
  );
}

function Resultado({
  previa,
  esperaEscolha,
  backup,
}: {
  previa: Previa;
  esperaEscolha: boolean;
  backup: boolean;
}) {
  const t = useT();
  const n = (grupo: GrupoDaPrevia) => ({ n: grupo.quantos });
  const { enviar, baixar, apagarAqui, apagarNaNuvem, conflitos } = previa;
  // As exclusões primeiro: são as que mais importa conferir.
  const grupos: [string, GrupoDaPrevia][] = [
    [
      apagarAqui.quantos === 1
        ? t("{n} arquivo será apagado deste computador", n(apagarAqui))
        : t("{n} arquivos serão apagados deste computador", n(apagarAqui)),
      apagarAqui,
    ],
    [
      apagarNaNuvem.quantos === 1
        ? t("{n} arquivo será apagado da nuvem", n(apagarNaNuvem))
        : t("{n} arquivos serão apagados da nuvem", n(apagarNaNuvem)),
      apagarNaNuvem,
    ],
    [
      conflitos.quantos === 1
        ? t("{n} arquivo mudou nos dois lados: as duas versões ficam", n(conflitos))
        : t("{n} arquivos mudaram nos dois lados: as duas versões ficam", n(conflitos)),
      conflitos,
    ],
    [
      enviar.quantos === 1
        ? t("{n} arquivo vai para a nuvem", n(enviar))
        : t("{n} arquivos vão para a nuvem", n(enviar)),
      enviar,
    ],
    [
      baixar.quantos === 1
        ? t("{n} arquivo vem para este computador", n(baixar))
        : t("{n} arquivos vêm para este computador", n(baixar)),
      baixar,
    ],
  ];
  const comMudanca = grupos.filter(([, grupo]) => grupo.quantos > 0);

  return (
    <>
      <p className="muted" style={{ fontSize: "var(--fs-sm)", margin: "0 0 10px" }}>
        {backup
          ? t(
              "Prévia feita às {hora}. Nenhum arquivo foi alterado. O que mudar até o backup pode mudar esta lista.",
              { hora: clock(previa.feitaEm) },
            )
          : t(
              "Prévia feita às {hora}. Nenhum arquivo foi alterado. O que mudar até a sincronização pode mudar esta lista.",
              { hora: clock(previa.feitaEm) },
            )}
      </p>
      {backup ? (
        <div className="banner info" style={{ marginBottom: 10 }}>
          <Icon name="info" size={16} />
          {t("Nada é apagado no backup. O que for substituído fica na lixeira por 30 dias.")}
        </div>
      ) : null}
      {previa.ressincroniza ? (
        <div className="banner info" style={{ marginBottom: 10 }}>
          <Icon name="info" size={16} />
          {t(
            "Os dois lados serão juntados: o que falta em um é copiado do outro, e nada será apagado. Se um arquivo for diferente, fica a versão mais nova e a outra vai para a lixeira.",
          )}
        </div>
      ) : null}
      {previa.barrada ? (
        <div className="banner danger" style={{ marginBottom: 10 }}>
          <Icon name="alert" size={16} />
          {previa.barrada === "todos_mudaram"
            ? t(
                "Todos os arquivos de um dos lados mudaram de uma vez. A sincronização vai parar antes de mudar qualquer coisa e pedir a sua confirmação.",
              )
            : t(
                "São muitas exclusões de uma vez. A sincronização vai parar antes de mudar qualquer coisa e pedir a sua confirmação.",
              )}
        </div>
      ) : null}
      {previa.parcial ? (
        <p>
          {apagarAqui.quantos + apagarNaNuvem.quantos > 0
            ? t("A lista não está completa: só as exclusões aparecem aqui.")
            : t("A lista não está completa: faltam as cópias. Nenhuma exclusão foi encontrada.")}
        </p>
      ) : null}
      {comMudanca.map(([titulo, grupo]) => (
        <details className="previa-grupo" key={titulo}>
          <summary>
            {titulo}
            {grupo.bytes ? <span className="muted"> · {formatBytes(grupo.bytes)}</span> : null}
          </summary>
          <ul>
            {grupo.nomes.map((nome) => (
              <li key={nome}>{nome}</li>
            ))}
            {grupo.quantos > grupo.nomes.length ? (
              <li>{t("e mais {n}", { n: grupo.quantos - grupo.nomes.length })}</li>
            ) : null}
          </ul>
        </details>
      ))}
      {comMudanca.length === 0 && !previa.barrada ? (
        <p>
          {backup
            ? t("Nada a copiar: o backup está em dia.")
            : t("Nada a mudar: os dois lados estão iguais.")}
        </p>
      ) : null}
      {esperaEscolha ? <p>{t("Para decidir, feche e toque no aviso da pasta.")}</p> : null}
    </>
  );
}
