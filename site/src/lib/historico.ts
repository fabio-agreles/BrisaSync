/**
 * Histórico de versões do site, nos dois idiomas: `texto` é o resumo da página
 * inicial, e `itens` são as notas completas da página /versoes/. Em português elas
 * repetem o CHANGELOG.md palavra por palavra (um teste compara); as linhas que só
 * interessam a quem usou uma versão de teste ficam de fora.
 *
 * Durante o ciclo de RC, as candidatas aparecem dentro da versão "em teste",
 * a mais nova em cima (um teste garante que a primeira é a `VERSION` do site).
 * Quando a versão estável sair: troque `EM_TESTE` por uma entrada em `ESTAVEIS`
 * com o resumo do ciclo inteiro, e as RCs saem do site.
 */
export type Linha = { pt: string; en: string };
export type Versao = { versao: string; data: string; texto: Linha };
export type VersaoEstavel = Versao & { itens: Linha[] };

export const EM_TESTE: { versao: string; candidatas: Versao[] } | null = null;

export const ESTAVEIS: VersaoEstavel[] = [
  {
    versao: "1.3.0",
    data: "2027-01-01",
    texto: {
      pt: "Backup em um só sentido, prévia do que vai mudar, versões anteriores de cada arquivo, cópia entre duas nuvens, horário e bateria, e correções importantes contra perda de arquivos.",
      en: "One-way backup, a preview of what will change, previous versions of each file, copying between two clouds, hours and battery, and important fixes against file loss.",
    },
    itens: [
      {
        pt: "Backup em um só sentido, escolhido ao adicionar a pasta: só do computador para a nuvem ou só da nuvem para o computador. O que você apaga na origem continua na cópia, e o que é trocado fica 30 dias na lixeira.",
        en: "One-way backup, chosen when you add the folder: only from the computer to the cloud, or only from the cloud to the computer. What you delete at the source stays in the copy, and what gets replaced is kept in the trash for 30 days.",
      },
      {
        pt: "Ver o que vai mudar: em Pastas, o app mostra o que seria enviado, baixado e apagado, sem mexer em nada. Ao adicionar uma pasta, Adicionar e ver antes faz o mesmo antes da primeira sincronização.",
        en: "See what will change: in Folders, the app shows what would be uploaded, downloaded and deleted, without touching anything. When you add a folder, Add and preview does the same before the first sync.",
      },
      {
        pt: "Versões anteriores: na aba Arquivos, o relógio ao lado de cada arquivo das suas pastas mostra as versões guardadas nos últimos 30 dias, no computador e na nuvem, e dá para restaurar uma delas como cópia ou escolher onde pôr. Neste computador ficam até 20 por arquivo; na nuvem, uma por dia. A Lixeira lista as deste computador.",
        en: "Previous versions: in the Files tab, the clock next to each file in your folders shows the versions kept in the last 30 days, on the computer and in the cloud, and you can restore one as a copy or choose where to put it. This computer keeps up to 20 per file; the cloud keeps one per day. Trash lists the ones on this computer.",
      },
      {
        pt: "Copiar para outra nuvem: na aba Arquivos, copie um arquivo ou uma pasta de uma conta para outra. Nada é apagado nem substituído no destino, e no fim o app confere o que chegou.",
        en: "Copy to another cloud: in the Files tab, copy a file or a folder from one account to another. Nothing is deleted or replaced at the destination, and at the end the app checks what arrived.",
      },
      {
        pt: "Quando sincronizar sozinho: só num horário, só na tomada quando a bateria está baixa e, no Linux, fora de redes limitadas. Sincronizar agora funciona sempre.",
        en: "When to sync on its own: only during certain hours, only on power when the battery is low and, on Linux, not on metered networks. Sync now always works.",
      },
      {
        pt: "Limite de exclusões de uma vez: além de mais da metade da pasta, o app passa a perguntar antes de apagar mais de 500 arquivos. O número muda em Ajustes → Sincronização.",
        en: "Deletion limit: besides more than half of a folder, the app now asks before deleting more than 500 files. Change the number in Settings → Sync.",
      },
      {
        pt: "Exportar e importar ajustes, regras e pastas em um arquivo, sem senhas nem acessos das contas. As pastas importadas entram desativadas.",
        en: "Export and import settings, rules and folders in one file, without passwords or account access. Imported folders come in turned off.",
      },
      {
        pt: "Espaço das contas: aviso de nuvem quase cheia, número que se atualiza depois de cada mudança e botão para ler na hora. A tela Atividade mostra os dados copiados por dia.",
        en: "Account storage: a warning when a cloud is almost full, a number that updates after every change and a button to read it right away. The Activity screen shows the data copied per day.",
      },
      {
        pt: "Modelos prontos de regras de ignorar (temporários, programação e Office) e um passo a passo mais claro para conectar o Google Drive.",
        en: "Ready-made ignore rules (temporary files, programming and Office) and clearer steps for connecting Google Drive.",
      },
      {
        pt: "Correção importante: parar uma sincronização no meio (pausa, saída, queda) podia fazer a seguinte mandar arquivos bons do computador para a lixeira. Existia na 1.2.1.",
        en: "Important fix: stopping a sync halfway (pause, quit, crash) could make the next one send good files from the computer to the trash. This existed in 1.2.1.",
      },
      {
        pt: "Correção importante: resolver um conflito não apaga mais nada da nuvem. A versão que sai vai para a lixeira na nuvem por 30 dias, mesmo que alguém a tenha acabado de salvar lá; antes ela sumia de vez. Existia na 1.2.1.",
        en: "Important fix: resolving a conflict no longer deletes anything from the cloud. The version that leaves goes to the cloud trash for 30 days, even if someone had just saved it there; before, it was gone for good. This existed in 1.2.1.",
      },
      {
        pt: "Uma pasta cujo disco de rede parou de responder não prende mais as outras depois que você pausa; restos de cópias interrompidas (.partial) não entram mais na sincronização; e o que há dentro de links de pasta não é mais apagado da nuvem.",
        en: "A folder whose network drive stopped responding no longer holds up the others after you pause; leftovers of interrupted copies (.partial) no longer enter the sync; and what is inside folder links is no longer deleted from the cloud.",
      },
      {
        pt: "A janela não ganha mais uma segunda barra de rolagem. Contribuição de Emerson Comar (#9).",
        en: "The window no longer gets a second scrollbar. Contributed by Emerson Comar (#9).",
      },
    ],
  },
  {
    versao: "1.2.1",
    data: "2026-12-20",
    texto: {
      pt: "Lixeira na nuvem: veja quanto a pasta .brisasync-lixeira ocupa em cada conta e esvazie quando quiser; no Google Drive e no OneDrive o espaço volta para a cota.",
      en: "Cloud trash: see how much the .brisasync-lixeira folder takes in each account and empty it whenever you like; on Google Drive and OneDrive the space goes back to your quota.",
    },
    itens: [
      {
        pt: "Na aba Lixeira, a seção Lixeira na nuvem mostra, para cada conta, quanto espaço ocupam as cópias de arquivos apagados ou substituídos guardadas na pasta .brisasync-lixeira, e o botão Esvaziar libera esse espaço sem esperar os 30 dias.",
        en: "In the Trash tab, the Cloud trash section shows, for each account, how much space is taken by the copies of deleted or replaced files kept in the .brisasync-lixeira folder, and the Empty button frees that space without waiting 30 days.",
      },
      {
        pt: "No Google Drive e no OneDrive, esvaziar apaga de vez, sem passar pela lixeira do provedor, que continuaria ocupando a cota. Se a conta não tiver essa permissão, como num drive compartilhado, os arquivos vão para a lixeira do provedor, e o app avisa.",
        en: "On Google Drive and OneDrive, emptying deletes for good, without going through the provider’s own trash, which would keep using your quota. If the account lacks that permission, as in a shared drive, the files go to the provider’s trash and the app tells you.",
      },
      {
        pt: "No Dropbox, os arquivos vão para a área de excluídos, que não conta na cota; no Nextcloud, vão para os arquivos excluídos do servidor, que também não contam na cota.",
        en: "On Dropbox, the files go to the deleted files area, which does not count towards your quota; on Nextcloud, they go to the server’s deleted files, which do not count either.",
      },
      {
        pt: "Pastas que estiverem sincronizando e envios em andamento ficam para depois: nada é apagado no meio de uma sincronização. A cota da conta é atualizada depois de esvaziar.",
        en: "Folders that are syncing and uploads in progress are left for later: nothing is deleted in the middle of a sync. The account’s storage number is updated after emptying.",
      },
      {
        pt: "A limpeza automática de 30 dias e o esvaziar nunca seguem atalhos do Google Drive nem pastas compartilhadas do OneDrive, e só recorrem à lixeira do provedor quando falta permissão para apagar de vez.",
        en: "The automatic 30-day cleanup and emptying never follow Google Drive shortcuts or OneDrive shared folders, and only use the provider’s trash when permission to delete for good is missing.",
      },
    ],
  },
  {
    versao: "1.2.0",
    data: "2026-12-19",
    texto: {
      pt: "Sincronização mais segura contra perda de arquivos, assistentes para conectar o Google Drive e o Dropbox com um projeto próprio, motor rclone 1.76.1, Atividade mais completa e pacotes .deb e .rpm que instalam no Debian, no Ubuntu e no Fedora.",
      en: "Safer syncing against file loss, wizards to connect Google Drive and Dropbox with your own project, the rclone 1.76.1 engine, a more complete Activity screen and .deb and .rpm packages that install on Debian, Ubuntu and Fedora.",
    },
    itens: [
      {
        pt: "Arquivos apagados não voltam sozinhos e nada some sem aviso: quando uma sincronização apagaria mais da metade de uma pasta, ou quando todos os arquivos de um lado aparecem alterados de uma vez, o app para e pergunta o que fazer.",
        en: "Deleted files don’t come back on their own and nothing disappears without notice: when a sync would delete more than half of a folder, or when every file on one side shows up as changed at once, the app stops and asks what to do.",
      },
      {
        pt: "Uma ressincronização sempre espera a sua confirmação e mantém a versão mais nova de cada arquivo; uma sincronização interrompida (pausa, saída, atualização, queda de rede) é retomada na rodada seguinte, sem ressincronizar.",
        en: "A resync always waits for your confirmation and keeps the newest version of each file; an interrupted sync (pause, quit, update, lost connection) resumes on the next run, without resyncing.",
      },
      {
        pt: "Pastas que se sobrepõem são recusadas, uma pasta em disco desconectado não é recriada vazia, e envios, downloads e restaurações nunca substituem um arquivo que apareceu durante a operação.",
        en: "Overlapping folders are refused, a folder on a disconnected drive is not recreated empty, and uploads, downloads and restores never replace a file that appeared during the operation.",
      },
      {
        pt: "Lixeira local de 30 dias, com item próprio na barra lateral. Na nuvem, o que é apagado ou substituído fica 30 dias na pasta .brisasync-lixeira; depois disso o app apaga de vez no Google Drive e no OneDrive quando a conta permite, para não ocupar a cota, e no Dropbox e no Nextcloud os arquivos passam para a área de excluídos do provedor.",
        en: "A 30-day local trash with its own sidebar entry. In the cloud, what is deleted or replaced stays 30 days in the .brisasync-lixeira folder; after that the app deletes it for good on Google Drive and OneDrive when the account allows it, so it does not use your quota, and on Dropbox and Nextcloud the files go to the provider’s deleted files area.",
      },
      {
        pt: "Ao conectar o Google Drive, um assistente guia a criação de um projeto OAuth próprio, e no Dropbox dá para usar um app próprio, cada conta com a própria cota. Login do Google e da Microsoft com PKCE.",
        en: "When connecting Google Drive, a wizard walks you through creating your own OAuth project, and on Dropbox you can use your own app, each account with its own quota. Google and Microsoft sign-in with PKCE.",
      },
      {
        pt: "Motor de sincronização rclone 1.76.1, exigido pelo OneDrive for Business e pelo SharePoint a partir de 1º de abril de 2027.",
        en: "The rclone 1.76.1 sync engine, required by OneDrive for Business and SharePoint from April 1, 2027.",
      },
      {
        pt: "Tela Atividade com filtro por conta, contagens reais, nomes que podem ser copiados, botão Mostrar mais e o motivo real quando uma sincronização para.",
        en: "Activity screen with a filter by account, real counts, names you can copy, a Show more button and the real reason when a sync stops.",
      },
      {
        pt: "Proxy, limite de banda em cada sentido e regras de ignorar que valem de fato. O app avisa quando há versão nova; no Arch e no rpm ele mostra o comando para atualizar pelo terminal.",
        en: "Proxy, bandwidth limits in each direction and ignore rules that really apply. The app tells you when there is a new version; on Arch and rpm it shows the command to update from the terminal.",
      },
      {
        pt: "Linux: o .deb e o .rpm usam a biblioteca Ayatana para o ícone da bandeja e instalam no Debian 12 e 13, no Ubuntu 24.04 e no Fedora; o AppImage cria o próprio atalho; a janela mostra o ícone do BrisaSync no Wayland.",
        en: "Linux: the .deb and the .rpm use the Ayatana library for the tray icon and install on Debian 12 and 13, Ubuntu 24.04 and Fedora; the AppImage creates its own shortcut; the window shows the BrisaSync icon on Wayland.",
      },
      {
        pt: "Interface com atalhos Alt+1 a Alt+7, navegação por teclado, melhor contraste, leitor de tela e textos completos em inglês. O relatório de diagnóstico remove senhas, tokens e o nome da pasta pessoal.",
        en: "Interface with Alt+1 to Alt+7 shortcuts, keyboard navigation, better contrast, screen reader support and complete English texts. The diagnostics report removes passwords, tokens and the name of your home folder.",
      },
    ],
  },
  {
    versao: "1.0.0",
    data: "2026-11-20",
    texto: {
      pt: "Dropbox e Nextcloud, sincronização seletiva de subpastas, detecção rápida de mudanças na nuvem e atualização pelo próprio app.",
      en: "Dropbox and Nextcloud, selective sync of subfolders, fast cloud change detection and updates from within the app.",
    },
    itens: [
      {
        pt: "Suporte a contas Dropbox e Nextcloud no fluxo de conexão.",
        en: "Support for Dropbox and Nextcloud accounts when connecting.",
      },
      {
        pt: "Sincronização seletiva visual de subpastas por perfil.",
        en: "Visual selective sync of subfolders for each folder.",
      },
      {
        pt: "Detecção rápida de alterações remotas no Google Drive e OneDrive.",
        en: "Fast detection of remote changes on Google Drive and OneDrive.",
      },
      {
        pt: "Envio múltiplo de arquivos e pastas por arrastar-e-soltar, animações de progresso e velocidade na bandeja.",
        en: "Upload several files and folders by dragging and dropping, with progress animations and speed in the tray.",
      },
      {
        pt: "Download e instalação de atualizações diretamente pelo aplicativo.",
        en: "Download and install updates straight from the app.",
      },
    ],
  },
];

/** "2026-12-08" -> "08/12/2026" (pt) ou "Dec 8, 2026" (en), sem fuso. */
export function formatarData(iso: string, lang: "pt" | "en"): string {
  const [a, m, d] = iso.split("-").map(Number);
  if (lang === "pt") return `${String(d).padStart(2, "0")}/${String(m).padStart(2, "0")}/${a}`;
  const meses = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  return `${meses[m - 1]} ${d}, ${a}`;
}
