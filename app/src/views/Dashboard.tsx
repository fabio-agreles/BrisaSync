import { useState, type CSSProperties } from "react";
import { Icon } from "../components/Icons";
import { ModoDaPasta } from "../components/ModoDaPasta";
import { VolumePorDia } from "../components/VolumePorDia";
import { MenuAcoes } from "../components/MenuAcoes";
import { Modal } from "../components/Modal";
import { resumoTexto } from "../lib/files";
import { clock, formatBytes, formatEta, formatSpeed, relativeTime } from "../lib/format";
import { explicacaoDaEspera, tituloDaEspera } from "../lib/condicoes";
import { dicaDaFila, esperaDaPasta, estadoDaPasta, estadoGeral, textoDePastasComErro } from "../lib/estadoDaPasta";
import { useT } from "../lib/i18n";
import { eBackup } from "../lib/modoDaPasta";
import type { Account, AccountUsage, ActivityEntry, DiaDeVolume, Profile, Snapshot } from "../lib/types";

function activityIcon(kind: string) {
  switch (kind) {
    case "upload":
      return "upload" as const;
    case "download":
      return "download" as const;
    case "conflict":
      return "conflict" as const;
    case "error":
      return "alert" as const;
    case "account":
      return "link" as const;
    case "sync":
      return "refresh" as const;
    default:
      return "info" as const;
  }
}

