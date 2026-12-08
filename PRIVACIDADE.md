# Política de privacidade do BrisaSync

Última atualização: 8 de dezembro de 2026.

O BrisaSync é um aplicativo de desktop que mantém pastas deste computador em
sincronização bidirecional com o Google Drive, OneDrive, Dropbox e Nextcloud. **Não existe servidor
do BrisaSync**: nada do seu conteúdo passa por máquinas nossas, porque não temos
nenhuma.

## Que dados o aplicativo acessa

| Dado | Para quê | Onde fica |
| --- | --- | --- |
| Arquivos e pastas da nuvem **que você escolhe sincronizar** | Copiar de/para a pasta local que você indicou (bisync) | No seu computador e no provedor que você conectou |
| Nome, e-mail e cota da sua conta (Google, OneDrive, Dropbox ou Nextcloud) | Mostrar o card da conta e o uso de armazenamento | No seu computador |
| Tokens de acesso (OAuth) e senha de aplicativo do Nextcloud | Falar com a API do provedor sem pedir sua senha a cada vez | `~/.config/rclone/rclone.conf` (Flatpak: `~/.var/app/app.brisasync.BrisaSync/config/rclone/rclone.conf`; Windows: `%APPDATA%\rclone`), permissão `0600`. A senha do Nextcloud fica apenas *obscurecida* pelo rclone: é uma codificação reversível, não criptografia |
| Cópia de segurança de arquivos substituídos ou apagados na nuvem durante a sincronização | Não perder um arquivo que o outro lado sobrescreveu ou apagou | Na **sua própria conta** na nuvem, na pasta `.brisasync-lixeira/<id da pasta>`; nada fica em máquinas nossas |
| Cópia local de arquivos substituídos ou apagados no computador durante a sincronização, e versões descartadas ao resolver conflitos | Recuperar pela aba Lixeira | `<pasta de dados do app>/lixeira/<id da pasta>` (conflitos em `lixeira/conflitos`); apagadas sozinhas depois de 30 dias |
| Ajustes e histórico de atividade | Manter as preferências e mostrar o que foi sincronizado | Pasta de dados do app: `~/.config/app.brisasync.BrisaSync` (Flatpak: `~/.var/app/app.brisasync.BrisaSync/config/app.brisasync.BrisaSync`; Windows: `%APPDATA%\app.brisasync.BrisaSync`) |

O aplicativo **não** lê arquivos fora das pastas que você adicionou, **não**
acessa Gmail, contatos, calendário ou fotos, e **não** guarda cópia do seu
conteúdo em lugar nenhum além do computador e da conta que você conectou.

## Permissões pedidas a cada provedor

### Google Drive

O BrisaSync pede o escopo `https://www.googleapis.com/auth/drive` porque a
sincronização precisa ler e gravar arquivos que **já existem** na sua conta —
é o caso de uma pasta de trabalho que você quer manter igual nos dois lados. O
escopo mais restrito (`drive.file`) só enxerga arquivos criados pelo próprio
aplicativo, o que impediria a sincronização de pastas existentes. O acesso é
usado exclusivamente para transferir os arquivos das pastas que você escolheu.

### OneDrive (Microsoft)

`Files.ReadWrite.All` (ler e gravar os arquivos do seu OneDrive, como faz o
rclone), `User.Read` (nome e e-mail da conta) e `offline_access` (renovar o
acesso sem pedir login de novo).

### Dropbox

O pedido de autorização não lista escopos: valem as permissões do app
registrado no Dropbox. O guia de credenciais próprias (Ajustes → Avançado ·
Dropbox) pede `account_info.read`, `files.metadata.read`,
`files.metadata.write`, `files.content.read` e `files.content.write`. O
`token_access_type=offline` garante a renovação do acesso.

### Nextcloud

Não usa OAuth: você informa o endereço do servidor, o usuário e uma senha de
aplicativo criada no próprio Nextcloud. O acesso é o dessa senha (WebDAV).

## O que sai do seu computador

- Requisições para as APIs do **Google**, **Microsoft**, **Dropbox** ou do seu servidor **Nextcloud** (as mesmas que o seu navegador faria ao usar o serviço na web), autenticadas com o token ou credencial da sua conta.
- Uma requisição para `https://api.github.com` perguntando a última versão
  publicada: sozinha, ao abrir o app e uma vez por dia, e quando você clica em
  "Verificar" em Ajustes → Sobre. Ela não leva identificador seu, arquivos,
  nomes de pastas nem token. A consulta automática desliga em Ajustes → Sobre →
  "Procurar atualizações sozinho"; desligada, o GitHub só é consultado pelo
  botão.

