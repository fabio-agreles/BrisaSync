import { defineDict, type Lang } from "@/i18n";

/** Textos fixos da página /recursos/. */
export const recursosDict = defineDict(
  {
    meta_title: "Tudo o que o BrisaSync faz — recursos",
    meta_desc: "A lista completa do que o BrisaSync faz: sincronização e backup, proteções, versões anteriores, cópia entre nuvens, horário, bateria e mais. E o que ele não faz.",
    eyebrow: "Recursos",
    title_a: "Tudo o que ele faz, ",
    title_i: "sem letra miúda.",
    lead: "Todos os recursos do aplicativo, por assunto. No fim da página, o que ele não faz.",
    shot_trash: "Tela Lixeira do BrisaSync, com os arquivos guardados no computador e o espaço da lixeira na nuvem",
    shot_files: "Tela Arquivos do BrisaSync, navegando por uma conta do Google Drive",
    shot_caption: "Captura real do aplicativo. Os dados exibidos são de exemplo.",
    more_kicker: "O que chegou em cada versão",
    more_title: "Histórico de versões",
  },
  {
    meta_title: "Everything BrisaSync does — features",
    meta_desc: "The full list of what BrisaSync does: sync and backup, safeguards, previous versions, copying between clouds, hours, battery and more. And what it does not do.",
    eyebrow: "Features",
    title_a: "Everything it does, ",
    title_i: "no fine print.",
    lead: "Every feature of the app, by topic. At the end of the page, what it does not do.",
    shot_trash: "BrisaSync Trash screen, with the files kept on the computer and the cloud trash space",
    shot_files: "BrisaSync Files screen, browsing a Google Drive account",
    shot_caption: "Real screenshot of the app. The data shown is sample data.",
    more_kicker: "What came in each version",
    more_title: "Release history",
  },
);

type Texto = Record<Lang, string>;
export type Recurso = { nome: Texto; texto: Texto };
export type Grupo = { id: string; titulo: Texto; recursos: Recurso[] };

