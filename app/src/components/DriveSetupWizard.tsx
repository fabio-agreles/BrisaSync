import { useEffect, useRef, useState } from "react";
import { Icon } from "./Icons";
import { Modal } from "./Modal";
import { api, errorMessage, subscribe } from "../lib/bridge";
import { AJUDA_DO_GOOGLE, type DestinoDaAjuda } from "../lib/ajudaDoGoogle";
import { copiarTexto } from "./Doacoes";
import { useT } from "../lib/i18n";
import { Copiavel, EtapasGuia, LinkExterno } from "./GuiaOAuth";

type Modo = "personal" | "manual" | "avancado";
type Passo = "escolha" | "guia" | "credenciais" | "api" | "autorizar";

/** Conteúdo do evento `oauth://endereco` (`login_comum::EnderecoDoLogin`). */
interface EnderecoDoLogin {
  provedor: string;
  url: string;
  abriu: boolean;
}

interface Credenciais {
  clientId: string;
  clientSecret: string;
  projectId: string;
}

/** Valida e extrai client_id/client_secret de um JSON de credenciais do Google. */
export function parseGoogleCredentialsJson(json: string): Credenciais {
  let parsed: unknown;
  try {
    parsed = JSON.parse(json);
  } catch {
    throw new Error("O arquivo não é um JSON válido.");
  }
  if (typeof parsed !== "object" || parsed === null) {
    throw new Error("Formato de credenciais não reconhecido.");
  }
  const obj = parsed as Record<string, unknown>;

  // Rejeitar service account
  if (obj["type"] === "service_account") {
    throw new Error(
      "Este arquivo é de uma conta de serviço (Service Account), que não é compatível com o BrisaSync. Baixe as credenciais de um cliente OAuth do tipo Desktop app.",
    );
  }

  // Rejeitar web application sem installed
  if (obj["web"] && !obj["installed"]) {
    throw new Error(
      'Este arquivo é de um cliente Web application. O BrisaSync precisa de um cliente do tipo "Desktop app". Crie um novo cliente OAuth do tipo Desktop app e baixe o JSON dele.',
    );
  }

  const installed = (obj["installed"] ?? obj) as Record<string, unknown>;
  const clientId = typeof installed["client_id"] === "string" ? installed["client_id"].trim() : "";
  const clientSecret =
    typeof installed["client_secret"] === "string" ? installed["client_secret"].trim() : "";
  const projectId =
    typeof installed["project_id"] === "string" ? installed["project_id"].trim() : "";

  if (!clientId) throw new Error("O arquivo não contém um client_id.");
  if (!clientSecret) throw new Error("O arquivo não contém um client_secret.");
  if (!clientId.endsWith(".apps.googleusercontent.com")) {
    throw new Error(
      "O client_id não termina em .apps.googleusercontent.com — verifique se escolheu o arquivo correto.",
    );
  }

  return { clientId, clientSecret, projectId };
}

/** Escopo que o projeto do Google precisa liberar (o mesmo que `login_google.rs` pede). */
const ESCOPO_DRIVE = "https://www.googleapis.com/auth/drive";

const URL_CONSOLE = {
  pessoal: "https://console.cloud.google.com/auth/overview/personal",
  criarProjeto: "https://console.cloud.google.com/projectcreate",
  driveApi: "https://console.cloud.google.com/apis/library/drive.googleapis.com",
  consentimento: "https://console.cloud.google.com/auth/overview",
  escopos: "https://console.cloud.google.com/auth/scopes",
  publico: "https://console.cloud.google.com/auth/audience",
  clientes: "https://console.cloud.google.com/auth/clients/create",
};

/** Acrescenta `?project=` quando já se sabe o projeto, para o Console abrir nele. */
function noProjeto(url: string, projectId: string) {
  if (!projectId) return url;
  return `${url}${url.includes("?") ? "&" : "?"}project=${encodeURIComponent(projectId)}`;
}

