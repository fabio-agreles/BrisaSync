import { defineDict } from "@/i18n";
import { VERSION } from "@/lib/release";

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
      "Sincronização de pastas em mão dupla para Linux e Windows, com Google Drive, OneDrive, Dropbox e Nextcloud. Seus arquivos vão direto do computador para a nuvem. Sem servidores no meio, sem anúncios, sem telemetria.",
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
    safety_2_t: "Apagar mais da metade? Pergunta antes.",
    safety_2_d: "Quando uma sincronização removeria mais de metade de uma pasta, nada acontece sem a sua confirmação.",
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
    feat_1_t: "Navegue sem baixar tudo",
    feat_1_d: "Explore a nuvem inteira pelo aplicativo e escolha o que entra no computador.",
    feat_2_t: "Arraste e solte",
    feat_2_d: "Envie arquivos para a nuvem soltando-os na janela.",
    feat_3_t: "Discreto na bandeja",
    feat_3_d: "Trabalha em segundo plano, a um clique na área de notificação.",
    feat_4_t: "Começa com o sistema",
    feat_4_d: "Liga junto com o computador, se você quiser.",
    feat_5_t: "Limite de banda",
    feat_5_d: "Defina quanto da sua conexão ele pode usar, para a chamada de vídeo não travar.",
    feat_6_t: "Tema claro e escuro",
    feat_6_d: "Combina com a sua área de trabalho.",
    feat_7_t: "Português e inglês",
    feat_7_d: "Interface pensada em português desde o primeiro dia.",

    /* steps */
    steps_eyebrow: "Como começar",
    steps_title: "Três passos.",
    steps_title_i: "Depois, esqueça.",
    step_1_t: "Instale",
    step_1_d: "Baixe o pacote do seu sistema logo abaixo e instale como qualquer outro aplicativo.",
    step_2_t: "Conecte a sua nuvem",
    step_2_d: "O login acontece na página do próprio provedor, no seu navegador. Para Nextcloud, informe o endereço do seu servidor.",
    step_3_t: "Escolha as pastas",
    step_3_d: "Aponte uma pasta local e uma pasta na nuvem. Daqui em diante, as duas ficam iguais.",

    /* what's new */
    new_eyebrow: "Novidades",
    new_title: `Novidades da ${VERSION}`,
    new_1_t: "Mais seguro por padrão",
    new_1_p: "O Nextcloud por http:// só é aceito para um servidor local de verdade, e as senhas OAuth não ficam mais expostas na interface.",
    new_2_t: "Pastas sobrepostas recusadas",
    new_2_p: "Pastas que se sobrepõem são recusadas mesmo com atalhos (symlinks) ou subpastas que ainda não existem.",
    new_3_t: "Envios e downloads sem esbarrão",
    new_3_p: "Envios e downloads pela aba Arquivos esperam a sincronização da mesma pasta terminar, e a cópia de segurança do envio fica fora da pasta sincronizada.",
    new_4_t: "Sair e atualizar com calma",
    new_4_p: "Fechar o app ou atualizar durante uma sincronização pergunta antes e para as tarefas com calma.",
    new_5_t: "Observação de pastas mais leve",
    new_5_p: "A observação de pastas ignora node_modules, as regras de ignorar e as subpastas excluídas.",
    new_6_t: "Lixeira que se cuida",
    new_6_p: "Esvaziar a lixeira pede confirmação, e a lixeira de pastas removidas expira sozinha em 30 dias.",
    new_7_t: "Retentativas e falhas visíveis",
    new_7_p: "As retentativas automáticas mantêm a espera crescente, e as falhas aparecem no cartão da pasta.",
    new_8_t: "Arquivos estável e erros em inglês",
    new_8_p: "Arrastar e soltar fica estável na aba Arquivos, os avisos só aparecem depois de o salvamento ser confirmado e as mensagens de erro também existem em inglês.",

    /* downloads */
    dl_eyebrow: "Baixar",
    dl_title: "Escolha o seu sistema.",
    dl_title_i: "É grátis.",
    version_note: (
      <p>
        Esta é a versão {VERSION}, a atual para todos. É uma versão candidata (RC): pronta para uso, salvo problemas de última hora:{" "}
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
    dl_arch_meta: "Pacote .pkg.tar.zst · montado pelo PKGBUILD",
    dl_copy_cmd: "Copiar comando",
    dl_all: "Todas as versões e notas de lançamento",
    pkg_exe_label: "Instalador .exe",
    pkg_exe_hint: "Windows 64 bits",
    pkg_deb_label: ".deb",
    pkg_deb_hint: "Debian, Ubuntu, Linux Mint, Pop!_OS",
    pkg_rpm_label: ".rpm",
    pkg_rpm_hint: "Fedora, openSUSE, RHEL",
    pkg_arch_label: "Arch (PKGBUILD)",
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
    caveat_google_t: "Google: aplicativo não verificado",
    caveat_google_pre:
      "Ao conectar o Google Drive, o Google pode avisar que o aplicativo ainda não foi verificado. Isso diz respeito ao processo de verificação do Google, não ao acesso aos seus arquivos, que continua indo direto entre o computador e a sua conta. Se preferir, use a sua própria chave OAuth: ",
    caveat_google_link: "guia da chave própria",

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
      "Sincronização bidirecional de pastas, livre e de código aberto, para Google Drive, OneDrive, Dropbox e Nextcloud. Sem servidores próprios, sem anúncios, sem telemetria.",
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
      "Two-way folder sync for Linux and Windows, with Google Drive, OneDrive, Dropbox, and Nextcloud. Your files go straight from your computer to the cloud. No servers in between, no ads, no telemetry.",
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
    safety_2_t: "Deleting over half? Ask first.",
    safety_2_d: "When a sync would remove more than half of a folder, nothing happens without your confirmation.",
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
    feat_1_t: "Browse the cloud without downloading everything",
    feat_1_d: "Explore your whole cloud from the app and choose what comes to your computer.",
    feat_2_t: "Drag and drop",
    feat_2_d: "Upload files to the cloud by dropping them on the window.",
    feat_3_t: "Quiet in the tray",
    feat_3_d: "Works in the background, one click away in the notification area.",
    feat_4_t: "Starts with your system",
    feat_4_d: "Launches with your computer, if you want it to.",
    feat_5_t: "Bandwidth limit",
    feat_5_d: "Set how much of your connection it can use, so your video call does not freeze.",
    feat_6_t: "Light and dark theme",
    feat_6_d: "Matches your desktop.",
    feat_7_t: "Portuguese and English",
    feat_7_d: "An interface designed around Portuguese from day one.",

    steps_eyebrow: "Getting started",
    steps_title: "Three steps.",
    steps_title_i: "Then forget about it.",
    step_1_t: "Install",
    step_1_d: "Download the package for your system right below and install it like any other application.",
    step_2_t: "Connect your cloud",
    step_2_d: "Sign-in happens on the provider’s own page, in your browser. For Nextcloud, enter your server address.",
    step_3_t: "Choose your folders",
    step_3_d: "Point to a local folder and a cloud folder. From then on, the two stay the same.",

    new_eyebrow: "What’s new",
    new_title: `What’s new in ${VERSION}`,
    new_1_t: "Safer by default",
    new_1_p: "Nextcloud over http:// is only accepted for a genuinely local server, and OAuth secrets are no longer exposed in the interface.",
    new_2_t: "Overlapping folders refused",
    new_2_p: "Overlapping folders are refused even through shortcuts (symlinks) or subfolders that do not exist yet.",
    new_3_t: "Uploads and downloads no longer collide",
    new_3_p: "Uploads and downloads in the Files tab wait for the same folder’s sync to finish, and the upload safety copy stays outside the synced folder.",
    new_4_t: "Quit and update gracefully",
    new_4_p: "Closing the app or updating during a sync asks first and stops the tasks gently.",
    new_5_t: "Lighter folder watching",
    new_5_p: "Folder watching skips node_modules, your ignore rules, and excluded subfolders.",
    new_6_t: "A trash that looks after itself",
    new_6_p: "Emptying the trash asks for confirmation, and the trash of removed folders expires on its own after 30 days.",
    new_7_t: "Visible retries and failures",
    new_7_p: "Automatic retries keep a growing wait, and failures show on the folder card.",
    new_8_t: "Stable Files tab and English errors",
    new_8_p: "Drag and drop is stable in the Files tab, notices only appear once saving is confirmed, and error messages are also available in English.",

    dl_eyebrow: "Download",
    dl_title: "Pick your system.",
    dl_title_i: "It’s free.",
    version_note: (
      <p>
        This is version {VERSION}, the current one for everyone. It is a release candidate (RC): ready to use unless last-minute problems show up:{" "}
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
    dl_arch_meta: "Package .pkg.tar.zst · built by the PKGBUILD",
    dl_copy_cmd: "Copy command",
    dl_all: "All versions and release notes",
    pkg_exe_label: ".exe installer",
    pkg_exe_hint: "Windows 64-bit",
    pkg_deb_label: ".deb",
    pkg_deb_hint: "Debian, Ubuntu, Linux Mint, Pop!_OS",
    pkg_rpm_label: ".rpm",
    pkg_rpm_hint: "Fedora, openSUSE, RHEL",
    pkg_arch_label: "Arch (PKGBUILD)",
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
    caveat_google_t: "Google: unverified app",
    caveat_google_pre:
      "When you connect Google Drive, Google may warn that the app has not been verified. That concerns Google’s verification process, not access to your files, which still goes straight between your computer and your account. If you prefer, use your own OAuth key: ",
    caveat_google_link: "own-key guide",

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
    footer_releases: "Releases",
    footer_support: "Support",
    footer_security: "Security",
    footer_help: "Help",
    footer_privacy: "Privacy",
    footer_google: "Google OAuth guide",
    footer_dropbox: "Dropbox OAuth guide",

    meta_title: "BrisaSync — free folder sync for Linux and Windows",
    meta_desc:
      "Free, open-source two-way folder sync for Google Drive, OneDrive, Dropbox, and Nextcloud. No servers of our own, no ads, no telemetry.",
    meta_og: "BrisaSync — your folders, the same everywhere",
  },
);