/** Só entra aqui o que existe na versão publicada. Os nomes de botões são os da tela. */
export const GRUPOS: Grupo[] = [
  {
    id: "contas",
    titulo: { pt: "Contas", en: "Accounts" },
    recursos: [
      {
        nome: { pt: "Quatro nuvens no mesmo lugar", en: "Four clouds in one place" },
        texto: {
          pt: "Google Drive, OneDrive, Dropbox e Nextcloud, com várias contas ao mesmo tempo, inclusive do mesmo provedor.",
          en: "Google Drive, OneDrive, Dropbox and Nextcloud, with several accounts at once, even from the same provider.",
        },
      },
      {
        nome: { pt: "Login na página do provedor", en: "Sign-in on the provider’s own page" },
        texto: {
          pt: "Você entra pelo navegador, no site do Google, da Microsoft ou do Dropbox. No Nextcloud, informa o servidor e uma senha de aplicativo.",
          en: "You sign in from your browser, on the Google, Microsoft or Dropbox website. For Nextcloud, you enter your server and an app password.",
        },
      },
      {
        nome: { pt: "Projeto próprio no Google e no Dropbox", en: "Your own project on Google and Dropbox" },
        texto: {
          pt: "No Google Drive, um assistente guia a criação de um projeto seu, com a sua própria cota de pedidos. No Dropbox, usar um app seu é opcional.",
          en: "On Google Drive, a wizard walks you through creating your own project, with its own request quota. On Dropbox, using your own app is optional.",
        },
      },
      {
        nome: { pt: "Espaço de cada conta", en: "Storage for each account" },
        texto: {
          pt: "A Visão geral mostra quanto cada nuvem tem ocupado e avisa quando está quase cheia. Um botão lê o número na hora.",
          en: "The Overview shows how much of each cloud is used and warns you when it is almost full. A button reads the number right away.",
        },
      },
    ],
  },
  {
    id: "sincronizar",
    titulo: { pt: "Sincronização e backup", en: "Sync and backup" },
    recursos: [
      {
        nome: { pt: "Dois sentidos", en: "Two-way" },
        texto: {
          pt: "A pasta do computador e a da nuvem ficam iguais: o que muda de um lado vai para o outro.",
          en: "The folder on your computer and the one in the cloud stay the same: what changes on one side goes to the other.",
        },
      },
      {
        nome: { pt: "Backup em um só sentido", en: "One-way backup" },
        texto: {
          pt: "Copie só do computador para a nuvem, ou só da nuvem para o computador. O que você apaga na origem continua na cópia.",
          en: "Copy only from the computer to the cloud, or only from the cloud to the computer. What you delete at the source stays in the copy.",
        },
      },
      {
        nome: { pt: "Prévia antes de sincronizar", en: "Preview before syncing" },
        texto: {
          pt: "“Ver o que vai mudar” lista o que seria enviado, baixado e apagado, sem mexer em nada.",
          en: "“See what will change” lists what would be uploaded, downloaded and deleted, without touching anything.",
        },
      },
      {
        nome: { pt: "Só as subpastas que você quer", en: "Only the subfolders you want" },
        texto: {
          pt: "Marque e desmarque subpastas numa lista, sem escrever regras.",
          en: "Tick and untick subfolders in a list, without writing any rules.",
        },
      },
      {
        nome: { pt: "Mudanças percebidas rápido", en: "Changes noticed quickly" },
        texto: {
          pt: "O que muda no computador sobe em segundos. No Google Drive, no OneDrive e no Dropbox, uma consulta leve procura novidades a cada 30 segundos. A conferência completa roda a cada 1 a 60 minutos, e cada pasta pode ter o seu intervalo.",
          en: "What changes on your computer goes up in seconds. On Google Drive, OneDrive and Dropbox, a light check looks for news every 30 seconds. The full check runs every 1 to 60 minutes, and each folder can have its own interval.",
        },
      },
      {
        nome: { pt: "Regras de ignorar", en: "Ignore rules" },
        texto: {
          pt: "Deixe de fora arquivos por nome ou tipo. Há modelos prontos para temporários, programação e Office.",
          en: "Leave files out by name or type. There are ready-made sets for temporary files, programming and Office.",
        },
      },
    ],
  },
  {
    id: "protecoes",
    titulo: { pt: "Proteções", en: "Safeguards" },
    recursos: [
      {
        nome: { pt: "Um lado vazio não apaga o outro", en: "An empty side never erases the other" },
        texto: {
          pt: "Se uma pasta some ou aparece vazia de repente, a sincronização para.",
          en: "If a folder disappears or suddenly shows up empty, syncing stops.",
        },
      },
      {
        nome: { pt: "Muitas exclusões pedem confirmação", en: "Large deletions ask first" },
        texto: {
          pt: "O app pergunta antes de apagar mais da metade de uma pasta, ou mais de 500 arquivos de uma vez. Você muda esse número.",
          en: "The app asks before deleting more than half of a folder, or more than 500 files at once. You can change that number.",
        },
      },
      {
        nome: { pt: "Conflitos lado a lado", en: "Conflicts side by side" },
        texto: {
          pt: "Quando o mesmo arquivo muda nos dois lados, as duas versões ficam guardadas. Você compara e escolhe uma, ou mantém as duas.",
          en: "When the same file changes on both sides, both versions are kept. You compare them and pick one, or keep both.",
        },
      },
      {
        nome: { pt: "Ressincronizar só com a sua ordem", en: "Resync only when you say so" },
        texto: {
          pt: "Juntar os dois lados do zero poderia trazer de volta o que você apagou, então o app sempre explica e pergunta.",
          en: "Merging both sides from scratch could bring back what you deleted, so the app always explains and asks.",
        },
      },
      {
        nome: { pt: "Interrupções são retomadas", en: "Interruptions are picked up" },
        texto: {
          pt: "Pausa, queda de internet ou computador desligado: a rodada seguinte continua de onde parou.",
          en: "Pause, lost connection or a computer turned off: the next run continues from there.",
        },
      },
      {
        nome: { pt: "Pastas no lugar certo", en: "Folders in the right place" },
        texto: {
          pt: "Um disco desconectado não vira uma pasta vazia, e pastas que se sobrepõem são recusadas.",
          en: "A disconnected drive does not turn into an empty folder, and overlapping folders are refused.",
        },
      },
    ],
  },
  {
    id: "recuperar",
    titulo: { pt: "Lixeira e versões", en: "Trash and versions" },
    recursos: [
      {
        nome: { pt: "Trinta dias para voltar atrás", en: "Thirty days to change your mind" },
        texto: {
          pt: "O que é apagado ou substituído fica guardado por 30 dias, no computador e na sua própria nuvem.",
          en: "What is deleted or replaced is kept for 30 days, on your computer and in your own cloud.",
        },
      },
      {
        nome: { pt: "Versões anteriores", en: "Previous versions" },
        texto: {
          pt: "Em Arquivos, o relógio ao lado do arquivo mostra as versões guardadas. Restaure uma como cópia, ou escolha outra pasta. O computador guarda até 20 por arquivo; a nuvem, uma por dia.",
          en: "In Files, the clock next to a file shows the versions kept. Restore one as a copy, or choose another folder. The computer keeps up to 20 per file; the cloud, one per day.",
        },
      },
      {
        nome: { pt: "Restaurar não substitui nada", en: "Restoring never replaces anything" },
        texto: {
          pt: "Um arquivo que já existe nunca é trocado pelo que volta da lixeira.",
          en: "An existing file is never swapped for the one coming back from the trash.",
        },
      },
      {
        nome: { pt: "Espaço da lixeira na nuvem", en: "Cloud trash space" },
        texto: {
          pt: "Veja quanto ela ocupa em cada conta e esvazie quando quiser. O que foi apagado na nuvem se recupera pelo site do provedor, na pasta .brisasync-lixeira.",
          en: "See how much it takes in each account and empty it whenever you like. To get back something deleted in the cloud, use the provider’s website, in the .brisasync-lixeira folder.",
        },
      },
    ],
  },
  {
    id: "arquivos",
    titulo: { pt: "Arquivos da nuvem", en: "Cloud files" },
    recursos: [
      {
        nome: { pt: "Navegar sem baixar", en: "Browse without downloading" },
        texto: {
          pt: "Abra as pastas da nuvem dentro do app, com filtro por nome e tamanho da pasta.",
          en: "Open your cloud folders inside the app, with a name filter and the folder size.",
        },
      },
      {
        nome: { pt: "Enviar e baixar avulsos", en: "Upload and download single files" },
        texto: {
          pt: "Arraste arquivos e pastas para a janela, ou baixe só o que precisa.",
          en: "Drag files and folders onto the window, or download just what you need.",
        },
      },
      {
        nome: { pt: "Copiar de uma nuvem para outra", en: "Copy from one cloud to another" },
        texto: {
          pt: "Leve um arquivo ou uma pasta do Google Drive para o OneDrive, por exemplo. Nada é apagado nem substituído no destino, e o app confere o que chegou.",
          en: "Take a file or a folder from Google Drive to OneDrive, for instance. Nothing is deleted or replaced at the destination, and the app checks what arrived.",
        },
      },
    ],
  },
  {
    id: "ritmo",
    titulo: { pt: "Quando e quanto", en: "When and how much" },
    recursos: [
      {
        nome: { pt: "Horário", en: "Hours" },
        texto: {
          pt: "Sincronize sozinho só entre duas horas do dia, mesmo passando da meia-noite.",
          en: "Sync on its own only between two times of the day, even past midnight.",
        },
      },
      {
        nome: { pt: "Bateria e rede limitada", en: "Battery and metered networks" },
        texto: {
          pt: "Espere a tomada quando a bateria está baixa. No Linux, espere também fora de redes limitadas, como a do celular.",
          en: "Wait for power when the battery is low. On Linux, also wait while on a metered network, such as your phone’s.",
        },
      },
      {
        nome: { pt: "Limite de banda", en: "Bandwidth limit" },
        texto: {
          pt: "Um limite para enviar e outro para baixar, para a chamada de vídeo não travar.",
          en: "One limit for uploads and one for downloads, so your video call does not freeze.",
        },
      },
      {
        nome: { pt: "Pausar", en: "Pause" },
        texto: {
          pt: "Pause tudo, ou só por 15 minutos, 1 hora ou até amanhã.",
          en: "Pause everything, or just for 15 minutes, 1 hour or until tomorrow.",
        },
      },
      {
        nome: { pt: "Proxy", en: "Proxy" },
        texto: {
          pt: "Use o proxy da sua rede ou informe outro.",
          en: "Use your network’s proxy or enter another one.",
        },
      },
    ],
  },
  {
    id: "acompanhar",
    titulo: { pt: "Acompanhar", en: "Keep an eye on it" },
    recursos: [
      {
        nome: { pt: "Visão geral", en: "Overview" },
        texto: {
          pt: "Fila, velocidade, tempo que falta, contas e pastas numa tela só.",
          en: "Queue, speed, time left, accounts and folders on a single screen.",
        },
      },
      {
        nome: { pt: "Atividade", en: "Activity" },
        texto: {
          pt: "O que foi enviado, baixado e apagado em cada sincronização, com busca e filtro por conta, e os dados copiados por dia.",
          en: "What was uploaded, downloaded and deleted in each sync, with search and a filter by account, plus the data copied per day.",
        },
      },
      {
        nome: { pt: "Bandeja e notificações", en: "Tray and notifications" },
        texto: {
          pt: "O app trabalha em segundo plano e avisa sobre conflitos, falhas e nuvem quase cheia.",
          en: "The app works in the background and tells you about conflicts, failures and an almost full cloud.",
        },
      },
      {
        nome: { pt: "Erros que se explicam", en: "Errors that explain themselves" },
        texto: {
          pt: "Cada erro diz o que houve e leva ao lugar certo. Falhas de rede são tentadas de novo sozinhas.",
          en: "Each error says what happened and takes you to the right place. Network failures are retried automatically.",
        },
      },
    ],
  },
  {
    id: "dia-a-dia",
    titulo: { pt: "No dia a dia", en: "Everyday use" },
    recursos: [
      {
        nome: { pt: "Do seu jeito", en: "Your way" },
        texto: {
          pt: "Tema claro, escuro ou o do sistema, em português ou inglês.",
          en: "Light, dark or system theme, in Portuguese or English.",
        },
      },
      {
        nome: { pt: "Teclado e leitor de tela", en: "Keyboard and screen reader" },
        texto: {
          pt: "Atalhos Alt+1 a Alt+7 para as telas, busca de ações com Ctrl+K e avisos lidos em voz alta.",
          en: "Alt+1 to Alt+7 for the screens, an action search with Ctrl+K and notices read aloud.",
        },
      },
      {
        nome: { pt: "Começa com o sistema", en: "Starts with your system" },
        texto: {
          pt: "Inicia minimizado, se você quiser.",
          en: "Launches minimized, if you want it to.",
        },
      },
      {
        nome: { pt: "Levar para outro computador", en: "Take it to another computer" },
        texto: {
          pt: "Exporte ajustes, regras e pastas para um arquivo, sem senhas, e importe onde quiser.",
          en: "Export settings, rules and folders to a file, without passwords, and import it wherever you like.",
        },
      },
      {
        nome: { pt: "Atualizações", en: "Updates" },
        texto: {
          pt: "No Windows, no .deb e no AppImage, o app se atualiza. Nos outros pacotes, ele mostra o que fazer.",
          en: "On Windows, .deb and AppImage, the app updates itself. On the other packages, it shows you what to do.",
        },
      },
      {
        nome: { pt: "Relatório de diagnóstico", en: "Diagnostics report" },
        texto: {
          pt: "Um arquivo para pedir ajuda, com senhas e acessos removidos.",
          en: "A file for when you ask for help, with passwords and access keys removed.",
        },
      },
    ],
  },
  {
    id: "privacidade",
    titulo: { pt: "Privacidade", en: "Privacy" },
    recursos: [
      {
        nome: { pt: "Sem servidor no meio", en: "No server in between" },
        texto: {
          pt: "Os arquivos passam só pelo seu computador e pelos provedores que você conectou.",
          en: "Files only go through your computer and the providers you connected.",
        },
      },
      {
        nome: { pt: "Sem telemetria e sem anúncios", en: "No telemetry and no ads" },
        texto: {
          pt: "A única outra consulta é a de versão nova, no GitHub, e dá para desligar.",
          en: "The only other request is the check for a new version, on GitHub, and you can turn it off.",
        },
      },
      {
        nome: { pt: "Código aberto", en: "Open source" },
        texto: {
          pt: "Licença MIT. Todo o código está no GitHub.",
          en: "MIT license. All the code is on GitHub.",
        },
      },
    ],
  },
];

export const LIMITES: { id: string; titulo: Texto; itens: Texto[] } = {
  id: "limites",
  titulo: { pt: "O que ele não faz", en: "What it does not do" },
  itens: [
    {
      pt: "Não há versão para macOS nem para celular.",
      en: "There is no version for macOS or phones.",
    },
    {
      pt: "O BrisaSync não criptografa os arquivos: na nuvem, eles ficam como o provedor os guarda.",
      en: "BrisaSync does not encrypt your files: in the cloud, they are stored the way your provider stores them.",
    },
    {
      pt: "O sentido de uma pasta não muda depois. Para trocar entre dois sentidos e backup, remova a pasta do app e adicione de novo; os arquivos ficam onde estão.",
      en: "A folder’s direction cannot be changed later. To switch between two-way and backup, remove the folder from the app and add it again; your files stay where they are.",
    },
    {
      pt: "A cópia entre nuvens passa pelo seu computador, que precisa ficar ligado até o fim.",
      en: "Copying between clouds goes through your computer, which has to stay on until the end.",
    },
  ],
};
