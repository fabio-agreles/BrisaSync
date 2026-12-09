# Política de privacidade do BrisaSync

Última atualização: 8 de dezembro de 2026. Também no site: <https://brisasync.com.br/privacidade.html>.
*English summary at the end: [Privacy policy — English summary](#privacy-policy--english-summary).*

O BrisaSync é um aplicativo de desktop que mantém pastas deste computador em
sincronização bidirecional com o Google Drive, OneDrive, Dropbox e Nextcloud.
**Não existe servidor do BrisaSync**: nada do seu conteúdo passa por máquinas
nossas, porque não temos nenhuma.

## Em resumo

- **Sem servidor do BrisaSync:** os arquivos vão direto entre o seu computador e o seu provedor de nuvem.
- **Sem telemetria, análise de uso ou publicidade.** A única outra conexão é a consulta de versão nova no GitHub, que pode ser desligada.
- **Credenciais e ajustes ficam só no seu computador.** Nada disso é enviado a ninguém.
- **Os dados do Google servem só para sincronizar** as pastas que você escolheu, dentro das regras de Uso Limitado do Google.

## Que dados o aplicativo acessa

| Dado | Para quê | Onde fica |
| --- | --- | --- |
| Arquivos e pastas da nuvem **que você escolhe sincronizar** | Copiar de e para a pasta local que você indicou | No seu computador e na sua conta na nuvem |
| Nome, e-mail e cota da sua conta | Mostrar o cartão da conta e o uso de armazenamento | No seu computador |
| Tokens de acesso (OAuth) e senha de aplicativo do Nextcloud | Falar com o provedor sem pedir sua senha a cada vez | No seu computador, no arquivo de configuração do rclone (permissão `0600`) |
| Ajustes e histórico de atividade | Manter as preferências e mostrar o que foi sincronizado | No seu computador, na pasta de dados do app |
| Cópia de arquivos substituídos ou apagados no computador, e versões descartadas em conflitos | Recuperar pela aba Lixeira | No seu computador, na lixeira do app, por 30 dias |
| Cópia de arquivos substituídos ou apagados na nuvem | Não perder um arquivo que o outro lado sobrescreveu ou apagou | Na **sua própria conta** na nuvem, na pasta `.brisasync-lixeira`, por 30 dias |

O aplicativo **não** lê arquivos fora das pastas que você adicionou, **não**
acessa Gmail, contatos, calendário ou fotos, e **não** guarda cópia do seu
conteúdo em lugar nenhum além do computador e da conta que você conectou.

## Onde os arquivos ficam no computador

| Instalação | Ajustes, histórico e lixeira | Credenciais das contas |
| --- | --- | --- |
| Linux (.deb, .rpm, Arch, AppImage) | `~/.config/app.brisasync.BrisaSync` | `~/.config/rclone/rclone.conf` |
| Flatpak | `~/.var/app/app.brisasync.BrisaSync/config/app.brisasync.BrisaSync` | `~/.var/app/app.brisasync.BrisaSync/config/rclone/rclone.conf` |
| Windows | `%APPDATA%\app.brisasync.BrisaSync` | `%APPDATA%\rclone\rclone.conf` |

A lixeira local fica dentro da pasta de dados do app, em `lixeira/` (as versões
descartadas em conflitos, em `lixeira/conflitos`). Apagar as duas pastas da sua
instalação remove tudo o que o BrisaSync guardou no computador.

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
registrado no Dropbox. O guia de credenciais próprias (Ajustes → Contas e
Avançado) pede `account_info.read`, `files.metadata.read`,
`files.metadata.write`, `files.content.read` e `files.content.write`. O
`token_access_type=offline` garante a renovação do acesso.

### Nextcloud

Não usa OAuth: você informa o endereço do servidor, o usuário e uma senha de
aplicativo criada no próprio Nextcloud. O acesso é o dessa senha (WebDAV).

## O que sai do seu computador

- Requisições para as APIs do **Google**, **Microsoft**, **Dropbox** ou do seu
  servidor **Nextcloud** (as mesmas que o seu navegador faria ao usar o serviço
  na web), autenticadas com o token ou credencial da sua conta.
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
aplicativo roda e o provedor que você conectou (Google, Microsoft, Dropbox ou
seu servidor Nextcloud) — este último porque é ele quem hospeda a sua pasta.
Nada é vendido, alugado ou cedido a corretores de dados, anunciantes ou qualquer
outro terceiro.

## Como os dados são protegidos

- Os tokens e a senha do Nextcloud ficam só no seu computador, no `rclone.conf`,
  com permissão `0600` (só o seu usuário lê). A senha do Nextcloud fica apenas
  *obscurecida* pelo rclone: é uma codificação reversível, não criptografia.
- Todo o tráfego com os provedores vai por HTTPS, com verificação de
  certificado.
- Não existe servidor do BrisaSync, então não existe base de dados nossa para
  vazar: o que não é coletado não pode ser perdido.
- O código é aberto (licença MIT): qualquer pessoa pode conferir o que o
  aplicativo faz com os dados.

## Uso limitado dos dados do Google (Limited Use)

O uso e a transferência para qualquer outro aplicativo das informações recebidas
das APIs do Google pelo BrisaSync aderirão à
[Política de Dados do Usuário dos Serviços de API do Google](https://developers.google.com/terms/api-services-user-data-policy),
incluindo os requisitos de Uso Limitado.

O BrisaSync não usa dados do Google para desenvolver, melhorar ou treinar
modelos de inteligência artificial ou de aprendizado de máquina, e não os
transfere para serviços de terceiros que façam isso — o aplicativo não usa IA/ML
em nenhuma função.

## Relatório de diagnóstico

O relatório (Ajustes → Sobre → Salvar) é gerado **localmente** e só é enviado
se você mesmo enviar. Ele contém versão do app, sistema, versão do rclone,
nomes das contas e das pastas, ajustes e os últimos erros. O app remove dos
erros as credenciais conhecidas (tokens, senhas, `client_secret`) e mostra a
pasta pessoal como `~`; confira o arquivo antes de publicar.

## Por quanto tempo os dados ficam e como apagá-los

Nada fica em servidores nossos, porque não temos nenhum. O que fica no seu
computador e na sua conta:

- **Credenciais da conta:** até você remover a conta no aplicativo.
- **Ajustes e histórico:** até você desinstalar o app e apagar a pasta de dados.
- **Arquivos sincronizados:** na pasta local e na nuvem. Apagar de um lado apaga
  do outro, como em qualquer sincronização.
- **Lixeira local:** 30 dias, e o app apaga sozinho depois disso. Dá para
  esvaziar antes pela aba Lixeira.
- **Cópias na nuvem** (`.brisasync-lixeira`, na sua própria conta): cada arquivo
  fica numa subpasta com a data em que entrou nela, por 30 dias, e o app apaga
  sozinho depois disso. Para liberar espaço antes, apague a pasta no provedor.

### Como apagar tudo

1. **Remover uma conta** (Visão geral → Contas): apaga as credenciais dela do
   `rclone.conf` e o estado do bisync daquelas pastas.
2. **Desinstalar** o aplicativo e apagar as duas pastas da sua instalação,
   listadas em [Onde os arquivos ficam no computador](#onde-os-arquivos-ficam-no-computador).
   Isso remove tudo, inclusive a lixeira local. Seus arquivos na nuvem não são
   tocados.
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

---

## Privacy policy — English summary

The full policy in English is on the website:
<https://brisasync.com.br/privacidade.html> (choose EN).

**In short.** BrisaSync is an open-source desktop application (MIT) that keeps
folders on your computer in two-way sync with Google Drive, OneDrive, Dropbox,
or Nextcloud. It has **no server**: files go straight between your computer and
your cloud provider, and your files and credentials never reach us. There is no
telemetry, analytics, remote crash reporting, or advertising.

**What the app accesses.** Only the files and folders you add to it, plus your
account name, e-mail and storage quota (to show them in the app). Credentials
and settings stay on your computer. Replaced or deleted files are kept for 30
days: on your computer in the app's trash, and in your own cloud account in the
`.brisasync-lixeira` folder.

**Where files are stored.** Linux: settings, history and trash in
`~/.config/app.brisasync.BrisaSync`, credentials in
`~/.config/rclone/rclone.conf`. Flatpak: everything under
`~/.var/app/app.brisasync.BrisaSync`. Windows: `%APPDATA%\app.brisasync.BrisaSync`
and `%APPDATA%\rclone\rclone.conf`.

**Permissions.** Google Drive: the `https://www.googleapis.com/auth/drive`
scope, because syncing an existing folder requires reading and writing files
the app did not create (the narrower `drive.file` scope only covers app-created
files). OneDrive: `Files.ReadWrite.All`, `User.Read` and `offline_access`.
Dropbox: the permissions set on the registered app (the own-credentials guide
lists `account_info.read`, `files.metadata.read`, `files.metadata.write`,
`files.content.read` and `files.content.write`). Nextcloud: an app password,
not OAuth.

**What leaves your computer.** Requests to the Google, Microsoft, Dropbox, or
your Nextcloud server APIs, and a request to `api.github.com` for the latest
release (on launch, once a day, and when you press "Check" in Settings →
About). The automatic check can be turned off in Settings → About → "Check for
updates automatically".

**Data use and sharing.** Google user data is used for one purpose only:
transferring the files of the folders you selected between Google Drive and
your computer, and showing your account name, e-mail and quota in the app.
Nothing is shared with third parties, sold, rented or handed to data brokers or
advertisers.

**Protection.** Tokens and the Nextcloud password stay in `rclone.conf` with
`0600` permissions; the Nextcloud password is only *obscured* by rclone
(reversible encoding, not encryption). All traffic uses HTTPS with certificate
validation, and there is no server-side database of ours that could leak.

**Limited Use.** BrisaSync's use and transfer to any other app of information
received from Google APIs will adhere to the
[Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy),
including the Limited Use requirements. Google user data is not used to develop,
improve or train AI/ML models and is not transferred to third-party AI/ML
services; the app does not use AI/ML at all.

**Diagnostic report.** Created locally and only shared if you send it; known
credentials are removed and your home folder is shown as `~`. Check the file
before sharing it.

**Retention and deletion.** Nothing is retained on our side. To delete your
data: remove the account in the app (Overview → Accounts), uninstall the app and
delete the two folders listed above, and revoke access at
[myaccount.google.com/permissions](https://myaccount.google.com/permissions) (Google),
[account.live.com/consent/Manage](https://account.live.com/consent/Manage) (Microsoft personal account; work or school:
[myapps.microsoft.com](https://myapps.microsoft.com)),
[dropbox.com/account/connected_apps](https://www.dropbox.com/account/connected_apps) (Dropbox),
or delete the app password in Nextcloud (Personal settings → Security).

**Contact:** open an issue at
[github.com/fabio-agreles/BrisaSync/issues](https://github.com/fabio-agreles/BrisaSync/issues).
