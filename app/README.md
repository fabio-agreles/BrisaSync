# BrisaSync

> **In English** — BrisaSync is an open-source (MIT) desktop app that keeps a
> folder on your computer in two-way sync with **Google Drive**, **OneDrive**,
> **Dropbox**, or **Nextcloud**.
> It is a thin, careful UI around the bundled [rclone bisync](https://rclone.org/bisync/)
> engine: accounts via OAuth, folder pairs, live progress, per-file activity,
> conflict resolution, storage quota, tray icon, autostart, bandwidth limits,
> ignore rules and light/dark themes — in Portuguese and English, with no
> telemetry and no server (only an update check on GitHub, which can be turned
> off). It ships as `.deb`, `.rpm`, an Arch package, AppImage, Flatpak and a
> Windows installer, all with rclone inside.
> Start at the [main README](../README.md) (English), the
> [project site](https://brisasync.com.br/) and the
> [releases](https://github.com/fabio-agreles/BrisaSync/releases/latest).
> This technical document is in Portuguese.

Aplicativo desktop de sincronização (Google Drive, OneDrive, Dropbox e Nextcloud) com foco em clareza
visual e poucos cliques. Fases 1, 2 e 3 implementadas: contas, pastas, bisync real
(nos dois sentidos), sincronização automática (inotify + intervalo), fila ao vivo,
atividade com histórico por arquivo, resolução de conflitos, quota por conta,
notificações, ajustes, nova tentativa automática, upload/download avulsos,
tamanho por pasta e início automático (`org.freedesktop.portal.Background`). Sincronização real com Google Drive verificada de ponta a ponta. Empacotado como **Flatpak** (GNOME 50), **`.deb`**, **AppImage** e **`.exe` x64 do
Windows**, todos com
o rclone embutido.

## Status

| Área | Estado |
| --- | --- |
| UI (7 telas, tema claro/escuro, Ctrl+K, atalhos Alt+1 a Alt+7) | ✅ |
| Motor de sync com rclone (`sync/bisync`, jobs assíncronos) | ✅ |
| Contas Google Drive/OneDrive via OAuth | ✅ (autorização no navegador; no Google quem recebe o retorno é o próprio app) |
| Progresso ao vivo, pausar/retomar, sincronizar agora | ✅ |
| Pastas (criar, ativar, remover, ressincronizar) | ✅ |
| Backup em um só sentido por pasta (computador → nuvem ou nuvem → computador) | ✅ |
| Navegação da nuvem (somente leitura) | ✅ |
| Atividade persistida | ✅ |
| Conflitos: detectar, comparar e resolver com sincronização imediata pós-resolução | ✅ |
| Limites de banda e regras de ignorar | ✅ (aplicados na próxima execução) |
| Bandeja com status, fechar para a bandeja | ✅ |
| Ícone simbólico na bandeja (preto no tema claro, branco no escuro) | ✅ |
| Layout que se reorganiza em janelas estreitas (elipse, cartões empilhados, painel icônico) | ✅ |
| Limpar o histórico de atividade (com confirmação) | ✅ |
| Iniciar com o sistema (Flatpak pelo portal `org.freedesktop.portal.Background`) | ✅ |
| Quota real por conta (`operations/about`), com último valor guardado | ✅ |
| Trava do bisync de execução interrompida removida sozinha | ✅ |
| Notificações nativas ao concluir/falhar | ✅ |
| Sincronização automática: reação a mudanças locais (`inotify`) | ✅ |
| Verificação periódica da nuvem (1/5/15/30/60 min, ajustável) | ✅ |
| Nova tentativa automática em falhas de rede (15 s / 60 s / 180 s) | ✅ |
| Enviar e baixar arquivos avulsos na aba Arquivos | ✅ |
| Copiar pastas e arquivos de uma nuvem para outra, sem trocar nada no destino | ✅ |
| Tamanho e contagem de itens da pasta aberta (`operations/size`) | ✅ |
| Flatpak (GNOME 50, rclone + bandeja embutidos, build **offline** com crates/npm/Go vendorizados) | ✅ construído e instalado localmente |
| Pacotes `.deb` e AppImage com rclone embutido | ✅ gerados e testados |
| Versão Windows (`BrisaSync.exe` x64 + `rclone.exe`), compilada a partir do Linux | ✅ pacote portátil gerado; instalação e teste em máquina Windows pendentes |
| Sincronização real (Google Drive, duas vias) | ✅ verificada: 1 pasta, ida e volta |
| Histórico por arquivo (lido do log do bisync, por execução) | ✅ |
| App de instância única (dois cliques não abrem dois motores) | ✅ |
| Desconectar conta (apaga as credenciais do rclone e o cache do bisync) | ✅ |
| OneDrive: escolha do drive concluída automaticamente ao conectar | ✅ |
| Adicionar pasta escolhendo na lista de pastas da nuvem | ✅ |
| Aba Arquivos mantém a conta e o caminho ao trocar de aba | ✅ |
| Transferências ajustadas para o limite do Google (3× mais rápido no teste) | ✅ |
| Credenciais OAuth próprias do Google em **Ajustes → Avançado** | ✅ |
| Projeto OAuth do próprio BrisaSync embutido no build (usuário > BrisaSync > rclone) | ✅ código e script; falta o par do projeto |
| Painel RC do rclone com senha sorteada a cada execução (HTTP Basic) | ✅ |
| Estado gravado com `0600` e recuperação automática de arquivo corrompido | ✅ |
| Licença MIT (`LICENSE`) e repositório git versionado | ✅ |
| Build Flatpak offline com crates, npm e módulos Go vendorizados | ✅ |
| Metainfo AppStream completo (`developer`, URLs, 6 capturas 2x, `releases`) e `.desktop` sem avisos | ✅ |
| Relatório de diagnóstico em um clique (sem senhas nem tokens) | ✅ |
| Aviso de nova versão publicada (consulta a última Release) | ✅ |
| Trava contra apagar tudo: um dos lados vazio e o outro cheio **barra** a sincronização | ✅ |
| Nenhum subprocesso abre janela de console no Windows (`CREATE_NO_WINDOW` em todos) | ✅ |
| Bandeja mostra o estado (parado/sincronizando/em dia/pausado/erro/offline), velocidade e progresso dinâmico, trocando a cor com o tema | ✅ |

## Prévia

Capturas do modo demonstração (`npm run dev`), com dados simulados — as do
metainfo do Flatpak são as mesmas, em 2480×1800:

| | |
| --- | --- |
| ![Visão geral](docs/previews/preview-dashboard.png) | ![Arquivos](docs/previews/preview-files.png) |
| ![Pastas](docs/previews/preview-folders.png) | ![Conflitos](docs/previews/preview-conflicts.png) |
| ![Ajustes](docs/previews/preview-settings.png) | ![Credenciais próprias do Google em Ajustes → Avançado](docs/previews/preview-settings-advanced.png) |
| ![Atividade com histórico por arquivo](docs/previews/preview-activity.png) | ![Limpar a atividade](docs/previews/preview-activity-clear.png) |
| ![Adicionar pasta escolhendo na nuvem](docs/previews/preview-add-folder.png) | ![Paleta de comandos](docs/previews/preview-palette.png) |
| ![Tema escuro](docs/previews/preview-dark.png) | ![Lixeira e versões anteriores](docs/previews/preview-trash.png) |

Para refazer o conjunto (o script esconde o selo *Modo demonstração* e usa
1240×900 @2x):

```bash
npm run build && npx vite preview --port 4173 &
NODE_PATH=/caminho/do/node_modules node scripts/capture-previews.mjs
```

`playwright-core` não é dependência do app: aponte `NODE_PATH` (ou
`PLAYWRIGHT_CORE=`) para onde ele estiver instalado.

## Rodar

Pré-requisitos para **desenvolver** no Linux: Node 22+, Rust 1.90+, `webkit2gtk-4.1`,
`libayatana-appindicator3` (pacote `libayatana-appindicator3-dev` no Debian/Ubuntu) e **rclone 1.76.1+** no `PATH` (ou `BRISASYNC_RCLONE=/caminho/rclone`).
Os pacotes prontos (`.deb`, AppImage, Flatpak e o `.exe` do Windows) já trazem o
rclone embutido.

Para **rodar** o AppImage numa máquina Linux, o sistema precisa do WebKitGTK 4.1
(`libwebkit2gtk-4.1-0` no Debian/Ubuntu, `webkit2gtk-4.1` no Fedora/Arch) e do
GTK 3 — o AppImage não empacota o WebKit, porque ele conversa com o compositor da
sessão. No Windows, o equivalente é o WebView2 (já vem no Windows 11).

```bash
cd BrisaSync/app

npm install

# 1) ver a interface sem rclone (dados simulados, abre no navegador)
npm run dev            # http://localhost:1420

# 2) rodar o app desktop de verdade
npm run tauri:dev

# 3) baixar o rclone que vai embutido (~82 MB; não fica no repositório)
scripts/fetch-rclone.sh            # ou: scripts/fetch-rclone.sh 1.76.1 linux

# 4) empacotar (.deb e AppImage)
npm run tauri:build
```

O modo navegador usa um backend de demonstração (`src/lib/demo.ts`); o app desktop
usa o backend Rust (`src-tauri/`). A UI escolhe automaticamente.

## Pacotes gerados

Nomes com a versão `x.y.z` da tag (em pré-release, por exemplo `1.2.0-rc.5`):

| Pacote | Arquivo | rclone |
| --- | --- | --- |
| `.deb` | Release, `BrisaSync_x.y.z_amd64.deb` | embutido em `/usr/lib/BrisaSync/rclone` |
| `.rpm` | Release, `BrisaSync-x.y.z-1.x86_64.rpm` (pré-release: `BrisaSync-1.2.0-0.rc.5.x86_64.rpm`) | embutido em `/usr/lib/BrisaSync/rclone` |
| Arch | Release, `brisasync-<pkgver>-1-x86_64.pkg.tar.zst` (pré-release: `pkgver` sem hífen, como `1.2.0rc5`), montado por `.github/workflows/arch-package.yml` a partir do `.deb` e do `packaging/arch/PKGBUILD` | embutido em `/usr/lib/BrisaSync/rclone` |
| AppImage | Release, `BrisaSync_x.y.z_amd64.AppImage` | embutido em `usr/lib/BrisaSync/rclone` |
| Flatpak | Release, `BrisaSync-vx.y.z-x86_64.flatpak` (bundle) | compilado em `/app/bin/rclone` |
| Windows (instalador) | Release, `BrisaSync_x.y.z_x64-setup.exe` | `resources/rclone.exe` dentro do NSIS |
| Windows (portátil) | só local: `src-tauri/target/x86_64-pc-windows-msvc/release/bundle/windows-portatil/BrisaSync-<versão>-windows-x64.zip` | `rclone.exe` ao lado do `BrisaSync.exe` |

Todos os pacotes da Release, menos o portátil, saem do `.github/workflows/release.yml` a cada tag `v*` — o
`.deb` de lá **não** passa por `scripts/fix-deb.sh` (ver “Metadados do `.deb`”) e leva `LICENSE` em
`/usr/share/doc/brisasync/copyright`, ícones 32/128/256/512 e um `.desktop` com
`Categories=Network;FileTransfer;`. O AppImage do CI sai menor (102,8 MB) porque o
`appimagetool` do Ubuntu 22.04 comprime diferente do daqui.

Canal da Release: tag sem sufixo (`v1.2.0`) sai como rascunho e é publicada à mão
depois de revisar as notas. Tag com sufixo (`-rc.N`, `-beta.N`) sai publicada; se a
release normal mais recente for uma estável, ela sai como **pré-release** e não vira
a "latest" (de onde o atualizador do app lê o `latest.json`), para quem está na
estável não receber rc. Enquanto não houver estável depois das rc (o ciclo da 1.2.0),
a rc vira a latest e atualiza as anteriores. A regra está em
`.github/scripts/canal_release.py`. Publique a estável antes de criar a tag da rc
seguinte: com a estável ainda em rascunho, a rc nova viraria a latest.

A busca do motor (`Rclone::find_binary`) tenta, em ordem: `BRISASYNC_RCLONE`, a cópia
ao lado do executável (`rclone` ou `rclone.exe`, conforme o sistema) e em
`resources/`, `lib/BrisaSync/rclone` e `lib/brisasync/rclone` (pacotes), `PATH`,
`/app/bin`, `/usr/bin`, `/usr/local/bin` e `~/.local/bin`. No Windows ainda
aparecem `%LOCALAPPDATA%\BrisaSync` e `%LOCALAPPDATA%\Programs\BrisaSync`. Por isso o
`.deb`, o AppImage e o `.exe` funcionam numa máquina sem rclone instalado.

```bash
# gerar os dois pacotes de uma vez (o rclone precisa estar em resources/)
scripts/fetch-rclone.sh
npm run tauri:build      # ou: npx tauri build --bundles deb appimage
```

### Metadados do `.deb`

A CLI do Tauri (`tauri_config_to_bundle_settings`, em `tauri-cli`) sempre
acrescenta ao `Depends` do `.deb` `libwebkit2gtk-4.1-0`, `libgtk-3-0` e a lib de
bandeja que o `pkg-config` achar na máquina de build — `libayatana-appindicator3-1`
se houver `ayatana-appindicator3-0.1`, senão `libappindicator3-1` (no `.rpm`, o
`Requires` equivalente: `libayatana-appindicator3.so.1()(64bit)` ou
`libappindicator3.so.1()(64bit)`). Não há opção de configuração que tire essa lib
do `Depends`. Até a 1.2.0-rc.7 o CI instalava `libappindicator3-dev`, e o `.deb`
saía com `libappindicator3-1`, pacote que **não existe** no Debian 11+ nem no
Ubuntu 24.04+ — o `apt install` falhava. O `tauri.conf.json` ainda declarava
`libwebkit2gtk-4.1-0` e `libgtk-3-0`, que a CLI já põe, e o `Depends` saía repetido.

Correção (a partir da 1.2.0-rc.8):

- o `release.yml` instala só `libayatana-appindicator3-dev` (o que a documentação
  do Tauri 2 indica), define `TAURI_LINUX_AYATANA_APPINDICATOR=true` e falha cedo se
  o `pkg-config` achar `appindicator3-0.1`. O `.deb` do CI sai com
  `Depends: libwebkit2gtk-4.1-0, libgtk-3-0, libayatana-appindicator3-1` (pacote
  presente no Debian 11+ e no Ubuntu 20.04+) e o `.rpm` com
  `libayatana-appindicator3.so.1()(64bit)`;
- o `tauri.conf.json` não declara mais `depends`/`recommends` do `.deb` (eram só a
  duplicata);
- um passo no fim do job Linux confere o `Depends`/`Requires` dos pacotes gerados
  e fica vermelho se `libappindicator3` voltar ou houver dependência repetida.

O ideal seria a lib de bandeja ficar em `Recommends` (ela é carregada por `dlopen`
e o app abre sem ela), mas isso exigiria reescrever o `.deb` **depois** que a CLI o
assina para o atualizador — o `.sig` e o `latest.json` ficariam errados. Por isso o
CI aceita a Ayatana como dependência dura.

No build **local**, `npm run tauri:build` ainda roda `scripts/fix-deb.sh` no fim
(`npm run deb:fix` aplica só a correção, sem reconstruir): ele tira a lib de bandeja
do `Depends` e deixa `libayatana-appindicator3-1` em `Recommends`:

```
Depends: libwebkit2gtk-4.1-0, libgtk-3-0
Recommends: libayatana-appindicator3-1
```

Esse `.deb` local não serve para o atualizador (a assinatura, se houver, deixa de
conferir).

Instalar o pacote:

```bash
sudo dpkg -i src-tauri/target/release/bundle/deb/BrisaSync_*_amd64.deb
# se faltar alguma dependência:
sudo apt -f install
```

Flatpak: veja [`flatpak/README.md`](flatpak/README.md).

### Flatpak: publicar na Release

O job `flatpak` do `.github/workflows/release.yml` constrói o bundle e o anexa à
Release depois do job `build`. Se ele falhar, ou para refazer o anexo de uma
Release já publicada, o Flatpak pode sair da máquina de desenvolvimento:

```bash
cd app
scripts/publicar-flatpak.sh v1.2.2     # builda (com o par do .env.oauth) e anexa
```

O script confere do lado do servidor se o anexo apareceu antes de dizer que deu
certo.

O **portátil do Windows** (`BrisaSync-<versão>-windows-x64.zip`) não sai no CI: o
job no `windows-latest` gera só o instalador NSIS. Se quiser publicá-lo, o
zip sai de `scripts/build-windows.sh` (cargo-xwin) e é anexado à parte:

```bash
cd app && scripts/build-windows.sh
gh release upload v1.2.2 src-tauri/target/x86_64-pc-windows-msvc/release/bundle/windows-portatil/BrisaSync-1.2.2-windows-x64.zip
```

O script lê a versão do `package.json` (o nome do zip acompanha sozinho) e, se
`app/.env.oauth` existir, embute o par do projeto OAuth do BrisaSync — sem ele o
portátil sai apontando para o projeto compartilhado do rclone. Confira com
`strings` no `BrisaSync.exe` de dentro do zip se o `client_id` está lá.


## Windows

A versão do Windows é compilada **a partir do Linux**, com `cargo-xwin` e o alvo
`x86_64-pc-windows-msvc`. O resultado é um PE de verdade (GUI, x64), sem precisar
de uma máquina Windows na hora do build:

```bash
rustup target add x86_64-pc-windows-msvc
cargo install cargo-xwin          # uma vez

# llvm-rc/llvm-lib no PATH: pacote `llvm` da distro ou a toolchain llvm-mingw
# (https://github.com/mstorsjo/llvm-mingw/releases)

scripts/build-windows.sh          # baixa o rclone.exe se faltar e monta o .zip
```

Sai em `src-tauri/target/x86_64-pc-windows-msvc/release/bundle/windows-portatil/`:
um `.zip` com `BrisaSync.exe`, `rclone.exe` (o app procura o motor ao lado do
executável) e um `LEIA-ME.txt` com requisitos, caminhos de dados e como ligar o
início automático.

O que muda no código por causa do Windows:

- **`rclone.exe`**: o nome do binário tem sufixo (`RCLONE` em `rclone.rs`), e a
  busca ganha `%LOCALAPPDATA%\BrisaSync` e `%LOCALAPPDATA%\Programs\BrisaSync`.
- **`CREATE_NO_WINDOW`** ao subir o daemon: sem isso, cada sincronização abriria
  uma janela de console preta piscando.
- **Abrir pasta**: `explorer` no lugar de `xdg-open`.
- **Início automático**: o módulo do Flatpak fala D-Bus com o portal; fora do
  Unix entra `autostart_outro.rs` e quem grava é o plugin do Tauri, na chave
  `Run` do registro (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
- **`zbus`** virou dependência só de Unix no `Cargo.toml` — era a única peça do
  projeto que não existe no Windows.
- **`tauri.windows.conf.json`** guarda o que é do pacote: alvo `nsis`, recurso
  `rclone.exe`, `webviewInstallMode: embedBootstrapper` (instala o WebView2 se
  faltar), instalação por usuário e idiomas pt-BR/en.

**O instalador NSIS não sai do Linux**: o bundler chama `makensis.exe`. Até rodar
num Windows — como no job `windows-latest` do `.github/workflows/release.yml`,
que monta o `-setup.exe` —, o que sai daqui é o pacote portátil.

O `.exe` não é assinado: na primeira execução o SmartScreen mostra “O Windows
protegeu o computador” e esconde o botão *Executar* atrás de *Mais informações*.
É o esperado para binário sem certificado; distribuir em escala pede um
certificado (EV ou Azure Trusted Signing).

## Instalar como Flatpak

Já construído neste ambiente (runtime GNOME 50, rclone e bibliotecas de bandeja
dentro do sandbox). Para reinstalar a partir do repositório local gerado:

```bash
flatpak install --user --reinstall -y \
  /home/agreles/Projetos/BrisaSync/flatpak-repo app.brisasync.BrisaSync
flatpak run app.brisasync.BrisaSync
```

O build é **offline**: crates (`cargo-sources.json`), pacotes npm
(`node-sources.json`) e módulos Go do rclone (o `rclone-v<versão>-vendor.tar.gz`
oficial) viajam como fontes no manifesto, e as etapas rodam com
`cargo --offline`, `npm ci --offline` e `go build -mod=vendor` — é o que o Flathub
exige. Para construir do zero, regenerar os arquivos vendorizados e ver as
pendências (`$HOME` apenas, `aarch64`, metainfo), veja
[`flatpak/README.md`](flatpak/README.md).

## Como usar

1. **Conectar conta** → escolha Google Drive, OneDrive, Dropbox ou Nextcloud. No
   Google, no OneDrive e no Dropbox (quando há credenciais do BrisaSync ou próprias) o próprio
   app abre o navegador e recebe o retorno local, mostrando a página
   "BrisaSync · Conta conectada" no fim; no Nextcloud você informa o servidor, o
   usuário e uma senha de aplicativo. Nomeie a conta como quiser.
2. **Adicionar pasta** → escolha a conta, navegue pelas pastas da nuvem na lista
   (dá para digitar o caminho também; vazio = raiz) e a pasta local. O app cria a
   pasta local e inicia um `bisync` com `--resync`. Na mesma janela dá para escolher
   backup em vez de dois sentidos: só um lado é copiado para o outro, e nada é
   apagado na cópia. A escolha não muda depois; para trocar, remova a pasta e
   adicione de novo.
3. Daí em diante é automático: mudanças na pasta local sobem em segundos (o app
   observa os arquivos) e a nuvem é conferida no intervalo escolhido em **Ajustes**
   (1, 5, 15, 30 ou 60 minutos). Verificações sem novidade não ocupam a atividade.
   Em **Ajustes → Quando sincronizar sozinho** dá para limitar isso a um horário, a
   ter bateria suficiente e, no Linux, a redes não limitadas. O que mudar durante a
   espera é sincronizado depois, e **Sincronizar agora** funciona sempre.
4. Acompanhe em **Visão geral** (fila, velocidade, ETA) e **Atividade**.
5. Ao mudar conta ou caminhos de uma pasta, a próxima execução ressincroniza
   automaticamente.
6. Em **Ajustes → Abrir com o sistema**, o BrisaSync passa a iniciar minimizado na
   bandeja junto com a sessão. Dentro do Flatpak quem escreve o item de
   inicialização é o sistema (portal), não o app.
7. Para desconectar uma conta: **Visão geral → Contas**, passe o mouse na conta e
   use a lixeira. Se ainda houver pasta usando a conta, o BrisaSync pede para removê-la
   antes (e leva você para **Pastas**). Nada é apagado na nuvem nem no disco.
8. **Limpar a atividade**: em **Atividade**, o botão *Limpar* (à direita dos filtros)
   pede confirmação e apaga o histórico deste computador — os arquivos não são
   tocados. A limpeza vale também depois de fechar o app.

## Arquitetura

```
React + TypeScript (src/)
  ↕ invoke/listen (Tauri IPC)
Rust (src-tauri/src/)
  ├─ commands/     contas, perfis, sync, arquivos, conflitos, lixeira, ajustes
  ├─ login_google.rs  autorização do Google: laço local, página de retorno, token
  ├─ login_microsoft.rs  o mesmo para o OneDrive (Entra, cliente público)
  ├─ login_dropbox.rs  o mesmo para o Dropbox
  ├─ login_comum.rs  peças comuns dos logins (PKCE, state, retorno local)
  ├─ atualizacao.rs  procura versão nova ao abrir e uma vez por dia
  ├─ monitor/      observa jobs e grava atividade
  ├─ rclone.rs     sobe/gerencia `rclone rcd` em porta loopback
  └─ state.rs      perfis, atividade e ajustes em JSON
  ↕ HTTP JSON local (127.0.0.1)
rclone 1.76 (rcd)  → sync/bisync, operations/list, core/stats, job/*
```

Cada pasta é um par `conta:caminho ←→ pasta local`. O app usa `sync/bisync` com
`_async: true`, guarda o `jobid` devolvido e acompanha cada tarefa com `job/status`
(e `core/stats` só enquanto há tarefa rodando).

## Onde ficam os dados

- Perfis, atividade e ajustes: `~/.config/app.brisasync.BrisaSync/` (Flatpak:
  `~/.var/app/app.brisasync.BrisaSync/config/app.brisasync.BrisaSync/`; Windows:
  `%APPDATA%\app.brisasync.BrisaSync`). As pastas de dois sentidos ficam em
  `profiles.json`; as de backup, em `profiles-backup.json`, que as versões até a
  1.2.1 não leem (elas as tratariam como dois sentidos).
- Lixeira local (substituídos e apagados no computador, 30 dias):
  `<pasta de dados>/lixeira/<id da pasta>/.brisasync-rodada-…`, uma pasta por
  rodada; versões descartadas em conflitos em `<pasta de dados>/lixeira/conflitos/`.
  Nas pastas de dois sentidos ficam até 20 versões de cada arquivo: as 3 mais
  recentes sempre, e as outras enquanto a soma das que ficam couber em 500 MB. Nos
  backups não há esse limite.
- Pastas de backup na nuvem: a pasta da rodada fica dentro da do dia. Uma rodada
  interrompida deixa a marca `devolucoes/<id da pasta>.json` até o que ela tirou do destino
  voltar da lixeira.
- `backups/<id da pasta>.json`: os arquivos que um backup não conseguiu copiar e
  a espera de cada um. `motor.json`: o motor em uso, para a abertura seguinte
  encerrá-lo se o app cair; some quando ele sai.
- Apagar `profiles.json`, `profiles-backup.json` ou `settings.json` à mão não
  redefine o app enquanto houver a cópia `.bak` ao lado: ele a recupera e avisa.
  Para redefinir, apague os dois.
- Lixeira na nuvem: `.brisasync-lixeira/<id da pasta>` na própria conta, 30 dias.
  Depois disso o app apaga de vez no Google Drive (`use_trash=false`) e no
  OneDrive (`hard_delete=true`); no Dropbox e no Nextcloud vai para a área de
  excluídos do provedor (ver `fs_para_apagar_de_vez`). Se apagar de vez falhar
  (ex.: drive compartilhado sem essa permissão), repete com `conta:`.
- Cópia entre nuvens em curso ou interrompida: `.brisasync-lixeira/entre-nuvens/<dia>` na
  conta de destino, 30 dias; o registro do que já subiu fica em `copias-entre-nuvens/`.
- Credenciais das contas: configuração padrão do rclone (`~/.config/rclone/rclone.conf`).
  A senha de aplicativo do Nextcloud fica só obscurecida (reversível).
- Nenhum dado vai para servidores do BrisaSync.

### O que o backup não faz

- Links (atalhos do sistema de arquivos) da pasta de origem não são copiados. Os
  da pasta do computador que recebe o backup ficam fora dele, com o que há dentro.
- Um arquivo criado ou salvo no destino **durante** um backup, com o mesmo nome de
  um que ainda vai chegar, pode ser trocado sem ir para a lixeira. Use a cópia só
  para consultar, ou edite com o backup parado.
- Uma pasta da origem que não abre fica de fora, e a pasta mostra qual é; o resto
  do backup segue.
- O arquivo oculto `.brisasync-backup`, na pasta do computador que recebe um
  backup, diz ao app que ela é a certa. Sem ele (disco desconectado, outra pasta no
  lugar) nada é gravado até a pessoa confirmar. Nunca é copiado.
- Dois itens da mesma pasta com nomes iguais, ou que só mudam em como o acento foi
  gravado (acontece com arquivos vindos de um Mac), são um só para o rclone: entra um
  deles, e a pasta mostra o nome até a pessoa renomear.
- Se o nome muda na forma do acento **e** o arquivo virou pasta (ou o contrário) no
  outro lado, uma devolução interrompida pode ficar pendente, com aviso. Não testado.

### O que a sincronização nos dois sentidos não faz

- Arquivos com nome no formato `nome.1a2b3c4d.partial` (oito dígitos hexadecimais e
  `.partial`) ficam fora das rodadas, nos três modos. São pedaços de uma cópia que uma
  queda interrompeu; o arquivo inteiro é copiado de novo. O app não apaga os que já
  existem: ficam ao lado do arquivo a que se referem, no computador ou na nuvem, e
  podem ser apagados à mão com a sincronização parada. Um arquivo seu com um nome
  exatamente assim também não é sincronizado.
- Links da pasta do computador, e o que há dentro deles, ficam fora. Se a nuvem tem
  algo com o mesmo nome, os dois lados ficam como estão e a atividade avisa: o rclone
  gravaria através do link e, na rodada seguinte, apagaria da nuvem.
- Se o disco enche no meio de uma rodada, a pasta pode pedir uma ressincronização.
  Libere espaço e confirme: ela junta os dois lados e não apaga nada, então um arquivo
  apagado pouco antes pode voltar.
- As versões anteriores não incluem as que um conflito descartou nem as que o Enviar
  da aba Arquivos substituiu. As duas ficam 30 dias na lixeira.
- Resolver um conflito não apaga nem substitui nada na nuvem: a versão que sai vai para
  a lixeira da nuvem, cada uma na sua pasta. Se alguém tinha acabado de salvar lá a
  versão escolhida, ou um arquivo com o nome dela, a rodada seguinte abre outro
  conflito, com as duas. Sem conseguir guardar a que sai, o app não mexe nela, avisa na
  atividade, e a rodada seguinte leva a escolha.
  A tela Lixeira só mostra o tamanho da lixeira da nuvem: para recuperar uma versão que
  só existia lá, procure pelo site do provedor em
  `.brisasync-lixeira/<id da pasta>/<dia>/.brisasync-rodada-…/`.
- Voltar para a 1.2.1 e salvar os Ajustes nela faz horário, bateria, rede limitada e o
  limite de exclusões voltarem ao padrão na 1.3.0. Pastas e backups não mudam.
- Um conflito novo num arquivo cujo conflito anterior ainda não foi resolvido toma o
  lugar das cópias antigas, que vão para a lixeira. A da nuvem guarda uma versão por
  dia: se a cópia `..path1` também foi mudada ou apagada no computador, a versão
  antiga dela na nuvem se perde. Resolva os conflitos antes de voltar a editar.
- Num servidor WebDAV que mostra o arquivo enquanto ele ainda está subindo, um envio
  interrompido (pausa, queda) deixa um pedaço com o nome final e data de agora. Na
  rodada comum seguinte isso vira um conflito, e as duas versões ficam. Já numa
  ressincronização (a primeira sincronização interrompida é uma) o pedaço, mais novo,
  **substitui o arquivo bom no computador**; o bom fica na lixeira do computador por 30
  dias. O backup do computador na nuvem se conserta sozinho na rodada seguinte. Já era
  assim na 1.2.1.
  - Medido com o rclone 1.76.1 e o servidor WebDAV dele, neste computador, com um envio
    de 8 MB cortado em 1 MB. Numa conta do tipo Nextcloud, o app grava direto no nome
    final até 10 MiB; acima disso envia em pedaços, e nada aparece antes do fim.
  - Não medido: Nextcloud, Google Drive, OneDrive e Dropbox de verdade. Pelo que se
    sabe deles, só publicam o arquivo quando o envio termina, e não seriam atingidos.
- No Windows, caracteres que o sistema não aceita em nomes (`:`, `?`, `*`…) aparecem
  trocados por parecidos (`：`). Um arquivo assim, restaurado da lixeira depois de uma
  rodada interrompida, pode voltar para ela na rodada seguinte. Não testado.

### O que a cópia entre nuvens não garante

- Cada arquivo só vai para o lugar depois de o app ver que ele está livre. Entre as
  duas coisas passam cerca de duas idas ao servidor (medido: uns 0,1 s com o servidor
  perto, até 0,5 s com 100 ms de atraso por pedido; mais, se a nuvem demorar a mostrar
  um arquivo novo). Um arquivo criado lá nesse intervalo, com o mesmo nome, pode ser
  trocado; no Google Drive ficam os dois.
- Entre nuvens sem uma verificação em comum, só o tamanho é comparado. Se a cópia
  parou e, antes de repeti-la, um arquivo da origem mudou mantendo o mesmo tamanho **e**
  a mesma data, vai a versão antiga e a conferência não percebe.
- O número de arquivos pesa mais que o tamanho: 5.000 arquivos pequenos levaram
  7 minutos num WebDAV no próprio computador. Numa nuvem de verdade, não foi medido.
- Pastas vazias e nomes com quebra de linha não são copiados.

## Segurança e limites conscientes

- O daemon `rclone rcd` escuta apenas em `127.0.0.1`, em porta aleatória, e **exige
  HTTP Basic**: a cada execução o app sorteia usuário e senha novos
  (`--rc-user`/`--rc-pass`, 24 bytes do gerador do sistema) e guarda só na memória.
  Antes disso o painel subia com `--rc-no-auth`, e em máquina multiusuário um
  `curl` de outro usuário conseguia ler os tokens via `config/dump`.
- Os arquivos de estado (`settings.json`, `profiles.json`, `activity.json`) são
  gravados com permissão `0600`, porque `settings.json` pode conter o
  `client_secret` do Google. A gravação é atômica (`.tmp` + `rename`) e a versão
  anterior fica como `.bak`: se um arquivo aparecer ilegível, o app recupera o
  backup, guarda a cópia quebrada como `.corrompido` e avisa na atividade — em vez
  de abrir “vazio” e apagar o resto na gravação seguinte.
- O daemon é filho do app e é encerrado na saída; perfis e jobs são descartados.
- Uma pasta por vez: enquanto uma sincroniza, as outras esperam na fila. Se a dela
  fica num disco de rede que parou de responder, a rodada pode não terminar nunca.
  Pausar resolve: se o motor não confirmar a parada em cerca de 1 minuto, o app o
  reinicia (depois de qualquer envio ou cópia em curso). O app não avisa sozinho que
  uma rodada não avança, porque não dá para saber: ao comparar um arquivo enorme, os
  números do rclone também ficam parados (medido com 40 GB, no 1.75.2).
- Fechar a janela **não** encerra o app: ele continua na bandeja. Use **Sair** nos
  ajustes ou o menu da bandeja.
- Arquivo salvo no lado que recebe, com a rodada em curso: se o outro lado também tem
  uma versão nova dele, e ela está sendo copiada ou espera a vez na mesma rodada, a que
  acabou de ser salva pode sumir sem ir para a lixeira. Vale para o computador e para a
  nuvem, com arquivo novo ou já existente. O rclone olha o destino no começo da rodada,
  guarda a versão antiga e não confere de novo ao gravar. É dele: medido sem o app, no
  1.75.2 e no 1.76.1, e já era assim na 1.2.1. A janela vai do começo da rodada até a
  cópia daquele arquivo terminar, e numa rodada grande pode ser longa.
- O bisync altera arquivos nos dois lados por definição. Use uma pasta descartável
  no primeiro teste.

## Cota por conta

## Qual conta está conectada

O `about` do rclone devolve só total/usado/livre — não diz de quem é a conta. Por
isso o app pergunta o e-mail no mesmo endpoint da API do Drive
(`GET /drive/v3/about?fields=user(emailAddress)`, dentro do escopo `drive` que já
está autorizado) e mostra o endereço embaixo do nome, nos cartões **Contas** e
**Armazenamento**: `Google Drive 1` não distingue duas contas, `ana@gmail.com` sim.

O comando é `account_emails` (`commands.rs`), com o HTTP em
`login_google::email_da_conta`: usa o `access_token` do `rclone.conf` e, se o
Google recusar, renova uma vez pelo `refresh_token`. O resultado fica em cache
enquanto o token não muda, para não repetir a pergunta a cada leitura de cota. Se
não der para saber (OneDrive, conta sem token, sem rede), o cartão cai para o nome
do provedor — nada quebra.

## Cota por conta

A **Visão geral** mostra o espaço usado de cada conta (`operations/about`). Uma leitura
vale 10 minutos. Quando o app muda a nuvem ou vê que ela mudou (rodada, envio, cópia
entre nuvens, conflito, lixeira), a leitura anterior, e as dos 5 minutos seguintes, valem só
1 minuto: o provedor pode demorar a recalcular. O botão ao lado do número lê na hora,
para o que foi apagado direto no site. Quando a leitura falha (o Google responde 403 de cota em rajada; o OneDrive some por alguns
segundos ao renovar o token), o app **repete uma vez** — subindo o daemon de novo se
for o caso — e, se ainda falhar, mantém na tela **o último valor lido**, com o selo
*desatualizada* e o motivo no tooltip. Só quando nunca houve leitura aparece
“não consegui ler agora”, com um link *tentar de novo*.

## Velocidade no Google Drive

O daemon sobe com um ajuste pensado no limite do Google (em `rclone.rs`):

| Opção | Valor | Por quê |
| --- | --- | --- |
| `--drive-pacer-min-sleep` / `--drive-pacer-burst` | 100ms / 20 | só no Google Drive (10 pedidos por segundo, rajada 20). O Google limita **requisições por minuto** no projeto OAuth compartilhado do rclone; sem teto, o rclone leva 403 em cascata e o *pacer* passa a dormir 8 s, 16 s por tentativa. O teto vale por conta: duas contas Google têm 10 pedidos por segundo cada |
| `--drive-upload-cutoff` | 16M | arquivos até 16 MiB sobem em **uma** requisição |
| `--drive-chunk-size` | 32M | um arquivo de 100 MiB vira 4 pedidos em vez de ~13 |
| `--transfers` / `--checkers` | 6 / 8 | mais arquivos em paralelo sem multiplicar os 403 |

Medido neste ambiente (link de ~10 MB/s de subida, mesma conta e mesmos arquivos,
antes → depois):

| Carga | Antes (padrões do rclone) | Depois (ajustes de transferência) | Com o projeto OAuth do BrisaSync |
| --- | --- | --- | --- |
| 1 arquivo de 64 MiB | 121 s (uma vez) / 27 s | **9 s** (~7,5 MB/s) | — |
| 100 arquivos de 200 KiB | 349 s | **242 s** | — |
| 3 arquivos de 200 KiB | 22 s, com **12** eventos `Rate limited` | — | **4,4–4,6 s, zero** `Rate limited` (3 medições) |

O teto real não é a banda: é a cota do projeto OAuth que o rclone usa por padrão.
O próprio rclone avisa que esse `client_id` compartilhado **vai parar de funcionar
durante 2026**.

Por isso o app aceita **credenciais próprias** em **Ajustes → Avançado · Google
Drive**: cole o `client_id` e o `client_secret` de um projeto seu
([passo a passo](https://rclone.org/drive/#making-your-own-client-id)) e as contas
conectadas a partir dali autorizam contra ele — a cota de requisições passa a ser só
sua. O cartão mostra o estado de cada conta (*projeto do rclone* / *cota própria*) e
avisa que contas antigas precisam ser removidas e conectadas de novo (o token vale
para o projeto que o emitiu).

O caminho definitivo é o **projeto do BrisaSync**, embutido no build: com ele todo
mundo que instala já usa uma cota do aplicativo, sem criar projeto nenhum. O par
entra pelas variáveis `BRISASYNC_GOOGLE_CLIENT_ID`/`BRISASYNC_GOOGLE_CLIENT_SECRET` na
compilação (ou em tempo de execução, sem recompilar) e a precedência é
**usuário > BrisaSync > rclone** — Ajustes → Avançado mostra qual está em vigor e o
`client_id` em uso. Para criar o projeto e embutir o par: `scripts/oauth-google.sh`
(sem argumentos, mostra o passo a passo do console). Para quem usa credenciais
próprias, o guia é <https://brisasync.com.br/guia-oauth.html>.

Ressalva do Google: projeto no modo *Testing* expira a autorização em **7 dias**;
publicar o app (Audience → Publish) evita reautorizar toda semana, ao custo da
tela "app não verificado" e de um teto de 100 usuários novos até a verificação do
escopo `drive` terminar. O projeto do BrisaSync **já atingiu esse teto**: conta
nova do Google Drive se conecta por um projeto próprio, criado pelo assistente; as
contas já ligadas continuam funcionando.

## Limitações atuais

- O histórico por arquivo vem do log do bisync: diz **o que** mudou (enviado,
  baixado, apagado de um dos lados), sem tamanho por arquivo. Fica guardado nas
  últimas 200 sincronizações.
- Na aba Arquivos, o envio aceita múltiplos arquivos e pastas via seleção ou arrastar-e-soltar direto na janela, com fila sequencial e indicador de progresso; o download avulso continua um a um.
- A nova tentativa automática cobre falhas de rede/limite do provedor; erros de
  configuração (token revogado, pasta sem permissão) aparecem na hora, sem repetir.
- A bandeja mostra o estado, velocidade e progresso no tooltip (ex.: `BrisaSync — sincronizando (3,5 MB/s · 45%)`), além do ícone simbólico com troca de tema claro/escuro.
- Resolver um conflito dispara imediatamente a sincronização da pasta para propagar a versão escolhida para a nuvem.
- No Flatpak, a sincronização fica restrita ao `$HOME` (`--filesystem=home`).

## Validação executada

- `npx tsc --noEmit` — sem erros.
- `npm run build` (tsc + Vite) — OK, bundle 300 kB (89 kB gzip).
- `cargo build` (Tauri debug) — OK, binário em `src-tauri/target/debug/brisasync`.
- UI renderizada em navegador headless (modo demonstração) sem erros de layout.
- `cargo build` com os plugins de notificação e diálogo — OK.
- Build Flatpak completo (`org.flatpak.Builder`, GNOME 50) — OK, exportado e
  instalado em `--user`; app abre, `rclone v1.75.2` responde em `core/version`
  dentro do sandbox e a bandeja registra no `StatusNotifierWatcher`.
- **Build Flatpak vendorizado (offline)**: crates, npm e módulos Go como fontes;
  nenhuma etapa com `--share=network`. Commit `ed74456` (90,7 MB de conteúdo)
  instalado e executado: interface real (contas e pastas do usuário), `rclone` de
  84 MB compilado do fonte e painel RC respondendo `401` sem credencial e `200`
  com HTTP Basic.
- `npx tauri build` — OK: `.deb` (31,1 MB) e AppImage (124,7 MB) com rclone embutido.
  Verificado extraindo o `.deb` e o AppDir do AppImage e rodando com `PATH` sem
  rclone: em ambos o app chamou o binário embutido (`version`, `config dump`).
  `scripts/fix-deb.sh` deixa o `Depends` sem `libappindicator3-1` (instalável em
  Ubuntu 24.04+).
- **AppImage executado nesta máquina**: o processo do app sobe, o WebKit cria os
  processos `WebKitNetworkProcess`/`WebKitWebProcess` e o `rclone` embutido em
  `usr/lib/BrisaSync/rclone` é o que responde ao daemon. Sem FUSE? O runtime 2 aceita
  `APPIMAGE_EXTRACT_AND_RUN=1` e roda igual.
- **Windows (compilado no Linux)**: `scripts/build-windows.sh` com
  `cargo-xwin` + `x86_64-pc-windows-msvc` produziu um `PE32+ GUI x86-64` de 4,7 MB
  e o `.zip` portátil de 30 MB com `rclone.exe`. O binário contém o código novo
  (`client_id`, `set_tray_theme`, `rclone.exe`). O bundler para antes do NSIS
  (`makensis.exe` é do Windows) — daí o workflow de CI.
  **Não executado**: rodar o `.exe` numa máquina Windows (bandeja, WebView2 e a
  chave `Run` do registro só se confirmam lá).
- **Sincronização automática**, medida com `syncIntervalMin` em 1 minuto:
  - arquivo criado na pasta local subiu para o Drive em ~4 s, sem nenhum clique;
  - arquivo criado no Drive desceu em ~30 s (verificação periódica);
  - verificação sem mudanças não gera atividade nem notificação, mas atualiza
    “última verificação” (contagem de atividades ficou igual por 80 s).
- **Sincronização real com Google Drive** (conta real, pasta `Documentos` ↔
  `~/Downloads/Brisa`), feita com a conta do usuário:
  - ressincronização inicial concluída em 3 s e `resyncNeeded` virou `false`;
  - arquivo criado na pasta local subiu para a nuvem;
  - arquivo criado na nuvem desceu para a pasta local;
  - exclusão nos dois lados foi bloqueada pela proteção do rclone
    (*too many deletes*), com mensagem traduzida na atividade, `resyncNeeded`
    ligado automaticamente e a sincronização seguinte aplicando a exclusão;
  - exclusão propagada nos dois sentidos depois da correção do `maxDelete`;
  - refazer a mesma verificação dentro do **Flatpak** instalado: arquivo local subiu
    em 4 s e a interface passou a “Tudo em dia · agora” sozinha.
- **Início automático**, exercitado com o código real dentro do Flatpak: ligar
  criou `~/.config/autostart/app.brisasync.BrisaSync.desktop` com
  `Exec=flatpak run --command=/app/bin/brisasync app.brisasync.BrisaSync --minimized`,
  `X-Flatpak=app.brisasync.BrisaSync` e `Icon=app.brisasync.BrisaSync`; desligar apagou o arquivo;
  `kreadconfig6` lê o `Exec` de volta. A linha de comando foi aberta com
  `--minimized` e a janela **não** apareceu (só a bandeja).
- **Histórico por arquivo**, no Flatpak com a conta real:
  - `historico-dois.txt` criado na pasta local → atividade com
    `historico-dois.txt · enviado`;
  - o mesmo arquivo apagado localmente → `historico-dois.txt · apagado aqui`
    (a exclusão foi propagada e a pasta ficou em dia);
  - `historico-nuvem.txt` criado direto no Drive → `historico-nuvem.txt ·
    baixado`, e o arquivo apareceu na pasta local.
- **Instância única**: `flatpak run app.brisasync.BrisaSync` com o app aberto não cria um
  segundo processo (continua 1 no `flatpak ps`) e a janela existente vem à frente.
- **Escolha de pasta e de conta** (modo demonstração, navegador headless): trocar
  para a segunda conta em Arquivos, ir para Pastas e voltar manteve a conta
  escolhida (`trabalho`); o modal de adicionar pasta listou as pastas da conta,
  permitiu entrar em uma delas pelo chevron e selecioná-la pelo nome.
- **OneDrive**, reparo da conta conectada pela metade (sem `drive_id`), exercitado
  com o código real: a máquina de estados do `config/update` foi percorrida
  (mantendo o token, escolhendo “onedrive”, escolhendo o drive *OneDrive* em vez do
  `ODCMetadataArchive` e confirmando), e a listagem passou a devolver `Anexos`,
  `Documentos`, `Imagens`… Também verificado no app instalado.
- **Remoção de conta**, exercitada com o código real (uma conta de teste `local`):
  com pasta vinculada, a resposta foi *“remova antes a pasta ‘Documentos’ — ela
  ainda usa esta conta”* e o remote ficou intacto; sem pasta, o remote saiu do
  `rclone config` (`listremotes` vazio).
- **Janela estreita** (navegador headless, modo demonstração): em 1177, 1024, 880,
  740 e 600 px de largura não há rolagem horizontal (`scrollWidth` = `clientWidth`)
  nem sobreposição. Em 1177 px o dashboard continua em duas colunas (520 + 335 px,
  com os textos truncados por elipse); abaixo de 1120 px empilha, o painel lateral
  vira ícone em ≤900 px e o *hero* joga os botões para a linha de baixo em ≤820 px.
- **Cota com falha passageira**: `ler_cota` tenta duas vezes (subindo o daemon de
  novo entre elas) e, persistindo o erro, devolve o último valor com
  `stale: true`; os cartões mostram o número com o selo *desatualizada* em vez de
  “cota indisponível”.
- **Limpar a atividade**, no app instalado: o botão *Limpar* aparece ao lado dos
  filtros, o modal confirma (“São N registros”), e o `activity.json` fica `[]` —
  verificado também no teste `limpar_atividade_apaga_memoria_e_arquivo`.
- **Ícone simbólico da bandeja**, no app instalado: painel escuro mostrou a nuvem
  em traço branco (64×64, sem nenhum pixel colorido) e o arquivo entregue ao painel
  é `~/.var/app/app.brisasync.BrisaSync/cache/brisasync/bandeja/tray-icon-main-0.png` — fora do
  tmpfs privado do sandbox, que é o que impedia o painel de ler o ícone.
- **Velocidade do Google Drive**, medida com o rclone do Flatpak contra a conta
  real: 64 MiB em 27 s → **9 s**; 100 arquivos de 200 KiB em 349 s → 242 s (tabela
  acima). Os 403 de cota (`Queries per minute`, projeto
  `202264815644`) desapareceram do log na maior parte das execuções depois do
  `--tpslimit 10` (hoje o teto é `--drive-pacer-min-sleep 100ms`, só no Drive).
- **Trava do bisync depois de fechar o app no meio de uma sincronização**:
  `prior lock file found` deixava a pasta em erro para sempre. O app agora remove
  `.lck` com mais de um minuto quando não tem tarefa rodando (na prática: no
  primeiro sync depois de abrir) e registra “Trava antiga do bisync removida”.
- `cargo test` — **35 testes** (retry + limpeza de log do rclone + detecção de
  ressincronização + histórico por arquivo + leitura do `.desktop` de autostart +
  limpeza de atividade + ícones da bandeja + travas do bisync + validação do par
  `client_id`/`client_secret` + credenciais do painel RC + recuperação de JSON
  corrompido + permissões do `settings.json`) passando.
- **Painel RC autenticado, testado contra o rclone de verdade**: com
  `--rc-user`/`--rc-pass` sorteados, `POST /core/version` sem credencial devolve
  **401** e com credencial devolve a versão (teste `daemon_sobe_autenticado`, que
  sobe o daemon e o derruba no fim). O cliente do app manda `Authorization: Basic`
  (teste `chamada_leva_autenticacao_basica`, contra um servidor TCP de mentira).
- **Arquivo de estado ilegível**: `settings.json` truncado (como uma queda no meio
  da gravação deixaria) é recuperado do `.bak`, a cópia quebrada vai para
  `.corrompido` e a atividade mostra o aviso — testes `json_corrompido_usa_backup_e_avisa`
  e `json_corrompido_sem_backup_avisa_que_perdeu`.
- **Não executado**: instalação do `.deb` via `dpkg` (sem `sudo`/`dpkg-deb` aqui).
- **Não executado**: o fluxo de credenciais próprias até o fim (autorizar no
  navegador e sincronizar com um `client_id` seu). O par é validado por teste
  (`credenciais_do_drive_precisam_vir_em_par`,
  `client_id_com_formato_errado_e_recusado`), o cartão está no binário do Flatpak e
  o `connect_account` passa os valores como `parameters` do `config/create`; falta
  apenas criar o projeto no Google Cloud para ver a cota trocar de dono.

## Armadilhas já resolvidas (para não voltar nelas)

- **Janela de console piscando no Windows a cada navegação**: o `rclone.exe` é um
  programa de console, então *todo* `Command::new` no Windows abre uma janela preta
  por um instante — mesmo com `.output()` capturando a saída. A flag
  `CREATE_NO_WINDOW` (`0x0800_0000`, via `creation_flags`) existia só no spawn do
  daemon; faltava em `config dump` (que roda a cada tela de contas), no
  `rclone version` e no `explorer`. Hoje tudo passa pelo trait `SemConsole`
  (`rclone.rs`), que é no-op no Linux/macOS. Ao criar um subprocesso novo, use-o.
- **Renomear o app sem quebrar quem já instalou**: o nome de exibição passou de
  O identificador atual é `app.brisasync.BrisaSync` e o binário atual é
  `brisasync`. Como o `productName` entra no nome do pacote Debian, o `.deb`
  declara `Conflicts`/`Replaces: nuvem (<< 1.3.0)` para o apt trocar o pacote
  antigo em vez de acusar conflito de arquivo em `/usr/bin/nuvem`.
- **Ícones da bandeja**: são 12 PNGs embutidos por `include_bytes!` (6 estados ×
  2 temas). O painel do KDE/GNOME **não** recolore ícone de bandeja, então o
  "tema claro/escuro" é escolhido no app (`set_tray_theme`, que o front-end chama
  ao montar) e o estado vem do `monitor`. `cada_estado_tem_desenho_proprio`
  falha se dois estados apontarem para o mesmo arquivo.
- **Um lado vazio apaga o outro**: o bisync propaga exclusões nos dois sentidos.
  Quando a pasta na nuvem foi esvaziada (lixeira do Drive) e a local estava cheia,
  a rodada apagaria os arquivos do computador — e o `maxDelete=50` do app não
  segurava, porque eram 9 arquivos. Agora `risco_de_apagar_tudo` barra a rodada
  antes de começar e o erro no cartão da pasta vira o botão de ressincronizar.

- **`cargo build --release` sem `--features custom-protocol`** gera um binário que
  carrega a `devUrl` e mostra *“Could not connect to localhost”*. Use `tauri build`
  ou passe a feature (é o que o manifesto Flatpak faz). O sintoma engana: a bandeja
  funciona, o rclone responde, só a interface não aparece.
- **`Operation not permitted` ao limpar `.flatpak-builder`**: o cache de módulos Go
  nasce sem permissão de escrita. Use `chmod -R u+w` antes do `rm -rf` (ou
  `GOFLAGS=-modcacherw`; o build vendorizado não cria esse cache).
- **JSON de fontes como objeto no manifesto Flatpak**: `{"type": "file", "path":
  "cargo-sources.json"}` só **copia** o arquivo para o build — as fontes de dentro
  dele nunca são aplicadas e o `cargo` sai tentando o crates.io. O correto é o nome
  do JSON como **string** na lista `sources` (`"cargo-sources.json"`).
- **Ícone `@2x` no `.deb` vira um diretório inválido**: o bundler do Tauri
  transforma `icons/128x128@2x.png` em `hicolor/256x256@2/apps/` (falta o `x`), e
  o GTK nunca procura esse caminho. Basta ter um arquivo chamado
  `icons/256x256.png` — o diretório sai certo.
- **`bundle.category` não aceita `Network`**: o enum é o do macOS (`Business`,
  `DeveloperTool`, `Productivity`, `Utility`…), e `Network` aborta o build com
  `invalid category`. Para o `.deb` ter o mesmo `.desktop` do Flatpak
  (`Network;FileTransfer;` + `Keywords` + `GenericName`), use
  `bundle.linux.deb.desktopTemplate` com um arquivo próprio
  (`src-tauri/deb/brisasync.desktop`).
- **`modules.txt` do `flatpak-go-mod` sai incompleto**: no rclone 1.75.2 ele gerou
  800 linhas em vez de 1743 e o `go build -mod=vendor` parou em
  `is explicitly required in go.mod, but not marked as explicit in
  vendor/modules.txt`. Desde o rclone 1.76.1 o manifesto usa o
  `rclone-v<versão>-vendor.tar.gz` publicado pelo próprio rclone (listado no
  `SHA256SUMS` assinado), que já traz o `vendor/` completo.
- **Bisync pela API RC não devolve estatísticas**: `sync/bisync` responde com
  `basePath/listing1/listing2/output/session/workDir` — sem `bytes`, `deletes` nem
  `renames`. Para saber se a verificação automática moveu algo é preciso ler o log
  capturado (`output.output`), que só existe com `--log-level INFO` (o daemon usava
  `ERROR`). O app procura o resumo `No changes found` / `N changes:` do bisync.
- **`too many deletes` em toda exclusão do usuário**: pela API RC o bisync **não
  herda** o `--max-delete` de 50% do CLI — em `cmd/bisync/rc.go` o campo só é
  preenchido se vier no JSON, então fica **0** e qualquer exclusão aborta
  (`too many deletes`, `>0%`). Apagar um arquivo local bastava para a pasta entrar
  em erro permanente. Agora `start_profile` manda `maxDelete: 50` explícito e a
  exclusão se propaga (verificado: arquivo removido localmente saiu do Drive).
- **`job/list` do rclone mente e trava a sincronização para sempre**: toda chamada
  RC também vira uma tarefa lá dentro — inclusive a própria `job/list`, que se
  lista em `runningIds`. O app perguntava “está sincronizando?” ao `job/list`, então
  a resposta nunca era “não”: a pasta ficava eternamente “precisa ressincronizar”,
  com atividades repetidas de *Ressincronização iniciada* e nenhuma de conclusão
  (além de ~3 tarefas novas por segundo, ids chegando a milhares). Agora o estado
  vem só das tarefas que o app disparou (`AppState.jobs` + `job/status`), e o
  `snapshot()` nem chama `core/stats` quando não há nada rodando.
- **Janela parada em “Sincronização iniciada”**: o monitor atualizava só o
  cabeçalho (`sync://snapshot`) quando a tarefa terminava, e a lista de atividade e
  os cartões de conta/pasta só se atualizavam com `sync://changed`. Resultado: sync
  concluído no backend, tela mostrando “sincronizando” e um erro antigo na pasta até
  a próxima ação. Agora o monitor emite os dois eventos ao fechar uma tarefa.
- **Duas tarefas bisync para a mesma pasta**: bandeja e janela (ou dois cliques
  rápidos) abriam dois `sync/bisync` concorrentes, que falhavam com *prior lock
  file found*. `start_profile` agora reserva a pasta antes de preparar a tarefa e
  devolve o estado atual se já existe um pedido em andamento.
- **Autostart do Flatpak não funciona pelo caminho normal**: o sandbox redireciona
  `XDG_CONFIG_HOME` para `~/.var/app/app.brisasync.BrisaSync/config`, pasta que a sessão
  gráfica não lê; o plugin do Tauri grava ali e o item nunca é iniciado. Dentro do
  Flatpak o pedido vai por `org.freedesktop.portal.Background.RequestBackground`,
  que escreve em `~/.config/autostart` (do sistema) com `X-Flatpak`. Nada de
  `~/.var/app` envolvido.
- **`RequestBackground` recusa `commandline` começando com `-`**: o portal exige
  que o **primeiro** item seja o executável (ele monta
  `flatpak run --command=<1º> <id> <resto>`). Mandar só `["--minimized"]` devolve
  `org.freedesktop.portal.Error.InvalidArgument` e o erro genérico “o sistema
  recusou o pedido” esconde a causa. Usamos `current_exe()` (`/app/bin/brisasync`).
- **O portal não devolve “deu certo”**: ele responde com um identificador de pedido
  e o resultado vem por sinal, assíncrono. O estado confiável é o próprio arquivo
  `.desktop`: o app consulta `~/.config/autostart` (e respeita `Hidden=true`, que é
  como o GNOME/KDE desligam o item sem apagar o arquivo).
- **OneDrive com “unable to get drive_id and drive_type”**: `config/create` guarda o
  token, mas `drive_id`/`drive_type` só entram depois de escolher o drive na máquina
  de estados da configuração (`config/update` com `opt.nonInteractive`, uma pergunta
  por vez). Faltando as duas chaves, **toda** listagem e sincronização falha. Agora o
  app completa isso ao conectar, repara na hora se a listagem der esse erro e o
  monitor tenta o reparo quando uma sincronização falha assim. Duas armadilhas no
  caminho: o RC exige `parameters` (mesmo vazio) e o drive padrão da conta pessoal é
  o `ODCMetadataArchive`, então a escolha prefere o drive chamado *OneDrive*.
- **Comando novo falha com “motor de sincronização não está em execução”**: o
  `call()` da API RC só conversa com um daemon que já existe, e quem sobe o daemon
  é o monitor (a cada 2 s). Um comando chamado logo na abertura, como remover conta,
  precisa de `state.rclone.ensure().await?` antes — foi o que apareceu no primeiro
  teste da remoção.
- **Histórico por arquivo sem estatística do rclone**: o bisync não devolve a lista
  do que mudou, mas registra cada ação em linhas de fila
  (`- Path1  Queue copy to Path2  - <arquivo>`). Elas vêm com códigos ANSI e com
  **caminho absoluto** — é preciso limpar a cor e recortar a base do perfil
  (`conta:Documentos` na nuvem, a pasta local do outro lado) para mostrar
  `sub/arquivo.txt`. Como `path1` é a nuvem e `path2` a pasta local, a linha
  “Queue copy to Path2” é um download e “Queue delete” no Path2 é uma exclusão
  vinda da nuvem.
- **`Depends` duplicado no `.deb`**: a CLI do Tauri soma o que ela detecta ao
  configurado. Desde a 1.2.0-rc.8 o `tauri.conf.json` não declara mais `depends`, e
  o CI compila com a Ayatana (ver “Metadados do `.deb`”); no build local,
  `scripts/fix-deb.sh` ainda normaliza e passa a lib de bandeja para `Recommends`.
- **Ícone da bandeja “voltando” para o ícone do app no Flatpak**: o `tray-icon`
  grava o PNG em `$XDG_RUNTIME_DIR/tray-icon`, mas dentro do Flatpak esse caminho é
  um tmpfs privado do sandbox — o painel, do lado de fora, não consegue ler o
  arquivo e cai no ícone do `.desktop`. O sintoma é o ícone trocar sempre para o
  azul do app (e um `IconName` apontando para um arquivo que não existe no
  sistema). A correção é `TrayIconBuilder::temp_dir_path` apontando para o cache
  (`~/.cache/brisasync/bandeja`, ou o cache do Flatpak), que é visível no sistema.
- **`Image::from_bytes` não existe**: ele só aparece com a feature `image-png` do
  Tauri. E `TrayIconBuilder::icon` descarta o ícone **em silêncio** quando a
  conversão falha (por exemplo, buffer RGBA com tamanho errado), deixando a
  bandeja com o ícone padrão — por isso o teste confere `width`, `height` e o
  tamanho do buffer.
- **Modal com o véu escuro só sobre um pedaço da tela**: `.content > *` tem
  animação de entrada com `transform`, e isso faz o elemento virar bloco de
  contenção de `position: fixed`. O overlay nascia dentro da tela e cobria só
  aquele bloco. `Modal` agora vai para `document.body` com `createPortal`.
- **Pasta presa em “erro” com `prior lock file found`**: fechar o app no meio de
  uma sincronização (ou matar o processo) deixa um `.lck` no cache do bisync, e
  toda execução seguinte para na trava — a pasta nunca mais sincroniza sozinha e o
  selo fica vermelho. Agora o app varre `*.lck` com mais de 60 s sempre que começa
  uma sincronização **sem nenhuma tarefa rodando**; a mensagem de erro também
  deixou de mandar o usuário “esperar”, que era o conselho errado.
- **Cota que “desaparece” no meio do dia**: `account_usage` trocava os números por
  “cota indisponível” na primeira falha, e uma falha é normal (403 de cota do
  Google, daemon reiniciando, token do OneDrive renovando). Agora há cache do
  último valor por conta, uma segunda tentativa e um selo *desatualizada* —
  a tela não perde mais a informação por causa de um soluço da API.
- **Elementos se sobrepondo em janela estreita**: os cartões da coluna direita
  têm ~340 px quando a janela tem ~1180 px. Faltava `min-width: 0` + elipse nos
  textos (e-mail da conta, nome da cota, caminho da pasta) e `flex: none` nos selos
  — sem isso o nome do e-mail vazava por baixo do “conectada” e o “em dia” quebrava
  em duas linhas. Além disso, o dashboard passou a empilhar em **≤1120 px** (antes
  1060, tarde demais para uma coluna de ~330 px) e o *hero* reorganiza os botões e
  as estatísticas em ≤820 px.
- **Google Drive lento com barulho de 403 no log**: o `rclone` usa por padrão um
  `client_id` OAuth compartilhado por todos os usuários; a cota é “consultas por
  minuto” e vive estourada. O rclone reage com o *pacer* dormindo 8 s, 16 s por
  tentativa — a sincronização parece travada. `--drive-pacer-min-sleep 100ms`, pedaços maiores e
  `upload-cutoff` menor de pedidos resolvem a maior parte; o resto é a cota global.
  A mensagem no log (`This remote uses rclone's shared Google Drive client_id…`)
  aponta o caminho definitivo: um `client_id` próprio.

## Licença

MIT — veja [`LICENSE`](../LICENSE). O rclone embutido nos pacotes também é MIT
(copyright do projeto rclone); o arquivo de licença vai junto no Flatpak
(`/app/share/licenses/app.brisasync.BrisaSync/LICENSE`) e no pacote portátil do Windows.

O código-fonte está versionado em git na raiz do projeto
(<https://github.com/fabio-agreles/BrisaSync>); `app/` é o aplicativo, `flatpak-repo/` e
`builddir/` são artefatos de build e ficam fora do repositório. Workflows em
`.github/workflows/`: `ci.yml` (testes, i18n, build, `fmt`, `clippy` e testes do
Rust em push e PR), `release.yml` (em tags `v*`: instalador NSIS, `.deb`, `.rpm`,
AppImage e Flatpak) e `arch-package.yml` (pacote Arch, chamado pelo `release.yml`).
O lint do Flatpak (`scripts/check-flatpak.sh`) roda localmente.

## Próximos passos

1. **Flathub**: build offline, metainfo completo e `.desktop` válido já estão
   prontos. Faltam duas coisas: rodar um build `aarch64` de
   verdade e decidir com a revisão se `--filesystem=home` fica (a justificativa está
   em [`flatpak/README.md`](flatpak/README.md)).
2. **Validações que faltam**: conta OneDrive real, conflito real (edição simultânea
   nos dois lados), login de verdade para conferir o item de autostart, e instalar o
   `.deb` com `dpkg` numa máquina limpa.
3. **Projeto OAuth para distribuição**: o projeto do BrisaSync **já atingiu o teto de
   100 usuários** de um app não verificado. Sem a verificação do escopo `drive`, cada
   pessoa conecta o Google Drive com um projeto próprio, pelo assistente (ver
   `scripts/oauth-google.sh` para o passo a passo do console). O `client_id`
   compartilhado do rclone se aposenta em 2026.
4. **Windows de verdade**: o `-setup.exe` já sai no CI a cada tag (23,1 MB, com
   `rclone.exe` dentro). Falta rodar o app numa máquina Windows (bandeja, WebView2,
   autostart pela chave `Run`, desinstalação) e assinar o binário — hoje o
   SmartScreen avisa. Os passos de Windows estão no roteiro de teste manual
   ([`docs/roteiro-teste-manual-1.2.0-rc.5.md`](docs/roteiro-teste-manual-1.2.0-rc.5.md), itens 1.1 e 17.3).
5. **Atualização**: feito. O app procura versão nova ao abrir e uma vez por dia
   (desliga em Ajustes → Sobre) e instala pelo botão **Atualizar agora**,
   conferindo a assinatura minisign do pacote. No pacote Arch e no `.rpm` ele
   mostra o comando do gerenciador de pacotes (`pacman -U`, `dnf install`).
6. **AppImage com WebKit embutido**: hoje ele usa o WebKitGTK do sistema (como todo
   AppImage de Tauri). Embutir é possível com `linuxdeploy-plugin-gtk`, ao custo de
   ~80 MB e de depender do mesmo runtime do sistema de qualquer jeito.
