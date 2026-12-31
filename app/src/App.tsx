import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { isPermissionGranted, requestPermission } from "@tauri-apps/plugin-notification";
import { CommandPalette, type PaletteAction } from "./components/CommandPalette";
import { CopiaEntreNuvens } from "./components/CopiaEntreNuvens";
import { AddAccountModal } from "./components/AddAccountModal";
import { AddFolderModal } from "./components/AddFolderModal";
import { PreviaModal } from "./components/PreviaModal";
import { Modal } from "./components/Modal";
import { OnboardingModal } from "./components/OnboardingModal";
import { Sidebar } from "./components/Sidebar";
import { Toasts, type ToastItem } from "./components/Toasts";
import { criarGerenciadorDeAvisos } from "./lib/avisos";
import { TopBar } from "./components/TopBar";
import { useActivity } from "./hooks/useActivity";
import { useEngineStatus } from "./hooks/useEngineStatus";
import { useProfiles } from "./hooks/useProfiles";
import { useUsage } from "./hooks/useUsage";
import { useCopiaEntreNuvens } from "./hooks/useCopiaEntreNuvens";
import { useVolume } from "./hooks/useVolume";
import { api, errorMessage, isDesktop, subscribe } from "./lib/bridge";
import { definirIdioma, t as tr, useIdioma } from "./lib/i18n";
import { eBackup } from "./lib/modoDaPasta";
import { arquivosNaLixeira } from "./lib/versoes";
import type { Account, MudancaNosAjustes, Settings, Snapshot, UpdateInfo, ViewId } from "./lib/types";
import { Activity } from "./views/Activity";
import { Conflicts } from "./views/Conflicts";
import { Trash } from "./views/Trash";
import { TELAS } from "./lib/navegacao";
import { Dashboard } from "./views/Dashboard";
import { Files } from "./views/Files";
import { Folders } from "./views/Folders";
import { Settings as SettingsView, type SettingsTab } from "./views/Settings";

const DEFAULT_SETTINGS: Settings = {
  theme: "system",
  bandwidthUp: "",
  bandwidthDown: "",
  notifications: true,
  ignoreRules: [],
  proxy: "",
  autoRetry: true,
  autoSync: true,
  syncIntervalMin: 5,
  driveClientId: "",
  driveClientSecret: "",
  driveSecretSalvo: false,
  dropboxClientId: "",
  dropboxClientSecret: "",
  dropboxSecretSalvo: false,
  language: "pt",
  closeQuits: false,
  conflictPolicy: "ask",
  checkUpdates: true,
  maxExclusoes: 500,
  janelaInicio: null,
  janelaFim: null,
  pausarNaBateria: null,
  pausarEmRedeLimitada: false,
};

const TITLES: Record<ViewId, { title: string; subtitle: string }> = {
  dashboard: { title: "Visão geral", subtitle: "O estado das suas pastas em uma olhada" },
  files: { title: "Arquivos", subtitle: "Navegue pela nuvem sem baixar nada" },
  folders: { title: "Pastas", subtitle: "Sincronização e backup de cada pasta" },
  activity: { title: "Atividade", subtitle: "Envios, conflitos e erros em ordem" },
  conflicts: { title: "Conflitos", subtitle: "Nada é sobrescrito sem você ver" },
  trash: { title: "Lixeira", subtitle: "Restaure ou apague de vez o que foi descartado" },
  settings: { title: "Ajustes", subtitle: "Contas, banda e comportamento do app" },
};

type ThemePreference = "light" | "dark" | "system";

function initialThemePreference(): ThemePreference {
  const stored = localStorage.getItem("brisasync.theme");
  if (stored === "light" || stored === "dark" || stored === "system") return stored;
  return "system";
}

