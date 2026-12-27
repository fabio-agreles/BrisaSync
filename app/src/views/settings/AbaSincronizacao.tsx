import { useEffect, useState } from "react";
import { Icon } from "../../components/Icons";
import { Modal } from "../../components/Modal";
import { locale, useT } from "../../lib/i18n";
import { MODELOS, aplicarModelo, estadoDoModelo, type Modelo } from "../../lib/modelosDeFiltro";
import { api } from "../../lib/bridge";
import { horaDoDia } from "../../lib/condicoes";
import { erroDoProxy } from "../../lib/proxy";
import type { MudancaNosAjustes, Settings as SettingsModel } from "../../lib/types";

const TEXTO_DOS_MODELOS: Record<Modelo["id"], { nome: string; descricao: string }> = {
  temporarios: {
    nome: "Temporários",
    descricao:
      "Arquivos passageiros, downloads pela metade e arquivos que o sistema cria nas pastas.",
  },
  programacao: {
    nome: "Programação",
    descricao: "Histórico do Git, bibliotecas baixadas e arquivos de apoio das ferramentas.",
  },
  office: {
    nome: "Office",
    descricao:
      "Arquivos de trava que o Office e o LibreOffice criam enquanto um documento está aberto.",
  },
};

const HORARIO_SUGERIDO = { janelaInicio: 22 * 60, janelaFim: 6 * 60 };
const MEIAS_HORAS = Array.from({ length: 48 }, (_, n) => n * 30);
const LIMITES_DA_BATERIA = [20, 30, 50, 80];

/** As opções da tela e, se for outro, o valor que já está gravado. */
const comOAtual = (opcoes: number[], atual: number | null) =>
  atual === null || opcoes.includes(atual)
    ? opcoes
    : [...opcoes, atual].sort((a, b) => a - b);