interface EtapaGuia {
  titulo: string;
  conteudo: React.ReactNode;
}

export function DriveSetupWizard({
  name,
  onClose,
  onConnect,
}: {
  name: string;
  onClose: () => void;
  /** Same signature as AddAccountModal's onConnect — wizard passes clientId/clientSecret. */
  onConnect: (
    provider: string,
    name: string,
    extra: { clientId: string; clientSecret: string },
  ) => Promise<void>;
}) {
  const t = useT();
  const [modo, setModo] = useState<Modo>("personal");
  const [passo, setPasso] = useState<Passo>("escolha");
  const [etapa, setEtapa] = useState(0);
  const [publico, setPublico] = useState<"externo" | "interno">("externo");
  const [clientId, setClientId] = useState("");
  const [clientSecret, setClientSecret] = useState("");
  const [projectId, setProjectId] = useState("");
  const [erroCredenciais, setErroCredenciais] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [erroAuth, setErroAuth] = useState<string | null>(null);
  const [decorrido, setDecorrido] = useState(0);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [endereco, setEndereco] = useState<EnderecoDoLogin | null>(null);
  const [copiou, setCopiou] = useState<boolean | null>(null);
  /**
   * A espera em curso (`null` sem nenhuma). O que chegar de outra — sucesso,
   * recusa ou endereço — é de uma espera abandonada e é ignorado.
   */
  const tentativa = useRef<symbol | null>(null);

  useEffect(
    () =>
      subscribe("oauth://endereco", (payload) => {
        const recebido = payload as EnderecoDoLogin;
        if (tentativa.current && recebido.provedor === "drive") setEndereco(recebido);
      }),
    [],
  );

  const prazo = 600;

  useEffect(() => {
    if (!busy) {
      setDecorrido(0);
      return;
    }
    const inicio = Date.now();
    const timer = setInterval(
      () => setDecorrido(Math.floor((Date.now() - inicio) / 1000)),
      1000,
    );
    return () => clearInterval(timer);
  }, [busy]);

  const desistirDaEspera = () => {
    tentativa.current = null;
    void api.cancelAuthorization().catch(() => undefined);
    setEndereco(null);
    setBusy(false);
  };
  const cancelar = () => {
    desistirDaEspera();
    onClose();
  };

  const credenciaisValidas =
    clientId.trim().endsWith(".apps.googleusercontent.com") && clientSecret.trim() !== "";

  const lerJson = (texto: string) => {
    try {
      const creds = parseGoogleCredentialsJson(texto);
      setClientId(creds.clientId);
      setClientSecret(creds.clientSecret);
      setProjectId(creds.projectId);
      setErroCredenciais(null);
    } catch (e) {
      // As mensagens de parseGoogleCredentialsJson são chaves do dicionário.
      setErroCredenciais(t(e instanceof Error ? e.message : String(e)));
    }
  };

  const lerArquivoInput = (evt: React.ChangeEvent<HTMLInputElement>) => {
    const file = evt.target.files?.[0];
    evt.target.value = "";
    if (!file) return;
    const reader = new FileReader();
    reader.onload = (e) => lerJson((e.target?.result as string) ?? "");
    reader.readAsText(file);
  };

  const autorizar = async () => {
    const minha = Symbol();
    tentativa.current = minha;
    setErroAuth(null);
    setEndereco(null);
    setCopiou(null);
    setBusy(true);
    try {
      await onConnect("drive", name, { clientId: clientId.trim(), clientSecret: clientSecret.trim() });
      // A conta criada depois de abandonada a espera não fecha o assistente
      // em cima do que a pessoa está lendo (o app avisa que conectou).
      if (minha === tentativa.current) onClose();
    } catch (cause) {
      if (minha !== tentativa.current) return;
      tentativa.current = null;
      setErroAuth(errorMessage(cause));
      setEndereco(null);
      setBusy(false);
    }
  };

  /** Caminho de cada modo: o projeto compartilhado já ativa a Drive API no guia. */
  const caminho: Passo[] =
    modo === "avancado"
      ? ["escolha", "guia", "credenciais", "autorizar"]
      : ["escolha", "credenciais", "api", "autorizar"];
  const indice = caminho.indexOf(passo);
  const irPara = (p: Passo) => {
    setErroAuth(null);
    setPasso(p);
  };
  const avancar = () => irPara(caminho[Math.min(indice + 1, caminho.length - 1)]);
  const voltar = () => irPara(caminho[Math.max(indice - 1, 0)]);

  /** Títulos do guia do projeto compartilhado (a etapa de usuários de teste só existe no Externo). */
  const titulosGuia = [
    t("Criar o projeto"),
    t("Ativar a Google Drive API"),
    t("Configurar a tela de consentimento"),
    t("Liberar o acesso ao Drive"),
    ...(publico === "externo" ? [t("Adicionar os usuários de teste")] : []),
    t("Criar o cliente e baixar o JSON"),
  ];
  /** Uma bolinha por etapa do caminho inteiro, igual nos três modos. */
  const titulosCaminho =
    modo === "avancado"
      ? [...titulosGuia, t("Importar o JSON"), t("Autorizar a conta")]
      : [
          modo === "personal" ? t("Criar o projeto pessoal") : t("Importar as credenciais"),
          t("Ativar a Google Drive API"),
          t("Autorizar a conta"),
        ];
  const posicao =
    passo === "guia"
      ? Math.min(etapa, titulosGuia.length - 1)
      : passo === "credenciais"
        ? modo === "avancado"
          ? titulosGuia.length
          : 0
        : passo === "api"
          ? 1
          : titulosCaminho.length - 1;
  const irParaPonto = (i: number) => {
    if (busy) return;
    if (modo === "avancado") {
      if (i < titulosGuia.length) {
        setEtapa(i);
        irPara("guia");
      } else {
        irPara(i === titulosGuia.length ? "credenciais" : "autorizar");
      }
      return;
    }
    irPara((["credenciais", "api", "autorizar"] as Passo[])[i]);
  };
  const progresso = (
    <EtapasGuia
      titulos={titulosCaminho}
      atual={posicao}
      onIr={irParaPonto}
      podeIr={(i) =>
        !busy && (i <= posicao || (passo === "guia" && i < titulosGuia.length))
      }
    />
  );

  /** Ação do botão de um caso da ajuda; `null` se o modo atual não tem o passo. */
  const irAoDestino = (destino: DestinoDaAjuda): (() => void) | null => {
    const abrirGuia = (indiceDaEtapa: number) => () => {
      setEtapa(indiceDaEtapa);
      irPara("guia");
    };
    if (destino === "usuarios") {
      return modo === "avancado" && publico === "externo"
        ? abrirGuia(titulosGuia.indexOf(t("Adicionar os usuários de teste")))
        : null;
    }
    if (destino === "cliente") {
      return modo === "avancado" ? abrirGuia(titulosGuia.length - 1) : () => irPara("credenciais");
    }
    // Depois de um erro a tela de autorizar já está aberta: não há para onde ir.
    return modo === "personal" && busy ? () => irPara("autorizar") : null;
  };

  // ── Passo 1: Escolha do modo ─────────────────────────────────────────────

  if (passo === "escolha") {
    const opcoes: { id: Modo; titulo: string; desc: string; selo?: string }[] = [
      {
        id: "personal",
        titulo: t("Conexão pessoal"),
        selo: t("Recomendado"),
        desc: t(
          "Um projeto do Google só seu, criado em poucos cliques. Autoriza apenas a conta que o criou.",
        ),
      },
      {
        id: "avancado",
        titulo: t("Projeto compartilhado"),
        desc: t(
          "Um projeto do Google Cloud para várias contas, como família, equipe ou Google Workspace. O BrisaSync mostra o passo a passo.",
        ),
      },
      {
        id: "manual",
        titulo: t("Já tenho um cliente OAuth"),
        desc: t(
          "Importe o JSON ou cole o Client ID e o Client Secret de um projeto que já está configurado.",
        ),
      },
    ];

    return (
      <Modal
        title={t("Conectar Google Drive")}
        onClose={onClose}
        footer={
          <>
            <button className="btn ghost" onClick={onClose}>
              {t("Cancelar")}
            </button>
            <button
              className="btn primary"
              onClick={() => {
                setEtapa(0);
                avancar();
              }}
            >
              {t("Continuar")}
              <Icon name="chevron-right" size={15} />
            </button>
          </>
        }
      >
        <p className="muted">
          {t(
            "O Google exige que cada instalação use um projeto OAuth próprio. Escolha como configurar o seu:",
          )}
        </p>

        <div className="drive-modo-lista" role="radiogroup" aria-label={t("Tipo de projeto")}>
          {opcoes.map((opcao) => (
            <button
              key={opcao.id}
              type="button"
              role="radio"
              aria-checked={modo === opcao.id}
              className={`drive-modo-item ${modo === opcao.id ? "selected" : ""}`}
              onClick={() => setModo(opcao.id)}
            >
              <span className="drive-modo-marca" aria-hidden="true" />
              <span className="drive-modo-texto">
                <span className="drive-modo-titulo">
                  {opcao.titulo}
                  {opcao.selo && <span className="badge ok">{opcao.selo}</span>}
                </span>
                <span className="drive-modo-desc">{opcao.desc}</span>
              </span>
            </button>
          ))}
        </div>

        {modo === "personal" && (
          <div className="banner info">
            <Icon name="shield" size={16} />
            {t(
              "Cada conta Google precisa do próprio projeto pessoal. Para conectar outra conta, repita este caminho com ela.",
            )}
          </div>
        )}
        {modo === "avancado" && (
          <div className="banner info">
            <Icon name="info" size={16} />
            {t(
              "Leva uns 10 minutos no Console do Google. Depois, todas as contas autorizadas usam o mesmo arquivo de credenciais.",
            )}
          </div>
        )}
      </Modal>
    );
  }

  // ── Guia do projeto compartilhado ────────────────────────────────────────

  if (passo === "guia") {
    const etapas: EtapaGuia[] = [
      {
        titulo: t("Criar o projeto"),
        conteudo: (
          <>
            <p>
              {t(
                "Entre no Console do Google com a conta que vai administrar o projeto. Ela não precisa ser uma das contas sincronizadas.",
              )}
            </p>
            <ol className="drive-passos">
              <li>
                <LinkExterno href={URL_CONSOLE.criarProjeto}>{t("Criar projeto no Console")}</LinkExterno>
              </li>
              <li>{t("Dê um nome, por exemplo BrisaSync, e clique em Criar (Create).")}</li>
              <li>
                {t(
                  "Confira no seletor do topo da página que o projeto novo está selecionado antes de seguir.",
                )}
              </li>
            </ol>
          </>
        ),
      },
      {
        titulo: t("Ativar a Google Drive API"),
        conteudo: (
          <ol className="drive-passos">
            <li>
              <LinkExterno href={URL_CONSOLE.driveApi}>{t("Abrir a Google Drive API")}</LinkExterno>
            </li>
            <li>
              {t(
                "Clique em Ativar (Enable). Se aparecer Gerenciar (Manage), ela já está ativa.",
              )}
            </li>
          </ol>
        ),
      },
      {
        titulo: t("Configurar a tela de consentimento"),
        conteudo: (
          <>
            <ol className="drive-passos">
              <li>
                <LinkExterno href={URL_CONSOLE.consentimento}>
                  {t("Abrir o Google Auth Platform")}
                </LinkExterno>{" "}
                {t("e clique em Começar (Get started).")}
              </li>
              <li>{t("Preencha o nome do app (ex.: BrisaSync) e o e-mail de suporte.")}</li>
              <li>{t("Em Público (Audience), escolha a opção que combina com as suas contas:")}</li>
            </ol>
            <div className="drive-publico" role="radiogroup" aria-label={t("Público do projeto")}>
              <button
                type="button"
                role="radio"
                aria-checked={publico === "externo"}
                className={`drive-modo-item compacto ${publico === "externo" ? "selected" : ""}`}
                onClick={() => setPublico("externo")}
              >
                <span className="drive-modo-marca" aria-hidden="true" />
                <span className="drive-modo-texto">
                  <span className="drive-modo-titulo">{t("Externo (External)")}</span>
                  <span className="drive-modo-desc">
                    {t("Contas Gmail comuns ou de organizações diferentes.")}
                  </span>
                </span>
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={publico === "interno"}
                className={`drive-modo-item compacto ${publico === "interno" ? "selected" : ""}`}
                onClick={() => setPublico("interno")}
              >
                <span className="drive-modo-marca" aria-hidden="true" />
                <span className="drive-modo-texto">
                  <span className="drive-modo-titulo">{t("Interno (Internal)")}</span>
                  <span className="drive-modo-desc">
                    {t("Só contas do mesmo Google Workspace que é dono do projeto.")}
                  </span>
                </span>
              </button>
            </div>
            <p className="muted drive-nota">
              {publico === "interno"
                ? t(
                    "Interno não tem limite de usuários, não expira a autorização e não passa por verificação do Google.",
                  )
                : t(
                    "Externo começa em modo de teste (Testing). Você vai adicionar as contas na etapa de usuários de teste.",
                  )}
            </p>
          </>
        ),
      },
      {
        titulo: t("Liberar o acesso ao Drive"),
        conteudo: (
          <ol className="drive-passos">
            <li>
              <LinkExterno href={noProjeto(URL_CONSOLE.escopos, projectId)}>
                {t("Abrir Acesso a dados (Data Access)")}
              </LinkExterno>
            </li>
            <li>
              {t("Clique em Adicionar ou remover escopos (Add or remove scopes) e cole este escopo:")}
              <Copiavel texto={ESCOPO_DRIVE} />
            </li>
            <li>{t("Clique em Atualizar (Update) e depois em Salvar (Save).")}</li>
          </ol>
        ),
      },
      ...(publico === "externo"
        ? [
            {
              titulo: t("Adicionar os usuários de teste"),
              conteudo: (
                <>
                  <ol className="drive-passos">
                    <li>
                      <LinkExterno href={URL_CONSOLE.publico}>{t("Abrir Público (Audience)")}</LinkExterno>
                    </li>
                    <li>
                      {t(
                        "Em Usuários de teste (Test users), adicione o e-mail de cada conta Google que vai conectar ao BrisaSync.",
                      )}
                    </li>
                  </ol>
                  <div className="banner" style={{ alignItems: "flex-start" }}>
                    <Icon name="clock" size={16} />
                    <span>
                      {t(
                        "Em modo de teste, o Google encerra a autorização a cada 7 dias e o BrisaSync pede para autorizar de novo. Para evitar isso, clique em Publicar app (Publish app) na mesma página. O app publicado sem verificação mostra o aviso de app não verificado e aceita até 100 contas.",
                      )}
                    </span>
                  </div>
                </>
              ),
            },
          ]
        : []),
      {
        titulo: t("Criar o cliente e baixar o JSON"),
        conteudo: (
          <>
            <ol className="drive-passos">
              <li>
                <LinkExterno href={URL_CONSOLE.clientes}>{t("Criar cliente OAuth")}</LinkExterno>
              </li>
              <li>
                {t("Em Tipo de aplicativo (Application type), escolha App para computador (Desktop app).")}
              </li>
              <li>{t("Dê um nome (ex.: BrisaSync) e clique em Criar (Create).")}</li>
              <li>
                {t(
                  "Na janela que abrir, clique em Baixar JSON (Download JSON). Esse arquivo é o que o BrisaSync vai importar.",
                )}
              </li>
            </ol>
            <p className="muted drive-nota">
              {t(
                "Guarde o arquivo. Para conectar outra conta deste projeto depois, escolha Já tenho um cliente OAuth e importe o mesmo arquivo.",
              )}
            </p>
          </>
        ),
      },
    ];
    const atual = Math.min(etapa, etapas.length - 1);
    const ultima = atual === etapas.length - 1;

    return (
      <Modal
        title={t("Configurar projeto compartilhado")}
        onClose={onClose}
        footer={
          <>
            <button
              className="btn ghost"
              onClick={() => (atual === 0 ? voltar() : setEtapa(atual - 1))}
            >
              {t("Voltar")}
            </button>
            <button
              className="btn primary"
              onClick={() => (ultima ? avancar() : setEtapa(atual + 1))}
            >
              {ultima ? t("Importar o JSON") : t("Próximo")}
              <Icon name="chevron-right" size={15} />
            </button>
          </>
        }
      >
        {progresso}
        <h3 className="drive-etapa-titulo">{etapas[atual].titulo}</h3>
        <div className="drive-etapa">{etapas[atual].conteudo}</div>
        {!ultima && (
          <button type="button" className="link-btn drive-pular" onClick={avancar}>
            {t("Já fiz tudo isso: importar o JSON")}
          </button>
        )}
      </Modal>
    );
  }

  // ── Credenciais ──────────────────────────────────────────────────────────

  if (passo === "credenciais") {
    return (
      <Modal
        title={
          modo === "personal"
            ? t("Criar projeto pessoal e baixar credenciais")
            : t("Importar credenciais")
        }
        onClose={onClose}
        footer={
          <>
            <button className="btn ghost" onClick={voltar}>
              {t("Voltar")}
            </button>
            <button className="btn primary" onClick={avancar} disabled={!credenciaisValidas}>
              {t("Continuar")}
              <Icon name="chevron-right" size={15} />
            </button>
          </>
        }
      >
        {progresso}
        {modo === "personal" && (
          <ol className="drive-passos">
            <li>
              {t("Abra o Console com a mesma conta Google que você quer sincronizar:")}{" "}
              <LinkExterno href={URL_CONSOLE.pessoal}>{t("Abrir Console do Google")}</LinkExterno>
            </li>
            <li>
              {t(
                "Selecione Create a new project, escolha Desktop app, dê um nome ao cliente OAuth (ex.: BrisaSync) e clique em Continue.",
              )}
            </li>
            <li>{t("Antes de fechar, clique em Download JSON e importe o arquivo abaixo.")}</li>
          </ol>
        )}

        {modo === "avancado" && (
          <p className="muted">
            {t("Importe o JSON que você baixou na última etapa do guia.")}
          </p>
        )}

        {modo === "manual" && (
          <p className="muted">
            {t(
              "Use o JSON de um cliente OAuth do tipo Desktop app. Se o projeto for compartilhado, a conta que você vai conectar precisa estar liberada nele.",
            )}
          </p>
        )}

        <div className="field">
          <label>{t("Credenciais OAuth (arquivo JSON)")}</label>
          <div style={{ display: "flex", gap: "var(--space-2)", alignItems: "center" }}>
            <button className="btn" onClick={() => fileInputRef.current?.click()}>
              <Icon name="file" size={15} />
              {clientId ? t("Importar outro arquivo") : t("Importar arquivo JSON")}
            </button>
            {credenciaisValidas && (
              <span className="badge ok" style={{ display: "flex", alignItems: "center", gap: 4 }}>
                <Icon name="check" size={13} />
                {t("Importado")}
              </span>
            )}
          </div>
          <input
            ref={fileInputRef}
            type="file"
            accept=".json,application/json"
            style={{ display: "none" }}
            onChange={lerArquivoInput}
          />
          {erroCredenciais && <span className="drive-erro-link">{erroCredenciais}</span>}
        </div>

        <details className="drive-manual">
          <summary>{t("Prefiro colar o Client ID e o Client Secret")}</summary>
          <div className="field">
            <label htmlFor="drive-client-id">Client ID</label>
            <input
              id="drive-client-id"
              className="input"
              value={clientId}
              onChange={(e) => {
                setClientId(e.target.value);
                setProjectId("");
                setErroCredenciais(null);
              }}
              placeholder="123456789-abc.apps.googleusercontent.com"
              autoComplete="off"
            />
          </div>
          <div className="field">
            <label htmlFor="drive-client-secret">Client Secret</label>
            <input
              id="drive-client-secret"
              className="input"
              type="password"
              value={clientSecret}
              onChange={(e) => {
                setClientSecret(e.target.value);
                setErroCredenciais(null);
              }}
              placeholder="GOCSPX-..."
              autoComplete="off"
            />
          </div>
        </details>
        <p className="hint">
          {t("O Client Secret fica salvo só neste computador e nunca é enviado ao BrisaSync.")}
        </p>
      </Modal>
    );
  }

  // ── Habilitar Drive API (pessoal e "já tenho") ───────────────────────────

  if (passo === "api") {
    return (
      <Modal
        title={t("Habilitar a Google Drive API")}
        onClose={onClose}
        footer={
          <>
            <button className="btn ghost" onClick={voltar}>
              {t("Voltar")}
            </button>
            <button className="btn primary" onClick={avancar}>
              {t("Continuar")}
              <Icon name="chevron-right" size={15} />
            </button>
          </>
        }
      >
        {progresso}
        <p>
          {t(
            "A Google Drive API precisa estar habilitada no projeto para que o BrisaSync possa sincronizar.",
          )}
        </p>
        <ol className="drive-passos">
          <li>
            <LinkExterno href={noProjeto(URL_CONSOLE.driveApi, projectId)}>
              {t("Abrir a Google Drive API")}
            </LinkExterno>
            {projectId && (
              <span className="muted"> {t("(já abre no projeto {projeto})", { projeto: projectId })}</span>
            )}
          </li>
          <li>
            {t(
              "Clique em Ativar (Enable). Se aparecer Gerenciar (Manage), ela já está ativa.",
            )}
          </li>
        </ol>
      </Modal>
    );
  }

  // ── Autorizar (e aguardar) ───────────────────────────────────────────────

  return (
    <Modal
      title={t("Autorizar conta")}
      onClose={busy ? () => undefined : onClose}
      footer={
        busy ? (
          <button className="btn ghost" onClick={cancelar}>
            {t("Cancelar")}
          </button>
        ) : (
          <>
            <button className="btn ghost" onClick={voltar}>
              {t("Voltar")}
            </button>
            <button className="btn primary" onClick={() => void autorizar()}>
              <Icon name="link" size={15} />
              {t("Autorizar no navegador")}
            </button>
          </>
        )
      }
    >
      {progresso}
      {!busy && (
        <>
          <p>{t("O BrisaSync vai abrir o navegador para você autorizar o acesso ao Google Drive.")}</p>
          <ul className="drive-passos">
            <li>
              {modo === "personal"
                ? t("Escolha a mesma conta Google que criou o projeto pessoal.")
                : modo === "avancado" && publico === "externo"
                  ? t("Escolha uma conta que esteja na lista de usuários de teste do projeto.")
                  : t("Escolha a conta Google que quer sincronizar.")}
            </li>
            <li>
              {t(
                "Se aparecer o aviso de app não verificado, clique em Avançado e depois em Acessar. O app é o seu próprio projeto.",
              )}
            </li>
            <li>{t("Sua senha do Google nunca é informada ao BrisaSync.")}</li>
          </ul>
          <p className="muted drive-nota">
            {t("Política de privacidade:")}{" "}
            <LinkExterno href="https://brisasync.com.br/privacidade.html">
              brisasync.com.br/privacidade.html
            </LinkExterno>
          </p>
        </>
      )}

      {busy && (
        <div className="banner info" style={{ alignItems: "flex-start" }}>
          <Icon name="refresh" size={16} className="spin" />
          <span>
            {t("Aguardando a autorização no navegador — {tempo} de {prazo}.", {
              tempo: `${String(Math.floor(decorrido / 60)).padStart(2, "0")}:${String(decorrido % 60).padStart(2, "0")}`,
              prazo: `${String(Math.floor(prazo / 60)).padStart(2, "0")}:${String(prazo % 60).padStart(2, "0")}`,
            })}
            <br />
            <span className="muted" style={{ fontSize: "var(--fs-sm)" }}>
              {t("Esta caixa fecha sozinha ao concluir.")}
            </span>
          </span>
        </div>
      )}

      {busy && (
        <>
          {endereco && !endereco.abriu && (
            <div className="banner danger" role="alert">
              <Icon name="alert" size={16} />
              {t("O navegador não abriu. Copie o link e cole nele.")}
            </div>
          )}
          <button
            type="button"
            className="btn"
            disabled={!endereco}
            onClick={() => {
              if (endereco) void copiarTexto(endereco.url).then(setCopiou);
            }}
          >
            <Icon name={copiou ? "check" : "copy"} size={15} />
            {copiou ? t("Link copiado") : t("Copiar link")}
          </button>
          <p className="hint">{t("O link só vale neste computador.")}</p>
          {copiou === false && endereco && (
            <div className="field">
              <label htmlFor="drive-link">
                {t("Não foi possível copiar. Selecione o link abaixo e copie.")}
              </label>
              <input
                id="drive-link"
                className="input"
                readOnly
                value={endereco.url}
                onFocus={(e) => e.target.select()}
              />
            </div>
          )}
        </>
      )}

      {(busy || erroAuth) && (
        <details className="drive-manual">
          <summary>{t("O que apareceu na página do Google?")}</summary>
          <p>{t("Procure o código do erro na página do Google.")}</p>
          <ul className="drive-passos">
            {AJUDA_DO_GOOGLE.map((caso) => {
              const ir = caso.passo ? irAoDestino(caso.passo) : null;
              return (
                <li key={caso.id}>
                  <strong>{t(caso.titulo)}</strong>
                  <br />
                  {t(caso.solucao)}
                  {ir && (
                    <>
                      <br />
                      <button
                        type="button"
                        className="link-btn"
                        onClick={() => {
                          if (busy) desistirDaEspera();
                          ir();
                        }}
                      >
                        {!busy
                          ? t("Ir para esse passo")
                          : caso.passo === "autorizar"
                            ? t("Cancelar a espera e voltar a autorizar")
                            : t("Cancelar a espera e ir para esse passo")}
                      </button>
                    </>
                  )}
                  {!ir && caso.linkPublico && (
                    <>
                      <br />
                      <LinkExterno href={noProjeto(URL_CONSOLE.publico, projectId)}>
                        {t("Abrir Público (Audience)")}
                      </LinkExterno>
                    </>
                  )}
                </li>
              );
            })}
          </ul>
        </details>
      )}

      {erroAuth && (
        <div className="banner danger" style={{ alignItems: "flex-start" }}>
          <Icon name="alert" size={16} />
          <span>
            {erroAuth}
            {erroAuth.includes("pessoal") || erroAuth.includes("personal") ? (
              <>
                {" "}
                <button
                  type="button"
                  className="link-btn"
                  onClick={() => {
                    setErroAuth(null);
                    setModo("manual");
                    setPasso("escolha");
                  }}
                >
                  {t("Usar outro projeto")}
                </button>
              </>
            ) : null}
          </span>
        </div>
      )}
    </Modal>
  );
}
