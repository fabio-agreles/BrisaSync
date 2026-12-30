# BrisaSync

[![Última versão](https://img.shields.io/github/v/release/fabio-agreles/BrisaSync?include_prereleases&label=vers%C3%A3o)](https://github.com/fabio-agreles/BrisaSync/releases/latest)
[![CI](https://github.com/fabio-agreles/BrisaSync/actions/workflows/ci.yml/badge.svg)](https://github.com/fabio-agreles/BrisaSync/actions/workflows/ci.yml)
[![Licença: MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-blue)](LICENSE)
![Linux e Windows](https://img.shields.io/badge/sistemas-Linux%20%7C%20Windows-informational)

Sincronização bidirecional entre pastas do seu computador e **Google Drive**, **OneDrive**, **Dropbox** ou **Nextcloud**, com visual cuidado e uso simples, em vez de um painel cheio de opções. Feito com [Tauri 2](https://tauri.app) (Rust + React) e o motor [bisync do rclone](https://rclone.org/bisync/) embutido nos pacotes.

**Site:** [brisasync.com.br](https://brisasync.com.br/) · **Português** · [English](README.md)

![Visão geral do BrisaSync no tema escuro](app/docs/previews/preview-dark.png)

## Destaques

- **Sincronização de verdade nos dois sentidos**: alterações no computador e na nuvem descem e sobem sozinhas.
- **Backup em um só sentido, por pasta**: copie só do computador para a nuvem ou só da nuvem para o computador. O que você apaga na origem continua na cópia.
- **Quatro provedores** no mesmo lugar: Google Drive, OneDrive, Dropbox e Nextcloud, com opção de usar credenciais próprias do Google ou do Dropbox.
- **Detecção rápida na nuvem**: consulta leve às APIs de alterações do Google Drive, OneDrive e Dropbox a cada 30 segundos (e à raiz da conta no Nextcloud). Só a pasta que contém a mudança roda.
- **Seguro por padrão**:
  - se um lado ficar vazio e o outro não, a sincronização para em vez de apagar o lado cheio;
  - quando uma sincronização apagaria mais da metade de uma pasta, ou mais de 500 arquivos (ajustável), o app pergunta antes;
  - ressincronizar (o que traria de volta arquivos apagados) só acontece com a sua confirmação;
  - arquivos substituídos ou apagados ficam 30 dias numa lixeira, no computador e na nuvem.
- **Veja antes de sincronizar**: a prévia mostra o que seria enviado, baixado e apagado, sem mexer em nada.
- **Versões anteriores**: restaure uma versão guardada nos últimos 30 dias, como cópia.
- **Cópia entre nuvens**: leve um arquivo ou uma pasta de uma conta para outra, sem apagar nem substituir nada.
- **Conflitos lado a lado**: compare as duas versões e escolha qual fica.
- **Sincronização seletiva visual**: escolha as subpastas da nuvem sem escrever regras de filtro.
- **Navegador de arquivos da nuvem** com arrastar e soltar para enviar arquivos e pastas.
- **Integração com o sistema**: ícone na bandeja com velocidade e progresso, iniciar com o sistema, notificações nativas, limite de banda, horário, bateria e rede limitada, regras de ignorar, proxy, tema claro e escuro, atalhos de teclado e atualizador integrado.
- **Português e inglês**, trocados em Ajustes → Geral → Idioma, sem reiniciar.
- **Sem servidor e sem telemetria**: os arquivos vão direto entre o seu computador e o provedor. A única outra consulta é a de versão nova em `api.github.com` (ao abrir e uma vez por dia), que desliga em Ajustes → Sobre.
- **Doações opcionais via Pix** em Ajustes, com QR code e "copia e cola". Nada do app depende disso.

## Telas

| | |
| --- | --- |
| ![Visão geral](app/docs/previews/preview-dashboard.png) | ![Pastas](app/docs/previews/preview-folders.png) |
| ![Arquivos da nuvem](app/docs/previews/preview-files.png) | ![Conflitos lado a lado](app/docs/previews/preview-conflicts.png) |
| ![Lixeira e versões anteriores](app/docs/previews/preview-trash.png) | ![Ajustes](app/docs/previews/preview-settings.png) |

## Instalar

Baixe em [Releases](https://github.com/fabio-agreles/BrisaSync/releases/latest) ou pelo [site](https://brisasync.com.br/#baixar):

| Pacote | Para |
| --- | --- |
| `BrisaSync_x.y.z_amd64.deb` | Debian, Ubuntu, Mint: `sudo apt install ./*.deb` |
| `BrisaSync-x.y.z-*.x86_64.rpm` | Fedora, RHEL, openSUSE: `sudo dnf install ./*.rpm` |
| `brisasync-*-x86_64.pkg.tar.zst` | Arch, Manjaro, EndeavourOS: `sudo pacman -U ./*.pkg.tar.zst`, ou monte com o [`PKGBUILD`](packaging/arch/PKGBUILD) (`makepkg -si`) |
| `BrisaSync_x.y.z_amd64.AppImage` | Qualquer Linux, sem instalar (usa o WebKitGTK do sistema) |
| `BrisaSync-vx.y.z-x86_64.flatpak` | Flatpak (`app.brisasync.BrisaSync`), isolado |
| `BrisaSync_x.y.z_x64-setup.exe` | Windows 10/11 (instalador NSIS, sem assinatura digital) |

O rclone vai dentro de todos os pacotes: não é preciso instalá-lo separadamente.

**Atualizações:** no Windows, no `.deb` e no AppImage o app se atualiza sozinho (Ajustes → Sobre). Instalado pelo Arch ou pelo rpm, ele mostra o comando para rodar no terminal; no Flatpak, leva à página da versão.

## Privacidade e segurança

- [Política de privacidade](PRIVACIDADE.md) (também no [site](https://brisasync.com.br/privacidade.html)).
- [Política de segurança](SECURITY.md): como relatar uma vulnerabilidade em sigilo (nunca em issue pública).

## Documentação

- [`CHANGELOG.md`](CHANGELOG.md): notas de cada versão (histórico curto no [site](https://brisasync.com.br/#novidades)).
- [`app/README.md`](app/README.md): arquitetura, como rodar do código e limites conhecidos.
- [`app/flatpak/README.md`](app/flatpak/README.md): build offline do Flatpak e detalhes do manifesto.
- [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD): receita do pacote para Arch Linux (reempacota o `.deb` do release).

## Estado

Funciona em Linux (Flatpak, `.deb`, `.rpm`, pacote Arch, AppImage) e Windows. Versão estável: **1.2.1**. Em teste: **1.3.0-rc.1**; o que ela traz está no [CHANGELOG](CHANGELOG.md).

Limitações conhecidas:
- os pacotes não são assinados, então o SmartScreen avisa no Windows;
- o AppImage não embute o WebKitGTK;
- cada conta do Google Drive se conecta por um projeto do Google Cloud seu (o app guia a criação na hora de conectar). Como o projeto é seu e não é verificado, o Google mostra o aviso de "app não verificado" no login; os arquivos continuam indo direto entre o computador e a sua conta.

Encontrou um problema? [Abra uma issue](https://github.com/fabio-agreles/BrisaSync/issues). Licença: [MIT](LICENSE).
