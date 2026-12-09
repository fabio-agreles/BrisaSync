import { defineDict } from "@/i18n";
import { B, C, Ext } from "@/components/docs/blocks";
import { Caminho } from "@/components/docs/privacy-blocks";

/**
 * Texts of the privacy policy page. Same legal substance as PRIVACIDADE.md, organized for
 * the web: a summary first, short tables, paths in one place. Commands, paths, URLs
 * and product names are identical in both languages.
 */
export const privacidadeDict = defineDict(
  {
    meta_title: "Política de privacidade — BrisaSync",
    meta_desc:
      "Não existe servidor do BrisaSync. Veja que dados o aplicativo acessa, onde eles ficam, o que sai do seu computador, as permissões pedidas a cada provedor e como apagar tudo.",
    eyebrow: "Privacidade",
    title_a: "Política de privacidade ",
    title_i: "do BrisaSync",
    updated: "Última atualização: 8 de dezembro de 2026.",
    lead: (
      <>
        O BrisaSync é um aplicativo de desktop que mantém pastas deste computador em sincronização bidirecional com o Google Drive, OneDrive, Dropbox e Nextcloud. <strong className="text-white">Não existe servidor do BrisaSync</strong>: nada do seu conteúdo passa por máquinas nossas, porque não temos nenhuma.
      </>
    ),

    toc_resumo: "Em resumo",
    toc_dados: "Que dados o aplicativo acessa",
    toc_onde: "Onde os arquivos ficam",
    toc_escopo: "Permissões de cada provedor",
    toc_sai: "O que sai do seu computador",
    toc_uso: "Como os dados são usados",
    toc_compartilhamento: "Com quem são compartilhados",
    toc_protecao: "Como são protegidos",
    toc_limitado: "Uso limitado (Google)",
    toc_diagnostico: "Relatório de diagnóstico",
    toc_retencao: "Retenção e exclusão",
    toc_contato: "Contato",

    resumo_h: "Em resumo",
    resumo_1: (<><B>Sem servidor do BrisaSync:</B> os arquivos vão direto entre o seu computador e o seu provedor de nuvem.</>),
    resumo_2: (<><B>Sem telemetria, análise de uso ou publicidade.</B> A única outra conexão é a consulta de versão nova no GitHub, que pode ser desligada.</>),
    resumo_3: (<><B>Credenciais e ajustes ficam só no seu computador.</B> Nada disso é enviado a ninguém.</>),
    resumo_4: (<><B>Os dados do Google servem só para sincronizar</B> as pastas que você escolheu, dentro das regras de Uso Limitado do Google.</>),

    dados_h: "Que dados o aplicativo acessa",
    th_dado: "Dado",
    th_para: "Para quê",
    th_onde: "Onde fica",
    r1_a: (<>Arquivos e pastas da nuvem <B>que você escolhe sincronizar</B></>),
    r1_b: "Copiar de e para a pasta local que você indicou",
    r1_c: "No seu computador e na sua conta na nuvem",
    r2_a: "Nome, e-mail e cota da sua conta",
    r2_b: "Mostrar o cartão da conta e o uso de armazenamento",
    r2_c: "No seu computador",
    r3_a: "Tokens de acesso (OAuth) e senha de aplicativo do Nextcloud",
    r3_b: "Falar com o provedor sem pedir sua senha a cada vez",
    r3_c: (<>No seu computador, no arquivo de configuração do rclone (permissão <C>0600</C>)</>),
    r4_a: "Ajustes e histórico de atividade",
    r4_b: "Manter as preferências e mostrar o que foi sincronizado",
    r4_c: "No seu computador, na pasta de dados do app",
    r6_a: "Cópia de arquivos substituídos ou apagados no computador, e versões descartadas em conflitos",
    r6_b: "Recuperar pela aba Lixeira",
    r6_c: "No seu computador, na lixeira do app, por 30 dias",
    r5_a: "Cópia de arquivos substituídos ou apagados na nuvem",
    r5_b: "Não perder um arquivo que o outro lado sobrescreveu ou apagou",
    r5_c: (<>Na <B>sua própria conta</B> na nuvem, na pasta <C>.brisasync-lixeira</C>, por 30 dias</>),
    dados_note: (
      <>O aplicativo <B>não</B> lê arquivos fora das pastas que você adicionou, <B>não</B> acessa Gmail, contatos, calendário ou fotos, e <B>não</B> guarda cópia do seu conteúdo em lugar nenhum além do computador e da conta que você conectou.</>
    ),

    onde_h: "Onde os arquivos ficam no computador",
    onde_p: (<>A lixeira local fica dentro da pasta de dados do app, em <C>lixeira/</C>. Apagar as duas pastas da sua instalação remove tudo o que o BrisaSync guardou no computador.</>),
    th_inst: "Instalação",
    th_app: "Ajustes, histórico e lixeira",
    th_cred: "Credenciais das contas",
    o1_a: "Linux (.deb, .rpm, Arch, AppImage)",
    o1_b: (<Caminho>{String.raw`~/.config/app.brisasync.BrisaSync`}</Caminho>),
    o1_c: (<Caminho>{String.raw`~/.config/rclone/rclone.conf`}</Caminho>),
    o2_a: "Flatpak",
    o2_b: (<Caminho>{String.raw`~/.var/app/app.brisasync.BrisaSync/config/app.brisasync.BrisaSync`}</Caminho>),
    o2_c: (<Caminho>{String.raw`~/.var/app/app.brisasync.BrisaSync/config/rclone/rclone.conf`}</Caminho>),
    o3_a: "Windows",
    o3_b: (<Caminho>{String.raw`%APPDATA%\app.brisasync.BrisaSync`}</Caminho>),
    o3_c: (<Caminho>{String.raw`%APPDATA%\rclone\rclone.conf`}</Caminho>),

    escopo_h: "Permissões pedidas a cada provedor",
    escopo_g_h: "Google Drive",
    escopo_p: (
      <>O BrisaSync pede o escopo <C>https://www.googleapis.com/auth/drive</C> porque a sincronização precisa ler e gravar arquivos que <B>já existem</B> na sua conta — é o caso de uma pasta de trabalho que você quer manter igual nos dois lados. O escopo mais restrito (<C>drive.file</C>) só enxerga arquivos criados pelo próprio aplicativo, o que impediria a sincronização de pastas existentes. O acesso é usado exclusivamente para transferir os arquivos das pastas que você escolheu.</>
    ),
    escopo_ms_h: "OneDrive (Microsoft)",
    escopo_ms: (<><C>Files.ReadWrite.All</C> (ler e gravar os arquivos do seu OneDrive), <C>User.Read</C> (nome e e-mail da conta) e <C>offline_access</C> (renovar o acesso sem pedir login de novo).</>),
    escopo_dbx_h: "Dropbox",
    escopo_dbx: (<>O pedido de autorização não lista escopos: valem as permissões do app registrado no Dropbox. O guia de credenciais próprias (Ajustes → Contas e Avançado) pede <C>account_info.read</C>, <C>files.metadata.read</C>, <C>files.metadata.write</C>, <C>files.content.read</C> e <C>files.content.write</C>.</>),
    escopo_nc_h: "Nextcloud",
    escopo_nc: "Não usa OAuth: você informa o endereço do servidor, o usuário e uma senha de aplicativo criada no próprio Nextcloud. O acesso é o dessa senha (WebDAV).",

    sai_h: "O que sai do seu computador",
    sai_1: (
      <>Requisições para as APIs do <B>Google</B>, <B>Microsoft</B>, <B>Dropbox</B> ou do seu servidor <B>Nextcloud</B> (as mesmas que o seu navegador faria ao usar o serviço na web), autenticadas com o token ou credencial da sua conta.</>
    ),
    sai_2: (
      <>Uma requisição para <C>https://api.github.com</C> perguntando a última versão publicada: sozinha, ao abrir o app e uma vez por dia, e quando você clica em "Verificar" em Ajustes → Sobre. Ela não leva identificador seu, arquivos, nomes de pastas nem token. A consulta automática desliga em Ajustes → Sobre → "Procurar atualizações sozinho"; desligada, o GitHub só é consultado pelo botão.</>
    ),
    sai_callout: "Não há telemetria, análise de uso, crash reporting remoto nem publicidade.",

    uso_h: "Como os dados são usados",
    uso_p:
      "Os dados do Google têm uma única finalidade: transferir os arquivos das pastas que você escolheu entre o Drive e o seu computador, e mostrar no aplicativo o nome, o e-mail e a cota da conta. Não há outra finalidade, não há análise de uso e não há uso publicitário.",

    comp_h: "Com quem os dados são compartilhados",
    comp_p: (
      <><B>Com ninguém.</B> O BrisaSync não tem servidor e não envia seus arquivos, seu token ou seu e-mail para terceiros. Só veem os dados: você, o computador onde o aplicativo roda e o provedor que você conectou (Google, Microsoft, Dropbox ou seu servidor Nextcloud) — este último porque é ele quem hospeda a sua pasta. Nada é vendido, alugado ou cedido a corretores de dados, anunciantes ou qualquer outro terceiro.</>
    ),

    prot_h: "Como os dados são protegidos",
    prot_1: (<>Os tokens e a senha do Nextcloud ficam só no seu computador, no <C>rclone.conf</C>, com permissão <C>0600</C> (só o seu usuário lê). A senha do Nextcloud fica apenas <B>obscurecida</B> pelo rclone: é uma codificação reversível, não criptografia.</>),
    prot_2: "Todo o tráfego com os provedores vai por HTTPS, com verificação de certificado.",
    prot_3: "Não existe servidor do BrisaSync, então não existe base de dados nossa para vazar: o que não é coletado não pode ser perdido.",
    prot_4: "O código é aberto (licença MIT): qualquer pessoa pode conferir o que o aplicativo faz com os dados.",

    lim_h: "Uso limitado dos dados do Google (Limited Use)",
    lim_p1: (
      <>O uso e a transferência para qualquer outro aplicativo das informações recebidas das APIs do Google pelo BrisaSync aderirão à <Ext href="https://developers.google.com/terms/api-services-user-data-policy">Política de Dados do Usuário dos Serviços de API do Google</Ext>, incluindo os requisitos de Uso Limitado.</>
    ),
    lim_p2:
      "O BrisaSync não usa dados do Google para desenvolver, melhorar ou treinar modelos de inteligência artificial ou de aprendizado de máquina, e não os transfere para serviços de terceiros que façam isso — o aplicativo não usa IA/ML em nenhuma função.",

    diag_h: "Relatório de diagnóstico",
    diag_p: (
      <>O relatório (Ajustes → Sobre → Salvar) é gerado <B>localmente</B> e só é enviado se você mesmo enviar. Ele contém versão do app, sistema, versão do rclone, nomes das contas e das pastas, ajustes e os últimos erros. O app remove dos erros as credenciais conhecidas (tokens, senhas, <C>client_secret</C>) e mostra a pasta pessoal como <C>~</C>; confira o arquivo antes de publicar.</>
    ),

    ret_h: "Por quanto tempo os dados ficam e como apagá-los",
    ret_p: "Nada fica em servidores nossos, porque não temos nenhum. O que fica no seu computador e na sua conta:",
    ret_i1: (<><B>Credenciais da conta:</B> até você remover a conta no aplicativo.</>),
    ret_i2: (<><B>Ajustes e histórico:</B> até você desinstalar o app e apagar a pasta de dados.</>),
    ret_i3: (<><B>Arquivos sincronizados:</B> na pasta local e na nuvem. Apagar de um lado apaga do outro, como em qualquer sincronização.</>),
    ret_i4: (<><B>Lixeira local:</B> 30 dias, e o app apaga sozinho depois disso. Dá para esvaziar antes pela aba Lixeira.</>),
    ret_i5: (<><B>Cópias na nuvem</B> (<C>.brisasync-lixeira</C>, na sua própria conta): cada arquivo fica numa subpasta com a data em que entrou nela, por 30 dias, e o app apaga sozinho depois disso. Para liberar espaço antes, apague a pasta no provedor.</>),
    ret_como_h: "Como apagar tudo",
    ret_1: (<><B>Remover uma conta</B> (Visão geral → Contas): apaga as credenciais dela do <C>rclone.conf</C> e o estado do bisync daquelas pastas.</>),
    ret_2_a: (<><B>Desinstalar</B> o aplicativo e apagar as duas pastas da sua instalação, listadas em </>),
    ret_2_link: "Onde os arquivos ficam",
    ret_2_b: ". Isso remove tudo, inclusive a lixeira local. Seus arquivos na nuvem não são tocados.",
    ret_3_a: (<><B>Revogar o acesso</B> direto no provedor: </>),
    ret_3_google: "(Google), ",
    ret_3_ms: "(Microsoft, conta pessoal; conta corporativa ou de escola: ",
    ret_3_ms_fim: "), ",
    ret_3_dbx: "(Dropbox) ou, no Nextcloud, em Configurações pessoais → Segurança, apagando a senha de aplicativo.",

    contato_h: "Contato",
    contato_a: "Dúvidas sobre privacidade: abra uma issue em ",
  },
  {
    meta_title: "Privacy Policy — BrisaSync",
    meta_desc:
      "There is no BrisaSync server. See what data the app accesses, where it is stored, what leaves your computer, the permissions requested from each provider, and how to delete everything.",
    eyebrow: "Privacy",
    title_a: "BrisaSync ",
    title_i: "Privacy Policy",
    updated: "Last updated: December 8, 2026.",
    lead: (
      <>
        BrisaSync is an open-source desktop application that keeps folders on your computer in two-way sync with Google Drive, OneDrive, Dropbox, and Nextcloud. <strong className="text-white">There is no BrisaSync server</strong>: none of your content ever passes through our machines, because we do not operate any.
      </>
    ),

    toc_resumo: "In short",
    toc_dados: "What data the app accesses",
    toc_onde: "Where files are stored",
    toc_escopo: "Permissions per provider",
    toc_sai: "What leaves your computer",
    toc_uso: "How data is used",
    toc_compartilhamento: "Who it is shared with",
    toc_protecao: "How it is protected",
    toc_limitado: "Limited Use (Google)",
    toc_diagnostico: "Diagnostic report",
    toc_retencao: "Retention and deletion",
    toc_contato: "Contact",

    resumo_h: "In short",
    resumo_1: (<><B>No BrisaSync server:</B> files go straight between your computer and your cloud provider.</>),
    resumo_2: (<><B>No telemetry, usage analytics, or advertising.</B> The only other connection is the new-version check on GitHub, which can be turned off.</>),
    resumo_3: (<><B>Credentials and settings stay on your computer only.</B> None of it is sent to anyone.</>),
    resumo_4: (<><B>Google data is used only to sync</B> the folders you chose, under Google's Limited Use rules.</>),

    dados_h: "What data the application accesses",
    th_dado: "Data",
    th_para: "Purpose",
    th_onde: "Where it is stored",
    r1_a: (<>Cloud files and folders <B>that you choose to sync</B></>),
    r1_b: "Copy to and from the local folder you selected",
    r1_c: "On your computer and in your cloud account",
    r2_a: "Your account name, e-mail address, and storage quota",
    r2_b: "Display the account card and storage usage",
    r2_c: "On your computer",
    r3_a: "OAuth access tokens and the Nextcloud app password",
    r3_b: "Talk to the provider without asking for your password every time",
    r3_c: (<>On your computer, in rclone's configuration file (permission <C>0600</C>)</>),
    r4_a: "Settings and activity history",
    r4_b: "Keep your preferences and show what was synced",
    r4_c: "On your computer, in the app data folder",
    r6_a: "Copies of files replaced or deleted on your computer, and versions discarded in conflicts",
    r6_b: "Recover them from the Trash tab",
    r6_c: "On your computer, in the app's trash, for 30 days",
    r5_a: "Copies of files replaced or deleted in the cloud",
    r5_b: "Not losing a file that the other side overwrote or deleted",
    r5_c: (<>In <B>your own</B> cloud account, in the <C>.brisasync-lixeira</C> folder, for 30 days</>),
    dados_note: (
      <>The application does <B>not</B> read files outside the folders you added, does <B>not</B> access Gmail, contacts, calendar, or photos, and does <B>not</B> store copies of your content anywhere other than your computer and the account you connected.</>
    ),

    onde_h: "Where files are stored on your computer",
    onde_p: (<>The local trash lives inside the app data folder, in <C>lixeira/</C>. Deleting both folders of your installation removes everything BrisaSync stored on your computer.</>),
    th_inst: "Installation",
    th_app: "Settings, history, and trash",
    th_cred: "Account credentials",
    o1_a: "Linux (.deb, .rpm, Arch, AppImage)",
    o1_b: (<Caminho>{String.raw`~/.config/app.brisasync.BrisaSync`}</Caminho>),
    o1_c: (<Caminho>{String.raw`~/.config/rclone/rclone.conf`}</Caminho>),
    o2_a: "Flatpak",
    o2_b: (<Caminho>{String.raw`~/.var/app/app.brisasync.BrisaSync/config/app.brisasync.BrisaSync`}</Caminho>),
    o2_c: (<Caminho>{String.raw`~/.var/app/app.brisasync.BrisaSync/config/rclone/rclone.conf`}</Caminho>),
    o3_a: "Windows",
    o3_b: (<Caminho>{String.raw`%APPDATA%\app.brisasync.BrisaSync`}</Caminho>),
    o3_c: (<Caminho>{String.raw`%APPDATA%\rclone\rclone.conf`}</Caminho>),

    escopo_h: "Permissions requested from each provider",
    escopo_g_h: "Google Drive",
    escopo_p: (
      <>BrisaSync requests the <C>https://www.googleapis.com/auth/drive</C> scope because two-way sync needs to read and write files that <B>already exist</B> in your account — for example, an existing work folder you want to keep in sync on both sides. The narrower <C>drive.file</C> scope only sees files created by the app itself, which would prevent syncing existing folders. Access is used exclusively to transfer files in the folders you selected.</>
    ),
    escopo_ms_h: "OneDrive (Microsoft)",
    escopo_ms: (<><C>Files.ReadWrite.All</C> (read and write the files in your OneDrive), <C>User.Read</C> (account name and e-mail) and <C>offline_access</C> (renew access without signing in again).</>),
    escopo_dbx_h: "Dropbox",
    escopo_dbx: (<>The authorization request lists no scopes: the permissions of the app registered with Dropbox apply. The own-credentials guide (Settings → Accounts &amp; Advanced) asks for <C>account_info.read</C>, <C>files.metadata.read</C>, <C>files.metadata.write</C>, <C>files.content.read</C> and <C>files.content.write</C>.</>),
    escopo_nc_h: "Nextcloud",
    escopo_nc: "No OAuth: you enter the server address, the user and an app password created in Nextcloud itself. Access is whatever that password allows (WebDAV).",

    sai_h: "What leaves your computer",
    sai_1: (
      <>Requests to the APIs of <B>Google</B>, <B>Microsoft</B>, <B>Dropbox</B>, or your <B>Nextcloud</B> server (the same requests your browser would make when using the service on the web), authenticated with your account token or credentials.</>
    ),
    sai_2: (
      <>A request to <C>https://api.github.com</C> asking for the latest published release: automatically on launch and once a day, and when you click "Check" in Settings → About. It carries no user identifier, files, folder names, or tokens. The automatic check can be turned off in Settings → About → "Check for updates automatically"; when off, GitHub is only asked through the button.</>
    ),
    sai_callout: "There is no telemetry, usage analytics, remote crash reporting, or advertising.",

    uso_h: "How data is used",
    uso_p:
      "Google user data has a single purpose: transferring the files of the folders you selected between Google Drive and your computer, and displaying your account name, e-mail address, and storage quota in the app. There is no other purpose, no usage analytics, and no advertising use.",

    comp_h: "Who data is shared with",
    comp_p: (
      <><B>No one.</B> BrisaSync has no server and does not send your files, tokens, or e-mail address to third parties. Only you, the computer running the app, and the cloud provider you connected (Google, Microsoft, Dropbox, or your Nextcloud server) see the data — the latter because it hosts your folder. Nothing is sold, rented, or transferred to data brokers, advertisers, or any other third party.</>
    ),

    prot_h: "How data is protected",
    prot_1: (<>Tokens and the Nextcloud password stay only on your computer, in <C>rclone.conf</C>, with <C>0600</C> permissions (readable only by your user). The Nextcloud password is only <B>obscured</B> by rclone: a reversible encoding, not encryption.</>),
    prot_2: "All traffic with cloud providers uses HTTPS with certificate verification.",
    prot_3: "There is no BrisaSync server, so there is no database of ours that could leak: what is not collected cannot be lost.",
    prot_4: "The source code is open (MIT license): anyone can inspect how the application handles data.",

    lim_h: "Limited Use of Google user data",
    lim_p1: (
      <>BrisaSync's use and transfer to any other app of information received from Google APIs will adhere to the <Ext href="https://developers.google.com/terms/api-services-user-data-policy">Google API Services User Data Policy</Ext>, including the Limited Use requirements.</>
    ),
    lim_p2:
      "BrisaSync does not use Google user data to develop, improve, or train artificial intelligence or machine learning models, and does not transfer it to third-party services that do — the application does not use AI/ML in any feature.",

    diag_h: "Diagnostic report",
    diag_p: (
      <>The diagnostic report (Settings → About → Save) is generated <B>locally</B> and is only shared if you choose to send it yourself. It contains the app version, OS, rclone version, account and folder names, settings, and recent errors. The app strips known credentials (tokens, passwords, <C>client_secret</C>) from errors and shows your home folder as <C>~</C>; check the file before publishing it.</>
    ),

    ret_h: "Data retention and deletion",
    ret_p: "Nothing is stored on our servers, because we have none. What stays on your computer and in your account:",
    ret_i1: (<><B>Account credentials:</B> until you remove the account in the app.</>),
    ret_i2: (<><B>Settings and history:</B> until you uninstall the app and delete its data folder.</>),
    ret_i3: (<><B>Synced files:</B> in your local folder and in the cloud. Deleting from one side deletes from the other, as in any sync tool.</>),
    ret_i4: (<><B>Local trash:</B> 30 days, then the app removes items automatically. You can empty it sooner in the Trash tab.</>),
    ret_i5: (<><B>Cloud copies</B> (<C>.brisasync-lixeira</C>, in your own account): each file sits in a subfolder named after the day it got there, for 30 days, then the app removes it automatically. To free space sooner, delete the folder at the provider.</>),
    ret_como_h: "How to delete everything",
    ret_1: (<><B>Remove an account</B> (Overview → Accounts): removes its credentials from <C>rclone.conf</C> and the bisync state for those folders.</>),
    ret_2_a: (<><B>Uninstall</B> the application and delete the two folders of your installation, listed in </>),
    ret_2_link: "Where files are stored",
    ret_2_b: ". This removes everything, including the local trash. Your cloud files are not touched.",
    ret_3_a: (<><B>Revoke access</B> directly at the provider: </>),
    ret_3_google: "(Google), ",
    ret_3_ms: "(Microsoft personal account; work or school: ",
    ret_3_ms_fim: "), ",
    ret_3_dbx: "(Dropbox), or delete the app password in Nextcloud (Personal settings → Security).",

    contato_h: "Contact",
    contato_a: "Privacy questions: open an issue at ",
  },
);
