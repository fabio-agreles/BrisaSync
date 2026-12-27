import { useEffect, useState } from "react";
import { Icon } from "../components/Icons";
import { ModoDaPasta } from "../components/ModoDaPasta";
import { MenuAcoes, type ItemDoMenu } from "../components/MenuAcoes";
import { Modal } from "../components/Modal";
import { api, errorCode, errorMessage } from "../lib/bridge";
import { joinPath, relativeTime } from "../lib/format";
import {
  barrada,
  barradaPorTodasAsMudancas,
  dicaDaFila,
  esperaRessincronizar,
  esperaDaPasta,
  esperaDecisao,
  estadoDaPasta,
} from "../lib/estadoDaPasta";
import { explicacaoDaEspera, seloDaEspera, esperaDaNovaTentativa } from "../lib/condicoes";
import { causaDaPasta, causaDoErro } from "../lib/erros";
import { useT } from "../lib/i18n";
import { eBackup, eDoisSentidos, modoDaPasta } from "../lib/modoDaPasta";
import type { Account, Espera, Profile, RemoteEntry } from "../lib/types";

/// Erros do rclone são longos ("bisync aborted", "a pasta na nuvem está
/// vazia…"). O cartão mostra o começo; o texto inteiro — e a dica de
/// ressincronizar — ficam no tooltip.
function resumoDoErro(texto: string): string {
  const limpo = texto.replace(/\s+/g, " ").trim();
  return limpo.length > 46 ? `${limpo.slice(0, 44).trimEnd()}…` : limpo;
}