/** Cartão das condições: valem só para o que o app faz sozinho. */
function QuandoSincronizarSozinho({
  settings,
  onUpdate,
}: {
  settings: SettingsModel;
  onUpdate: (mudanca: MudancaNosAjustes) => Promise<boolean> | void;
}) {
  const t = useT();
  // `null` = ainda perguntando ao sistema.
  const [sabeDaRede, setSabeDaRede] = useState<boolean | null>(null);
  useEffect(() => {
    let vale = true;
    api
      .meteredSupported()
      .catch(() => false)
      .then((sabe) => vale && setSabeDaRede(sabe));
    return () => {
      vale = false;
    };
  }, []);

  const { janelaInicio, janelaFim, pausarNaBateria, pausarEmRedeLimitada } = settings;
  const comHorario = janelaInicio !== null && janelaFim !== null;
  const horario = (campo: "janelaInicio" | "janelaFim", valor: number, nome: string) => (
    <select
      className="select"
      aria-label={nome}
      value={valor}
      onChange={(event) => onUpdate({ [campo]: Number(event.target.value) })}
    >
      {comOAtual(MEIAS_HORAS, valor).map((minutos) => (
        <option key={minutos} value={minutos}>
          {horaDoDia(minutos, locale())}
        </option>
      ))}
    </select>
  );

  return (
    <section className="card">
      <div className="card-head">
        <h2>{t("Quando sincronizar sozinho")}</h2>
      </div>
      <div className="card-body" style={{ paddingTop: 8 }}>
        <div className="row-desc" style={{ marginBottom: 12 }}>
          {t(
            "Vale só para o que o BrisaSync faz sozinho: “Sincronizar agora” funciona sempre. O que mudar durante a espera é sincronizado depois.",
          )}
        </div>
        <div className="row">
          <div className="row-text">
            <div className="row-title">{t("Só neste horário")}</div>
            <div className="row-desc">
              {t("Começa e termina na hora deste computador. Pode passar da meia-noite.")}
              {comHorario && janelaInicio === janelaFim
                ? ` ${t("Com os dois horários iguais, sincroniza o dia todo.")}`
                : null}
            </div>
          </div>
          <div className="row-control">
            {comHorario ? (
              <>
                {horario("janelaInicio", janelaInicio, t("Início do horário"))}
                <span className="muted">{t("até")}</span>
                {horario("janelaFim", janelaFim, t("Fim do horário"))}
              </>
            ) : null}
            <button
              className={`switch ${comHorario ? "on" : ""}`}
              role="switch"
              aria-checked={comHorario}
              aria-label={t("Só neste horário")}
              onClick={() =>
                onUpdate(comHorario ? { janelaInicio: null, janelaFim: null } : HORARIO_SUGERIDO)
              }
            />
          </div>
        </div>

        <div className="row">
          <div className="row-text">
            <div className="row-title">{t("Esperar a tomada com pouca bateria")}</div>
            <div className="row-desc">
              {t("Na tomada, ou num computador sem bateria, nunca espera.")}
            </div>
          </div>
          <div className="row-control">
            <select
              className="select"
              aria-label={t("Esperar a tomada com pouca bateria")}
              value={pausarNaBateria ?? ""}
              onChange={(event) =>
                onUpdate({
                  pausarNaBateria: event.target.value === "" ? null : Number(event.target.value),
                })
              }
            >
              <option value="">{t("Desligado")}</option>
              {comOAtual(LIMITES_DA_BATERIA, pausarNaBateria).map((limite) => (
                <option key={limite} value={limite}>
                  {t("Abaixo de {n}%", { n: limite })}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div className="row">
          <div className="row-text">
            <div className="row-title">{t("Esperar em rede limitada")}</div>
            <div className="row-desc">
              {sabeDaRede === false
                ? t("Este sistema não informa ao BrisaSync quando a rede é limitada.")
                : t(
                    "Para o celular usado como internet e outras redes que o sistema marca como limitadas.",
                  )}
            </div>
          </div>
          {/* Ligada, dá para desligar mesmo que o sistema não tenha respondido. */}
          {sabeDaRede || pausarEmRedeLimitada ? (
            <div className="row-control">
              <button
                className={`switch ${pausarEmRedeLimitada ? "on" : ""}`}
                role="switch"
                aria-checked={pausarEmRedeLimitada}
                aria-label={t("Esperar em rede limitada")}
                onClick={() => onUpdate({ pausarEmRedeLimitada: !pausarEmRedeLimitada })}
              />
            </div>
          ) : null}
        </div>
      </div>
    </section>
  );
}

/** Aba de Ajustes: Sincronização automática, intervalo, banda, regras de ignorar e proxy. */
export function AbaSincronizacao({
  settings,
  onUpdate,
  notify,
}: {
  settings: SettingsModel;
  onUpdate: (mudanca: MudancaNosAjustes) => Promise<boolean> | void;
  notify: (message: string, kind?: "info" | "ok" | "error") => void;
}) {
  const t = useT();
  const [up, setUp] = useState(settings.bandwidthUp);
  const [down, setDown] = useState(settings.bandwidthDown);
  const [newRule, setNewRule] = useState("");
  const [proxy, setProxy] = useState(settings.proxy);
  // Modelo esperando a confirmação: mudar as regras faz tudo ser conferido de novo.
  const [pedido, setPedido] = useState<{ modelo: Modelo; ligar: boolean } | null>(null);

  useEffect(() => {
    setProxy(settings.proxy);
  }, [settings.proxy]);

  // Gravadas por uma versão que não as recusava.
  const [regrasRuins, setRegrasRuins] = useState<string[]>([]);
  useEffect(() => {
    let vale = true;
    api
      .brokenRules()
      .then((regras) => vale && setRegrasRuins(regras))
      .catch(() => undefined);
    return () => {
      vale = false;
    };
  }, [settings.ignoreRules]);
  // A lista da tela manda: uma regra já apagada não é mais problema.
  const ruins = settings.ignoreRules.filter((regra) => regrasRuins.includes(regra));

  const erroProxy = erroDoProxy(proxy);
  const maisEmUso =
    settings.janelaInicio !== null ||
    settings.pausarNaBateria !== null ||
    settings.pausarEmRedeLimitada ||
    [settings.bandwidthUp, settings.bandwidthDown, settings.proxy].some((valor) => valor.trim()) ||
    erroProxy !== null;
  // Abre quando algo passa a valer (os ajustes chegam depois da tela); fechar é da pessoa.
  const [maisAberto, setMaisAberto] = useState(maisEmUso);
  useEffect(() => {
    if (maisEmUso) setMaisAberto(true);
  }, [maisEmUso]);
  const salvarProxy = () => {
    if (erroProxy) return;
    // O aviso só vale depois que o backend aceitou o proxy.
    void Promise.resolve(onUpdate({ proxy: proxy.trim() })).then((salvou) => {
      if (salvou === false) return;
      notify(
        proxy.trim()
          ? t("Proxy salvo. Vale para as próximas sincronizações.")
          : t("Proxy removido: o BrisaSync usa o do sistema."),
        "ok",
      );
    });
  };

  useEffect(() => {
    setUp(settings.bandwidthUp);
    setDown(settings.bandwidthDown);
  }, [settings.bandwidthUp, settings.bandwidthDown]);

  // Sobre a lista mais recente, na vez da gravação: calculada sobre a da tela,
  // a segunda de duas mudanças seguidas desfaria a primeira.
  const mudarRegras = (mudar: (regras: string[]) => string[]) =>
    onUpdate((atuais) => ({ ignoreRules: mudar(atuais.ignoreRules) }));

  const addRule = () => {
    const rule = newRule.trim();
    if (!rule) return;
    if (settings.ignoreRules.includes(rule)) {
      notify(t("Essa regra já existe."), "info");
      return;
    }
    mudarRegras((regras) => (regras.includes(rule) ? regras : [...regras, rule]));
    setNewRule("");
  };

  const confirmarModelo = () => {
    if (!pedido) return;
    const { modelo, ligar } = pedido;
    mudarRegras((regras) => aplicarModelo(regras, modelo, ligar));
    setPedido(null);
  };

  return (
    <>
      {/* Sincronização automática e intervalo */}
      <section className="card">
        <div className="card-head">
          <h2>{t("Sincronização")}</h2>
        </div>
        <div className="card-body" style={{ paddingTop: 8 }}>
          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Sincronizar sozinho")}</div>
              <div className="row-desc">
                {t(
                  "Verifica as pastas e envia mudanças locais sem você pedir. Reage a arquivos novos em segundos e confere a nuvem no intervalo escolhido.",
                )}
              </div>
            </div>
            <div className="row-control">
              <button
                className={`switch ${settings.autoSync ? "on" : ""}`}
                role="switch"
                aria-checked={settings.autoSync}
                aria-label={t("Sincronizar automaticamente")}
                onClick={() => onUpdate({ autoSync: !settings.autoSync })}
              />
            </div>
          </div>

          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Conferir a nuvem a cada")}</div>
              <div className="row-desc">
                {t(
                  "Mudanças locais entram na hora; este intervalo pega o que mudou do outro lado.",
                )}
              </div>
            </div>
            <div className="row-control">
              <select
                className="select"
                aria-label={t("Intervalo da sincronização automática")}
                value={settings.syncIntervalMin}
                disabled={!settings.autoSync}
                onChange={(event) =>
                  onUpdate({ syncIntervalMin: Number(event.target.value) })
                }
              >
                <option value={1}>{t("1 minuto")}</option>
                <option value={5}>{t("5 minutos")}</option>
                <option value={15}>{t("15 minutos")}</option>
                <option value={30}>{t("30 minutos")}</option>
                <option value={60}>{t("1 hora")}</option>
              </select>
            </div>
          </div>

          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Perguntar antes de apagar muitos arquivos")}</div>
              <div className="row-desc">
                {t(
                  "Para e pergunta antes de apagar mais que isto ou mais da metade da pasta. Em pastas muito grandes, só a partir de 1% dos arquivos.",
                )}
              </div>
            </div>
            <div className="row-control">
              <select
                className="select"
                aria-label={t("Limite de exclusões de uma vez")}
                value={settings.maxExclusoes}
                onChange={(event) =>
                  onUpdate({ maxExclusoes: Number(event.target.value) })
                }
              >
                <option value={100}>{t("100 arquivos")}</option>
                <option value={500}>{t("500 arquivos")}</option>
                <option value={1000}>{t("1000 arquivos")}</option>
                <option value={0}>{t("Só se passar da metade")}</option>
              </select>
            </div>
          </div>

          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Tentar de novo sozinho")}</div>
              <div className="row-desc">
                {t(
                  "Repete a sincronização até 3 vezes (15 s, 60 s, 180 s) quando a falha parece ser de rede ou de limite do provedor.",
                )}
              </div>
            </div>
            <div className="row-control">
              <button
                className={`switch ${settings.autoRetry ? "on" : ""}`}
                role="switch"
                aria-checked={settings.autoRetry}
                aria-label={t("Repetir falhas transitórias")}
                onClick={() => onUpdate({ autoRetry: !settings.autoRetry })}
              />
            </div>
          </div>

          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Em caso de conflito")}</div>
              <div className="row-desc">
                {t("O que fazer quando o mesmo arquivo muda nos dois lados. Não vale para pastas de backup.")}
              </div>
            </div>
            <div className="row-control">
              {(
                [
                  ["ask", "Perguntar"],
                  ["newer", "Mais recente"],
                  ["remote", "Nuvem"],
                  ["local", "Local"],
                ] as const
              ).map(([value, label]) => (
                <button
                  key={value}
                  className={`chip ${(settings.conflictPolicy ?? "ask") === value ? "active" : ""}`}
                  aria-pressed={(settings.conflictPolicy ?? "ask") === value}
                  onClick={() => onUpdate({ conflictPolicy: value })}
                >
                  {t(label)}
                </button>
              ))}
            </div>
          </div>
        </div>
      </section>
      {/* Regras de ignorar */}
      <section className="card">
        <div className="card-head">
          <h2>{t("Regras de ignorar")}</h2>
        </div>
        <div className="card-body" style={{ paddingTop: 8 }}>
          {/* Embaixo, o mesmo espaço que uma `.row` deixa antes da linha seguinte. */}
          <div className="row-desc" style={{ marginBottom: 12 }}>
            {t(
              "Valem para todas as pastas. Ao mudar as regras, a próxima sincronização de cada pasta confere tudo de novo — pode demorar mais que o normal.",
            )}
          </div>
          {MODELOS.map((modelo) => {
            const estado = estadoDoModelo(settings.ignoreRules, modelo);
            const { nome, descricao } = TEXTO_DOS_MODELOS[modelo.id];
            const idDescricao = `modelo-${modelo.id}`;
            return (
              <div className="row" key={modelo.id}>
                <div className="row-text">
                  <div className="row-title">{t(nome)}</div>
                  <div className="row-desc" id={idDescricao}>
                    {t(descricao)}
                    {estado === "algumas"
                      ? ` ${t("Algumas destas regras já estão na lista.")}`
                      : null}
                  </div>
                </div>
                <div className="row-control">
                  <button
                    className={`switch ${estado === "todas" ? "on" : ""}`}
                    role="switch"
                    aria-checked={estado === "todas"}
                    aria-label={t("Modelo {nome}", { nome: t(nome) })}
                    aria-describedby={idDescricao}
                    onClick={() => setPedido({ modelo, ligar: estado !== "todas" })}
                  />
                </div>
              </div>
            );
          })}
          {ruins.length > 0 ? (
            <div className="banner danger" id="regras-ruins" style={{ marginTop: 10 }}>
              <Icon name="alert" size={16} />
              <span>
                {ruins.length === 1
                  ? t("Esta regra pode impedir a sincronização de todas as pastas. Apague-a: {regras}", {
                      regras: ruins.join(", "),
                    })
                  : t(
                      "Cada uma destas regras pode impedir a sincronização de todas as pastas. Apague-as: {regras}",
                      { regras: ruins.join(", ") },
                    )}
              </span>
            </div>
          ) : null}
          <div className="rules">
            {settings.ignoreRules.map((rule) => (
              <span className={`rule ${ruins.includes(rule) ? "ruim" : ""}`} key={rule}>
                {rule}
                <button
                  aria-label={t("Remover regra {regra}", { regra: rule })}
                  aria-describedby={ruins.includes(rule) ? "regras-ruins" : undefined}
                  onClick={() => mudarRegras((regras) => regras.filter((item) => item !== rule))}
                >
                  <Icon name="x" size={11} />
                </button>
              </span>
            ))}
          </div>
          <div style={{ display: "flex", gap: 8, marginTop: 10 }}>
            <input
              className="input"
              value={newRule}
              placeholder={t("nova regra, ex.: *.iso")}
              onChange={(event) => setNewRule(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") addRule();
              }}
              aria-label={t("Nova regra de ignorar")}
            />
            <button className="btn sm ghost" onClick={addRule} aria-label={t("Adicionar regra")}>
              <Icon name="plus" size={14} />
            </button>
          </div>
        </div>
      </section>
      {pedido ? (
        <Modal
          title={t(pedido.ligar ? "Ligar o modelo {nome}?" : "Desligar o modelo {nome}?", {
            nome: t(TEXTO_DOS_MODELOS[pedido.modelo.id].nome),
          })}
          onClose={() => setPedido(null)}
          footer={
            <>
              <button className="btn ghost" onClick={() => setPedido(null)}>
                {t("Cancelar")}
              </button>
              <button className="btn primary" onClick={confirmarModelo}>
                {pedido.ligar ? t("Ligar modelo") : t("Desligar modelo")}
              </button>
            </>
          }
        >
          <p>
            {pedido.ligar
              ? t("Estas regras entram na lista: {regras}", {
                  regras: pedido.modelo.regras
                    .filter((regra) => !settings.ignoreRules.includes(regra))
                    .join(", "),
                })
              : t("Estas regras saem da lista: {regras}", {
                  regras: pedido.modelo.regras.join(", "),
                })}
          </p>
          <p>
            {pedido.ligar
              ? t(
                  "O que já está na nuvem continua lá, mas o que as regras deixam de fora para de ser atualizado.",
                )
              : t("Os arquivos que estas regras deixavam de fora voltam a ser sincronizados.")}{" "}
            {t(
              "Na próxima sincronização, cada pasta confere tudo de novo — pode demorar mais que o normal.",
            )}
          </p>
        </Modal>
      ) : null}
      {/* O que a maioria não muda. Sem isso à vista, um ajuste ligado pareceria defeito:
          com qualquer um deles em uso, o grupo abre sozinho. */}
      <details
        className="mais-opcoes"
        open={maisAberto}
        onToggle={(event) => setMaisAberto(event.currentTarget.open)}
      >
        <summary>
          <Icon name="chevron-right" size={15} />
          <span>{t("Mais opções")}</span>
          <span className="muted">{t("Horário, bateria, rede limitada, banda e proxy")}</span>
        </summary>
        <div className="settings-grid">
          <QuandoSincronizarSozinho settings={settings} onUpdate={onUpdate} />
          <section className="card">
            <div className="card-head">
              <h2>{t("Banda")}</h2>
            </div>
            <div className="card-body" style={{ paddingTop: 8 }}>
              <div className="row">
                <div className="row-text">
                  <div className="row-title">{t("Limite de envio")}</div>
                  <div className="row-desc">{t("Vazio = sem limite. Ex.: 5M, 800k.")}</div>
                </div>
                <div className="row-control">
                  <input
                    className="input sm"
                    value={up}
                    placeholder="∞"
                    onChange={(event) => setUp(event.target.value)}
                    aria-label={t("Limite de envio")}
                  />
                </div>
              </div>
              <div className="row">
                <div className="row-text">
                  <div className="row-title">{t("Limite de download")}</div>
                  <div className="row-desc">{t("Aplicado na próxima sincronização.")}</div>
                </div>
                <div className="row-control">
                  <input
                    className="input sm"
                    value={down}
                    placeholder="∞"
                    onChange={(event) => setDown(event.target.value)}
                    aria-label={t("Limite de download")}
                  />
                </div>
              </div>
              <div style={{ display: "flex", justifyContent: "flex-end", paddingTop: 10 }}>
                <button
                  className="btn sm ghost"
                  onClick={() => {
                    // Só confirma depois que o backend aceitou: ele recusa limite
                    // inválido e o erro já aparece como aviso.
                    void Promise.resolve(
                      onUpdate({ bandwidthUp: up.trim(), bandwidthDown: down.trim() }),
                    ).then((salvou) => {
                      if (salvou) notify(t("Limites salvos."), "ok");
                    });
                  }}
                >
                  {t("Salvar limites")}
                </button>
              </div>
            </div>
          </section>
          <section className="card">
            <div className="card-head">
              <h2>{t("Rede")}</h2>
            </div>
            <div className="card-body" style={{ paddingTop: 8 }}>
              <div className="row">
                <div className="row-text">
                  <div className="row-title">{t("Proxy")}</div>
                  <div className="row-desc">
                    {t(
                      "Vazio = usa o proxy do sistema (HTTP_PROXY). Vale para a sincronização, a checagem da nuvem, o login e as atualizações. Ex.: http://proxy.empresa:3128",
                    )}
                  </div>
                </div>
                <div className="row-control">
                  <input
                    className="input"
                    value={proxy}
                    placeholder={t("do sistema")}
                    spellCheck={false}
                    autoComplete="off"
                    onChange={(event) => setProxy(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") salvarProxy();
                    }}
                    aria-label={t("Proxy")}
                    aria-invalid={erroProxy ? true : undefined}
                    aria-describedby={erroProxy ? "erro-proxy" : undefined}
                  />
                </div>
              </div>
              {erroProxy ? (
                <div id="erro-proxy" className="row-desc" role="alert" style={{ color: "var(--danger-ink)" }}>
                  {erroProxy === "esquema"
                    ? t("Use um proxy http:// ou https://.")
                    : t("Endereço de proxy inválido. Ex.: http://proxy.empresa:3128")}
                </div>
              ) : null}
              <div style={{ display: "flex", justifyContent: "flex-end", paddingTop: 10 }}>
                <button
                  className="btn sm ghost"
                  disabled={Boolean(erroProxy) || proxy.trim() === settings.proxy.trim()}
                  onClick={salvarProxy}
                >
                  {t("Salvar proxy")}
                </button>
              </div>
            </div>
          </section>
        </div>
      </details>
    </>
  );
}