Não há telemetria, análise de uso, crash reporting remoto nem publicidade.

## Como os dados são usados

Os dados do Google têm uma única finalidade: transferir os arquivos das pastas
que você escolheu entre o Drive e o seu computador, e mostrar no aplicativo o
nome, o e-mail e a cota da conta. Não há outra finalidade, não há análise de uso
e não há uso publicitário.

## Com quem os dados são compartilhados

**Com ninguém.** O BrisaSync não tem servidor e não envia seus arquivos, seu
token ou seu e-mail para terceiros. Só veem os dados: você, o computador onde o
aplicativo roda e o provedor que você conectou (Google, Microsoft, Dropbox ou seu servidor Nextcloud) — este
último porque é ele quem hospeda a sua pasta. Nada é vendido, alugado ou cedido a
corretores de dados, anunciantes ou qualquer outro terceiro.

## Como os dados são protegidos

- O token OAuth fica só no seu computador, em `rclone.conf`, com permissão
  `0600` (só o seu usuário lê).
- Todo o tráfego com os provedores vai por HTTPS, com verificação de
  certificado.
- Não existe servidor do BrisaSync, então não existe base de dados nossa para
  vazar: o que não é coletado não pode ser perdido.
- O código é aberto (licença MIT): qualquer pessoa pode conferir o que o
  aplicativo faz com os dados.

## Uso limitado dos dados do Google (Limited Use)