export function Folders({
  profiles,
  accounts,
  onAddFolder,
  onUpdate,
  onDelete,
  onSync,
  onPreview,
  notify,
  runningProfiles,
  queuedProfiles,
  esperando,
  esperandoPastas,
  removendo,
  onOpenAccounts,
  repeticaoAutomatica = true,
}: {
  profiles: Profile[];
  accounts: Account[];
  onAddFolder: () => void;
  // Só os campos alterados (e o id): quem grava parte da versão mais recente.
  onUpdate: (alteracao: Pick<Profile, "id"> & Partial<Profile>, mensagem?: string) => Promise<boolean>;
  onDelete: (id: string) => void;
  onSync: (id: string, resync?: boolean, force?: boolean) => void;
  /** Abre a prévia da próxima sincronização da pasta. */
  onPreview?: (id: string) => void;
  /** Pastas com rodada em andamento, de `snapshot.runningProfiles`. */
  runningProfiles?: string[];
  /** Pastas esperando a vez, de `snapshot.queuedProfiles`. */
  queuedProfiles?: string[];
  /** Por que a sincronização automática espera, de `snapshot.esperando`. */
  esperando?: Espera | null;
  /** Só estas esperam, de `snapshot.esperandoPastas`; sem isso, todas. */
  esperandoPastas?: string[] | null;
  /** Pastas sendo removidas: a remoção pode esperar um backup devolver arquivos. */
  removendo?: string[];
  notify: (message: string, kind?: "info" | "ok" | "error") => void;
  /** Leva à tela onde as contas são geridas (cartão Contas da Visão geral). */
  onOpenAccounts?: () => void;
  /** Alguma coisa tenta de novo sozinha (repetição ou sincronização automática ligada). */
  repeticaoAutomatica?: boolean;
}) {
  const t = useT();
  const [confirming, setConfirming] = useState<Profile | null>(null);
  const [selecting, setSelecting] = useState<Profile | null>(null);
  // Pasta em que o bisync barrou exclusões em massa: o usuário decide.
  const [blocked, setBlocked] = useState<Profile | null>(null);
  // Todo resync pedido nesta tela passa por aqui: ele junta os dois lados e
  // traz de volta o que foi apagado de um deles.
  const [ressincronizando, setRessincronizando] = useState<Profile | null>(null);

  // Backup com um dos lados vazio: a pessoa escolhe se continua.
  const [insistindo, setInsistindo] = useState<Profile | null>(null);

  const itensDoMenu = (profile: Profile): ItemDoMenu[] => [
    ...(onPreview
      ? [
          {
            rotulo: t("Ver o que vai mudar"),
            icone: "search",
            aoEscolher: () => onPreview(profile.id),
          } satisfies ItemDoMenu,
        ]
      : []),
    {
      rotulo: t("Escolher subpastas"),
      icone: "filter",
      aoEscolher: () => setSelecting(profile),
    },
    {
      rotulo: t("Abrir pasta local"),
      icone: "folder-open",
      aoEscolher: () => {
        void api
          .revealPath(profile.localPath)
          .catch((cause) => notify(errorMessage(cause), "error"));
      },
    },
    { tipo: "separador" },
    { tipo: "titulo", rotulo: t("Intervalo desta pasta") },
    ...[
      { valor: null, rotulo: t("Padrão") },
      { valor: 1, rotulo: t("1 min") },
      { valor: 5, rotulo: t("5 min") },
      { valor: 15, rotulo: t("15 min") },
      { valor: 30, rotulo: t("30 min") },
      { valor: 60, rotulo: t("60 min") },
    ].map(
      (opcao): ItemDoMenu => ({
        tipo: "opcao",
        rotulo: opcao.rotulo,
        marcado: (profile.syncIntervalMin ?? null) === opcao.valor,
        aoEscolher: () => {
          void onUpdate(
            { id: profile.id, syncIntervalMin: opcao.valor },
            t("Intervalo da pasta salvo."),
          );
        },
      }),
    ),
    { tipo: "separador" },
    {
      rotulo: t("Remover"),
      icone: "trash",
      perigo: true,
      aoEscolher: () => setConfirming(profile),
    },
  ];

  return (
    <div>
      <div className="toolbar">
        <div>
          <strong style={{ fontSize: "var(--fs-base)" }}>{t("Suas pastas")}</strong>
          <div className="muted" style={{ fontSize: "var(--fs-sm)" }}>
            {t("Cada pasta liga uma pasta da nuvem a uma pasta local.")}
          </div>
        </div>
        <span style={{ flex: 1 }} />
        <button className="btn primary" onClick={onAddFolder} disabled={accounts.length === 0}>
          <Icon name="plus" size={16} />
          {t("Adicionar pasta")}
        </button>
      </div>

      {accounts.length === 0 ? (
        <div className="banner info" style={{ marginBottom: 14 }}>
          <Icon name="info" size={16} />
          {t("Conecte uma conta antes de escolher pastas.")}
        </div>
      ) : null}

      {esperando && !esperandoPastas && profiles.some((profile) => profile.enabled) ? (
        <div className="banner info" style={{ marginBottom: 14 }} role="status">
          <Icon name="clock" size={16} />
          <span>{explicacaoDaEspera(esperando, t)}</span>
        </div>
      ) : null}

      <section className="card" style={{ overflow: "hidden" }}>
        {profiles.length === 0 ? (
          <div className="empty">
            <div className="empty-art">
              <Icon name="layers" size={28} />
            </div>
            <h3>{t("Nenhuma pasta ainda")}</h3>
            <p>
              {t(
                "Escolha uma pasta na nuvem e uma pasta local. O BrisaSync mantém as duas iguais ou guarda em uma o backup da outra.",
              )}
            </p>
            <button className="btn primary" onClick={onAddFolder} disabled={accounts.length === 0}>
              <Icon name="plus" size={16} />
              {t("Adicionar pasta")}
            </button>
          </div>
        ) : (
          profiles.map((profile) => {
            const provider =
              accounts.find((account) => account.name === profile.account)?.provider ?? "other";
            const backup = eBackup(profile);
            const espera = esperaDaPasta({ esperando, esperandoPastas }, profile.id);
            const estado = estadoDaPasta(profile, runningProfiles, queuedProfiles, espera);
            const saindo = removendo?.includes(profile.id) === true;
            return (
            <div className="folder-row" key={profile.id}>
              <div className="folder-name">
                <div
                  className={`provider ${provider}`}
                  style={{ width: 34, height: 34, borderRadius: "var(--radius-sm)" }}
                >
                  <Icon
                    name={
                      provider === "drive" ||
                      provider === "onedrive" ||
                      provider === "dropbox" ||
                      provider === "nextcloud"
                        ? provider
                        : "cloud"
                    }
                    size={17}
                  />
                </div>
                <div style={{ minWidth: 0 }}>
                  <strong title={`${profile.account}:${profile.remotePath}`}>
                    {profile.remotePath || t("Raiz da conta")}
                  </strong>
                  <div className="folder-path" title={profile.localPath}>
                    {profile.account} {modoDaPasta(profile)?.seta ?? "·"} {profile.localPath}
                  </div>
                  <ModoDaPasta profile={profile} />
                </div>
              </div>

              <div className="folder-state">
                {saindo ? (
                  <>
                    <span className="badge muted" role="status">
                      <Icon name="refresh" size={12} className="spin" />
                      {t("removendo…")}
                    </span>
                    {backup ? (
                      <div className="folder-hint">
                        {t("Pode levar até um minuto, se um backup parou no meio.")}
                      </div>
                    ) : null}
                  </>
                ) : estado === "sincronizando" ? (
                  <span className="badge info">
                    {backup ? t("fazendo backup") : t("sincronizando")}
                  </span>
                ) : estado === "naFila" ? (
                  <span className="badge muted" title={dicaDaFila(profiles, runningProfiles, t)}>
                    {t("na fila")}
                  </span>
                ) : profile.lastError ? (
                  // O erro é um botão. Erro que se resolve aceitando o estado atual
                  // das duas pastas abre a confirmação do resync; qualquer outro,
                  // inclusive o desconhecido, só tenta de novo, sem pular a
                  // conferência de segurança.
                  (() => {
                    const causa = causaDaPasta(profile);
                    const naConta = causa?.naConta === true && onOpenAccounts !== undefined;
                    const tentarDeNovo = causa?.pedeResync !== true && !naConta;
                    const textoDaAcao = causa
                      ? t(
                          !repeticaoAutomatica && causa.acaoManual ? causa.acaoManual : causa.acao,
                        )
                      : "";
                    const pasta = profile.remotePath || profile.account;
                    const dica =
                      causa && !causa.mensagemInteira ? textoDaAcao : t("Clique para tentar de novo.");
                    const insistir = causa?.insistir !== undefined;
                    const naTrava = barrada(profile);
                    const todasMudaram = barradaPorTodasAsMudancas(profile);
                    return (
                      <>
                        <button
                          className="badge danger badge-btn"
                          title={
                            todasMudaram
                              ? `${profile.lastError}\n\n${t("Clique para escolher: confirmar as alterações ou ressincronizar.")}`
                              : naTrava
                                ? `${profile.lastError}\n\n${t("Clique para escolher: confirmar as exclusões ou restaurar os arquivos.")}`
                                : insistir
                                ? dica
                                : `${profile.lastError}\n\n${dica}`
                          }
                          aria-label={
                            todasMudaram
                              ? t("{erro} — Decidir sobre as alterações em {pasta}", {
                                  erro: profile.lastError,
                                  pasta,
                                })
                              : naTrava
                              ? t("{erro} — Decidir sobre as exclusões em {pasta}", {
                                  erro: profile.lastError,
                                  pasta,
                                })
                              : insistir
                                ? t("{erro} — Decidir sobre o backup de {pasta}", {
                                    erro: t(causa.titulo),
                                    pasta,
                                  })
                              : naConta
                                ? t("{erro} — Abrir Contas ({pasta})", {
                                    erro: profile.lastError,
                                    pasta,
                                  })
                                : tentarDeNovo
                                ? t("{erro} — Tentar de novo em {pasta}", {
                                    erro: profile.lastError,
                                    pasta,
                                  })
                                : t("{erro} — Ressincronizar {pasta}", {
                                    erro: profile.lastError,
                                    pasta,
                                  })
                          }
                          onClick={() =>
                            naTrava
                              ? setBlocked(profile)
                              : insistir
                              ? setInsistindo(profile)
                              : naConta
                                ? onOpenAccounts?.()
                                : tentarDeNovo
                                  ? onSync(profile.id, false)
                                  : setRessincronizando(profile)
                          }
                        >
                          <Icon name="alert" size={12} />
                          {causa && !naTrava
                            ? t(causa.titulo)
                            : resumoDoErro(profile.lastError)}
                        </button>
                        {causa && !naTrava ? (
                          <div className="folder-hint">
                            {causa.mensagemInteira ? profile.lastError : textoDaAcao}
                            {naConta ? (
                              <>
                                {" "}
                                <button className="link" onClick={onOpenAccounts}>
                                  {t("Ir para Contas")}
                                </button>
                              </>
                            ) : null}
                            {insistir ? (
                              <>
                                {" "}
                                <button className="link" onClick={() => setInsistindo(profile)}>
                                  {t("Fazer o backup mesmo assim")}
                                </button>
                              </>
                            ) : null}
                          </div>
                        ) : null}
                        {espera && profile.enabled && !esperaDecisao(profile) ? (
                          <div className="folder-hint">{esperaDaNovaTentativa(espera, t)}</div>
                        ) : null}
                      </>
                    );
                  })()
                ) : !profile.enabled ? (
                  <span className="badge muted">{t("desativada")}</span>
                ) : estado === "esperando" ? (
                  <span
                    className="badge muted"
                    title={`${explicacaoDaEspera(esperando, t)} ${t("Última verificação {tempo}", {
                      tempo: relativeTime(profile.lastSync),
                    })}`}
                  >
                    <Icon name="clock" size={12} />
                    {seloDaEspera(esperando, t)}
                  </span>
                ) : estado === "primeira" ? (
                  <span className="badge muted">
                    {backup ? t("primeiro backup") : t("primeira sincronização")}
                  </span>
                ) : estado === "ressincronizar" ? (
                  <span className="badge warn">{t("precisa ressincronizar")}</span>
                ) : (
                  <span className="badge ok">
                    <Icon name="check" size={12} />
                    {t("em dia · {tempo}", { tempo: relativeTime(profile.lastSync) })}
                  </span>
                )}
                {(profile.excludedFolders?.length ?? 0) > 0 ? (
                  <span className="badge muted" style={{ marginLeft: 6 }}>
                    {t(
                      profile.excludedFolders!.length === 1
                        ? "{n} subpasta ignorada"
                        : "{n} subpastas ignoradas",
                      { n: profile.excludedFolders!.length },
                    )}
                  </span>
                ) : null}
              </div>

              <div className="folder-actions">
                <button
                  className="tiny-btn"
                  title={backup ? t("Fazer backup agora") : t("Sincronizar agora")}
                  aria-label={t(backup ? "Fazer backup de {pasta}" : "Sincronizar {pasta}", {
                    pasta: profile.remotePath || profile.account,
                  })}
                  disabled={!profile.enabled || saindo}
                  // Só sincroniza: se a pasta precisa de resync por uma edição, o
                  // backend faz o resync com a trava de lado vazio. `true` aqui
                  // seria um resync forçado, que pula essa conferência. O resync
                  // que o rclone exigiu depois de uma falha pede confirmação.
                  onClick={() =>
                    esperaRessincronizar(profile)
                      ? setRessincronizando(profile)
                      : onSync(profile.id, false)
                  }
                >
                  <Icon name="refresh" size={15} />
                </button>
                <button
                  className={`switch ${profile.enabled ? "on" : ""}`}
                  role="switch"
                  aria-checked={profile.enabled}
                  disabled={saindo}
                  title={profile.enabled ? t("Desativar") : t("Ativar")}
                  aria-label={t("Pasta {pasta} ativa", { pasta: profile.remotePath || profile.account })}
                  onClick={() => void onUpdate({ id: profile.id, enabled: !profile.enabled })}
                />
                {saindo ? null : (
                  <MenuAcoes
                    rotulo={t("Mais ações de {pasta}", {
                      pasta: profile.remotePath || profile.account,
                    })}
                    itens={itensDoMenu(profile)}
                  />
                )}
              </div>
            </div>
            );
          })
        )}
      </section>

      <p className="muted" style={{ fontSize: "var(--fs-sm)", marginTop: 10 }}>
        {profiles.length === 0 || profiles.some(eDoisSentidos)
          ? t(
              "Nas pastas de dois sentidos, as mudanças de um lado vão para o outro. Ao alterar caminhos, a próxima sincronização refaz a comparação completa.",
            )
          : null}
        {profiles.some(eBackup)
          ? ` ${t("Nas pastas de backup, nada é apagado na cópia.")}`
          : null}
      </p>

      {confirming ? (
        <Modal
          title={t("Remover pasta?")}
          onClose={() => setConfirming(null)}
          footer={
            <>
              <button className="btn ghost" onClick={() => setConfirming(null)}>
                {t("Cancelar")}
              </button>
              <button
                className="btn danger"
                onClick={() => {
                  onDelete(confirming.id);
                  setConfirming(null);
                }}
              >
                {t("Remover")}
              </button>
            </>
          }
        >
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {eBackup(confirming) ? (
              t(
                "Nada é apagado, nem no computador nem na nuvem. O BrisaSync só deixa de fazer o backup desta pasta.",
              )
            ) : (
              <>
                {t("A pasta local")} <strong>{confirming.localPath}</strong>{" "}
                {t(
                  "não será apagada nem enviada. Apenas o par de sincronização sai do BrisaSync.",
                )}
              </>
            )}
          </p>
        </Modal>
      ) : null}

      {blocked && barradaPorTodasAsMudancas(blocked) ? (
        <Modal
          title={t("Confirmar as alterações?")}
          onClose={() => setBlocked(null)}
          footer={
            <>
              <button className="btn ghost" onClick={() => setBlocked(null)}>
                {t("Cancelar")}
              </button>
              <button
                className="btn"
                onClick={() => {
                  onSync(blocked.id, true);
                  setBlocked(null);
                }}
              >
                {t("Ressincronizar")}
              </button>
              <button
                className="btn danger"
                onClick={() => {
                  onSync(blocked.id, false, true);
                  setBlocked(null);
                }}
              >
                {t("Confirmar alterações")}
              </button>
            </>
          }
        >
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {t(
              "Na última sincronização de {pasta}, todos os arquivos de um dos lados apareceram como alterados de uma vez, e o BrisaSync parou por segurança. Isso costuma vir de uma mudança de relógio ou de horário de verão, ou de a pasta ter sido copiada de novo por cima.",
              { pasta: blocked.remotePath || blocked.account },
            )}
          </p>
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {t(
              "Se as alterações são suas, confirme e elas serão copiadas para o outro lado, junto com as exclusões que houver, sem o limite de segurança de exclusões. Se não tem certeza, ressincronize: em cada arquivo fica a versão mais nova, e a outra é guardada na lixeira.",
            )}
          </p>
        </Modal>
      ) : blocked ? (
        <Modal
          title={t("Confirmar as exclusões?")}
          onClose={() => setBlocked(null)}
          footer={
            <>
              <button className="btn ghost" onClick={() => setBlocked(null)}>
                {t("Cancelar")}
              </button>
              <button
                className="btn"
                onClick={() => {
                  onSync(blocked.id, true);
                  setBlocked(null);
                }}
              >
                {t("Restaurar os arquivos")}
              </button>
              <button
                className="btn danger"
                onClick={() => {
                  onSync(blocked.id, false, true);
                  setBlocked(null);
                }}
              >
                {t("Confirmar exclusões")}
              </button>
            </>
          }
        >
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {t(
              "A última sincronização de {pasta} apagaria muitos arquivos de uma vez em um dos lados, e o BrisaSync parou por segurança.",
              { pasta: blocked.remotePath || blocked.account },
            )}
          </p>
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {t(
              "Se foi você que apagou, confirme e as exclusões serão aplicadas no outro lado. Se não foi, restaure: os arquivos que sumiram voltam a partir do lado que ainda os tem.",
            )}
          </p>
        </Modal>
      ) : null}

      {ressincronizando ? (
        <Modal
          title={t("Ressincronizar {pasta}?", {
            pasta: ressincronizando.remotePath || ressincronizando.account,
          })}
          onClose={() => setRessincronizando(null)}
          footer={
            <>
              <button className="btn ghost" onClick={() => setRessincronizando(null)}>
                {t("Cancelar")}
              </button>
              <button
                className="btn"
                onClick={() => {
                  onSync(ressincronizando.id, true);
                  setRessincronizando(null);
                }}
              >
                {t("Ressincronizar")}
              </button>
            </>
          }
        >
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {t(
              "O BrisaSync perdeu a base de comparação desta pasta e precisa comparar os dois lados do zero, juntando o que existe em cada um.",
            )}
          </p>
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {t(
              "Arquivos apagados de um lado desde a última sincronização voltam a aparecer. Quando um arquivo difere, fica a versão mais nova, e a outra vai para a lixeira.",
            )}
          </p>
        </Modal>
      ) : null}

      {insistindo ? (
        <InsistirNoBackup
          profile={insistindo}
          onClose={() => setInsistindo(null)}
          onSync={(insistir) => {
            onSync(insistindo.id, insistir);
            setInsistindo(null);
          }}
        />
      ) : null}

      {selecting ? (
        <SelectiveSyncModal
          profile={selecting}
          onClose={() => setSelecting(null)}
          onSave={async (excludedFolders) => {
            // O aviso só vale depois que o backend aceitou; se falhar, o erro já
            // apareceu e a janela fica aberta para tentar de novo.
            const salvou = await onUpdate(
              { id: selecting.id, excludedFolders },
              eBackup(selecting)
                ? t("Seleção salva. Vale a partir do próximo backup.")
                : t("Seleção salva. A próxima sincronização aplicará os filtros."),
            );
            if (salvou) setSelecting(null);
          }}
        />
      ) : null}
    </div>
  );
}

