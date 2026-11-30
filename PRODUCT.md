# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Qualquer pessoa leiga, no Linux ou no Windows, que só quer as pastas do computador sincronizadas com a nuvem. Não sabe o que é rclone nem precisa saber: conecta a conta, escolhe as pastas e espera que os arquivos fiquem iguais dos dois lados sem ter de pensar nisso. No Linux, em geral, não há cliente oficial do Google Drive, do OneDrive nem do Dropbox.

## Product Purpose

O BrisaSync mantém pastas deste computador em sincronização bidirecional com Google Drive, OneDrive, Dropbox ou Nextcloud: o que muda de um lado aparece do outro, sozinho. Existe para que sincronizar a nuvem no desktop seja simples e de graça, com visual cuidado e uso simples em vez de um painel cheio de opções.

Sucesso é a pessoa esquecer que o app está rodando, e nunca perder um arquivo por causa dele.

## Positioning

Alternativa livre (licença MIT) e gratuita aos clientes de sincronização pagos, como o Insync: várias nuvens num só app, sem assinatura, sem servidor próprio no meio e sem telemetria. Usa por baixo o motor bisync do rclone, embutido nos pacotes, sem que a pessoa precise instalá-lo ou configurá-lo.

## Operating Context

- App de desktop (Tauri 2: Rust no motor, interface React) que fica na bandeja do sistema, com velocidade e progresso ao vivo, inicia com o sistema e avisa por notificações nativas. A interface é usada de vez em quando: para conectar uma conta, adicionar uma pasta, resolver um conflito ou conferir o que aconteceu.
- Fluxos principais: conectar conta (login no navegador), adicionar pasta e escolher subpastas da nuvem, acompanhar a sincronização, resolver conflitos lado a lado, confirmar ou desfazer exclusões em massa, navegar e enviar arquivos pela nuvem, ajustar banda, regras de ignorar, proxy e idioma.
- Site em brisasync.com.br (páginas estáticas em `docs/`): apresentação, downloads, novidades, guias ilustrados de credenciais OAuth (Google Drive e Dropbox) e política de privacidade.
- Distribuição: `.deb`, `.rpm`, AppImage e Flatpak no Linux; instalador NSIS no Windows 10/11. Atualizador integrado.

## Capabilities and Constraints

- Provedores: Google Drive, OneDrive, Dropbox e Nextcloud. Credenciais OAuth próprias opcionais para Google Drive e Dropbox, em Ajustes.
- Proteções contra perda de dados: trava quando um lado fica vazio, confirmação antes de exclusões em massa, conflitos comparados lado a lado, envio que pergunta antes de substituir, lixeira.
- Detecção de mudanças na nuvem a cada 30 segundos, só na pasta afetada.
- Interface em português e inglês, trocada sem reiniciar.
- Limitações conhecidas: pacotes sem assinatura digital (o SmartScreen avisa no Windows); o AppImage usa o WebKitGTK do sistema; o projeto OAuth padrão do Google não é verificado (teto de 100 contas).
- macOS não é suportado.

## Brand Commitments

- Nome **BrisaSync** e a logo atual (nuvem com ondas) permanecem como estão.
- **Sem servidor, sem telemetria**: nada sai do computador além do tráfego direto para o provedor escolhido. É uma promessa que não muda.
- **Português do Brasil primeiro**: é o idioma principal do app e do projeto; o inglês é tradução.
- Doações opcionais via Pix, em Ajustes e no site; nada do app depende delas.

## Evidence on Hand

- Capturas reais do app, nos temas claro e escuro: `docs/assets/images/` (PT-BR), `docs/assets/images/en/` e `app/docs/previews/`.
- Política de privacidade (`PRIVACIDADE.md`, `docs/privacidade.html`) e política de segurança (`SECURITY.md`).
- Releases públicas no GitHub (fabio-agreles/BrisaSync).
- Não há depoimentos, números de usuários, avaliações nem menções na imprensa. Trabalhos futuros não devem inventá-los.

## Product Principles

1. Nunca perder um arquivo: na dúvida, o app para e pergunta em vez de apagar.
2. Simples para quem é leigo: nenhuma tarefa comum exige saber o que é rclone, bisync ou OAuth; o que é avançado fica em Avançado.
3. Privacidade sem exceção: sem servidor próprio e sem telemetria.
4. Livre e gratuito, de verdade: nada essencial atrás de pagamento.
5. Dizer o que está acontecendo: status, avisos e erros em linguagem clara, em português primeiro.
