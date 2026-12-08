# Política de segurança do BrisaSync

O BrisaSync é um aplicativo de desktop de código aberto que sincroniza pastas entre este computador e **Google Drive**, **OneDrive**, **Dropbox** e **Nextcloud**. Ele **não tem servidor**: os tokens e os arquivos ficam na máquina de quem usa.

## Como relatar uma vulnerabilidade

**Não abra uma issue pública** para falhas de segurança. Escreva para `fabioagreles@gmail.com` com o assunto `[segurança] BrisaSync`.

Se preferir o canal privado do GitHub (Settings → *Private vulnerability reporting* precisa estar ligado no repositório):
<https://github.com/fabio-agreles/BrisaSync/security/advisories/new>

Inclua, se possível: versão do app (Ajustes → Sobre), sistema operacional, o que acontece, como reproduzir e o impacto que você imagina.

## O que esperar

| Etapa | Prazo |
| --- | --- |
| Confirmação de recebimento | até 5 dias |
| Avaliação inicial e classificação | até 10 dias |
| Correção e versão publicada | depende da gravidade: falhas críticas o quanto antes; o restante entra na versão seguinte |

Você será avisado quando a correção sair e, se quiser, será creditado na nota da versão. Não há programa de recompensa financeira.

## O que está no escopo

- O aplicativo e o motor de sincronização embutido (rclone 1.75.2).
- O fluxo de autorização (OAuth) do próprio app: `login_google.rs`, `login_microsoft.rs`, `login_dropbox.rs`, `login_comum.rs` e `oauth.rs`.
- O armazenamento local de credenciais (`rclone.conf`, `0600`) e dos ajustes.
- Os pacotes publicados nas Releases (instalador NSIS `.exe` do Windows, `.deb`, `.rpm`, AppImage, Flatpak e pacote Arch `.pkg.tar.zst`) e os scripts de build.

## O que está fora do escopo

- Falhas no rclone que já tenham correção em versão mais nova (avise mesmo assim; atualizamos).
- Falhas nas APIs do Google, Microsoft, Dropbox ou Nextcloud.
- Ataques que exijam acesso físico à máquina ou um usuário já comprometido.
- Engenharia social e spam.
- Relatos automáticos de scanner sem impacto demonstrado.

## Práticas do projeto

- Dependências travadas em `Cargo.lock`; o Flatpak usa fontes vendorizadas com verificação de checksum (`app/flatpak/cargo-sources.json`).
- O rclone embutido nos pacotes `.deb`, `.rpm`, AppImage, Arch (que reempacota o `.deb`) e Windows é conferido contra um SHA256 fixado (`app/scripts/fetch-rclone.sh` e o workflow de release), tirado do `SHA256SUMS` assinado do rclone; o Flatpak compila o rclone de um tarball também com SHA256 fixado.
- As GitHub Actions dos workflows são fixadas por SHA de commit, não por tag.
- CI em cada push para a `main` e em cada pull request: `tsc`, checagem de i18n, `cargo fmt --check`, `clippy --all-targets -D warnings` e testes; build de release por workflow com os pacotes publicados no GitHub.
- Nenhum segredo no repositório: as credenciais OAuth do projeto ficam em `app/.env.oauth` (fora do git) e nos *repository secrets* do CI. As credenciais vão embutidas no binário quando o build tem essas variáveis, e portanto são extraíveis dele por natureza — para app instalado o Google não trata o `client_secret` como confidencial (o próprio rclone publica o dele); por isso todo login usa PKCE. No Flatpak elas entram por um `oauth.env` temporário (0600), não pelo manifesto, e não aparecem no `manifest.json` publicado.
- Autorizações (Google, Microsoft, Dropbox) feitas pelo app com retorno local (`127.0.0.1`/`localhost`), `state` sorteado e PKCE S256: um programa que intercepte o código não consegue trocá-lo por um token sem o verificador, que nunca sai do processo.
- Atualizador alternativo: só aceita URLs `https` em `github.com` sob `/fabio-agreles/BrisaSync/releases/download/` (sem query nem fragmento). Confere a assinatura minisign (a `.sig` publicada é base64 e é decodificada antes) e exige que o comentário confiável assinado traga `file:` igual ao nome do pacote e `version:` mais nova que a instalada (sem rebaixar versão). O pacote é gravado numa pasta temporária privada e nova (nome aleatório, modo `0700` no Unix; `%TEMP%` do usuário no Windows), com criação exclusiva.
- O retorno local do OAuth confere o `state` antes de qualquer outra coisa: pedidos que não são da tentativa atual recebem HTTP 400 e são ignorados; cada conexão tem 5 s de limite de leitura, e o prazo total de 10 minutos do navegador continua valendo.
- `settings.json` e o relatório de diagnóstico são criados já com modo `0600` no Linux; o `rclone.conf` também fica `0600` (gravado pelo rclone).
- Nenhuma telemetria. O relatório de diagnóstico é gerado localmente e só sai se quem usa decidir enviar; antes de gravar, o app remove tokens, segredos e senhas conhecidos (`access_token`, `refresh_token`, `client_secret`, `Bearer`, senha de proxy e de URL, entre outros; ver `app/src-tauri/src/redacao.rs`) e troca a pasta pessoal por `~`. A remoção é por padrões conhecidos: confira o arquivo antes de publicar.
- A política de privacidade e as práticas de dados estão em [`PRIVACIDADE.md`](PRIVACIDADE.md).