/// A origem está vazia ou o destino não é o de antes. Continuar é escolha da pessoa.
function InsistirNoBackup({
  profile,
  onClose,
  onSync,
}: {
  profile: Profile;
  onClose: () => void;
  onSync: (insistir: boolean) => void;
}) {
  const t = useT();
  const causa = causaDaPasta(profile);
  const texto = { fontSize: "var(--fs-md)", color: "var(--text-soft)" };
  return (
    <Modal
      title={t("Fazer o backup de {pasta} mesmo assim?", {
        pasta: profile.remotePath || profile.account,
      })}
      onClose={onClose}
      footer={
        <>
          <button className="btn ghost" onClick={onClose}>
            {t("Cancelar")}
          </button>
          <button className="btn" onClick={() => onSync(true)}>
            {t("Fazer o backup mesmo assim")}
          </button>
          <button className="btn primary" onClick={() => onSync(false)}>
            {t("Tentar de novo")}
          </button>
        </>
      }
    >
      <p style={texto}>
        {causa ? `${t(causa.titulo)}: ` : null}
        <strong>
          {causa?.id === "origem_vazia" && profile.modo === "daNuvem"
            ? `${profile.account}:${profile.remotePath}`
            : profile.localPath}
        </strong>
        {causa ? `. ${t(causa.acao)}` : null}
      </p>
      {causa?.insistir ? <p style={texto}>{t(causa.insistir)}</p> : null}
    </Modal>
  );
}

