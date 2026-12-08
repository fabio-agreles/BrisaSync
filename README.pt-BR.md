# BrisaSync

Sincronização bidirecional entre pastas deste computador e **Google Drive**, **OneDrive**, **Dropbox** ou **Nextcloud** — com visual cuidado e uso simples, em vez de um painel cheio de opções. Feito com [Tauri 2](https://tauri.app) (Rust + React) e o motor [bisync do rclone](https://rclone.org/bisync/) embutido nos pacotes.

**Português** · [English](README.md)

![BrisaSync no tema escuro](app/docs/previews/preview-dark.png)

## O que ele faz

- **Bisync de verdade**: alterações locais e da nuvem descem e sobem sozinhas, sem sincronização em um sentido só.
- **Quatro provedores integrados**: conecte contas do **Google Drive**, **OneDrive**, **Dropbox** e **Nextcloud** no mesmo lugar, com opção de usar suas próprias credenciais OAuth do Google.
- **Detecção rápida na nuvem**: consulta leve às APIs de alterações do Google Drive, OneDrive e Dropbox a cada 30 segundos (e à listagem da raiz da conta no Nextcloud), evitando varreduras pesadas quando nada mudou. No Drive, OneDrive e Dropbox, só a pasta sincronizada que contém a mudança roda: um arquivo novo em outro canto da conta não acorda todas as pastas. Edições feitas no computador no meio de uma sincronização longa sobem logo que ela termina.
- **Sincronização seletiva visual**: escolha quais subpastas da nuvem sincronizar ou ignorar em cada perfil sem editar filtros manualmente.
- **Navegador de arquivos com arrastar e soltar**: explore pastas remotas, baixe itens avulsos ou arraste múltiplos arquivos e pastas para enviar.
- **Conflitos lado a lado**: compare versões conflitantes, escolha qual fica e retome a sincronização imediatamente.
- **Trava de segurança**: se um dos lados ficar vazio e o outro não, a sincronização é barrada em vez de apagar o lado cheio.
- **Pastas que não podem ser sincronizadas**: a raiz (`/` ou `C:\`), a pasta pessoal inteira, a pasta de dados do app e as pastas de configuração e cache do rclone (ou qualquer pasta que contenha ou esteja dentro delas) são recusadas como pasta local. Se uma pasta local que já tinha sincronizado desaparecer (por exemplo, um disco desconectado), o app avisa e não baixa nada.
- **Proxy**: defina um proxy `http://` ou `https://` em Ajustes → Sincronização → Rede, ou deixe vazio para usar o do sistema (`HTTP_PROXY`). Vale para a sincronização, a checagem da nuvem, o login e as atualizações; o relatório de diagnóstico esconde a senha.
- **Integração com o sistema**: bandeja com velocidade e progresso ao vivo, iniciar com o sistema, notificações nativas, limites de banda, regras de ignorar, tema claro/escuro, atualizador integrado e relatório de diagnóstico sem segredos.
- **Português e inglês**, trocados em Ajustes → Geral → Idioma (sem reiniciar), sem telemetria. Além do tráfego direto para o provedor escolhido, o app só consulta `api.github.com` para saber a última versão (ao abrir e uma vez por dia, sem arquivos nem dados da conta) e baixa a atualização do GitHub quando você manda instalar. A consulta automática desliga em Ajustes → Sobre → "Procurar atualizações sozinho".
- **Doações opcionais via Pix** em Ajustes, para quem quiser ajudar a manter o projeto — com QR code e "copia e cola". Nada do app depende disso.

## Instalar

Baixe em [Releases](https://github.com/fabio-agreles/BrisaSync/releases/latest):

| Pacote | Para |
| --- | --- |
| `BrisaSync_x.y.z_amd64.deb` | Debian, Ubuntu, Mint — `sudo apt install ./*.deb` |
| `BrisaSync-x.y.z-*.x86_64.rpm` | Fedora, RHEL, openSUSE — `sudo dnf install ./*.rpm` |
| `brisasync-*-x86_64.pkg.tar.zst` | Arch, Manjaro, EndeavourOS — `sudo pacman -U ./*.pkg.tar.zst`, ou monte você mesmo com o [`PKGBUILD`](packaging/arch/PKGBUILD) (`makepkg -si`) |
| `BrisaSync_x.y.z_amd64.AppImage` | Qualquer Linux, sem instalar (usa o WebKitGTK do sistema) |
| `BrisaSync-vx.y.z-x86_64.flatpak` | Flatpak (`app.brisasync.BrisaSync`), isolado |
| `BrisaSync_x.y.z_x64-setup.exe` | Windows 10/11 (instalador NSIS, sem assinatura digital) |

O rclone vai dentro de todos os pacotes: não é preciso instalá-lo separadamente.

## Documentação

- [`app/README.md`](app/README.md) — arquitetura, como rodar do código, decisões de velocidade e limites conhecidos.
- [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD) — receita do pacote para Arch Linux (reempacota o `.deb` do release; rclone incluso).
- [`app/flatpak/README.md`](app/flatpak/README.md) — build offline do Flatpak e detalhes do manifesto.
- [`PRIVACIDADE.md`](PRIVACIDADE.md) — política de privacidade.
- [`SECURITY.md`](SECURITY.md) — como relatar uma vulnerabilidade (nunca em issue pública) e o que esperar.

## Estado

Funciona em Linux (Flatpak, `.deb`, `.rpm`, pacote Arch, AppImage) e Windows. Versão atual: **1.2.0-rc.5** (versão candidata). Limitações conhecidas: os pacotes não são assinados (o SmartScreen avisa no Windows), o AppImage não embute o WebKitGTK, e o projeto OAuth padrão do Google ainda não é verificado (teto de 100 contas — você pode usar suas próprias credenciais do Google Cloud em Ajustes → Avançado).

Licença: [MIT](LICENSE).