export function Dashboard({
  snapshot,
  accounts,
  profiles,
  activity,
  usage,
  usageErro = false,
  volume = null,
  emails,
  onRefreshUsage,
  usageLendo = false,
  onSyncAll,
  onTogglePause,
  onPauseFor,
  onAddAccount,
  onOpenActivity,
  onOpenFolders,
  onSyncProfile,
  onDeleteAccount,
}: {
  snapshot: Snapshot;
  accounts: Account[];
  profiles: Profile[];
  activity: ActivityEntry[];
  usage: AccountUsage[];
  /** A leitura da cota falhou e não há número anterior para mostrar. */
  usageErro?: boolean;
  /** `null` = ainda não lido. */
  volume?: DiaDeVolume[] | null;
  emails: Record<string, string>;
  onRefreshUsage: () => void;
  usageLendo?: boolean;
  onSyncAll: () => void;
  onTogglePause: () => void;
  onPauseFor?: (minutes: number) => void;
  onAddAccount: () => void;
  onOpenActivity: () => void;
  onOpenFolders: () => void;
  onSyncProfile: (id: string) => void;
  onDeleteAccount: (account: string) => Promise<void>;
}) {
  const t = useT();
  const enabled = profiles.filter((profile) => profile.enabled);
  const [removendo, setRemovendo] = useState<Account | null>(null);
  const geral = estadoGeral(snapshot, profiles);
  const pending = snapshot.transfers.filter((transfer) => transfer.percent < 100);
  const lastSync = profiles
    .map((profile) => profile.lastSync ?? 0)
    .reduce((left, right) => Math.max(left, right), 0);
  // Sem total conhecido (o rclone ainda está contando) não existe porcentagem:
  // "0%" parecia travado. A barra fica indeterminada e o texto diz o que falta.
  const totalConhecido = snapshot.totalBytes > 0;
  const percent = totalConhecido
    ? Math.min(100, Math.round((snapshot.bytes / snapshot.totalBytes) * 100))
    : 0;

  const sincronizando = geral === "sincronizando";
  const heroClass = snapshot.paused
    ? "paused"
    : sincronizando
      ? ""
      : geral === "erro"
        ? "error"
        : geral === "esperando"
          ? "waiting"
          : geral === "emDia"
            ? "idle"
            : "";
  const title =
    geral === "pausado"
      ? t("Sincronização pausada")
      : sincronizando
        ? t("Sincronizando agora")
        : geral === "erro"
          ? textoDePastasComErro(profiles, t)
          : geral === "semPastas"
            ? t("Nenhuma pasta ainda")
            : geral === "semAtivas"
              ? t("Nenhuma pasta ativa")
              : geral === "esperando"
                ? tituloDaEspera(snapshot.esperando, t)
                : geral === "aguardando"
                  ? t("Aguardando a primeira sincronização")
                  : t("Tudo em dia");
  const subtitle = snapshot.paused
    ? snapshot.pauseUntil
      ? t("Retoma automaticamente às {hora}.", { hora: clock(snapshot.pauseUntil) })
      : t("Nada foi perdido: retome quando quiser.")
    : snapshot.running
      ? `${t(
          snapshot.jobs === 1 ? "{n} tarefa em andamento" : "{n} tarefas em andamento",
          { n: snapshot.jobs },
        )} · ${formatSpeed(snapshot.speed)}`
      : sincronizando
        ? t("Preparando a sincronização…")
        : geral === "erro"
          ? t("Veja o motivo em Pastas.")
          : geral === "semAtivas"
            ? t("Ative uma pasta em Pastas para sincronizar.")
            : geral === "esperando"
              ? explicacaoDaEspera(snapshot.esperando, t)
            : geral === "aguardando"
              ? t("Ela começa na próxima rodada, ou toque em Sincronizar agora.")
              : lastSync > 0
            ? t("Última verificação {tempo}", { tempo: relativeTime(lastSync) })
            : t("Adicione uma pasta para começar.");

  return (
    <div>
      <section className={`hero ${heroClass}`}>
        <div className="hero-top">
          <div className="hero-icon">
            <Icon
              name={
                snapshot.paused
                  ? "pause"
                  : sincronizando
                    ? "refresh"
                    : geral === "erro"
                      ? "alert"
                      : geral === "emDia"
                        ? "check"
                        : geral === "aguardando" || geral === "esperando"
                          ? "clock"
                          : "folder"
              }
              size={22}
              className={sincronizando ? "spin" : undefined}
            />
          </div>
          <div>
            <h2>{title}</h2>
            <div className="hero-sub">{subtitle}</div>
          </div>
          <div className="hero-actions">
            {geral === "erro" ? (
              <button className="btn light" onClick={onOpenFolders}>
                <Icon name="alert" size={16} />
                {t("Ver o problema")}
              </button>
            ) : null}
            {!sincronizando && !snapshot.paused ? (
              <button
                className={geral === "erro" ? "btn on-hero" : "btn light"}
                onClick={onSyncAll}
                disabled={enabled.length === 0}
              >
                <Icon name="refresh" size={16} />
                {t("Sincronizar agora")}
              </button>
            ) : null}
            <button className="btn on-hero" onClick={onTogglePause}>
              <Icon name={snapshot.paused ? "play" : "pause"} size={15} />
              {snapshot.paused ? t("Retomar") : t("Pausar tudo")}
            </button>
            {!snapshot.paused && onPauseFor ? (
              <MenuAcoes
                rotulo={t("Pausar por tempo")}
                classe="btn on-hero"
                conteudo={
                  <>
                    {t("Pausar por…")}
                    <Icon name="chevron-down" size={14} />
                  </>
                }
                itens={[
                  { rotulo: t("15 min"), aoEscolher: () => onPauseFor(15) },
                  { rotulo: t("1 hora"), aoEscolher: () => onPauseFor(60) },
                  {
                    rotulo: t("Até amanhã"),
                    aoEscolher: () => {
                      const now = new Date();
                      const tomorrow = new Date(now);
                      tomorrow.setDate(now.getDate() + 1);
                      tomorrow.setHours(8, 0, 0, 0);
                      onPauseFor(
                        Math.max(1, Math.round((tomorrow.getTime() - now.getTime()) / 60_000)),
                      );
                    },
                  },
                ]}
              />
            ) : null}
          </div>
        </div>

        <div className="hero-stats">
          {snapshot.running ? (
            <>
              <div>
                <div className="hero-stat-label">{t("Velocidade")}</div>
                <div className="hero-stat-value">{formatSpeed(snapshot.speed)}</div>
              </div>
              <div>
                <div className="hero-stat-label">{t("Transferido")}</div>
                <div className="hero-stat-value">{formatBytes(snapshot.bytes)}</div>
              </div>
            </>
          ) : null}
          <div>
            <div className="hero-stat-label">{t("Pastas ativas")}</div>
            <div className="hero-stat-value">
              {t("{a} de {b}", { a: enabled.length, b: profiles.length })}
            </div>
          </div>
        </div>

        {snapshot.running ? (
          <div className="hero-bar">
            <div
              className={`hero-track ${totalConhecido && percent > 0 ? "" : "indeterminate"}`}
              role="progressbar"
              aria-label={t("Progresso da sincronização")}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={totalConhecido ? percent : undefined}
              aria-valuetext={totalConhecido ? `${percent}%` : t("Calculando o total…")}
            >
              <span
                className={totalConhecido && percent > 0 ? "active" : undefined}
                style={fracao(percent)}
              />
            </div>
            <span className="hero-percent">
              {totalConhecido ? `${percent}%` : t("Calculando o total…")}
            </span>
          </div>
        ) : null}
      </section>

      <div className="dashboard-grid">
        <div className="stack">
          {snapshot.running || pending.length > 0 ? (
          <section className="card">
            <div className="card-head">
              <h2>{t("Na fila")}</h2>
              <span className="spacer" />
              {snapshot.running ? (
                <span className="muted" style={{ fontSize: "var(--fs-sm)" }}>
                  {totalConhecido
                    ? t("{a} de {b}", {
                        a: formatBytes(snapshot.bytes),
                        b: formatBytes(snapshot.totalBytes),
                      })
                    : formatBytes(snapshot.bytes)}
                </span>
              ) : null}
            </div>
            <div className="card-body">
              {pending.length === 0 ? (
                <div className="empty" style={{ padding: "26px 12px" }}>
                  <div className="empty-art">
                    <Icon
                      name={snapshot.running ? "refresh" : "check"}
                      size={26}
                      className={snapshot.running ? "spin" : undefined}
                    />
                  </div>
                  <h3>
                    {snapshot.running
                      ? t("Verificando alterações…")
                      : t("Nada para transferir")}
                  </h3>
                  <p>
                    {snapshot.paused
                      ? t("A sincronização está pausada.")
                      : snapshot.running
                        ? t("Comparando arquivos locais e da nuvem.")
                        : t("Todas as pastas ativas estão atualizadas.")}
                  </p>
                  {enabled.length > 0 && !snapshot.running ? (
                    <button className="btn sm ghost" onClick={onSyncAll}>
                      <Icon name="refresh" size={14} />
                      {t("Verificar novamente")}
                    </button>
                  ) : null}
                </div>
              ) : (
                pending.map((transfer) => (
                  <div className="transfer" key={transfer.name}>
                    <div className="transfer-icon active">
                      <Icon name="upload" size={16} />
                    </div>
                    <div style={{ minWidth: 0 }}>
                      <div className="transfer-name" title={transfer.name}>
                        {transfer.name}
                      </div>
                      <div className="transfer-meta">
                        <span>
                          {t("{a} de {b}", {
                            a: formatBytes(transfer.bytes),
                            b: formatBytes(transfer.size),
                          })}
                        </span>
                        <span>·</span>
                        <span>{formatSpeed(transfer.speed)}</span>
                        <span>·</span>
                        <span>{t("faltam {tempo}", { tempo: formatEta(transfer.eta) })}</span>
                      </div>
                      <div className="progress" style={{ marginTop: 7 }}>
                        <span className="active" style={fracao(Math.round(transfer.percent))} />
                      </div>
                    </div>
                    <div className="transfer-percent">{Math.round(transfer.percent)}%</div>
                  </div>
                ))
              )}
            </div>
          </section>
          ) : null}

          <section className="card">
            <div className="card-head">
              <h2>{t("Atividade recente")}</h2>
              <span className="spacer" />
              <button className="link" onClick={onOpenActivity}>
                {t("Ver tudo")}
              </button>
            </div>
            <div className="card-body" style={{ paddingTop: 6 }}>
              {activity.length === 0 ? (
                <p className="muted" style={{ fontSize: "var(--fs-md)", padding: "10px 0" }}>
                  {t("Nada por aqui ainda.")}
                </p>
              ) : (
                <div className="mini-activity">
                  {activity.slice(0, 4).map((entry) => (
                    <div className="mini-row" key={entry.id}>
                      <div className={`feed-icon ${entry.kind}`} style={{ width: 28, height: 28 }}>
                        <Icon name={activityIcon(entry.kind)} size={14} />
                      </div>
                      <div style={{ minWidth: 0 }}>
                        <div className="mini-title">{t(entry.title)}</div>
                        <div className="mini-detail">{t(entry.detail)}</div>
                        {entry.files && entry.files.length > 0 ? (
                          <div className="mini-files">{resumoTexto(entry.files, entry.filesOmitted)}</div>
                        ) : null}
                      </div>
                      <div className="mini-time">{relativeTime(entry.at)}</div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </section>

          {volume ? <VolumePorDia historico={volume} /> : null}
        </div>

        <div className="stack">
          <section className="card">
            <div className="card-head">
              <h2>{t("Contas")}</h2>
              <span className="spacer" />
              <button className="link" onClick={onAddAccount}>
                {t("Adicionar")}
              </button>
            </div>
            <div className="card-body" style={{ paddingTop: 8 }}>
              <div className="accounts">
                {accounts.map((account) => {
                  const linked = profiles.filter((profile) => profile.account === account.name);
                  const failing = linked.some((profile) => profile.lastError);
                  const cota = usage.find((item) => item.account === account.name);
                  return (
                    <div className="account-block" key={account.name}>
                      <div className="account">
                        <div className={`provider ${account.provider}`}>
                          <Icon
                            name={
                              account.provider === "drive" ||
                              account.provider === "onedrive" ||
                              account.provider === "dropbox" ||
                              account.provider === "nextcloud"
                                ? account.provider
                                : "cloud"
                            }
                            size={18}
                          />
                        </div>
                        <div style={{ minWidth: 0 }}>
                          <div className="account-name">{account.name}</div>
                          <div className="account-meta">
                            {emails[account.name] ?? account.label} ·{" "}
                            {linked.length === 1
                              ? t("1 pasta")
                              : t("{n} pastas", { n: linked.length })}
                          </div>
                        </div>
                        <div className="account-end">
                          {/* Conta em dia: só um ponto, com a dica "Conectada" no
                              hover e no foco. A exceção ganha texto e fica sempre visível. */}
                          {failing || linked.length === 0 ? (
                            <div className="account-status">
                              <span className={`dot ${failing ? "danger" : ""}`} />
                              {failing ? t("atenção") : t("sem pasta")}
                            </div>
                          ) : (
                            <span
                              className="dot-tip"
                              tabIndex={0}
                              role="img"
                              aria-label={t("Conectada")}
                            >
                              <span className="dot ok" />
                              <span className="dot-tip-text" aria-hidden="true">
                                {t("Conectada")}
                              </span>
                            </span>
                          )}
                          <button
                            className="tiny-btn account-remove"
                            title={t("Remover conta")}
                            aria-label={t("Remover a conta {nome}", { nome: account.name })}
                            onClick={() => setRemovendo(account)}
                          >
                            <Icon name="trash" size={14} />
                          </button>
                        </div>
                      </div>
                      {cota ? (
                        <CotaDaConta item={cota} onRefresh={onRefreshUsage} lendo={usageLendo} />
                      ) : null}
                    </div>
                  );
                })}
                {accounts.length > 0 && usage.length === 0 ? (
                  <p className="muted account-quota-note">
                    {usageErro ? t("Não foi possível ler a cota.") : t("Lendo a cota…")}
                    {usageErro ? (
                      <>
                        {" "}
                        <button className="link" onClick={onRefreshUsage}>
                          {t("Tentar de novo")}
                        </button>
                      </>
                    ) : null}
                  </p>
                ) : null}
                {accounts.length === 0 ? (
                  <div className="empty" style={{ padding: "20px 8px" }}>
                    <div className="empty-art">
                      <Icon name="cloud" size={24} />
                    </div>
                    <h3>{t("Nenhuma conta ainda")}</h3>
                    <p>{t("Conecte Google Drive, OneDrive, Dropbox ou Nextcloud para começar.")}</p>
                    <button className="btn sm primary" onClick={onAddAccount}>
                      <Icon name="plus" size={14} />
                      {t("Conectar conta")}
                    </button>
                  </div>
                ) : null}
              </div>
            </div>
          </section>

          <section className="card">
            <div className="card-head">
              <h2>{t("Pastas")}</h2>
              <span className="spacer" />
              <button className="link" onClick={onOpenFolders}>
                {t("Gerenciar")}
              </button>
            </div>
            <div className="card-body" style={{ paddingTop: 6 }}>
              {enabled.length === 0 ? (
                <p className="muted" style={{ fontSize: "var(--fs-md)", padding: "8px 0" }}>
                  {t("Nenhuma pasta ativa.")}
                </p>
              ) : (
                enabled.slice(0, 5).map((profile) => (
                  <div className="mini-row" key={profile.id}>
                    <div className="file-ico dir" style={{ width: 28, height: 28 }}>
                      <Icon name="folder" size={14} />
                    </div>
                    <div style={{ minWidth: 0 }}>
                      <div className="mini-title" title={`${profile.account}:${profile.remotePath}`}>
                        {profile.remotePath || profile.account}
                      </div>
                      <div className="mini-detail">{profile.localPath}</div>
                      {eBackup(profile) ? <ModoDaPasta profile={profile} /> : null}
                    </div>
                    <div
                      style={{
                        marginLeft: "auto",
                        display: "flex",
                        alignItems: "center",
                        gap: 8,
                        flex: "none",
                        whiteSpace: "nowrap",
                      }}
                    >
                      <SeloDaPasta
                        backup={eBackup(profile)}
                        estado={estadoDaPasta(
                          profile,
                          snapshot.runningProfiles,
                          snapshot.queuedProfiles,
                          esperaDaPasta(snapshot, profile.id),
                        )}
                        esperando={snapshot.esperando}
                        dicaNaFila={dicaDaFila(profiles, snapshot.runningProfiles, t)}
                      />
                      <button
                        className="tiny-btn"
                        onClick={() => onSyncProfile(profile.id)}
                        title={eBackup(profile) ? t("Fazer backup agora") : t("Sincronizar esta pasta")}
                        aria-label={t(eBackup(profile) ? "Fazer backup de {pasta}" : "Sincronizar {pasta}", {
                          pasta: profile.remotePath || profile.account,
                        })}
                      >
                        <Icon name="refresh" size={14} />
                      </button>
                    </div>
                  </div>
                ))
              )}
            </div>
          </section>
        </div>
      </div>

      {removendo ? (
        <Modal
          title={t("Remover {nome}?", { nome: removendo.name })}
          onClose={() => setRemovendo(null)}
          footer={
            removendo &&
            profiles.some((profile) => profile.account === removendo.name) ? (
              <button
                className="btn primary"
                onClick={() => {
                  setRemovendo(null);
                  onOpenFolders();
                }}
              >
                {t("Abrir Pastas")}
              </button>
            ) : (
              <>
                <button className="btn ghost" onClick={() => setRemovendo(null)}>
                  {t("Cancelar")}
                </button>
                <button
                  className="btn danger"
                  onClick={() => {
                    void onDeleteAccount(removendo.name);
                    setRemovendo(null);
                  }}
                >
                  {t("Remover conta")}
                </button>
              </>
            )
          }
        >
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {t(
              "O BrisaSync apaga o acesso a esta conta neste computador. Nenhum arquivo é apagado, nem na nuvem nem no disco.",
            )}
          </p>
          {profiles.some((profile) => profile.account === removendo.name) ? (
            <p style={{ fontSize: "var(--fs-md)", color: "var(--warn-ink)", marginTop: 10 }}>
              {t(
                "Esta conta ainda tem pasta configurada. Remova a pasta antes para não deixar um par de sincronização apontando para uma conta que não existe.",
              )}
            </p>
          ) : (
            <p style={{ fontSize: "var(--fs-md)", color: "var(--muted)", marginTop: 10 }}>
              {t(
                "Para voltar depois, é só conectar de novo (o navegador abre para a autorização).",
              )}
            </p>
          )}
          <p style={{ fontSize: "var(--fs-md)", color: "var(--warn-ink)", marginTop: 10 }}>
            {t(
              "Outros programas deste computador que usam a conexão “{nome}” também deixam de funcionar.",
              { nome: removendo.name },
            )}
          </p>
        </Modal>
      ) : null}
    </div>
  );
}

/// Preenchimento das barras: a CSS anima `transform: scaleX`, que não força
/// novo layout a cada quadro como `width` forçaria.
function fracao(percent: number): CSSProperties {
  return { "--p": Math.max(0, Math.min(100, percent)) / 100 } as CSSProperties;
}

export function CotaDaConta({
  item,
  onRefresh,
  lendo = false,
}: {
  item: AccountUsage;
  onRefresh: () => void;
  lendo?: boolean;
}) {
  const t = useT();
  // Para baixo, como na notificação; multiplica antes para não perder 1% na divisão.
  const percent =
    item.total && item.used ? Math.min(100, Math.floor((item.used * 100) / item.total)) : 0;
  const temNumeros = item.total !== null && item.used !== null;
  // Cota ilimitada (Nextcloud, Workspace): o provedor informa o usado, mas não o total.
  const soUsado = item.total === null && item.used !== null;
  const nivel = item.nivel === "alta" || item.nivel === "critica" ? item.nivel : null;
  return (
    <div className="account-quota">
      {soUsado ? null : (
        <div className={nivel ? `progress ${nivel}` : "progress"}>
          <span style={fracao(percent)} />
        </div>
      )}
      {nivel ? (
        <div className={`quota-aviso ${nivel}`}>
          {nivel === "critica" ? t("Nuvem praticamente cheia") : t("Nuvem quase cheia")}
        </div>
      ) : null}
      <div className="quota-foot">
        <span>
          {temNumeros
            ? t("{a} de {b}", { a: formatBytes(item.used!), b: formatBytes(item.total!) })
            : soUsado
              ? t("{a} usados", { a: formatBytes(item.used!) })
              : item.error
              ? t("não consegui ler agora")
              : // O backend só devolve o registro depois de ler a cota: sem
                // números e sem erro, o provedor não informou o uso.
                t("uso não informado")}
        </span>
        {item.error ? (
          item.stale ? (
            // A leitura falhou, mas o número anterior continua valendo.
            <span className="badge warn" title={item.error}>
              {t("desatualizada")}
            </span>
          ) : (
            <button className="link" title={item.error} onClick={onRefresh}>
              {t("tentar de novo")}
            </button>
          )
        ) : temNumeros ? (
          <span>{t("{n}% usado", { n: percent })}</span>
        ) : null}
        <button
          className="tiny-btn quota-reler"
          title={t("Atualizar o espaço usado")}
          aria-label={t("Atualizar o espaço usado")}
          aria-disabled={lendo}
          onClick={lendo ? undefined : onRefresh}
        >
          <Icon name="refresh" size={12} className={lendo ? "spin" : undefined} />
        </button>
      </div>
    </div>
  );
}

function SeloDaPasta({
  estado,
  esperando,
  backup,
  dicaNaFila,
}: {
  estado: ReturnType<typeof estadoDaPasta>;
  esperando: Snapshot["esperando"];
  backup: boolean;
  dicaNaFila: string;
}) {
  const t = useT();
  switch (estado) {
    case "sincronizando":
      return <span className="badge info">{backup ? t("fazendo backup") : t("sincronizando")}</span>;
    case "naFila":
      return (
        <span className="badge muted" title={dicaNaFila}>
          {t("na fila")}
        </span>
      );
    case "erro":
      return <span className="badge danger">{t("erro")}</span>;
    case "desativada":
      return <span className="badge muted">{t("desativada")}</span>;
    case "esperando":
      // Curto: o cartão é estreito, e o motivo já está no alto desta tela.
      return (
        <span className="badge muted" title={explicacaoDaEspera(esperando, t)}>
          {t("esperando")}
        </span>
      );
    case "primeira":
      return (
        <span className="badge muted">
          {backup ? t("primeiro backup") : t("primeira sincronização")}
        </span>
      );
    case "ressincronizar":
      return <span className="badge warn">{t("precisa ressincronizar")}</span>;
    default:
      return <span className="badge ok">{t("em dia")}</span>;
  }
}
