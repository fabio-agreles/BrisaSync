import { useCallback, useEffect, useRef, useState } from "react";
import { Icon } from "./Icons";
import { Modal } from "./Modal";
import { api, errorMessage } from "../lib/bridge";
import { causaDoErro } from "../lib/erros";
import { escolherPastaParaRestaurar } from "../lib/escolherPasta";
import { formatBytes, diasDaVersao, fullDateTime } from "../lib/format";
import { useT } from "../lib/i18n";
import { eDoisSentidos } from "../lib/modoDaPasta";
import type { Profile, Versao } from "../lib/types";
import { formasDoCaminho } from "../lib/versoes";

/** `null` = ainda lendo. */
type Lado = { versoes: Versao[] | null; erro: string | null };
const LENDO: Lado = { versoes: null, erro: null };

/// Lê um dos lados. Só a resposta do último pedido vale.
function useLado(ler: () => Promise<Versao[]>): [Lado, () => void] {
  const [lado, setLado] = useState(LENDO);
  const pedido = useRef(0);
  const reler = useCallback(() => {
    const este = ++pedido.current;
    const valer = (novo: Lado) => {
      if (pedido.current === este) setLado(novo);
    };
    setLado(LENDO);
    ler().then(
      (versoes) => valer({ versoes, erro: null }),
      (cause) => valer({ versoes: [], erro: errorMessage(cause) }),
    );
  }, [ler]);
  useEffect(() => {
    reler();
    return () => {
      pedido.current += 1;
    };
  }, [reler]);
  return [lado, reler];
}