O uso das informações recebidas das APIs do Google pelo BrisaSync está em
conformidade com a
[Política de Dados do Usuário dos Serviços de API do Google](https://developers.google.com/terms/api-services-user-data-policy),
incluindo os requisitos de Uso Limitado.

O BrisaSync não usa dados do Google para desenvolver, melhorar ou treinar
modelos de inteligência artificial ou de aprendizado de máquina, e não os
transfere para serviços de terceiros que façam isso — o aplicativo não usa IA/ML
em nenhuma função.

## Relatório de diagnóstico

O relatório (Ajustes → Sobre → Salvar) é gerado **localmente** e só é enviado
se você mesmo enviar. Ele contém versão do app, sistema, versão do rclone,
nomes das contas e das pastas, ajustes e os últimos erros. O app remove dos erros
as credenciais conhecidas (tokens, senhas, `client_secret`) e mostra a pasta pessoal como `~`; confira o arquivo antes de publicar.

## Por quanto tempo os dados ficam e como apagá-los

**Retenção:** nada é guardado em servidores nossos, porque não temos nenhum. No
seu computador, o token da conta fica até você desconectar a conta no aplicativo;
os ajustes e o histórico ficam até você desinstalar e apagar as pastas de
configuração; os arquivos sincronizados ficam na pasta local e no Drive, e apagar
de um lado apaga do outro, como em qualquer sincronização.

Na pasta `.brisasync-lixeira` cada arquivo fica numa subpasta com a data em que
entrou nela; o aplicativo apaga sozinho o que tem mais de 30 dias (como na
lixeira local). Para liberar espaço antes disso, apague-a você mesmo, no
provedor.

A lixeira local (`<pasta de dados do app>/lixeira/<id da pasta>`) guarda a cópia
do que foi substituído ou apagado no computador durante a sincronização e as
versões descartadas em conflitos. O que tem mais de 30 dias é apagado sozinho;
dá para esvaziar antes pela aba Lixeira.

1. **Desconectar uma conta** (Visão geral → Contas): apaga as credenciais dela
   do `rclone.conf` e o estado do bisync daquelas pastas.
2. **Desinstalar** o aplicativo: os arquivos ficam em `~/.config/app.brisasync.BrisaSync`
   e `~/.config/rclone` (Windows: `%APPDATA%`; Flatpak: tudo em
   `~/.var/app/app.brisasync.BrisaSync`). Apague essas pastas para remover tudo,
   inclusive a lixeira local. Seus arquivos na nuvem não são tocados.
3. **Revogar o acesso** direto no provedor:
   [myaccount.google.com/permissions](https://myaccount.google.com/permissions)
   (Google), [account.live.com/consent/Manage](https://account.live.com/consent/Manage)
   (Microsoft, conta pessoal; conta corporativa ou de escola:
   [myapps.microsoft.com](https://myapps.microsoft.com)),
   [dropbox.com/account/connected_apps](https://www.dropbox.com/account/connected_apps)
   (Dropbox) ou, no Nextcloud, em Configurações pessoais → Segurança, apagando a
   senha de aplicativo.

## Contato

Dúvidas sobre privacidade: abra uma issue em
<https://github.com/fabio-agreles/BrisaSync/issues>.

## Privacy policy — English summary

BrisaSync is an open-source desktop application (MIT) that keeps folders on
your computer in two-way sync with Google Drive, OneDrive, Dropbox, or Nextcloud. It has **no
server**: your files and credentials never reach us.

The application only accesses the files and folders you explicitly add to it,
plus your account name, e-mail and storage quota (to show them in the
interface). OAuth tokens and settings are stored locally with `0600`
permissions; the Nextcloud app password is only *obscured* by rclone in
`rclone.conf` (reversible encoding, not encryption). On Flatpak, everything
lives under `~/.var/app/app.brisasync.BrisaSync` (settings in
`config/app.brisasync.BrisaSync`). The `https://www.googleapis.com/auth/drive` scope is requested
because syncing an existing folder requires reading and writing files the app
did not create — the narrower `drive.file` scope would only cover app-created
files. Data received from Google APIs is used solely to transfer the files in
the folders you selected. OneDrive asks for `Files.ReadWrite.All`, `User.Read`
and `offline_access`. Dropbox uses the permissions set on the registered app
(the own-credentials guide lists `account_info.read`, `files.metadata.read`,
`files.metadata.write`, `files.content.read` and `files.content.write`).
Nextcloud uses an app password, not OAuth.

Network requests go only to the Google, Microsoft, Dropbox, or your Nextcloud server APIs, and to
`api.github.com` to ask for the latest release — on launch and once a day, and
when you press "Check" in Settings → About. The automatic check can be turned
off in Settings → About → "Check for updates automatically". There is no telemetry, analytics,
remote crash reporting or advertising.

**Cloud trash folder:** files replaced or deleted on the cloud side during a
sync are moved to `.brisasync-lixeira/<folder id>` in your own cloud account
(never to a server of ours), in a subfolder named after the day they got there.
The app removes items older than 30 days automatically (as with the local
trash); to free space sooner, delete the folder yourself at the provider.

**Local trash:** files replaced or deleted on your computer during a sync, and
versions discarded when resolving conflicts, are kept in
`<app data folder>/lixeira/<folder id>` for 30 days, then removed
automatically. You can empty it sooner in the Trash tab.

**Data use:** Google user data is used for one purpose only — transferring the
files of the folders you selected between your Drive and your computer, and
showing your account name, e-mail and quota in the app. No analytics, no
advertising.

**Data transfer:** nothing is shared with third parties. There is no server of
ours; data is never sold, rented or handed to data brokers, advertisers or any
other party.

**Data protection:** the OAuth token stays on your machine in `rclone.conf` with
`0600` permissions, all traffic to your cloud providers uses HTTPS with
certificate validation, and there is no server-side database of ours that could
leak.

**Retention and deletion:** nothing is retained on our side. The account token
stays on your computer until you disconnect the account; settings and history
stay until you uninstall and remove the configuration folders; synced files stay
in your local folder and in your Drive, and deleting one side deletes the other,
as in any sync tool.

**Limited Use:** BrisaSync's use and transfer to any other app of information
received from Google APIs will adhere to the
[Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy),
including the Limited Use requirements. Google user data is not used to develop,
improve or train AI/ML models and is not transferred to third-party AI/ML
services; the app does not use AI/ML at all.

To delete your data: disconnect the account in the app, remove `~/.config/app.brisasync.BrisaSync` and `~/.config/rclone`,
and revoke access at
[myaccount.google.com/permissions](https://myaccount.google.com/permissions) (Google),
[account.live.com/consent/Manage](https://account.live.com/consent/Manage) (Microsoft personal account; work or school:
[myapps.microsoft.com](https://myapps.microsoft.com)),
[dropbox.com/account/connected_apps](https://www.dropbox.com/account/connected_apps) (Dropbox),
or delete the app password in Nextcloud (Personal settings → Security).
Contact: open an issue at
[github.com/fabio-agreles/BrisaSync/issues](https://github.com/fabio-agreles/BrisaSync/issues).