export default function App() {
  const [view, setView] = useState<ViewId>("dashboard");
  const [themePreference, setThemePreference] = useState<ThemePreference>(initialThemePreference);
  const [systemDark, setSystemDark] = useState<boolean>(
    () => window.matchMedia("(prefers-color-scheme: dark)").matches,
  );
  const resolvedTheme: "light" | "dark" =
    themePreference === "system" ? (systemDark ? "dark" : "light") : themePreference;
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [settings, setSettings] = useState<Settings>(DEFAULT_SETTINGS);
  const [filesAccount, setFilesAccount] = useState("");
  const [filesPath, setFilesPath] = useState("");
  const [autostart, setAutostart] = useState(false);
  const [autostartBusy, setAutostartBusy] = useState(false);
  const [conflictCount, setConflictCount] = useState(0);
  const [trashCount, setTrashCount] = useState(0);
  const [lixeiraTick, setLixeiraTick] = useState(0);
  // Releitura da tela Conflitos quando uma rodada termina com ela aberta.
  const [conflitosTick, setConflitosTick] = useState(0);
  const viewRef = useRef(view);
  viewRef.current = view;
  // Versão nova achada pela procura automática (Rust): selo em Ajustes e o
  // botão de atualizar já pronto em Ajustes → Sobre.
  const [atualizacao, setAtualizacao] = useState<UpdateInfo | null>(null);
  // Nome da conta → e-mail. Vazio quando não dá para descobrir (OneDrive, conta
  // sem token): o cartão cai para o nome do provedor.
  const [emails, setEmails] = useState<Record<string, string>>({});
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [addAccountOpen, setAddAccountOpen] = useState(false);
  const [settingsTabRequest, setSettingsTabRequest] = useState<{
    tab: SettingsTab;
    nonce: number;
  } | null>(null);
  const [addFolderOpen, setAddFolderOpen] = useState(false);
  // Pasta com a prévia aberta; `nova` = acabou de ser adicionada, desativada.
  const [previa, setPrevia] = useState<{ id: string; nova: boolean } | null>(null);
  const [initialLoaded, setInitialLoaded] = useState(false);
  const [onboardingDismissed, setOnboardingDismissed] = useState(
    () => localStorage.getItem("brisasync.onboardingDismissed") === "1",
  );
  // Pedido de saída vindo da bandeja (ou de Ajustes) com tarefa rodando:
  // `hidden` diz se a janela estava escondida — ao "continuar em segundo plano"
  // ela volta a sumir em vez de ficar aberta à toa.
  const [exitRequest, setExitRequest] = useState<{
    hidden: boolean;
    syncing: boolean;
    transferring: boolean;
  } | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  // Assina o idioma: trocar de idioma em Ajustes redesenha o app inteiro,
  // inclusive os rótulos memorizados da paleta de comandos.
  const idioma = useIdioma();

  // Avisos: ok e info somem sozinhos; erro fica até ser dispensado (lib/avisos.ts).
  const avisos = useRef(criarGerenciadorDeAvisos((fn) => setToasts(fn)));
  const notify = avisos.current.notify;
  const dismissToast = avisos.current.dismiss;

  const { activity, setActivity, refreshActivity, clearActivity } = useActivity(notify);
  const { usage, usageErro, usageLendo, refreshUsage, cotaMudou } = useUsage();
  const { volume, refreshVolume } = useVolume();
  const entreNuvens = useCopiaEntreNuvens(notify);
  const conteudo = useRef<HTMLElement>(null);
  const [profilesState, setProfilesState] = useState<import("./lib/types").Profile[]>([]);
  const {
    engine,
    setEngine,
    snapshot,
    setSnapshot,
    syncAll,
    togglePause,
    pauseFor,
  } = useEngineStatus(profilesState, notify);
  const {
    profiles,
    removendo,
    setProfiles,
    refreshProfiles,
    syncProfile,
    updateProfile,
    deleteProfile,
    addFolder,
  } = useProfiles(notify, setSnapshot);

  useEffect(() => {
    setProfilesState(profiles);
  }, [profiles]);

  // Idioma: a preferência vem dos ajustes (padrão "pt"). O efeito cobre tanto a
  // carga inicial quanto a troca em Ajustes, inclusive quando o backend avisa.
  useEffect(() => {
    definirIdioma(settings.language === "en" ? "en" : "pt");
  }, [settings.language]);

  // A bandeja e o tema "system" acompanham o tema do sistema operacional:
  // se o sistema for escuro, o ícone na bandeja deve ser claro.
  useEffect(() => {
    const mediaQuery = window.matchMedia("(prefers-color-scheme: dark)");
    const updateSystemTheme = (sistemaEscuro: boolean) => {
      setSystemDark(sistemaEscuro);
      void api.setTrayTheme(sistemaEscuro).catch(() => undefined);
    };

    updateSystemTheme(mediaQuery.matches);

    const listener = (event: MediaQueryListEvent) => updateSystemTheme(event.matches);
    mediaQuery.addEventListener("change", listener);
    return () => mediaQuery.removeEventListener("change", listener);
  }, []);

  useEffect(() => {
    document.documentElement.dataset.theme = resolvedTheme;
    localStorage.setItem("brisasync.theme", themePreference);
  }, [resolvedTheme, themePreference]);

  // Só o que o backend devolveu vira estado: se salvar falhar, a tela continua
  // com o que de fato está gravado. O save fica fora do updater do
  // `setSettings` (que o React pode repetir) e os saves entram numa fila: cada
  // um parte do resultado do anterior, senão dois toques seguidos mandariam
  // objetos inteiros e o segundo desfaria o primeiro. A releitura vinda de
  // `settings://changed` entra na mesma fila, senão uma resposta atrasada
  // sobrescreveria um save mais novo.
  const settingsRef = useRef(settings);
  useEffect(() => {
    settingsRef.current = settings;
  }, [settings]);
  const filaSalvar = useRef<Promise<unknown>>(Promise.resolve());
  // Contador da lixeira na barra lateral (a tela Lixeira o mantém em dia quando aberta).
  const lerLixeira = useCallback(() => {
    void api
      .listTrash()
      .then((lista) => setTrashCount(arquivosNaLixeira(lista)))
      .catch(() => undefined);
  }, []);
  const updateSettings = useCallback(
    (mudanca: MudancaNosAjustes): Promise<boolean> => {
      const tarefa = filaSalvar.current.then(async () => {
        const atuais = settingsRef.current;
        const next = {
          ...atuais,
          ...(typeof mudanca === "function" ? mudanca(atuais) : mudanca),
        };
        try {
          const saved = await api.saveSettings(next);
          const merged = { ...next, ...saved };
          settingsRef.current = merged;
          setSettings(merged);
          return true;
        } catch (cause) {
          notify(errorMessage(cause), "error");
          return false;
        }
      });
      filaSalvar.current = tarefa;
      return tarefa;
    },
    [notify],
  );

  // Os ajustes mudaram fora da tela (importação, bandeja). O tema tem estado
  // próprio, que só segue o gravado quando ele de fato mudou por fora: depois de
  // um save daqui os dois já são iguais.
  const relerAjustes = useCallback(() => {
    filaSalvar.current = filaSalvar.current.then(async () => {
      try {
        const merged = { ...DEFAULT_SETTINGS, ...(await api.getSettings()) };
        const { theme } = merged;
        if (
          theme !== settingsRef.current.theme &&
          (theme === "light" || theme === "dark" || theme === "system")
        ) {
          setThemePreference(theme);
        }
        settingsRef.current = merged;
        setSettings(merged);
      } catch {
        // Fica com o que já está na tela.
      }
    });
  }, []);

  const relerTudo = useCallback(() => {
    relerAjustes();
    void refreshProfiles().catch(() => undefined);
    void refreshActivity().catch(() => undefined);
  }, [relerAjustes, refreshProfiles, refreshActivity]);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      // Cada parte aplica o que veio: sem o rclone (ou com ele falhando) o app
      // ainda abre com perfis, ajustes e atividade, e avisa do motor.
      const [engineStatus, accountList, profileList, info] = await Promise.allSettled([
        api.engineStatus(),
        api.listAccounts(),
        api.listProfiles(),
        api.getSettings(),
      ]);
      if (cancelled) return;
      if (engineStatus.status === "fulfilled") {
        setEngine(engineStatus.value);
      } else {
        setEngine({ available: false, version: null, binary: null, accounts: 0 });
        notify(errorMessage(engineStatus.reason), "error");
      }
      if (accountList.status === "fulfilled") {
        const lista = accountList.value;
        setAccounts(lista);
        // Mantém a conta escolhida em Arquivos; só cai para a primeira quando ela
        // não existe mais (conta removida) ou na primeira abertura.
        setFilesAccount((atual) =>
          lista.some((item) => item.name === atual) ? atual : lista[0]?.name ?? "",
        );
      } else if (engineStatus.status === "fulfilled") {
        // O motor respondeu mas não listou as contas: o aviso é este.
        notify(errorMessage(accountList.reason), "error");
      }
      if (profileList.status === "fulfilled") setProfiles(profileList.value);
      if (info.status === "fulfilled") {
        const mergedSettings = { ...DEFAULT_SETTINGS, ...info.value };
        if (
          mergedSettings.theme === "light" ||
          mergedSettings.theme === "dark" ||
          mergedSettings.theme === "system"
        ) {
          setThemePreference(mergedSettings.theme);
        }
        settingsRef.current = mergedSettings;
        setSettings(mergedSettings);
      }
      const [auto, atividade, estado] = await Promise.allSettled([
        api.autostartEnabled(),
        api.recentActivity(),
        api.syncStatus(),
      ]);
      if (cancelled) return;
      setAutostart(auto.status === "fulfilled" ? auto.value : false);
      if (atividade.status === "fulfilled") setActivity(atividade.value);
      if (estado.status === "fulfilled") setSnapshot(estado.value);
      void refreshUsage();
      void api.accountEmails().then(setEmails).catch(() => undefined);
      setInitialLoaded(true);
      lerLixeira();
      // Varredura recursiva das pastas: fora da abertura, a tela não espera por ela.
      void api
        .scanConflicts()
        .then((lista) => {
          if (!cancelled) setConflictCount(lista.length);
        })
        .catch(() => {
          if (!cancelled) setConflictCount(0);
        });
    })();
    return () => {
      cancelled = true;
    };
  }, [notify, lerLixeira]);

  useEffect(() => {
    if (!isDesktop || !settings.notifications) return;
    void (async () => {
      try {
        if (!(await isPermissionGranted())) await requestPermission();
      } catch {
        // Sem permissão: o app segue funcionando, apenas sem avisos.
      }
    })();
  }, [settings.notifications]);

  // Mantém a versão mais recente de syncAll acessível ao listener da bandeja sem
  // reassinar o evento a cada mudança de estado.
  const syncAllRef = useRef<(() => Promise<void>) | null>(null);
  const releituraTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const releituraPesada = useRef(false);
  const releituraDaCota = useRef(false);
  const varrendoConflitos = useRef(false);
  const conflitosDeNovo = useRef(false);

  useEffect(() => {
    let ativo = true;
    // Uma varredura por vez: pedidos durante uma em curso viram uma só repetição.
    const varrerConflitos = () => {
      if (varrendoConflitos.current) {
        conflitosDeNovo.current = true;
        return;
      }
      varrendoConflitos.current = true;
      void api
        .scanConflicts()
        .then((lista) => {
          // Com a tela Conflitos aberta, a lista dela manda no contador.
          if (ativo && viewRef.current !== "conflicts") setConflictCount(lista.length);
        })
        .catch(() => undefined)
        .finally(() => {
          varrendoConflitos.current = false;
          if (conflitosDeNovo.current && ativo) {
            conflitosDeNovo.current = false;
            varrerConflitos();
          }
        });
    };
    const disposers = [
      subscribe("sync://snapshot", (payload) => setSnapshot(payload as Snapshot)),
      // Rajadas de eventos viram uma releitura só (1 s). Sem payload (perfil
      // editado, upload...) a releitura é leve: perfis, atividade e estado. Só
      // quando o monitor diz que uma rodada terminou (`concluidas > 0`) vêm
      // também as contas (`rclone config dump`) e a varredura de conflitos.
      subscribe("sync://changed", (payload) => {
        const concluidas =
          payload && typeof payload === "object" && "concluidas" in payload
            ? Number((payload as { concluidas: unknown }).concluidas)
            : 0;
        if (concluidas > 0) releituraPesada.current = true;
        // Envio e conflito resolvido mudam a nuvem sem rodada (`cota: true`).
        if (concluidas > 0 || (payload as { cota?: boolean } | null | undefined)?.cota === true) {
          releituraDaCota.current = true;
        }
        if (releituraTimer.current !== null) return;
        releituraTimer.current = setTimeout(() => {
          releituraTimer.current = null;
          const pesada = releituraPesada.current;
          releituraPesada.current = false;
          void refreshProfiles().catch(() => undefined);
          void refreshActivity().catch(() => undefined);
          void refreshVolume();
          if (releituraDaCota.current) cotaMudou();
          releituraDaCota.current = false;
          void api.syncStatus().then(setSnapshot).catch(() => undefined);
          if (!pesada) return;
          void api.listAccounts().then(setAccounts).catch(() => undefined);
          // Uma rodada pode ter acabado de criar (ou o usuário resolvido) um
          // conflito: o contador da barra lateral só era lido na abertura. Com
          // a tela Conflitos aberta, ela relê a lista e é a fonte do contador
          // (uma varredura só, sem duas respostas disputando o número).
          if (viewRef.current === "conflicts") setConflitosTick((n) => n + 1);
          else varrerConflitos();
          lerLixeira();
          setLixeiraTick((n) => n + 1);
        }, 1000);
      }),
      subscribe("update://available", (payload) => setAtualizacao(payload as UpdateInfo)),
      subscribe("settings://changed", relerAjustes),
      // “Sincronizar agora” pela bandeja: mostra a visão geral e dispara as pastas.
      subscribe("ui://sync-all", () => {
        setView("dashboard");
        void syncAllRef.current?.();
      }),
      // “Sair” com sincronização rodando: o Rust trouxe a janela à frente e
      // pediu a pergunta. O texto vem do estado da interface, sempre atualizado.
      subscribe("ui://confirm-exit", (payload) => {
        const pedido = (payload ?? {}) as {
          hidden?: boolean;
          syncing?: boolean;
          transferring?: boolean;
        };
        setExitRequest({
          hidden: pedido.hidden === true,
          // Sem detalhe (aviso antigo), vale o texto da sincronização.
          syncing: pedido.syncing !== false,
          transferring: pedido.transferring === true,
        });
      }),
    ];
    return () => {
      ativo = false;
      conflitosDeNovo.current = false;
      disposers.forEach((dispose) => dispose());
      if (releituraTimer.current !== null) clearTimeout(releituraTimer.current);
      releituraTimer.current = null;
    };
  }, [refreshActivity, refreshProfiles, setSnapshot, lerLixeira, relerAjustes, cotaMudou]);

  useEffect(() => {
    syncAllRef.current = syncAll;
  }, [syncAll]);

  // O aviso do Rust pode ter saído antes de a interface abrir (app iniciado
  // na bandeja): pergunta uma vez o que ele já achou.
  useEffect(() => {
    void api
      .pendingUpdate()
      .then((info) => {
        if (info) setAtualizacao(info);
      })
      .catch(() => undefined);
  }, []);

  const changeTheme = useCallback(
    (next: ThemePreference) => {
      setThemePreference(next);
      void updateSettings({ theme: next });
    },
    [updateSettings],
  );

  const changeAutostart = useCallback(
    async (enabled: boolean) => {
      setAutostartBusy(true);
      try {
        // A resposta é o estado final do sistema, que pode não ser o pedido
        // (dentro do Flatpak quem escreve o arquivo é o portal).
        const value = await api.setAutostart(enabled);
        setAutostart(value);
        notify(
          value
            ? tr("BrisaSync abrirá junto com o sistema.")
            : tr("Início automático desativado."),
          "ok",
        );
      } catch (cause) {
        notify(errorMessage(cause), "error");
        setAutostart(await api.autostartEnabled().catch(() => enabled));
      } finally {
        setAutostartBusy(false);
      }
    },
    [notify],
  );

  const removeAccount = useCallback(
    async (name: string) => {
      try {
        await api.deleteAccount(name);
        const lista = await api.listAccounts();
        setAccounts(lista);
        setFilesAccount((atual) =>
          lista.some((item) => item.name === atual) ? atual : lista[0]?.name ?? "",
        );
        void refreshUsage();
        void api.accountEmails().then(setEmails).catch(() => undefined);
        notify(tr("Conta “{nome}” removida.", { nome: name }), "ok");
      } catch (cause) {
        notify(errorMessage(cause), "error");
      }
    },
    [notify],
  );

  const addAccount = useCallback(
    async (
      provider: string,
      name: string,
      extra?: { url?: string; user?: string; pass?: string; clientId?: string; clientSecret?: string },
    ) => {
      const account = await api.connectAccount(provider, name, extra);
      setAccounts(await api.listAccounts());
      setFilesAccount(account.name);
      setFilesPath("");
      void api.accountEmails().then(setEmails).catch(() => undefined);
      notify(tr("Conta “{nome}” conectada.", { nome: account.name }), "ok");
    },
    [notify],
  );

  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        // Com outro diálogo aberto a paleta não abre por cima dele; fechar a
        // própria paleta continua valendo.
        if (document.querySelector('[role="dialog"]:not([data-palette])')) return;
        setPaletteOpen((open) => !open);
        return;
      }
      if (event.key === "Escape") {
        setPaletteOpen(false);
        return;
      }
      // Só Alt+número: tecla de caractere único sem modificador dispararia
      // sem querer para quem usa voz ou teclado adaptado (WCAG 2.1.4).
      if (!event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
      // Com uma janela modal aberta (inclusive a paleta) o atalho não vale: a
      // tela de trás não pode mudar nem a paleta abrir por cima.
      if (document.querySelector('[role="dialog"]')) return;
      // `code` em vez de `key`: no macOS Alt+1 produz outro caractere.
      const digito = /^Digit([1-9])$/.exec(event.code ?? "");
      const index = digito ? Number(digito[1]) - 1 : -1;
      if (index >= 0 && index < TELAS.length) {
        event.preventDefault();
        setView(TELAS[index].id);
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);

  const pastaDaPrevia = profiles.find((profile) => profile.id === previa?.id);

  const paletteActions = useMemo<PaletteAction[]>(() => {
    const nav: PaletteAction[] = TELAS.map(({ id, label, icon, shortcut }) => ({
      id: `go-${id}`,
      label: tr(label),
      group: tr("Ir para"),
      icon,
      shortcut,
      run: () => setView(id),
    }));

    const actions: PaletteAction[] = [
      {
        id: "sync",
        label: tr("Sincronizar agora"),
        group: tr("Sincronização"),
        icon: "refresh",
        run: () => void syncAll(),
      },
      {
        id: "pause",
        label: snapshot.paused ? tr("Retomar sincronização") : tr("Pausar tudo"),
        group: tr("Sincronização"),
        icon: snapshot.paused ? "play" : "pause",
        run: () => void togglePause(),
      },
      {
        id: "add-folder",
        label: tr("Adicionar pasta"),
        group: tr("Sincronização"),
        icon: "plus",
        run: () => setAddFolderOpen(true),
      },
      {
        id: "add-account",
        label: tr("Conectar conta"),
        group: tr("Sincronização"),
        icon: "link",
        run: () => setAddAccountOpen(true),
      },
      {
        id: "theme",
        label: resolvedTheme === "light" ? tr("Ativar tema escuro") : tr("Ativar tema claro"),
        group: tr("Sistema"),
        icon: resolvedTheme === "light" ? "moon" : "sun",
        run: () => changeTheme(resolvedTheme === "light" ? "dark" : "light"),
      },
      {
        id: "quit",
        label: tr("Sair do BrisaSync"),
        group: tr("Sistema"),
        icon: "x",
        run: () => void api.requestQuit(),
      },
    ];

    return [...nav, ...actions];
  }, [idioma, snapshot.paused, syncAll, resolvedTheme, togglePause, changeTheme]);

  const meta = TITLES[view];

  const dismissOnboarding = useCallback(() => {
    localStorage.setItem("brisasync.onboardingDismissed", "1");
    setOnboardingDismissed(true);
  }, []);

  useEffect(() => {
    if (profiles.length > 0 && !onboardingDismissed) {
      dismissOnboarding();
    }
  }, [profiles.length, onboardingDismissed, dismissOnboarding]);

  const showOnboarding =
    initialLoaded &&
    !onboardingDismissed &&
    !addAccountOpen &&
    !addFolderOpen &&
    profiles.length === 0;

  return (
    <div className="app">
      <Sidebar
        view={view}
        onNavigate={setView}
        folderCount={profiles.length}
        conflictCount={conflictCount}
        trashCount={trashCount}
        updateAvailable={atualizacao !== null}
        engine={engine}
        closeQuits={settings.closeQuits}
      />

      <div className="main">
        <TopBar
          title={tr(meta.title)}
          subtitle={tr(meta.subtitle)}
          snapshot={snapshot}
          profiles={profiles}
          theme={resolvedTheme}
          onToggleTheme={() => changeTheme(resolvedTheme === "light" ? "dark" : "light")}
          onOpenPalette={() => setPaletteOpen(true)}
          onStatusClick={() => setView("dashboard")}
        />

        <main className="content" ref={conteudo} tabIndex={-1}>
          {entreNuvens.copia ? (
            <CopiaEntreNuvens
              copia={entreNuvens.copia}
              profiles={profiles}
              onCancelar={() => void entreNuvens.cancelar()}
              onPular={() => void entreNuvens.pular()}
              onDispensar={() => {
                // O botão some com o painel; o foco fica no conteúdo.
                conteudo.current?.focus({ preventScroll: true });
                void entreNuvens.dispensar();
              }}
            />
          ) : null}
          {view === "dashboard" ? (
            <Dashboard
              snapshot={snapshot}
              accounts={accounts}
              profiles={profiles}
              activity={activity}
              usage={usage}
              usageErro={usageErro}
              volume={volume}
              emails={emails}
              onRefreshUsage={() => void refreshUsage(true)}
              usageLendo={usageLendo}
              onSyncAll={() => void syncAll()}
              onTogglePause={() => void togglePause()}
              onPauseFor={(mins) => void pauseFor(mins)}
              onAddAccount={() => setAddAccountOpen(true)}
              onOpenActivity={() => setView("activity")}
              onOpenFolders={() => setView("folders")}
              onSyncProfile={(id) => void syncProfile(id)}
              onDeleteAccount={removeAccount}
            />
          ) : null}

          {view === "files" ? (
            <Files
              accounts={accounts}
              account={filesAccount}
              path={filesPath}
              onAccount={setFilesAccount}
              onPath={setFilesPath}
              onAddAccount={() => setAddAccountOpen(true)}
              onOpenAccounts={() => setView("dashboard")}
              copiando={entreNuvens.andando}
              onCopiaIniciada={() => void entreNuvens.reler()}
              profiles={profiles}
              notify={notify}
            />
          ) : null}

          {view === "folders" ? (
            <Folders
              profiles={profiles}
              accounts={accounts}
              onAddFolder={() => setAddFolderOpen(true)}
              onUpdate={updateProfile}
              onDelete={(id) => void deleteProfile(id)}
              onSync={(id, resync, force) => void syncProfile(id, resync, force)}
              onPreview={(id) => setPrevia({ id, nova: false })}
              onOpenAccounts={() => setView("dashboard")}
              // Esperando o horário, a tomada ou outra rede, nada repete por ora.
              repeticaoAutomatica={
                (settings.autoRetry || settings.autoSync) && !snapshot.esperando
              }
              runningProfiles={snapshot.runningProfiles}
              queuedProfiles={snapshot.queuedProfiles}
              esperando={snapshot.esperando}
              esperandoPastas={snapshot.esperandoPastas}
              removendo={removendo}
              notify={notify}
            />
          ) : null}

          {view === "activity" ? (
            <Activity entries={activity} onClear={clearActivity} accounts={accounts} profiles={profiles} />
          ) : null}

          {view === "conflicts" ? (
            <Conflicts
              notify={notify}
              onCount={setConflictCount}
              onTrashChanged={lerLixeira}
              recarregar={conflitosTick}
            />
          ) : null}

          {view === "trash" ? <Trash
              notify={notify}
              onCountChange={setTrashCount}
              recarregar={lixeiraTick}
              profiles={profiles}
              accounts={accounts}
              onCloudTrashEmptied={cotaMudou}
            /> : null}

          {view === "settings" ? (
            <SettingsView
              settings={settings}
              theme={themePreference}
              engine={engine}
              accounts={accounts}
              autostart={autostart}
              autostartBusy={autostartBusy}
              requestedTab={settingsTabRequest}
              atualizacao={atualizacao}
              onAtualizacao={setAtualizacao}
              onUpdate={updateSettings}
              onTheme={changeTheme}
              onAutostart={(enabled) => void changeAutostart(enabled)}
              onAddAccount={() => setAddAccountOpen(true)}
              onImportado={relerTudo}
              notify={notify}
            />
          ) : null}
        </main>
      </div>

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        actions={paletteActions}
      />

      {showOnboarding ? (
        <OnboardingModal
          hasAccount={accounts.length > 0}
          onConnectAccount={() => setAddAccountOpen(true)}
          onAddFolder={() => setAddFolderOpen(true)}
          onDismiss={dismissOnboarding}
        />
      ) : null}

      {addAccountOpen ? (
        <AddAccountModal
          onClose={() => setAddAccountOpen(false)}
          onConnect={addAccount}
          onOpenSettings={(secao) => {
            setAddAccountOpen(false);
            setSettingsTabRequest({ tab: "contas", nonce: Date.now() });
            setView("settings");
            setTimeout(() => {
              document
                .getElementById(secao)
                ?.scrollIntoView({ behavior: "smooth", block: "start" });
            }, 80);
          }}
        />
      ) : null}

      {addFolderOpen ? (
        <AddFolderModal
          accounts={accounts}
          defaultAccount={filesAccount}
          onClose={() => setAddFolderOpen(false)}
          onCreate={async (input, verAntes) => {
            const nova = await addFolder(input, verAntes);
            if (verAntes) setPrevia({ id: nova.id, nova: true });
          }}
          notify={notify}
        />
      ) : null}

      {previa && pastaDaPrevia ? (
        <PreviaModal
          key={previa.id}
          profile={pastaDaPrevia}
          nova={previa.nova}
          profiles={profiles}
          runningProfiles={snapshot.runningProfiles}
          onClose={() => setPrevia(null)}
          onSairSemEscolher={() =>
            notify(tr("Pasta adicionada, mas desativada. Ative em Pastas quando quiser."), "info")
          }
          onSync={async (insistir) => {
            if (!pastaDaPrevia.enabled) {
              const ativou = await updateProfile({ id: pastaDaPrevia.id, enabled: true });
              if (!ativou) return;
            }
            // Em dois sentidos, a primeira é sempre a que junta os dois lados.
            const juntar = previa.nova && !eBackup(pastaDaPrevia);
            await syncProfile(pastaDaPrevia.id, juntar || insistir);
          }}
          onDelete={() => deleteProfile(pastaDaPrevia.id)}
        />
      ) : null}

      {exitRequest ? (
        <Modal
          title={tr("Sair do BrisaSync?")}
          onClose={() => {
            // Fechar a pergunta é responder "continua": nada é interrompido.
            setExitRequest(null);
            if (exitRequest.hidden) void api.hideWindow();
          }}
          footer={
            <>
              <button
                className="btn ghost"
                onClick={() => {
                  // Igual a fechar a pergunta: nada é interrompido.
                  setExitRequest(null);
                  if (exitRequest.hidden) void api.hideWindow();
                }}
              >
                {tr("Cancelar")}
              </button>
              <button
                className="btn danger"
                onClick={() => {
                  setExitRequest(null);
                  void api.quitApp();
                }}
              >
                {tr("Sair e interromper")}
              </button>
              <button
                className="btn primary"
                autoFocus
                onClick={() => {
                  setExitRequest(null);
                  if (exitRequest.hidden) void api.hideWindow();
                }}
              >
                {tr("Continuar em segundo plano")}
              </button>
            </>
          }
        >
          {exitRequest.syncing ? (
            <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
              {tr(
                "A sincronização está rodando agora. Se o app for encerrado no meio, a próxima execução pode precisar refazer a comparação da pasta inteira.",
              )}
            </p>
          ) : null}
          {exitRequest.transferring ? (
            <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
              {entreNuvens.andando
                ? tr(
                    "Há uma cópia entre nuvens em andamento. Se o app for encerrado agora, ela para e não continua sozinha; repetir a cópia completa o que faltar.",
                  )
                : tr(
                    "Há um envio ou download da aba Arquivos em andamento. Se o app for encerrado agora, ele é interrompido e o arquivo fica incompleto.",
                  )}
            </p>
          ) : null}
          {snapshot.jobs > 0 ? (
            <p style={{ fontSize: "var(--fs-md)", color: "var(--muted)" }}>
              {tr(
                snapshot.jobs === 1
                  ? "{n} tarefa em andamento"
                  : "{n} tarefas em andamento",
                { n: snapshot.jobs },
              )}
            </p>
          ) : null}
        </Modal>
      ) : null}

      <Toasts items={toasts} onDismiss={dismissToast} />
    </div>
  );
}