function SelectiveSyncModal({
  profile,
  onClose,
  onSave,
}: {
  profile: Profile;
  onClose: () => void;
  onSave: (excludedFolders: string[]) => void | Promise<void>;
}) {
  const t = useT();
  const doComputador = profile.modo === "paraNuvem";
  const [subPath, setSubPath] = useState("");
  const [dirs, setDirs] = useState<RemoteEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [excluded, setExcluded] = useState<Set<string>>(
    () => new Set(profile.excludedFolders ?? []),
  );

  useEffect(() => {
    let active = true;
    setLoading(true);
    setError(null);
    // Num backup do computador, o que ainda não foi copiado só existe aqui.
    const listagem = doComputador
      ? api.listLocalSubfolders(profile.id, subPath)
      : api.listRemote(profile.account, joinPath(profile.remotePath, subPath));
    void listagem
      .then((entries) => {
        if (!active) return;
        setDirs(entries.filter((entry) => entry.isDir));
      })
      .catch((cause) => {
        if (!active) return;
        setDirs([]);
        const texto = errorMessage(cause);
        const causa = causaDoErro(texto, errorCode(cause));
        setError(causa ? `${t(causa.titulo)}. ${t(causa.acao)}` : texto);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
    // `t` muda só com o idioma, que não refaz a lista.
  }, [doComputador, profile.id, profile.account, profile.remotePath, subPath]);

  const backup = eBackup(profile);
  const segments = subPath.split("/").filter(Boolean);

  const isExcluded = (relPath: string) => {
    if (excluded.has(relPath)) return true;
    const parts = relPath.split("/");
    for (let i = 1; i < parts.length; i += 1) {
      if (excluded.has(parts.slice(0, i).join("/"))) return true;
    }
    return false;
  };

  const toggle = (relPath: string) => {
    setExcluded((prev) => {
      const next = new Set(prev);
      if (next.has(relPath)) {
        next.delete(relPath);
      } else {
        next.add(relPath);
      }
      return next;
    });
  };

  return (
    <Modal
      title={t("Escolher subpastas")}
      onClose={onClose}
      footer={
        <>
          <button className="btn ghost" onClick={onClose}>
            {t("Cancelar")}
          </button>
          <button
            className="btn primary"
            onClick={() => onSave(Array.from(excluded).sort())}
          >
            {t("Salvar seleção")}
          </button>
        </>
      }
    >
      <ModoDaPasta profile={profile} />
      <p className="muted" style={{ fontSize: "var(--fs-md)", marginBottom: 12 }}>
        {backup
          ? t("Desmarque as subpastas que não devem entrar no backup.")
          : t("Desmarque as subpastas que não devem ser baixadas para este computador.")}
      </p>

      <div className="breadcrumb" style={{ marginBottom: 10 }}>
        <button
          onClick={() => setSubPath("")}
          className={segments.length === 0 ? "current" : undefined}
        >
          {profile.remotePath || t("Raiz da pasta")}
        </button>
        {segments.map((segment, index) => {
          const target = segments.slice(0, index + 1).join("/");
          const last = index === segments.length - 1;
          return (
            <span key={target} style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
              <Icon name="chevron-right" size={13} />
              <button
                onClick={() => setSubPath(target)}
                className={last ? "current" : undefined}
              >
                {segment}
              </button>
            </span>
          );
        })}
      </div>

      {error ? (
        <div className="banner danger" role="alert">
          <Icon name="alert" size={15} />
          <span>{error}</span>
        </div>
      ) : null}

      <div
        hidden={error !== null}
        style={{
          border: "1px solid var(--border)",
          borderRadius: "var(--radius-banner)",
          maxHeight: 280,
          overflowY: "auto",
        }}
      >
        {loading ? (
          <div className="empty" style={{ padding: "24px 12px" }}>
            <Icon name="refresh" size={20} className="spin" />
          </div>
        ) : dirs.length === 0 ? (
          <div className="empty" style={{ padding: "24px 12px" }}>
            <p className="muted" style={{ fontSize: "var(--fs-md)" }}>
              {error ? null : t("Nenhuma subpasta encontrada aqui.")}
            </p>
          </div>
        ) : (
          dirs.map((dir) => {
            const relPath = joinPath(subPath, dir.name);
            const checked = !isExcluded(relPath);
            return (
              <div
                key={dir.path}
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 10,
                  padding: "9px 12px",
                  borderBottom: "1px solid var(--border)",
                }}
              >
                <input
                  type="checkbox"
                  checked={checked}
                  onChange={() => toggle(relPath)}
                  aria-label={dir.name}
                />
                <Icon name="folder" size={16} />
                <span style={{ flex: 1, fontSize: "var(--fs-md)", fontWeight: 500 }}>{dir.name}</span>
                <button
                  className="tiny-btn"
                  disabled={!checked}
                  onClick={() => setSubPath(relPath)}
                  title={dir.name}
                  aria-label={t("Abrir {pasta}", { pasta: dir.name })}
                >
                  <Icon name="chevron-right" size={14} />
                </button>
              </div>
            );
          })
        )}
      </div>
    </Modal>
  );
}
