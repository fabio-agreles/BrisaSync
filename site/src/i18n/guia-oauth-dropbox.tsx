import { defineDict } from "@/i18n";
import { B, C, Ext } from "@/components/docs/blocks";

const link = "text-[hsl(var(--primary))] underline underline-offset-4";

/** Texts of the "own Dropbox app" guide. EN reuses PAGE_I18N.en of docs/guia-oauth-dropbox.html where the PT meaning is unchanged. */
export const guiaOauthDropboxDict = defineDict(
  {
    meta_title: "Como usar seu próprio app do Dropbox — BrisaSync",
    meta_desc: "Passo a passo para criar um app no Dropbox App Console, conceder as permissões, registrar os endereços de retorno e usar App key e App secret próprios no BrisaSync.",
    eyebrow: "App Dropbox",
    title_a: "Como usar seu ",
    title_i: "próprio app",
    title_b: " do Dropbox",
    lead: "Opcional: o BrisaSync já funciona com o próprio app do Dropbox. Crie o seu se quiser uma cota de requisições só sua ou limitar o acesso a uma única pasta.",

    toc_1: "1. Criar um app",
    toc_2: "2. Permissões",
    toc_3: "3. Endereço de retorno",
    toc_4: "4. App key e App secret",
    toc_5: "5. Colar no BrisaSync",
    toc_faq: "Problemas comuns",

    where_title: "Antes de começar: onde isso entra no BrisaSync.",
    where_body: (
      <>
        O Dropbox emite uma <B>App key</B> (pública) e um <B>App secret</B>. Você cola os dois no BrisaSync em <B>Ajustes → Contas e Avançado → Avançado · Dropbox</B>. Versões mais antigas, sem esse campo, podem usar as variáveis de ambiente do{" "}
        <a href="#passo-5" className={link}>
          passo 5
        </a>
        , sem precisar recompilar. Esses valores vão apenas no aplicativo de desktop, nunca neste site.
      </>
    ),
    why_title: "Por que isolar o app?",
    why_body: "Os limites de requisição do Dropbox valem por app. Com o seu próprio app, o tráfego de outros usuários do BrisaSync não divide a sua cota, e uma credencial vazada não afeta ninguém além de você.",

    /* step 1 */
    s1_title: "Crie um app no Dropbox App Console",
    s1_p: (
      <>
        Abra o <Ext href="https://www.dropbox.com/developers/apps">dropbox.com/developers/apps</Ext> com a conta que você quer sincronizar.
      </>
    ),
    s1_l1: (
      <>
        Clique em <B>Create app</B>.
      </>
    ),
    s1_l2: (
      <>
        Em <B>Choose an API</B>, selecione <B>Scoped access</B>.
      </>
    ),
    s1_l3: (
      <>
        Em <B>Choose the type of access</B>, escolha <B>App folder</B> (apenas uma pasta do app) ou <B>Full Dropbox</B> (a conta inteira). O BrisaSync funciona com os dois.
      </>
    ),
    s1_l4: (
      <>
        Dê um nome único, como <C>BrisaSync Personal</C>, e clique em <B>Create app</B>.
      </>
    ),
    s1_mock: "Create a new app",
    s1_m_all: "tudo",
    s1_m_name: "Nome",

    /* step 2 */
    s2_title: "Conceda as permissões que a sincronização precisa",
    s2_p: (
      <>
        Na aba <B>Permissions</B> do app, marque as permissões abaixo e salve:
      </>
    ),
    perm_and: " e ",
    perm_1: "ler o e-mail da conta.",
    perm_2: "listar pastas e comparar mudanças, e também apagar, mover, renomear e criar pastas.",
    perm_3: "baixar e enviar arquivos.",
    perm_4: "links compartilhados e pastas montadas.",
    s2_warn_title: "Mudou as permissões?",
    s2_warn_body: "Depois de alterar as permissões, o Dropbox exige que a conta autorize o app de novo. Desconecte e reconecte a conta no BrisaSync para que o novo conjunto passe a valer.",

    /* step 3 */
    s3_title: "Registre o endereço de retorno",
    s3_p: (
      <>
        Ainda nas configurações do app, abra <B>OAuth 2 → Redirect URIs</B> e adicione exatamente:
      </>
    ),
    s3_p2: (
      <>
        O BrisaSync usa uma porta fixa, então o registro precisa usar a <C>53682</C>. O BrisaSync usa o endereço <C>localhost</C>; o <C>127.0.0.1</C> é apenas uma alternativa de reserva. Depois clique em <B>Add</B>.
      </>
    ),
    s3_warn: (
      <>
        O Dropbox compara o endereço caractere por caractere, incluindo a porta e a barra final (<C>/</C>). Esses endereços são usados apenas pelo aplicativo de desktop no seu computador, durante o login.
      </>
    ),

    /* step 4 */
    s4_title: "Copie a App key e o App secret",
    s4_p: (
      <>
        Volte para a aba <B>Settings</B> do app:
      </>
    ),
    s4_l1: (
      <>
        Copie a <B>App key</B>: ela é pública e vai na URL de autorização.
      </>
    ),
    s4_l2: (
      <>
        Copie o <B>App secret</B> (clique em <B>Show</B>): o BrisaSync precisa dos dois; sem o secret, o app informado é ignorado.
      </>
    ),
    s4_mock: "App settings",
    s4_warn_title: "O secret de um app instalado não é um cofre.",
    s4_warn_body: (
      <>
        Ele fica guardado em <C>settings.json</C> no seu computador, da mesma forma que o rclone guarda tokens. É por isso que o login do BrisaSync tem uma proteção extra que não depende do secret. Não publique o secret nem o compartilhe com outras pessoas.
      </>
    ),

    /* step 5 */
    s5_title: "Cole as credenciais no BrisaSync",
    s5_p: (
      <>
        Abra <B>Ajustes → Contas e Avançado</B> e vá até o card <B>Avançado · Dropbox</B>:
      </>
    ),
    s5_l1: (
      <>
        Cole a <B>App key</B> e o <B>App secret</B> e clique em <B>Salvar app do Dropbox</B>.
      </>
    ),
    s5_l2: "Conecte a conta do Dropbox normalmente. Contas já conectadas continuam no app antigo: remova as pastas que usam a conta, remova a conta e conecte de novo. Remover a pasta ou a conta no BrisaSync não apaga nenhum arquivo, nem no computador nem na nuvem: basta adicioná-las de novo depois.",
    s5_l3: (
      <>
        Versão sem esse campo? Inicie o BrisaSync com as variáveis <C>BRISASYNC_DROPBOX_CLIENT_ID</C> (App key) e <C>BRISASYNC_DROPBOX_CLIENT_SECRET</C> (App secret) definidas.
      </>
    ),
    s5_mock: "Avançado · Dropbox — seu app",
    s5_m_btn: "Salvar app do Dropbox",
    ok_title: "Como saber que deu certo",
    ok_body: (
      <>
        O card <B>Avançado · Dropbox</B> mostra o selo <B>seu app</B>, e as contas do Dropbox conectadas depois disso mostram o selo <B>app próprio</B>.
      </>
    ),

    /* FAQ */
    faq1_a: (
      <>
        O endereço registrado não é idêntico a <C>http://localhost:53682/</C>. Confira a porta e a barra final.
      </>
    ),
    faq2_q: "“App folder” vazia",
    faq2_a: (
      <>
        Com essa opção, o app só enxerga <C>/Apps/&lt;nome do app&gt;</C>. Se você esperava o Dropbox inteiro, crie o app de novo como <B>Full Dropbox</B>.
      </>
    ),
    faq3_q: "Erro 400 na troca do token",
    faq3_a: (
      <>
        Confira se as permissões foram <i>enviadas</i> (<B>Submit</B>) na aba Permissions e se a conta foi reconectada depois.
      </>
    ),
    faq4_q: "Erro ao apagar, mover ou renomear",
    faq4_a: (
      <>
        Falta a permissão <C>files.metadata.write</C>. Marque a permissão, clique em <B>Submit</B> e conecte a conta de novo.
      </>
    ),

    next_kicker: "Usa o Google Drive também?",
    next_title: "Veja como usar a sua própria chave do Google",
  },
  {
    meta_title: "How to use your own Dropbox app — BrisaSync",
    meta_desc: "Step by step: create an app in the Dropbox App Console, grant the permissions, register the redirect addresses and use your own App key and App secret in BrisaSync.",
    eyebrow: "Dropbox app",
    title_a: "How to use ",
    title_i: "your own Dropbox app",
    title_b: "",
    lead: "Optional: BrisaSync already works with its own Dropbox app. Create yours if you want a request quota of your own or to limit access to a single folder.",

    toc_1: "1. Create an app",
    toc_2: "2. Permissions",
    toc_3: "3. Redirect address",
    toc_4: "4. App key and App secret",
    toc_5: "5. Paste into BrisaSync",
    toc_faq: "Common problems",

    where_title: "Before you start: where this fits into BrisaSync.",
    where_body: (
      <>
        Dropbox issues an <B>App key</B> (public) and an <B>App secret</B>. You paste both into BrisaSync under <B>Settings → Accounts &amp; Advanced → Advanced · Dropbox</B>. Older versions without that field can use the environment variables in{" "}
        <a href="#passo-5" className={link}>
          step 5
        </a>
        , with no rebuild needed. These values go only into the desktop app, never on this site.
      </>
    ),
    why_title: "Why isolate the app?",
    why_body: "Dropbox rate limits apply per app. With your own app, traffic from other BrisaSync users does not share your quota, and a leaked credential affects nobody but you.",

    s1_title: "Create an app in the Dropbox App Console",
    s1_p: (
      <>
        Open <Ext href="https://www.dropbox.com/developers/apps">dropbox.com/developers/apps</Ext> with the account you want to sync.
      </>
    ),
    s1_l1: (
      <>
        Click <B>Create app</B>.
      </>
    ),
    s1_l2: (
      <>
        Under <B>Choose an API</B>, select <B>Scoped access</B>.
      </>
    ),
    s1_l3: (
      <>
        Under <B>Choose the type of access</B>, pick <B>App folder</B> (only one app folder) or <B>Full Dropbox</B> (the whole account). BrisaSync works with both.
      </>
    ),
    s1_l4: (
      <>
        Give it a unique name such as <C>BrisaSync Personal</C> and click <B>Create app</B>.
      </>
    ),
    s1_mock: "Create a new app",
    s1_m_all: "everything",
    s1_m_name: "Name",

    s2_title: "Grant the permissions syncing needs",
    s2_p: (
      <>
        On the app's <B>Permissions</B> tab, check the permissions below and save:
      </>
    ),
    perm_and: " and ",
    perm_1: "read the account e-mail.",
    perm_2: "list folders and compare changes, and also delete, move, rename and create folders.",
    perm_3: "download and upload files.",
    perm_4: "shared links and mounted folders.",
    s2_warn_title: "Changed the permissions?",
    s2_warn_body: "After you change the permissions, Dropbox requires the account to authorize the app again. Disconnect and reconnect the account in BrisaSync so the new set takes effect.",

    s3_title: "Register the redirect address",
    s3_p: (
      <>
        Still in the app settings, open <B>OAuth 2 → Redirect URIs</B> and add exactly:
      </>
    ),
    s3_p2: (
      <>
        BrisaSync uses a fixed port, so the registration must use <C>53682</C>. BrisaSync uses the <C>localhost</C> address; <C>127.0.0.1</C> is only a fallback. Then click <B>Add</B>.
      </>
    ),
    s3_warn: (
      <>
        Dropbox compares the address character by character, including the port and the trailing slash (<C>/</C>). These addresses are used only by the desktop app on your computer, during sign-in.
      </>
    ),

    s4_title: "Copy the App key and App secret",
    s4_p: (
      <>
        Go back to the app's <B>Settings</B> tab:
      </>
    ),
    s4_l1: (
      <>
        Copy the <B>App key</B>: it is public and goes in the authorization URL.
      </>
    ),
    s4_l2: (
      <>
        Copy the <B>App secret</B> (click <B>Show</B>): BrisaSync needs both; without the secret, the app you entered is ignored.
      </>
    ),
    s4_mock: "App settings",
    s4_warn_title: "An installed app's secret is not a vault.",
    s4_warn_body: (
      <>
        It is stored in <C>settings.json</C> on your computer, the same way rclone stores tokens. That is why BrisaSync’s sign-in has an extra protection that does not depend on the secret. Do not publish the secret or share it with other people.
      </>
    ),

    s5_title: "Paste the credentials into BrisaSync",
    s5_p: (
      <>
        Open <B>Settings → Accounts &amp; Advanced</B> and go to the <B>Advanced · Dropbox</B> card:
      </>
    ),
    s5_l1: (
      <>
        Paste the <B>App key</B> and <B>App secret</B> and click <B>Save Dropbox app</B>.
      </>
    ),
    s5_l2: "Connect the Dropbox account as usual. Accounts already connected stay on the old app: remove the folders that use the account, remove the account and connect it again. Removing the folder or the account in BrisaSync does not delete any file, on your computer or in the cloud: you just add them again afterwards.",
    s5_l3: (
      <>
        Version without that field? Start BrisaSync with the <C>BRISASYNC_DROPBOX_CLIENT_ID</C> (App key) and <C>BRISASYNC_DROPBOX_CLIENT_SECRET</C> (App secret) variables set.
      </>
    ),
    s5_mock: "Advanced · Dropbox — your app",
    s5_m_btn: "Save Dropbox app",
    ok_title: "How to tell it worked",
    ok_body: (
      <>
        The <B>Advanced · Dropbox</B> card shows the <B>your app</B> badge, and Dropbox accounts connected after that show the <B>own app</B> badge.
      </>
    ),

    faq1_a: (
      <>
        The registered address is not identical to <C>http://localhost:53682/</C>. Check the port and the trailing slash.
      </>
    ),
    faq2_q: "Empty “App folder”",
    faq2_a: (
      <>
        With that option the app only sees <C>/Apps/&lt;app name&gt;</C>. If you expected the whole Dropbox, recreate the app as <B>Full Dropbox</B>.
      </>
    ),
    faq3_q: "400 error on token exchange",
    faq3_a: (
      <>
        Check that the permissions were <i>submitted</i> (<B>Submit</B>) on the Permissions tab and that the account was reconnected afterwards.
      </>
    ),
    faq4_q: "Error deleting, moving or renaming",
    faq4_a: (
      <>
        The <C>files.metadata.write</C> permission is missing. Check the permission, click <B>Submit</B> and connect the account again.
      </>
    ),

    next_kicker: "Use Google Drive too?",
    next_title: "See how to use your own Google key",
  },
);
