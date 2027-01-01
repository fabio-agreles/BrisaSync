import { defineDict } from "@/i18n";
import { IS_RC, VERSION } from "@/lib/release";

const GH = "https://github.com/fabio-agreles/BrisaSync";
const link = "font-medium text-[hsl(var(--primary))] underline underline-offset-4";

export const homeDict = defineDict(
  {
    /* nav / shared */
    skip: "Pular para o conteúdo",
    nav_label: "Principal",
    nav_privacy: "Privacidade",
    nav_safety: "Proteções",
    nav_features: "Recursos",
    nav_start: "Como começar",
    nav_new: "Novidades",
    nav_download: "Baixar",
    nav_help: "Ajuda",
    nav_github_label: "Código no GitHub",
    nav_menu_label: "Abrir menu",

    /* sync visual */
    sync_file_1: "Relatório anual.pdf",
    sync_file_2: "serra-do-rio.jpg",
    sync_file_3: "notas-reunião.md",
    sync_file_4: "orçamento.ods",
    sync_file_5: "tese-v3.docx",
    sync_demo: "demonstração ilustrativa",
    sync_ok: "em dia",
    sync_this_pc: "Este computador",
    sync_pc_path: "~/Documentos",
    sync_cloud: "Sua nuvem",
    sync_cloud_path: "/Documentos",
    sync_up: "enviando →",
    sync_down: "← baixando",
    sync_tag_1: "direto, sem intermediários",
    sync_tag_2: "mão dupla",
    sync_tag_3: "0 telemetria",

    /* hero */
    hero_badge: "livre e de código aberto",
    hero_title: "Suas pastas, iguais",
    hero_title_i: "em todo lugar.",
    hero_lead:
      "Sincronização em mão dupla ou backup em um só sentido, para Linux e Windows, com Google Drive, OneDrive, Dropbox e Nextcloud. Seus arquivos vão direto do computador para a nuvem. Sem servidores no meio, sem anúncios, sem telemetria.",
    hero_cta: "Baixar grátis",
    hero_code: "Ver o código",
    hero_scroll: "role",

    /* providers */
    providers_label: "funciona com a nuvem que você já usa",

    /* privacy */
    privacy_eyebrow: "Privacidade",
    privacy_title: "O caminho mais curto",
    privacy_title_i: "é o mais privado.",
    privacy_lead: "Entre o seu computador e a sua nuvem existe exatamente uma coisa: a conexão que você autorizou.",
    privacy_policy: "Ler a política de privacidade",
    privacy_1_t: "Sem servidores próprios",
    privacy_1_d: "O BrisaSync não tem um servidor no meio do caminho. O arquivo sai do seu computador e chega ao seu provedor de nuvem, e só.",
    privacy_2_t: "Sem telemetria",
    privacy_2_d: "Nada sobre o que você sincroniza, quando ou quanto é enviado para ninguém. Não há o que coletar.",
    privacy_3_t: "Sem anúncios, sem planos",
    privacy_3_d: "Gratuito e de código aberto. Você pode ler cada linha no GitHub antes de confiar suas pastas a ele.",

    /* safety */
    safety_eyebrow: "Proteções",
    safety_title: "Sincronizar é fácil.",
    safety_title_i: "Não perder nada",
    safety_title_end: "é o trabalho.",
    safety_lead: "Três travas pensadas para o dia em que algo dá errado. Experimente os exemplos abaixo: são ilustrações, nenhuma nuvem é tocada.",
    safety_1_t: "Um lado esvaziou? Para tudo.",
    safety_1_d: "Se uma pasta some ou fica vazia de repente, o BrisaSync interrompe a sincronização em vez de espelhar o vazio para o outro lado.",
    safety_2_t: "Apagar demais? Pergunta antes.",
    safety_2_d: "Quando uma sincronização removeria mais da metade de uma pasta, ou mais de 500 arquivos, nada acontece sem a sua confirmação.",
    safety_3_t: "Conflito? Lado a lado.",
    safety_3_d: "Duas versões do mesmo arquivo aparecem uma ao lado da outra, com data e tamanho, para você escolher com calma.",
    guard_local_path: "~/Fotos",
    guard_cloud_path: "nuvem:/Fotos",
    guard_empty_files: "0 arquivos",
    guard_cloud_files: "2.184 arquivos",
    guard_paused: "Sincronização pausada",
    guard_mass: (
      <>
        312 de 540 arquivos seriam apagados em <span className="font-mono">Projetos</span>. Continuar?
      </>
    ),
    guard_cancel: "Cancelar",
    guard_confirm: "Apagar mesmo assim",
    guard_no: "Nada foi apagado. Você decide.",
    guard_ok: "Na vida real, só com a sua confirmação.",
    guard_side_pc: "Neste computador",
    guard_side_cloud: "Na nuvem",
    guard_side_pc_meta: "hoje, 14:32 · 48 KB",
    guard_side_cloud_meta: "hoje, 14:29 · 47 KB",
    guard_file: "Relatório final.docx",

    /* showcase */
    shot_eyebrow: "O aplicativo",
    shot_title: "O estado das suas pastas",
    shot_title_i: "em uma olhada.",
    shot_window: "BrisaSync — Visão geral",
    shot_alt: "Tela de Visão geral do BrisaSync em português, mostrando sincronização em andamento, fila de arquivos, contas conectadas e atividade recente",
    shot_caption: "Captura real do aplicativo. Os dados exibidos são de exemplo.",

    /* features */
    feat_eyebrow: "Recursos",
    feat_title: "Pequenos detalhes,",
    feat_title_i: "todo dia.",
    feat_1_t: "Backup em um só sentido",
    feat_1_d: "Além de manter duas pastas iguais, copie só do computador para a nuvem, ou só da nuvem para o computador. O que você apaga na origem continua na cópia.",
    feat_2_t: "Veja antes de sincronizar",
    feat_2_d: "Uma prévia mostra o que vai subir, descer e sair.",
    feat_3_t: "Versões anteriores",
    feat_3_d: "Volte a uma versão dos últimos 30 dias.",
    feat_4_t: "Navegue sem baixar tudo",
    feat_4_d: "Explore a nuvem inteira pelo aplicativo.",
    feat_5_t: "Arraste e solte",
    feat_5_d: "Envie arquivos para a nuvem soltando-os na janela.",
    feat_6_t: "De uma nuvem para outra",
    feat_6_d: "Copie arquivos e pastas entre duas contas, como do Google Drive para o OneDrive, sem apagar nem substituir nada no destino.",
    feat_7_t: "Discreto na bandeja",
    feat_7_d: "Trabalha em segundo plano e avisa quando precisa de você.",
    feat_8_t: "Começa com o sistema",
    feat_8_d: "Liga junto com o computador, se você quiser.",
    feat_9_t: "No seu ritmo",
    feat_9_d: "Limite de banda, horário para sincronizar e espera pela tomada.",
    feat_10_t: "Claro, escuro, dois idiomas",
    feat_10_d: "Combina com a sua área de trabalho, em português ou inglês.",
    feat_all: "Tudo o que ele faz",

    /* steps */
    steps_eyebrow: "Como começar",
    steps_title: "Três passos.",
    steps_title_i: "Depois, esqueça.",
    step_1_t: "Instale",
    step_1_d: "Baixe o pacote do seu sistema logo abaixo e instale como qualquer outro aplicativo.",
    step_2_t: "Conecte a sua nuvem",
    step_2_d: "O login acontece na página do próprio provedor, no seu navegador. Para Nextcloud, informe o endereço do seu servidor.",
    step_3_t: "Escolha as pastas",
    step_3_d: "Aponte uma pasta local e uma pasta na nuvem, e diga se elas ficam iguais ou se uma é o backup da outra.",

    /* what's new */
    new_eyebrow: "Novidades",
    new_title: `Novidades da ${VERSION}`,
    hist_title: "Histórico de versões",
    hist_testing: "em teste",
    hist_all: "Ver tudo o que mudou em cada versão",
    new_1_t: "Backup em um só sentido",
    new_1_p: "Escolha, ao adicionar a pasta, se ela sincroniza nos dois sentidos ou se um lado é só a cópia do outro.",
    new_2_t: "Ver o que vai mudar",
    new_2_p: "O app mostra o que seria enviado, baixado e apagado antes de mexer em qualquer arquivo.",
    new_3_t: "Versões anteriores",
    new_3_p: "Em Arquivos, o relógio ao lado do arquivo mostra as versões guardadas nos últimos 30 dias, e você restaura a que quiser.",
    new_4_t: "Copiar para outra nuvem",
    new_4_p: "Leve arquivos e pastas de uma conta para outra. No fim, o app confere o que chegou.",
    new_5_t: "Horário, bateria e rede",
    new_5_p: "Sincronize sozinho só em certas horas, só na tomada quando a bateria está baixa e, no Linux, fora de redes limitadas.",
    new_6_t: "Limite de exclusões ajustável",
    new_6_p: "Além de mais da metade da pasta, o app pergunta antes de apagar mais de 500 arquivos. O número é seu.",
    new_7_t: "Exportar e importar",
    new_7_p: "Leve ajustes, regras e pastas para outro computador em um arquivo, sem senhas.",
    new_8_t: "Mais segurança para os seus arquivos",
    new_8_p: "Parar uma sincronização no meio e resolver um conflito ficaram mais seguros: nada bom vai para a lixeira por engano, e a versão descartada na nuvem fica guardada.",

    /* downloads */
    dl_eyebrow: "Baixar",
    dl_title: "Escolha o seu sistema.",
    dl_title_i: "É grátis.",
    version_note: (
      <p>
        Esta é a versão {VERSION}, a atual para todos.{" "}
        {IS_RC ? "É uma versão candidata (RC): pronta para uso, salvo problemas de última hora:" : "Se algo der errado,"}{" "}
        <a href={`${GH}/issues`} target="_blank" rel="noreferrer" className={link}>
          conte o que encontrar
        </a>
        .{" "}
        <a href="#novidades" className={link}>
          Veja as novidades
        </a>{" "}
        ou{" "}
        <a href={`${GH}/releases`} target="_blank" rel="noreferrer" className={link}>
          todas as versões
        </a>
        .
      </p>
    ),
    dl_os_label: "Sistema operacional",
    dl_file: "arquivo",
    dl_btn: "Baixar",
    dl_view_pkgbuild: "Ver PKGBUILD",
    dl_copy_cmd: "Copiar comando",
    dl_all: "Todas as versões e notas de lançamento",
    pkg_exe_label: "Instalador .exe",
    pkg_exe_hint: "Windows 64 bits",
    pkg_deb_label: ".deb",
    pkg_deb_hint: "Debian, Ubuntu, Linux Mint, Pop!_OS",
    pkg_rpm_label: ".rpm",
    pkg_rpm_hint: "Fedora, openSUSE, RHEL",
    pkg_arch_label: "Arch",
    pkg_arch_hint: "Arch, Manjaro, EndeavourOS",
    pkg_flatpak_label: "Flatpak",
    pkg_flatpak_hint: "Qualquer distribuição com Flatpak",
    pkg_appimage_label: "AppImage",
    pkg_appimage_hint: "Portátil, sem instalar",
    caveat_win_t: "Aviso do Windows SmartScreen",
    caveat_win: (
      <>
        O instalador do Windows ainda não é assinado digitalmente, então o SmartScreen pode exibir "O Windows protegeu o computador". Para continuar, clique em <em>Mais informações</em> e depois em{" "}
        <em>Executar assim mesmo</em>. Se preferir, confira o código-fonte no GitHub antes.
      </>
    ),
    caveat_google_t: "Google: projeto próprio",
    caveat_google_pre:
      "Para conectar o Google Drive, cada conta usa um projeto do Google seu, com a própria cota. O aplicativo guia a criação na hora de conectar, em poucos cliques. Se o Google avisar que o app não foi verificado, é o seu próprio projeto: os arquivos continuam indo direto entre o computador e a sua conta. Veja o passo a passo no ",
    caveat_google_link: "guia da chave do Google",

    /* support (Pix, pt only) */
    pix_title: "Apoie o projeto",
    pix_lead: "O BrisaSync é gratuito e vai continuar sendo. Se ele ajuda no seu dia a dia, uma contribuição pelo Pix ajuda a mantê-lo.",
    pix_sub: "Contribuição voluntária",
    pix_desc: (
      <>
        Escaneie o QR Code no app do seu banco ou copie o código abaixo. Beneficiário: <strong>Fábio Agreles Bezerra</strong>. Nada do app depende disso.
      </>
    ),
    pix_qr_alt: "QR Code do Pix para apoiar o BrisaSync",
    pix_btn_code: "Copiar Pix Copia e Cola",
    pix_btn_key: "Copiar chave Pix",
    pix_copied_code: "Pix Copia e Cola copiado.",
    pix_copied_key: "Chave Pix copiada.",
    star_title: "Gostando do BrisaSync?",
    star_text: "É gratuito e de código aberto. Uma estrela no GitHub ajuda outras pessoas a encontrá-lo.",
    star_btn: "Dar uma estrela no GitHub",

    /* closing / footer */
    closing_title: "Deixe a brisa",
    closing_title_i: "cuidar das pastas.",
    closing_download: "Baixar",
    closing_issue: "Relatar um problema",
    footer_label: "Rodapé",
    footer_copy: "BrisaSync · software livre",
    footer_features: "Recursos",
    footer_releases: "Versões",
    footer_support: "Suporte",
    footer_security: "Segurança",
    footer_help: "Ajuda",
    footer_privacy: "Privacidade",
    footer_google: "Guia OAuth Google",
    footer_dropbox: "Guia OAuth Dropbox",

    /* meta */
    meta_title: "BrisaSync — sincronização de pastas livre para Linux e Windows",
    meta_desc:
      "Sincronização e backup de pastas, livre e de código aberto, para Google Drive, OneDrive, Dropbox e Nextcloud. Sem servidores próprios, sem anúncios, sem telemetria.",
    meta_og: "BrisaSync — suas pastas, iguais em todo lugar",
  },
  {
    skip: "Skip to content",
    nav_label: "Main",
    nav_privacy: "Privacy",
    nav_safety: "Safeguards",
    nav_features: "Features",
    nav_start: "Getting started",
    nav_new: "What’s new",
    nav_download: "Download",
    nav_help: "Help",
    nav_github_label: "Code on GitHub",
    nav_menu_label: "Open menu",

    sync_file_1: "Annual report.pdf",
    sync_file_2: "river-hills.jpg",
    sync_file_3: "meeting-notes.md",
    sync_file_4: "budget.ods",
    sync_file_5: "thesis-v3.docx",
    sync_demo: "illustrative demo",
    sync_ok: "up to date",
    sync_this_pc: "This computer",
    sync_pc_path: "~/Documents",
    sync_cloud: "Your cloud",
    sync_cloud_path: "/Documents",
    sync_up: "uploading →",
    sync_down: "← downloading",
    sync_tag_1: "direct, no middlemen",
    sync_tag_2: "two-way",
    sync_tag_3: "0 telemetry",

    hero_badge: "free and open source",
    hero_title: "Your folders, the same",
    hero_title_i: "everywhere.",
    hero_lead:
      "Two-way sync or one-way backup for Linux and Windows, with Google Drive, OneDrive, Dropbox, and Nextcloud. Your files go straight from your computer to the cloud. No servers in between, no ads, no telemetry.",
    hero_cta: "Download for free",
    hero_code: "View the code",
    hero_scroll: "scroll",

    providers_label: "works with the cloud you already use",

    privacy_eyebrow: "Privacy",
    privacy_title: "The shortest path",
    privacy_title_i: "is the most private.",
    privacy_lead: "Between your computer and your cloud there is exactly one thing: the connection you authorized.",
    privacy_policy: "Read the privacy policy",
    privacy_1_t: "No servers of our own",
    privacy_1_d: "BrisaSync has no server in the middle. The file leaves your computer and reaches your cloud provider, and that is all.",
    privacy_2_t: "No telemetry",
    privacy_2_d: "Nothing about what you sync, when, or how much is sent to anyone. There is nothing to collect.",
    privacy_3_t: "No ads, no plans",
    privacy_3_d: "Free and open source. You can read every line on GitHub before trusting it with your folders.",

    safety_eyebrow: "Safeguards",
    safety_title: "Syncing is easy.",
    safety_title_i: "Losing nothing",
    safety_title_end: "is the job.",
    safety_lead: "Three safeguards built for the day something goes wrong. Try the examples below: they are illustrations, and no cloud is touched.",
    safety_1_t: "One side emptied? Stop everything.",
    safety_1_d: "If a folder suddenly disappears or becomes empty, BrisaSync stops syncing instead of mirroring the emptiness to the other side.",
    safety_2_t: "Deleting too much? Ask first.",
    safety_2_d: "When a sync would remove more than half of a folder, or more than 500 files, nothing happens without your confirmation.",
    safety_3_t: "Conflict? Side by side.",
    safety_3_d: "Two versions of the same file appear next to each other, with date and size, so you can choose calmly.",
    guard_local_path: "~/Photos",
    guard_cloud_path: "cloud:/Photos",
    guard_empty_files: "0 files",
    guard_cloud_files: "2,184 files",
    guard_paused: "Sync paused",
    guard_mass: (
      <>
        312 of 540 files would be deleted in <span className="font-mono">Projects</span>. Continue?
      </>
    ),
    guard_cancel: "Cancel",
    guard_confirm: "Delete anyway",
    guard_no: "Nothing was deleted. You decide.",
    guard_ok: "In real life, only with your confirmation.",
    guard_side_pc: "On this computer",
    guard_side_cloud: "In the cloud",
    guard_side_pc_meta: "today, 14:32 · 48 KB",
    guard_side_cloud_meta: "today, 14:29 · 47 KB",
    guard_file: "Final report.docx",

    shot_eyebrow: "The app",
    shot_title: "The state of your folders",
    shot_title_i: "at a glance.",
    shot_window: "BrisaSync — Overview",
    shot_alt: "BrisaSync Overview screen: sync in progress, upload queue, connected accounts, and storage.",
    shot_caption: "Real screenshot of the app. The data shown is sample data.",

    feat_eyebrow: "Features",
    feat_title: "Small details,",
    feat_title_i: "every day.",
    feat_1_t: "One-way backup",
    feat_1_d: "Besides keeping two folders the same, copy only from the computer to the cloud, or only from the cloud to the computer. What you delete at the source stays in the copy.",
    feat_2_t: "Look before you sync",
    feat_2_d: "A preview shows what will go up, come down and be removed.",
    feat_3_t: "Previous versions",
    feat_3_d: "Go back to a version from the last 30 days.",
    feat_4_t: "Browse without downloading everything",
    feat_4_d: "Explore your whole cloud from the app.",
    feat_5_t: "Drag and drop",
    feat_5_d: "Upload files to the cloud by dropping them on the window.",
    feat_6_t: "From one cloud to another",
    feat_6_d: "Copy files and folders between two accounts, such as Google Drive to OneDrive, without deleting or replacing anything at the destination.",
    feat_7_t: "Quiet in the tray",
    feat_7_d: "Works in the background and tells you when it needs you.",
    feat_8_t: "Starts with your system",
    feat_8_d: "Launches with your computer, if you want it to.",
    feat_9_t: "At your pace",
    feat_9_d: "Bandwidth limits, hours for syncing and waiting for power.",
    feat_10_t: "Light, dark, two languages",
    feat_10_d: "Matches your desktop, in Portuguese or English.",
    feat_all: "Everything it does",

    steps_eyebrow: "Getting started",
    steps_title: "Three steps.",
    steps_title_i: "Then forget about it.",
    step_1_t: "Install",
    step_1_d: "Download the package for your system right below and install it like any other application.",
    step_2_t: "Connect your cloud",
    step_2_d: "Sign-in happens on the provider’s own page, in your browser. For Nextcloud, enter your server address.",
    step_3_t: "Choose your folders",
    step_3_d: "Point to a local folder and a cloud folder, and say whether they stay the same or one is the backup of the other.",

    new_eyebrow: "What’s new",
    new_title: `What’s new in ${VERSION}`,
    hist_title: "Release history",
    hist_testing: "in testing",
    hist_all: "See everything that changed in each version",
    new_1_t: "One-way backup",
    new_1_p: "When you add a folder, choose whether it syncs both ways or whether one side is just a copy of the other.",
    new_2_t: "See what will change",
    new_2_p: "The app shows what would be uploaded, downloaded and deleted before touching any file.",
    new_3_t: "Previous versions",
    new_3_p: "In Files, the clock next to a file shows the versions kept in the last 30 days, and you restore the one you want.",
    new_4_t: "Copy to another cloud",
    new_4_p: "Take files and folders from one account to another. At the end, the app checks what arrived.",
    new_5_t: "Hours, battery and network",
    new_5_p: "Sync on its own only at certain hours, only on power when the battery is low and, on Linux, not on metered networks.",
    new_6_t: "Adjustable deletion limit",
    new_6_p: "Besides more than half of a folder, the app asks before deleting more than 500 files. You set the number.",
    new_7_t: "Export and import",
    new_7_p: "Take settings, rules and folders to another computer in one file, without passwords.",
    new_8_t: "Safer with your files",
    new_8_p: "Stopping a sync halfway and resolving a conflict are now safer: no good file goes to the trash by mistake, and the discarded cloud version is kept.",

    dl_eyebrow: "Download",
    dl_title: "Pick your system.",
    dl_title_i: "It’s free.",
    version_note: (
      <p>
        This is version {VERSION}, the current one for everyone.{" "}
        {IS_RC ? "It is a release candidate (RC): ready to use unless last-minute problems show up:" : "If something goes wrong,"}{" "}
        <a href={`${GH}/issues`} target="_blank" rel="noreferrer" className={link}>
          tell us what you find
        </a>
        .{" "}
        <a href="#novidades" className={link}>
          See what’s new
        </a>{" "}
        or{" "}
        <a href={`${GH}/releases`} target="_blank" rel="noreferrer" className={link}>
          all releases
        </a>
        .
      </p>
    ),
    dl_os_label: "Operating system",
    dl_file: "file",
    dl_btn: "Download",
    dl_view_pkgbuild: "View PKGBUILD",
    dl_copy_cmd: "Copy command",
    dl_all: "All versions and release notes",
    pkg_exe_label: ".exe installer",
    pkg_exe_hint: "Windows 64-bit",
    pkg_deb_label: ".deb",
    pkg_deb_hint: "Debian, Ubuntu, Linux Mint, Pop!_OS",
    pkg_rpm_label: ".rpm",
    pkg_rpm_hint: "Fedora, openSUSE, RHEL",
    pkg_arch_label: "Arch",
    pkg_arch_hint: "Arch, Manjaro, EndeavourOS",
    pkg_flatpak_label: "Flatpak",
    pkg_flatpak_hint: "Any distribution with Flatpak",
    pkg_appimage_label: "AppImage",
    pkg_appimage_hint: "Portable, no install",
    caveat_win_t: "Windows SmartScreen warning",
    caveat_win: (
      <>
        The Windows installer is not digitally signed yet, so SmartScreen may show "Windows protected your PC". To continue, click <em>More info</em> and then <em>Run anyway</em>. If you prefer,
        check the source code on GitHub first.
      </>
    ),
    caveat_google_t: "Google: your own project",
    caveat_google_pre:
      "To connect Google Drive, every account uses a Google project of your own, with its own quota. The app walks you through creating it when you connect, in a few clicks. If Google warns that the app is unverified, that is your own project: files still go straight between your computer and your account. See the steps in the ",
    caveat_google_link: "Google key guide",

    pix_title: "Support the project",
    pix_lead: "BrisaSync is free and will stay free. If it helps your daily work, a Pix contribution helps keep it going.",
    pix_sub: "Voluntary contribution",
    pix_desc: (
      <>
        Scan the QR Code in your banking app or copy the code below. Recipient: <strong>Fábio Agreles Bezerra</strong>. Nothing in the app depends on it.
      </>
    ),
    pix_qr_alt: "Pix QR Code to support BrisaSync",
    pix_btn_code: "Copy Pix Copy & Paste",
    pix_btn_key: "Copy Pix key",
    pix_copied_code: "Pix Copy & Paste copied.",
    pix_copied_key: "Pix key copied.",
    star_title: "Enjoying BrisaSync?",
    star_text: "It is free and open source. A star on GitHub helps other people find it.",
    star_btn: "Star it on GitHub",

    closing_title: "Let the breeze",
    closing_title_i: "look after your folders.",
    closing_download: "Download",
    closing_issue: "Report a problem",
    footer_label: "Footer",
    footer_copy: "BrisaSync · free software",
    footer_features: "Features",
    footer_releases: "Releases",
    footer_support: "Support",
    footer_security: "Security",
    footer_help: "Help",
    footer_privacy: "Privacy",
    footer_google: "Google OAuth guide",
    footer_dropbox: "Dropbox OAuth guide",

    meta_title: "BrisaSync — free folder sync for Linux and Windows",
    meta_desc:
      "Free, open-source folder sync and backup for Google Drive, OneDrive, Dropbox, and Nextcloud. No servers of our own, no ads, no telemetry.",
    meta_og: "BrisaSync — your folders, the same everywhere",
  },
);
