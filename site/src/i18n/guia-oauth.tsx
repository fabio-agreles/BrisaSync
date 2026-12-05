import { defineDict } from "@/i18n";
import { B, C, Ext } from "@/components/docs/blocks";

const link = "text-[hsl(var(--primary))] underline underline-offset-4";

/** Texts of the "own Google key" guide. EN reuses PAGE_I18N.en of docs/guia-oauth.html where the PT meaning is unchanged. */
export const guiaOauthDict = defineDict(
  {
    meta_title: "Como usar sua própria chave do Google — BrisaSync",
    meta_desc: "Passo a passo para criar um projeto no Google Cloud, ativar a Google Drive API e usar seu próprio client_id e client_secret no BrisaSync.",
    eyebrow: "Chave Google",
    title_a: "Como usar sua ",
    title_i: "própria chave",
    title_b: " do Google",
    lead: "Opcional: o BrisaSync já funciona sem isso. Crie seu próprio projeto no Google Cloud se você atingir o limite de 100 contas, ou se sincroniza muitos arquivos e quer uma cota de requisições só sua.",

    toc_1: "1. Criar um projeto",
    toc_2: "2. Ativar a Google Drive API",
    toc_3: "3. Tela de consentimento",
    toc_4: "4. ID do cliente OAuth",
    toc_5: "5. Colar no BrisaSync",
    toc_faq: "Problemas comuns",

    needs_title: "Você vai precisar de",
    needs_body: (
      <>
        uma conta Google e alguns minutos. É gratuito. No final, você copia dois valores, o <C>client_id</C> e o <C>client_secret</C>, para dentro do BrisaSync. Esses valores são colados apenas no aplicativo de desktop, nunca neste site.
      </>
    ),

    /* step 1 */
    s1_title: "Crie um projeto no Google Cloud Console",
    s1_p: (
      <>
        Abra o <Ext href="https://console.cloud.google.com/">console.cloud.google.com</Ext> com a sua conta Google.
      </>
    ),
    s1_l1: (
      <>
        Clique no seletor de projetos no topo da página e escolha <B>Novo projeto</B> (<i>New Project</i>).
      </>
    ),
    s1_l2: (
      <>
        Dê um nome claro, como <C>BrisaSync Personal</C>, e clique em <B>Criar</B> (<i>Create</i>).
      </>
    ),
    s1_l3: "Aguarde alguns segundos e selecione o projeto recém-criado no topo.",
    s1_mock: "Google Cloud Console",
    s1_m_project: "Projeto",
    s1_m_new: "Novo projeto · Nome do projeto",
    s1_m_btn: "Criar",

    /* step 2 */
    s2_title: "Ative a Google Drive API",
    s2_p: "Com o seu projeto selecionado, ative o acesso ao Google Drive:",
    s2_l1: (
      <>
        No menu à esquerda, abra <B>APIs e serviços → Biblioteca</B> (<i>APIs &amp; Services → Library</i>).
      </>
    ),
    s2_l2: (
      <>
        Pesquise por <C>Google Drive API</C> e clique no resultado oficial.
      </>
    ),
    s2_l3: (
      <>
        Clique no botão azul <B>Ativar</B> (<i>Enable</i>).
      </>
    ),
    s2_mock: "Google Drive API",
    s2_m_btn: "ATIVAR",

    /* step 3 */
    s3_title: "Configure a tela de consentimento OAuth",
    s3_p: "Antes de criar as credenciais, o Google pede alguns dados básicos do aplicativo:",
    s3_l1: (
      <>
        Vá em <B>APIs e serviços → Tela de consentimento OAuth</B> (<i>OAuth consent screen</i>).
      </>
    ),
    s3_l2: (
      <>
        Selecione <B>Externo</B> (<i>External</i>) e clique em <B>Criar</B>.
      </>
    ),
    s3_l3: (
      <>
        Preencha o nome do aplicativo (por exemplo, <C>BrisaSync</C>) e o seu e-mail nos campos obrigatórios.
      </>
    ),
    s3_l4: (
      <>
        Em <B>Usuários de teste</B> (<i>Test users</i>), adicione o seu próprio endereço do Gmail.
      </>
    ),
    s3_mock: "Tela de consentimento OAuth",
    s3_m_ext: "Externo",
    s3_m_ext_d: "Qualquer conta Google",
    s3_m_int: "Interno",
    s3_m_int_d: "Só Workspace",
    s3_m_test: "Usuários de teste",
    s3_m_test_v: "voce@gmail.com  + Adicionar",
    s3_warn_title: "Dica importante sobre o limite de 7 dias",
    s3_warn_body: (
      <>
        Projetos no modo <i>Teste</i> (<i>Testing</i>) expiram a autorização a cada 7 dias. Para não precisar reconectar toda semana, clique em <B>Publicar aplicativo</B> (<i>Publish App</i>) na tela de consentimento. Para uso pessoal, a verificação do Google não é necessária (basta clicar em "Avançado → Acessar BrisaSync" na primeira vez).
      </>
    ),

    /* step 4 */
    s4_title: "Crie um ID do cliente OAuth (App para computador)",
    s4_p: "Agora gere o par de credenciais para o BrisaSync:",
    s4_l1: (
      <>
        Abra <B>APIs e serviços → Credenciais</B> (<i>Credentials</i>).
      </>
    ),
    s4_l2: (
      <>
        Clique em <B>+ Criar credenciais → ID do cliente OAuth</B> (<i>Create Credentials → OAuth client ID</i>).
      </>
    ),
    s4_l3: (
      <>
        Em <B>Tipo de aplicativo</B> (<i>Application type</i>), escolha <B>App para computador</B> (<i>Desktop app</i>).
      </>
    ),
    s4_l4: (
      <>
        Clique em <B>Criar</B> e copie o <C>Client ID</C> e o <C>Client Secret</C> exibidos.
      </>
    ),
    s4_mock: "Criar ID do cliente OAuth",
    s4_m_type: "Tipo de aplicativo",
    s4_m_type_v: "App para computador ▾",
    s4_example: "Os valores acima são apenas exemplos ilustrativos.",

    /* step 5 */
    s5_title: "Cole as credenciais no BrisaSync",
    s5_p: "Por fim, informe as chaves no aplicativo:",
    s5_l1: (
      <>
        Abra o BrisaSync e vá em <B>Ajustes → Contas e Avançado → Avançado · Google Drive</B>.
      </>
    ),
    s5_l2: (
      <>
        Cole o <C>client_id</C> e o <C>client_secret</C> nos campos correspondentes.
      </>
    ),
    s5_l3: (
      <>
        Clique em <B>Salvar credenciais</B>. O selo no topo muda para <B>seu projeto</B>.
      </>
    ),
    s5_l4: "Se você já tinha uma conta do Google Drive conectada, desconecte e conecte de novo para que ela use a nova cota.",
    s5_mock: "Avançado · Google Drive — seu projeto",
    s5_m_btn: "Salvar credenciais",
    ok_title: "Como saber que deu certo",
    ok_body: (
      <>
        O card <B>Avançado · Google Drive</B> mostra o selo <B>seu projeto</B>, e as contas Google conectadas depois disso mostram o selo <B>cota própria</B>.
      </>
    ),

    /* FAQ */
    faq1_q: "O Google diz que não verificou o aplicativo",
    faq1_a: (
      <>
        Isso é normal para um projeto próprio em modo de teste. Na tela de aviso, clique em <B>Avançado</B> e depois em <B>Acessar</B> o nome do seu aplicativo.
      </>
    ),
    faq2_q_pre: "Erro 403: ",
    faq2_a: (
      <>
        A conta que você está conectando não está em <B>Usuários de teste</B>. Volte ao{" "}
        <a href="#passo-3" className={link}>
          passo 3
        </a>{" "}
        e adicione o e-mail dela.
      </>
    ),
    faq3_q: "Preciso reconectar a conta toda semana",
    faq3_a: (
      <>
        Projetos em modo <i>Teste</i> expiram a autorização após 7 dias. Publique o aplicativo, como no aviso acima do{" "}
        <a href="#passo-4" className={link}>
          passo 4
        </a>
        .
      </>
    ),
    faq4_q: "O selo não mudou para “seu projeto”",
    faq4_a: (
      <>
        Confira se você colou os dois valores e clicou em <B>Salvar credenciais</B>. O <C>client_id</C> termina em <C>.apps.googleusercontent.com</C>.
      </>
    ),

    next_kicker: "Usa o Dropbox também?",
    next_title: "Veja como usar o seu próprio app do Dropbox",
  },
  {
    meta_title: "How to use your own Google key — BrisaSync",
    meta_desc: "Step by step: create a Google Cloud project, enable the Google Drive API and use your own client_id and client_secret in BrisaSync.",
    eyebrow: "Google key",
    title_a: "How to use ",
    title_i: "your own Google key",
    title_b: "",
    lead: "Optional: BrisaSync already works without this. Create your own Google Cloud project if you hit the 100-account limit, or if you sync a lot of files and want a request quota of your own.",

    toc_1: "1. Create a project",
    toc_2: "2. Enable the Google Drive API",
    toc_3: "3. Consent screen",
    toc_4: "4. OAuth client ID",
    toc_5: "5. Paste into BrisaSync",
    toc_faq: "Common problems",

    needs_title: "You will need",
    needs_body: (
      <>
        a Google account and a few minutes. It is free. At the end, you copy two values, the <C>client_id</C> and the <C>client_secret</C>, into BrisaSync. These values are pasted only into the desktop app, never on this site.
      </>
    ),

    s1_title: "Create a project in Google Cloud Console",
    s1_p: (
      <>
        Open <Ext href="https://console.cloud.google.com/">console.cloud.google.com</Ext> with your Google account.
      </>
    ),
    s1_l1: (
      <>
        Click the project selector at the top of the page and choose <B>New Project</B>.
      </>
    ),
    s1_l2: (
      <>
        Give it a clear name such as <C>BrisaSync Personal</C> and click <B>Create</B>.
      </>
    ),
    s1_l3: "Wait a few seconds and select the newly created project at the top.",
    s1_mock: "Google Cloud Console",
    s1_m_project: "Project",
    s1_m_new: "New project · Project name",
    s1_m_btn: "Create",

    s2_title: "Enable the Google Drive API",
    s2_p: "With your project selected, enable Google Drive access:",
    s2_l1: (
      <>
        In the left menu, open <B>APIs &amp; Services → Library</B>.
      </>
    ),
    s2_l2: (
      <>
        Search for <C>Google Drive API</C> and click the official result.
      </>
    ),
    s2_l3: (
      <>
        Click the blue <B>Enable</B> button.
      </>
    ),
    s2_mock: "Google Drive API",
    s2_m_btn: "ENABLE",

    s3_title: "Configure the OAuth consent screen",
    s3_p: "Before creating credentials, Google asks for basic app details:",
    s3_l1: (
      <>
        Go to <B>APIs &amp; Services → OAuth consent screen</B>.
      </>
    ),
    s3_l2: (
      <>
        Select <B>External</B> and click <B>Create</B>.
      </>
    ),
    s3_l3: (
      <>
        Fill in the app name (e.g. <C>BrisaSync</C>) and your email in the required fields.
      </>
    ),
    s3_l4: (
      <>
        Under <B>Test users</B>, add your own Gmail address.
      </>
    ),
    s3_mock: "OAuth consent screen",
    s3_m_ext: "External",
    s3_m_ext_d: "Any Google account",
    s3_m_int: "Internal",
    s3_m_int_d: "Workspace only",
    s3_m_test: "Test users",
    s3_m_test_v: "you@gmail.com  + Add",
    s3_warn_title: "Important tip about the 7-day limit",
    s3_warn_body: (
      <>
        Projects in <i>Testing</i> mode expire the authorization every 7 days. To avoid reconnecting every week, click <B>Publish App</B> on the consent screen. For personal use, Google verification is not required (just click "Advanced → Go to BrisaSync" the first time).
      </>
    ),

    s4_title: "Create an OAuth client ID (Desktop app)",
    s4_p: "Now generate the credential pair for BrisaSync:",
    s4_l1: (
      <>
        Open <B>APIs &amp; Services → Credentials</B>.
      </>
    ),
    s4_l2: (
      <>
        Click <B>+ Create Credentials → OAuth client ID</B>.
      </>
    ),
    s4_l3: (
      <>
        Under <B>Application type</B>, choose <B>Desktop app</B>.
      </>
    ),
    s4_l4: (
      <>
        Click <B>Create</B> and copy the <C>Client ID</C> and <C>Client Secret</C> shown.
      </>
    ),
    s4_mock: "Create OAuth client ID",
    s4_m_type: "Application type",
    s4_m_type_v: "Desktop app ▾",
    s4_example: "The values above are illustrative examples only.",

    s5_title: "Paste the credentials into BrisaSync",
    s5_p: "Finally, enter the keys in the app:",
    s5_l1: (
      <>
        Open BrisaSync and go to <B>Settings → Accounts &amp; Advanced → Advanced · Google Drive</B>.
      </>
    ),
    s5_l2: (
      <>
        Paste the <C>client_id</C> and <C>client_secret</C> into the matching fields.
      </>
    ),
    s5_l3: (
      <>
        Click <B>Save credentials</B>. The badge at the top changes to <B>your project</B>.
      </>
    ),
    s5_l4: "If you already had a Google Drive account connected, disconnect and reconnect it so it uses the new quota.",
    s5_mock: "Advanced · Google Drive — your project",
    s5_m_btn: "Save credentials",
    ok_title: "How to tell it worked",
    ok_body: (
      <>
        The <B>Advanced · Google Drive</B> card shows the <B>your project</B> badge, and Google accounts connected after that show the <B>own quota</B> badge.
      </>
    ),

    faq1_q: "Google says it has not verified the app",
    faq1_a: (
      <>
        That is normal for your own project in testing mode. On the warning screen, click <B>Advanced</B> and then <B>Go to</B> your app’s name.
      </>
    ),
    faq2_q_pre: "Error 403: ",
    faq2_a: (
      <>
        The account you are connecting is not under <B>Test users</B>. Go back to{" "}
        <a href="#passo-3" className={link}>
          step 3
        </a>{" "}
        and add its e-mail.
      </>
    ),
    faq3_q: "I have to reconnect the account every week",
    faq3_a: (
      <>
        Projects in <i>Testing</i> mode expire the authorization after 7 days. Publish the app, as in the warning above{" "}
        <a href="#passo-4" className={link}>
          step 4
        </a>
        .
      </>
    ),
    faq4_q: "The badge did not change to “your project”",
    faq4_a: (
      <>
        Check that you pasted both values and clicked <B>Save credentials</B>. The <C>client_id</C> ends in <C>.apps.googleusercontent.com</C>.
      </>
    ),

    next_kicker: "Use Dropbox too?",
    next_title: "See how to use your own Dropbox app",
  },
);
