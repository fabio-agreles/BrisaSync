import { useState } from "react";
import { BETA, NOME, VERSAO } from "../../lib/marca";
import { Doacoes } from "../../components/Doacoes";
import { Icon } from "../../components/Icons";
import { api, errorMessage } from "../../lib/bridge";
import { useT } from "../../lib/i18n";
import type { Settings, UpdateInfo } from "../../lib/types";

/** Aba de Ajustes: Atualizações, doações e informações do app. */
export function AbaSobre({
  settings,
  atualizacao,
  onAtualizacao: setAtualizacao,
  onUpdate,
  notify,
}: {
  settings: Settings;
  /** Versão nova já achada (pela procura automática ou pelo botão Verificar). */
  atualizacao: UpdateInfo | null;
  onAtualizacao: (info: UpdateInfo | null) => void;
  onUpdate: (patch: Partial<Settings>) => Promise<boolean> | void;
  notify: (message: string, kind?: "info" | "ok" | "error") => void;
}) {
  const t = useT();
  const [procurandoAtualizacao, setProcurandoAtualizacao] = useState(false);
  const [baixandoAtualizacao, setBaixandoAtualizacao] = useState(false);

  return (
    <>
      {/* Apoie o projeto (Doações) e Sobre */}
      <section className="card">
        <div className="card-head">
          <h2>{t("Sobre")}</h2>
        </div>
        <div className="card-body" style={{ paddingTop: 8 }}>
          <div className="row">
            <div className="row-text">
              <div className="row-title">
                {NOME} {VERSAO}
                {BETA ? <span className="badge-beta">Beta</span> : null}
              </div>
              <div className="row-desc">
                {BETA
                  ? t("Versão de teste: pode ter falhas. Se algo der errado, conte em github.com/fabio-agreles/BrisaSync/issues.")
                  : "Tauri · React · rclone"}
              </div>
            </div>
            <div className="row-control">
              <span className="badge muted">app.brisasync.BrisaSync</span>
            </div>
          </div>
          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Atualizações")}</div>
              <div className="row-desc">
                {atualizacao
                  ? t("A versão {versao} já está publicada.", { versao: atualizacao.version })
                  : t("Consulta a última versão publicada no repositório do projeto.")}
              </div>
            </div>
            <div className="row-control">
              {atualizacao ? (
                atualizacao.assetUrl && atualizacao.assetName ? (
                  <button
                    className="btn sm primary"
                    disabled={baixandoAtualizacao}
                    onClick={() => {
                      setBaixandoAtualizacao(true);
                      void api
                        .installUpdate(atualizacao.assetUrl!, atualizacao.assetName!)
                        .then((caminho) => {
                          notify(t("Atualização baixada em {caminho}", { caminho }), "ok");
                        })
                        .catch((cause) => notify(errorMessage(cause), "error"))
                        .finally(() => setBaixandoAtualizacao(false));
                    }}
                  >
                    <Icon
                      name={baixandoAtualizacao ? "refresh" : "download"}
                      size={14}
                      className={baixandoAtualizacao ? "spin" : undefined}
                    />
                    {baixandoAtualizacao ? t("Baixando…") : t("Atualizar agora")}
                  </button>
                ) : (
                  <button
                    className="btn sm primary"
                    onClick={() => {
                      void api
                        .openUrl(atualizacao.url)
                        .catch((cause) => notify(errorMessage(cause), "error"));
                    }}
                  >
                    <Icon name="download" size={14} />
                    {t("Baixar")}
                  </button>
                )
              ) : null}
              <button
                className="btn sm ghost"
                disabled={procurandoAtualizacao}
                onClick={() => {
                  setProcurandoAtualizacao(true);
                  void api
                    .checkUpdate()
                    .then((info) => {
                      setAtualizacao(info);
                      notify(
                        info
                          ? t("A versão {versao} está disponível.", {
                              versao: info.version,
                            })
                          : t("Você está na versão mais nova."),
                        info ? "info" : "ok",
                      );
                    })
                    .catch((cause) => notify(errorMessage(cause), "error"))
                    .finally(() => setProcurandoAtualizacao(false));
                }}
              >
                <Icon name="refresh" size={14} />
                {procurandoAtualizacao ? t("Procurando…") : t("Verificar")}
              </button>
            </div>
          </div>
          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Procurar atualizações sozinho")}</div>
              <div className="row-desc">
                {settings.checkUpdates
                  ? t("Ao abrir e uma vez por dia, o app pergunta ao GitHub a última versão e avisa quando houver uma nova.")
                  : t("Desligado, o GitHub só é consultado quando você clica em Verificar.")}
              </div>
            </div>
            <div className="row-control">
              <button
                className={`switch ${settings.checkUpdates ? "on" : ""}`}
                role="switch"
                aria-checked={settings.checkUpdates}
                aria-label={t("Procurar atualizações sozinho")}
                onClick={() => onUpdate({ checkUpdates: !settings.checkUpdates })}
              />
            </div>
          </div>
          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Relatório de diagnóstico")}</div>
              <div className="row-desc">
                {t(
                  "Contas, pastas, ajustes e os últimos erros num arquivo de texto — sem senhas nem tokens. Útil ao abrir um problema no projeto.",
                )}
              </div>
            </div>
            <div className="row-control">
              <button
                className="btn sm ghost"
                onClick={() => {
                  void api
                    .saveDiagnostics()
                    .then((path) => notify(t("Relatório salvo em {caminho}", { caminho: path }), "ok"))
                    .catch((cause) => notify(errorMessage(cause), "error"));
                }}
              >
                <Icon name="file" size={14} />
                {t("Salvar")}
              </button>
            </div>
          </div>
          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Privacidade")}</div>
              <div className="row-desc">
                {t(
                  "Credenciais ficam na configuração local do rclone. O BrisaSync não envia dados para servidores próprios.",
                )}
              </div>
            </div>
          </div>
        </div>
      </section>
      <Doacoes notify={notify} />
    </>
  );
}