/// As versões de um arquivo que o app guardou ao sincronizar. Só lê e copia: nenhuma
/// sai daqui, e o arquivo atual não é trocado.
export function VersoesModal({
  pasta,
  caminho,
  notify,
  onClose,
  aoRestaurar,
}: {
  pasta: Profile;
  /** Dentro da pasta, com `/`. */
  caminho: string;
  notify: (message: string, kind?: "info" | "ok" | "error") => void;
  onClose: () => void;
  /** Uma cópia foi criada: a listagem aberta mudou. */
  aoRestaurar?: () => void;
}) {
  const t = useT();
  const { id, account } = pasta;
  // Um backup da nuvem no computador não troca nada na nuvem.
  const olhaNuvem = pasta.modo !== "daNuvem";
  const lerAqui = useCallback(() => api.listVersions(id, formasDoCaminho(caminho)), [id, caminho]);
  const lerNuvem = useCallback(
    () => (olhaNuvem ? api.listCloudVersions(id, formasDoCaminho(caminho)) : Promise.resolve([])),
    [id, caminho, olhaNuvem],
  );
  const [aqui, relerAqui] = useLado(lerAqui);
  const [nuvem, relerNuvem] = useLado(lerNuvem);
  const [restaurando, setRestaurando] = useState<string | null>(null);
  // O estado só vale na renderização seguinte; dois cliques seguidos fariam duas cópias.
  const ocupado = useRef(false);

  const versoes = [...(aqui.versoes ?? []), ...(nuvem.versoes ?? [])].sort(
    (a, b) => b.quando - a.quando,
  );
  const lendo = !aqui.versoes || !nuvem.versoes;
  const vazio = versoes.length === 0 && !lendo && !aqui.erro && !nuvem.erro;

  // As três frases de cada versão: a da lista e as dos dois botões.
  const frases = (versao: Versao): [string, string, string] => {
    const dias = versao.soDia ? diasDaVersao(versao.quando) : [fullDateTime(versao.quando)];
    if (dias.length > 1) {
      const [de, ate] = dias;
      return [
        t("Guardada entre {de} e {ate}", { de, ate }),
        t("Restaurar como cópia a versão guardada entre {de} e {ate}", { de, ate }),
        t("Escolher onde pôr a versão guardada entre {de} e {ate}", { de, ate }),
      ];
    }
    const quando = dias[0];
    return [
      t("Guardada em {quando}", { quando }),
      t("Restaurar como cópia a versão guardada em {quando}", { quando }),
      t("Escolher onde pôr a versão guardada em {quando}", { quando }),
    ];
  };

  const restaurar = async (versao: Versao, escolher = false) => {
    if (ocupado.current) return;
    ocupado.current = true;
    setRestaurando(versao.id);
    try {
      let criado: string;
      if (escolher) {
        const pasta = await escolherPastaParaRestaurar(t("Escolha a pasta para restaurar"));
        if (pasta === null) return;
        criado = await api.restoreVersionTo(versao.id, pasta);
      } else {
        criado = await api.restoreVersion(versao.id);
      }
      notify(t("Cópia criada: {caminho}", { caminho: criado }), "ok");
      aoRestaurar?.();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      ocupado.current = false;
      setRestaurando(null);
    }
  };

  const falha = (titulo: string, erro: string, reler: () => void) => {
    const causa = causaDoErro(erro);
    return (
      <div className="banner danger" role="alert" title={causa ? erro : undefined}>
        <Icon name="alert" size={16} />
        <span style={{ flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>
          {titulo} {causa ? `${t(causa.titulo)}.` : erro}
          {/* As outras ações falam da próxima sincronização, que não relê esta lista. */}
          {causa?.naConta ? ` ${t(causa.acao)}` : null}
        </span>
        <button className="btn sm ghost" onClick={reler}>
          <Icon name="refresh" size={13} />
          {t("Tentar de novo")}
        </button>
      </div>
    );
  };

  return (
    <Modal
      title={t("Versões anteriores")}
      wide
      onClose={onClose}
      footer={
        <button className="btn ghost" onClick={onClose}>
          {t("Fechar")}
        </button>
      }
    >
      <div className="versoes">
        <p className="versoes-arquivo">{caminho}</p>
        <p className="versoes-nota">
          {eDoisSentidos(pasta)
            ? t(
                "O que o BrisaSync guardou nos últimos 30 dias ao sincronizar. Neste computador, até 20 por arquivo: as 3 mais recentes sempre, e as outras enquanto couberem em 500 MB. Na nuvem, uma por dia. Versões feitas fora do BrisaSync não aparecem.",
              )
            : t(
                "O que este backup guardou nos últimos 30 dias ao trocar o arquivo. Versões feitas fora do BrisaSync não aparecem.",
              )}
        </p>

        {aqui.erro
          ? falha(t("Não foi possível ver as versões guardadas neste computador."), aqui.erro, relerAqui)
          : null}
        {nuvem.erro
          ? falha(t("Não foi possível ver as versões guardadas na nuvem."), nuvem.erro, relerNuvem)
          : null}

        {versoes.length > 0 ? (
          <p className="versoes-nota">
            {t("A data é o dia em que a versão deu lugar a outra ou foi apagada: o conteúdo é de antes.")}
          </p>
        ) : null}

        {versoes.length > 0 ? (
          <ul className="versoes-lista">
            {versoes.map((versao) => (
              <li key={versao.id}>
                <div>
                  <strong>{frases(versao)[0]}</strong>
                  <span>
                    {formatBytes(versao.tamanho)} ·{" "}
                    {versao.onde === "computador"
                      ? t("Neste computador")
                      : t("Na nuvem ({conta})", { conta: account })}
                  </span>
                </div>
                <div className="versoes-acoes">
                  <button
                    className="btn sm ghost"
                    // Com `disabled`, o foco se perderia no meio da lista.
                    aria-disabled={restaurando !== null}
                    aria-label={frases(versao)[1]}
                    onClick={() => void restaurar(versao)}
                  >
                    <Icon
                      name={restaurando === versao.id ? "refresh" : "copy"}
                      size={13}
                      className={restaurando === versao.id ? "spin" : undefined}
                    />
                    {restaurando === versao.id ? t("Restaurando…") : t("Restaurar como cópia")}
                  </button>
                  <button
                    className="btn sm ghost"
                    aria-disabled={restaurando !== null}
                    aria-label={frases(versao)[2]}
                    onClick={() => void restaurar(versao, true)}
                  >
                    <Icon name="folder" size={13} />
                    {t("Escolher onde pôr")}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        ) : null}

        <p className="versoes-nota" role="status">
          {!aqui.versoes
            ? t("Verificando…")
            : !nuvem.versoes
              ? t("Procurando na nuvem…")
              : vazio
                ? t(
                    "Nenhuma versão guardada. Quando uma sincronização trocar ou apagar este arquivo, a versão antiga aparece aqui.",
                  )
                : versoes.length > 0
                  ? t(
                      "A cópia fica ao lado do arquivo, ou na pasta que você escolher, com a data no nome. O arquivo atual não muda.",
                    )
                  : null}
        </p>
      </div>
    </Modal>
  );
}
