import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { CopiarParaNuvemModal } from "../components/CopiarParaNuvemModal";
import { Icon } from "../components/Icons";
import { VersoesModal } from "../components/VersoesModal";
import { causaDoErro } from "../lib/erros";
import { api, errorCode, errorMessage, isDesktop } from "../lib/bridge";
import { formatBytes, joinPath, parentPath } from "../lib/format";
import { locale, useT } from "../lib/i18n";
import type { Account, FolderSize, Profile, RemoteEntry } from "../lib/types";
import { arquivoNaPasta } from "../lib/versoes";

const MSG_PASTA_SINCRONIZANDO_PT =
  "Essa pasta está sincronizando agora. Tente de novo quando a rodada terminar.";

export function Files({
  accounts,
  account,
  path,
  onAccount,
  onPath,
  onAddAccount,
  onOpenAccounts,
  copiando = false,
  onCopiaIniciada,
  profiles = [],
  notify,
}: {
  accounts: Account[];
  /// Conta e caminho vivem no App: trocar de aba não pode perder a escolha.
  account: string;
  path: string;
  onAccount: (name: string) => void;
  onPath: (path: string) => void;
  onAddAccount: () => void;
  /// Leva a Visão geral → Contas, quando o erro se resolve conectando a conta de novo.
  onOpenAccounts?: () => void;
  /// Já há uma cópia entre nuvens em curso: só uma por vez.
  copiando?: boolean;
  onCopiaIniciada?: () => void;
  /// Pastas do app: os arquivos delas têm versões anteriores.
  profiles?: Profile[];
  notify: (message: string, kind?: "info" | "ok" | "error") => void;
}) {
  const t = useT();
  /// A listagem guarda de qual conta e pasta ela veio: a lista só aparece (e
  /// os botões só agem sobre ela) enquanto for a da conta e pasta abertas.
  const [listagem, setListagem] = useState<{
    account: string;
    path: string;
    entries: RemoteEntry[];
    size: FolderSize | null;
  } | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  /// Cada pedido de listagem ganha um número; só a resposta do último vale.
  const pedidoAtual = useRef(0);
  /// Conta e pasta abertas agora (atualizado a cada renderização) e se a tela
  /// ainda existe: o fim de um envio e as respostas de listagem consultam isto.
  const aberta = useRef({ account, path });
  aberta.current = { account, path };
  const montado = useRef(true);
  useEffect(() => {
    montado.current = true;
    return () => {
      montado.current = false;
    };
  }, []);
  const atual = listagem && listagem.account === account && listagem.path === path ? listagem : null;
  const entries = useMemo(() => atual?.entries ?? [], [atual]);
  const size = atual?.size ?? null;
  const [busy, setBusyEstado] = useState<string | null>(null);
  /// Espelho síncrono de `busy`: o drop e os cliques rápidos leem isto, pois o
  /// estado do React só vale na renderização seguinte.
  const busyRef = useRef<string | null>(null);
  const setBusy = useCallback((valor: string | null) => {
    busyRef.current = valor;
    setBusyEstado(valor);
  }, []);
  const [uploadProgress, setUploadProgress] = useState<{ current: number; total: number } | null>(
    null,
  );
  const [dragging, setDragging] = useState(false);
  /// O item a copiar para outra nuvem, com a conta da listagem em que ele apareceu.
  const [aCopiar, setACopiar] = useState<{ conta: string; item: RemoteEntry } | null>(null);
  /// O arquivo com as versões anteriores abertas.
  const [versoesDe, setVersoesDe] = useState<{ pasta: Profile; caminho: string } | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());

  const load = useCallback(async () => {
    const pedido = ++pedidoAtual.current;
    if (!account) {
      setLoading(false);
      return;
    }
    // Só a resposta do último pedido, da conta e pasta ainda abertas, com a tela
    // montada, vale. Descartar não prende o "carregando": quem invalidou um
    // pedido (troca de pasta) dispara outro, que o encerra.
    const vale = () =>
      montado.current &&
      pedido === pedidoAtual.current &&
      aberta.current.account === account &&
      aberta.current.path === path;
    setLoading(true);
    setError(null);
    let listing: RemoteEntry[];
    try {
      listing = await api.listRemote(account, path);
    } catch (cause) {
      if (!vale()) return;
      setListagem({ account, path, entries: [], size: null });
      setError(errorMessage(cause));
      setLoading(false);
      return;
    }
    // Uma resposta atrasada (de outra conta ou pasta) não substitui a atual.
    if (!vale()) return;
    setListagem({ account, path, entries: listing, size: null });
    setLoading(false);

    // O tamanho total é uma segunda chamada (operations/size) e pode falhar
    // sozinho — não impede a listagem de aparecer.
    try {
      // Adiado: quem navega rápido não dispara um tamanho por pasta visitada.
      await new Promise((resolve) => setTimeout(resolve, 800));
      if (!vale()) return;
      const total = await api.folderSize(account, path);
      if (!vale()) return;
      setListagem((anterior) =>
        anterior && anterior.account === account && anterior.path === path
          ? { ...anterior, size: total }
          : anterior,
      );
    } catch {
      // Sem total: a listagem continua valendo.
    }
  }, [account, path]);

  /// Recarrega só se a conta e a pasta do envio ainda forem as abertas: senão o
  /// pedido novo invalidaria a listagem da pasta aberta agora.
  const recarregarSeAberta = useCallback(async () => {
    const agora = aberta.current;
    if (montado.current && agora.account === account && agora.path === path) await load();
  }, [account, path, load]);

  const uploadPaths = useCallback(
    async (files: string[]) => {
      if (!account || files.length === 0 || busyRef.current !== null) return;
      setBusy("upload");
      let enviados = 0;
      try {
        for (let index = 0; index < files.length; index += 1) {
          setUploadProgress({ current: index + 1, total: files.length });
          const file = files[index];
          try {
            await api.uploadFile(account, path, file);
            enviados += 1;
          } catch (cause) {
            const codigo = errorCode(cause);
            const nome = file.split(/[\\/]/).pop() ?? file;
            if (codigo === "tipo_diferente") {
              notify(
                t(
                  `Já existe na nuvem uma pasta (ou arquivo) com o nome "{nome}". Renomeie antes de enviar.`,
                  { nome },
                ),
                "error",
              );
              continue;
            }
            if (codigo !== "arquivo_existe" && codigo !== "pasta_existe") throw cause;
            // Pasta: o envio mescla e sobrescreve arquivos iguais, então a pergunta
            // avisa que os substituídos vão para a lixeira da nuvem (`.brisasync-lixeira/envios`).
            const substituir =
              codigo === "pasta_existe"
                ? await ask(
                    t(
                      `Já existe a pasta "{nome}" na nuvem. Substituir os arquivos iguais? Os substituídos ficam guardados por 30 dias em ".brisasync-lixeira/envios/", dentro da sua conta, numa subpasta com a data de hoje. A aba Arquivos não mostra essa pasta: para recuperá-los, use o site ou o app do provedor.`,
                      { nome },
                    ),
                    { title: t("Pasta já existe"), kind: "warning" },
                  )
                : await ask(
                    t(
                      `Já existe "{nome}" nessa pasta da nuvem. Substituir? Uma cópia da versão atual fica guardada por 30 dias em ".brisasync-lixeira/envios/", dentro da sua conta, numa subpasta com a data de hoje. A aba Arquivos não mostra essa pasta: para recuperar a cópia, use o site ou o app do provedor.`,
                      { nome },
                    ),
                    { title: t("Arquivo já existe"), kind: "warning" },
                  );
            if (substituir) {
              await api.uploadFile(account, path, file, true);
              enviados += 1;
            }
          }
        }
        const caminho = path || "/";
        if (enviados === 0) {
          notify(t("Nenhum arquivo enviado."), "info");
        } else if (files.length === 1) {
          notify(t("Enviado para {conta}:{caminho}.", { conta: account, caminho }), "ok");
        } else if (enviados === files.length) {
          notify(
            t("{n} arquivos enviados para {conta}:{caminho}.", { n: enviados, conta: account, caminho }),
            "ok",
          );
        } else {
          notify(
            t("{enviados} de {total} arquivos enviados para {conta}:{caminho}.", {
              enviados,
              total: files.length,
              conta: account,
              caminho,
            }),
            "ok",
          );
        }
        await recarregarSeAberta();
      } catch (cause) {
        notify(
          errorCode(cause) === "pasta_sincronizando"
            ? t(MSG_PASTA_SINCRONIZANDO_PT)
            : errorMessage(cause),
          "error",
        );
        if (enviados > 0) {
          notify(
            t("{enviados} de {total} arquivos enviados para {conta}:{caminho}.", {
              enviados,
              total: files.length,
              conta: account,
              caminho: path || "/",
            }),
            "ok",
          );
          await recarregarSeAberta();
        } else if (errorCode(cause) === "arquivo_apareceu") {
          // O arquivo novo na nuvem não estava na listagem aberta.
          await recarregarSeAberta();
        }
      } finally {
        if (montado.current) {
          setUploadProgress(null);
          setBusy(null);
        }
      }
    },
    [account, path, recarregarSeAberta, notify, setBusy, t],
  );

  const upload = useCallback(async () => {
    if (!account) return;
    if (isDesktop) {
      try {
        const picked = await open({
          multiple: true,
          title: t("Enviar arquivos para a nuvem"),
        });
        const files = Array.isArray(picked) ? picked : picked ? [picked] : [];
        if (files.length === 0) return;
        await uploadPaths(files);
      } catch (cause) {
        notify(errorMessage(cause), "error");
      }
    } else {
      if (busyRef.current !== null) return;
      setBusy("upload");
      try {
        const remote = await api.uploadFile(
          account,
          path,
          `/tmp/demonstracao/arquivo-${Date.now()}.txt`,
        );
        notify(t("Demonstração: {caminho} entrou na lista.", { caminho: remote }), "ok");
        await recarregarSeAberta();
      } catch (cause) {
        notify(errorMessage(cause), "error");
      } finally {
        setBusy(null);
      }
    }
  }, [account, path, recarregarSeAberta, notify, t, uploadPaths]);

  useEffect(() => {
    if (!isDesktop || !account) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (!active) return;
        if (event.payload.type === "enter" || event.payload.type === "over") {
          setDragging(true);
        } else if (event.payload.type === "leave") {
          setDragging(false);
        } else if (event.payload.type === "drop") {
          setDragging(false);
          if (event.payload.paths.length > 0) {
            void uploadPaths(event.payload.paths);
          }
        }
      })
      .then((dispose) => {
        if (active) {
          unlisten = dispose;
        } else {
          dispose();
        }
      });
    return () => {
      active = false;
      setDragging(false);
      unlisten?.();
    };
  }, [account, uploadPaths]);

  const download = useCallback(
    async (entry: RemoteEntry) => {
      // A conta é a da listagem em que a linha apareceu, não a selecionada
      // agora: o mesmo caminho pode existir nas duas.
      const conta = atual?.account;
      if (!conta || !atual.entries.includes(entry) || busyRef.current !== null) return;
      setBusy(entry.path);
      try {
        let target = "/tmp/demonstracao";
        if (isDesktop) {
          const picked = await open({
            directory: true,
            title: t("Escolha a pasta para baixar"),
          });
          if (typeof picked !== "string") return;
          target = picked;
        }
        const saved = await api.downloadFile(conta, entry.path, target);
        notify(t("Baixado para {caminho}", { caminho: saved }), "ok");
      } catch (cause) {
        notify(errorMessage(cause), "error");
      } finally {
        setBusy(null);
      }
    },
    [atual, notify, setBusy, t],
  );

  useEffect(() => {
    setSelected(new Set());
    void load();
  }, [load]);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return entries;
    return entries.filter((entry) => entry.name.toLowerCase().includes(needle));
  }, [entries, query]);

  const selectableFiles = useMemo(
    () => filtered.filter((entry) => !entry.isDir),
    [filtered],
  );

  const allSelected =
    selectableFiles.length > 0 && selectableFiles.every((entry) => selected.has(entry.path));

  const toggleSelect = useCallback((entryPath: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(entryPath)) next.delete(entryPath);
      else next.add(entryPath);
      return next;
    });
  }, []);

  const toggleSelectAll = useCallback(() => {
    setSelected((prev) => {
      if (selectableFiles.length > 0 && selectableFiles.every((e) => prev.has(e.path))) {
        return new Set();
      }
      return new Set(selectableFiles.map((e) => e.path));
    });
  }, [selectableFiles]);

  const downloadSelected = useCallback(async () => {
    const conta = atual?.account;
    if (!conta || selected.size === 0 || busyRef.current !== null) return;
    const targets = atual.entries.filter((e) => !e.isDir && selected.has(e.path));
    if (targets.length === 0) return;

    let folder = "/tmp/demonstracao";
    // Ocupado já durante o seletor de pasta, para nada começar por cima.
    setBusy(targets[0].path);
    if (isDesktop) {
      try {
        const picked = await open({
          directory: true,
          title: t("Escolha a pasta para baixar"),
        });
        if (typeof picked !== "string") {
          setBusy(null);
          return;
        }
        folder = picked;
      } catch (cause) {
        setBusy(null);
        notify(errorMessage(cause), "error");
        return;
      }
    }

    let okCount = 0;
    for (const entry of targets) {
      setBusy(entry.path);
      try {
        await api.downloadFile(conta, entry.path, folder);
        okCount += 1;
      } catch (cause) {
        notify(errorMessage(cause), "error");
        // Pasta sincronizando vale para os próximos também: um aviso só.
        if (errorCode(cause) === "pasta_sincronizando") break;
      }
    }
    setBusy(null);
    if (okCount > 0) {
      setSelected(new Set());
      notify(
        okCount === 1
          ? t("1 arquivo baixado para {caminho}", { caminho: folder })
          : t("{n} arquivos baixados para {caminho}", { n: okCount, caminho: folder }),
        "ok",
      );
    }
  }, [atual, notify, selected, setBusy, t]);

  /// A pasta do app que cobre o arquivo: só o que ela troca ou apaga fica guardado.
  const noApp = (entry: RemoteEntry) =>
    entry.isDir || !atual ? null : arquivoNaPasta(profiles, accounts, atual.account, entry.path);

  const segments = path.split("/").filter(Boolean);

  if (accounts.length === 0) {
    return (
      <section className="card">
        <div className="empty">
          <div className="empty-art">
            <Icon name="cloud" size={28} />
          </div>
          <h3>{t("Conecte uma conta para navegar")}</h3>
          <p>{t("Seus arquivos aparecem aqui sem precisar baixar nada antes.")}</p>
          <button className="btn primary" onClick={onAddAccount}>
            <Icon name="plus" size={16} />
            {t("Conectar conta")}
          </button>
        </div>
      </section>
    );
  }

  return (
    <div
      className="files-wrap"
      onDragOver={(event) => {
        if (isDesktop) return;
        event.preventDefault();
        setDragging(true);
      }}
      onDragLeave={(event) => {
        if (isDesktop) return;
        if (event.currentTarget.contains(event.relatedTarget as Node | null)) return;
        setDragging(false);
      }}
      onDrop={(event) => {
        if (isDesktop) return;
        event.preventDefault();
        setDragging(false);
        const dropped = Array.from(event.dataTransfer.files).map(
          (file) => `/tmp/demonstracao/${file.name}`,
        );
        if (dropped.length > 0) {
          void uploadPaths(dropped);
        }
      }}
    >
      {dragging ? (
        <div className="dropzone-overlay">
          <div className="dropzone-icon">
            <Icon name="upload" size={24} />
          </div>
          <strong>
            {t("Solte aqui para enviar para {conta}:{caminho}", {
              conta: account,
              caminho: path || "/",
            })}
          </strong>
          <span>{t("Arquivos e pastas serão enviados para a pasta aberta.")}</span>
        </div>
      ) : null}
      <div className="toolbar">
        <select
          className="select"
          value={account}
          onChange={(event) => {
            onAccount(event.target.value);
            onPath("");
          }}
          aria-label={t("Conta")}
        >
          {accounts.map((item) => (
            <option key={item.name} value={item.name}>
              {item.name} · {item.label}
            </option>
          ))}
        </select>

        <div className="breadcrumb">
          <button
            onClick={() => onPath("")}
            className={segments.length === 0 ? "current" : undefined}
          >
            {t("Início")}
          </button>
          {segments.map((segment, index) => {
            const target = segments.slice(0, index + 1).join("/");
            const last = index === segments.length - 1;
            return (
              <span key={target} style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                <Icon name="chevron-right" size={13} />
                <button
                  onClick={() => onPath(target)}
                  className={last ? "current" : undefined}
                >
                  {segment}
                </button>
              </span>
            );
          })}
        </div>

        <span style={{ flex: 1 }} />

        <label className="search-field">
          <Icon name="search" size={15} />
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder={t("Filtrar nesta pasta")}
            aria-label={t("Filtrar arquivos")}
          />
        </label>

        <button
          className="btn primary small"
          onClick={() => void upload()}
          disabled={busy === "upload"}
          title={t("Enviar arquivos desta pasta do computador")}
        >
          <Icon name={busy === "upload" ? "refresh" : "upload"} size={15} className={busy === "upload" ? "spin" : undefined} />
          {uploadProgress
            ? t("Enviando {atual} de {total}…", {
                atual: uploadProgress.current,
                total: uploadProgress.total,
              })
            : t("Enviar")}
        </button>

        <button
          className="icon-btn"
          onClick={() => void load()}
          title={t("Atualizar")}
          aria-label={t("Atualizar listagem")}
        >
          <Icon name="refresh" size={17} className={loading ? "spin" : undefined} />
        </button>
      </div>

      <div className="files-summary">
        <span>
          <Icon name="cloud" size={14} />
          {account}:{path || "/"}
        </span>
        {size ? (
          <span className="muted">
            {size.count === 1 ? t("1 item") : t("{n} itens", { n: size.count })} ·{" "}
            {formatBytes(size.bytes)}
            {size.sizeless > 0
              ? t(" · {n} sem tamanho informado", { n: size.sizeless })
              : ""}
          </span>
        ) : null}
        {selected.size > 0 ? (
          <span style={{ marginLeft: "auto", display: "flex", gap: 8, alignItems: "center" }}>
            <button
              className="btn primary"
              style={{ padding: "4px 10px", fontSize: "var(--fs-sm)" }}
              disabled={busy !== null}
              onClick={() => void downloadSelected()}
            >
              <Icon name="download" size={13} />
              {t("Baixar selecionados ({n})", { n: selected.size })}
            </button>
            <button
              className="btn"
              style={{ padding: "4px 10px", fontSize: "var(--fs-sm)" }}
              onClick={() => setSelected(new Set())}
            >
              {t("Limpar seleção")}
            </button>
          </span>
        ) : null}
      </div>

      {error
        ? (() => {
            // Causa conhecida (autorização expirada, rede…) em palavras, com o
            // texto do rclone só na dica; desconhecida, o texto como veio.
            const causa = causaDoErro(error);
            return (
              <div className="banner danger" role="alert" style={{ marginBottom: 14 }} title={causa ? error : undefined}>
                <Icon name="alert" size={16} />
                {causa ? (
                  <span>
                    <strong>{t(causa.titulo)}.</strong> {t(causa.acao)}
                  </span>
                ) : (
                  error
                )}
                {causa?.naConta && onOpenAccounts ? (
                  <button className="btn ghost sm" onClick={onOpenAccounts}>
                    {t("Ir para Contas")}
                  </button>
                ) : null}
              </div>
            );
          })()
        : null}

      <section className="card" style={{ overflow: "hidden" }}>
        {loading && entries.length === 0 ? (
          <div className="empty">
            <div className="empty-art">
              <Icon name="refresh" size={26} className="spin" />
            </div>
            <h3>{t("Lendo a nuvem…")}</h3>
            <p>{t("Listando {conta}:{caminho}", { conta: account, caminho: path || "/" })}</p>
          </div>
        ) : filtered.length === 0 && error ? null : filtered.length === 0 ? (
          <div className="empty">
            <div className="empty-art">
              <Icon name={query ? "search" : "folder-open"} size={26} />
            </div>
            <h3>{query ? t("Nada encontrado") : t("Pasta vazia")}</h3>
            <p>
              {query
                ? t("Nenhum item corresponde a “{busca}”.", { busca: query })
                : t("Esta pasta não tem arquivos na nuvem. Você pode enviar um agora.")}
            </p>
          </div>
        ) : (
          <table className="file-table">
            <thead>
              <tr>
                <th style={{ width: 32 }}>
                  {selectableFiles.length > 0 ? (
                    <input
                      type="checkbox"
                      checked={allSelected}
                      onChange={toggleSelectAll}
                      aria-label={t("Selecionar todos os arquivos")}
                    />
                  ) : null}
                </th>
                <th>{t("Nome")}</th>
                <th>{t("Tamanho")}</th>
                <th>{t("Modificado")}</th>
                <th aria-label={t("Ações")} />
              </tr>
            </thead>
            <tbody>
              {filtered.map((entry) => (
                <tr
                  key={entry.path}
                  className="file-row"
                  onClick={() => {
                    if (entry.isDir) {
                      onPath(entry.path);
                      setQuery("");
                    }
                  }}
                  tabIndex={entry.isDir ? 0 : -1}
                  onKeyDown={(event) => {
                    // A tecla num botão da linha é do botão.
                    if (event.target !== event.currentTarget) return;
                    if (entry.isDir && (event.key === "Enter" || event.key === " ")) {
                      event.preventDefault();
                      onPath(entry.path);
                      setQuery("");
                    }
                  }}
                >
                  <td>
                    {!entry.isDir ? (
                      <input
                        type="checkbox"
                        checked={selected.has(entry.path)}
                        onChange={() => toggleSelect(entry.path)}
                        onClick={(event) => event.stopPropagation()}
                        aria-label={t("Selecionar {nome}", { nome: entry.name })}
                      />
                    ) : null}
                  </td>
                  <td>
                    <div className="file-cell">
                      <span className={`file-ico ${entry.isDir ? "dir" : ""}`}>
                        <Icon name={entry.isDir ? "folder" : "file"} size={15} />
                      </span>
                      {entry.name}
                    </div>
                  </td>
                  <td>{entry.isDir ? "—" : formatBytes(entry.size)}</td>
                  <td>
                    {entry.modified
                      ? new Date(entry.modified).toLocaleDateString(locale())
                      : "—"}
                  </td>
                  <td>
                    <span className="row-actions">
                      {!entry.isDir ? (
                        <button
                          className="tiny-btn"
                          title={t("Baixar para o computador")}
                          aria-label={t("Baixar arquivo")}
                          disabled={busy !== null}
                          onClick={(event) => {
                            event.stopPropagation();
                            void download(entry);
                          }}
                        >
                          <Icon
                            name={busy === entry.path ? "refresh" : "download"}
                            size={14}
                            className={busy === entry.path ? "spin" : undefined}
                          />
                        </button>
                      ) : null}
                      {noApp(entry) ? (
                        <button
                          className="tiny-btn"
                          title={t("Versões anteriores")}
                          aria-label={t("Versões anteriores de {nome}", { nome: entry.name })}
                          onClick={(event) => {
                            event.stopPropagation();
                            setVersoesDe(noApp(entry));
                          }}
                        >
                          <Icon name="clock" size={14} />
                        </button>
                      ) : null}
                      {accounts.length > 1 && atual ? (
                        <button
                          className="tiny-btn"
                          title={
                            copiando
                              ? t("Espere a cópia entre nuvens em andamento terminar")
                              : t("Copiar para outra nuvem")
                          }
                          aria-label={t("Copiar {nome} para outra nuvem", { nome: entry.name })}
                          // Com `disabled`, o foco que volta do diálogo se perderia.
                          aria-disabled={copiando}
                          onClick={(event) => {
                            event.stopPropagation();
                            if (!copiando) setACopiar({ conta: atual.account, item: entry });
                          }}
                        >
                          <Icon name="copy" size={14} />
                        </button>
                      ) : null}
                      <button
                        className="tiny-btn"
                        title={entry.isDir ? t("Abrir") : t("Copiar caminho")}
                        aria-label={entry.isDir ? t("Abrir pasta") : t("Copiar caminho")}
                        onClick={(event) => {
                          event.stopPropagation();
                          if (entry.isDir) {
                            onPath(entry.path);
                            setQuery("");
                          } else {
                            const texto = `${atual?.account ?? account}:${entry.path || joinPath(path, entry.name)}`;
                            const copiarFallback = () => {
                              try {
                                const area = document.createElement("textarea");
                                area.value = texto;
                                area.setAttribute("readonly", "");
                                area.style.position = "fixed";
                                area.style.top = "-1000px";
                                area.style.opacity = "0";
                                document.body.appendChild(area);
                                area.select();
                                const ok = document.execCommand("copy");
                                document.body.removeChild(area);
                                return ok;
                              } catch {
                                return false;
                              }
                            };
                            if (navigator.clipboard?.writeText) {
                              void navigator.clipboard
                                .writeText(texto)
                                .then(() => notify(t("Caminho copiado."), "ok"))
                                .catch(() => {
                                  const ok = copiarFallback();
                                  notify(
                                    ok ? t("Caminho copiado.") : t("Não foi possível copiar."),
                                    ok ? "ok" : "error",
                                  );
                                });
                            } else {
                              const ok = copiarFallback();
                              notify(
                                ok ? t("Caminho copiado.") : t("Não foi possível copiar."),
                                ok ? "ok" : "error",
                              );
                            }
                          }
                        }}
                      >
                        <Icon name={entry.isDir ? "chevron-right" : "link"} size={14} />
                      </button>
                    </span>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      {aCopiar ? (
        <CopiarParaNuvemModal
          contas={accounts.filter((outra) => outra.name !== aCopiar.conta)}
          conta={aCopiar.conta}
          deGoogle={accounts.some(
            (outra) => outra.name === aCopiar.conta && outra.provider === "drive",
          )}
          item={aCopiar.item}
          onClose={() => setACopiar(null)}
          onComecou={() => onCopiaIniciada?.()}
        />
      ) : null}

      {versoesDe ? (
        <VersoesModal
          pasta={versoesDe.pasta}
          caminho={versoesDe.caminho}
          notify={notify}
          onClose={() => setVersoesDe(null)}
          aoRestaurar={() => void recarregarSeAberta()}
        />
      ) : null}

      <p className="muted" style={{ fontSize: "var(--fs-sm)", marginTop: 10 }}>
        {t("Enviar e baixar arquivos avulsos não substitui uma pasta de sincronização: para manter tudo igual nos dois lados, crie um par em")}{" "}
        <strong>{t("Pastas")}</strong>.
        {path ? (
          <>
            {" "}
            <button
              className="link-btn"
              onClick={() => {
                onPath(parentPath(path));
                setQuery("");
              }}
            >
              {t("Voltar um nível")}
            </button>
          </>
        ) : null}
      </p>
    </div>
  );
}
