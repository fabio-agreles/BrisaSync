# Roteiro de teste manual — BrisaSync 1.2.0-rc.5

Substitui o roteiro da rc.3 (`roteiro-teste-manual-1.2.0-rc.3.md`), que não chegou a ser feito. Traz os testes que continuam valendo, corrigidos para a rc.5, e blocos novos para o que mudou depois da rc.4. Cada teste diz o que fazer e o resultado esperado. Marque `[x]` quando passar e anote em **Obs.** o que fugir do esperado.

**Testador:** ______  **Data:** ______
**Sistema:** ☐ Windows ☐ Linux .deb ☐ Linux .rpm ☐ Arch .pkg.tar.zst ☐ AppImage ☐ Flatpak
**Ambiente (Linux):** ☐ KDE ☐ GNOME ☐ Wayland ☐ X11

## Preparação (uma vez)

- [ ] Em cada formato em que for testar a atualização (bloco 1), instalar **antes** a 1.2.0-rc.4 e deixar a pasta de teste sincronizada nela. Nos outros, instalar a 1.2.0-rc.5 direto da [página da versão](https://github.com/fabio-agreles/BrisaSync/releases/tag/v1.2.0-rc.5) ou do site (bloco 16).
- [ ] Usar uma **conta de teste** (Google Drive é o principal; OneDrive, Dropbox ou Nextcloud se houver) e uma **pasta descartável**: `~/BrisaTeste` ligada a `BrisaTeste` na nuvem. Nunca rode os testes com `chmod` ou movendo arquivos internos com pastas de dados reais.
- [ ] Deixar a pasta sincronizada uma vez, com 3 ou 4 arquivos pequenos (`a.txt`, `b.txt`, `foto.jpg`).
- [ ] Anotar onde ficam os dados do app neste sistema:
  - Linux (.deb, .rpm, Arch, AppImage): `~/.config/app.brisasync.BrisaSync`
  - Flatpak: `~/.var/app/app.brisasync.BrisaSync/config/app.brisasync.BrisaSync`
  - Windows: `%APPDATA%\app.brisasync.BrisaSync`

  Nos testes abaixo, `$DADOS` é essa pasta.
- [ ] Anotar onde ficam os arquivos de trabalho do motor (listas do bisync, usadas só no bloco 11):
  - Linux (.deb, .rpm, Arch, AppImage): `~/.cache/rclone/bisync` (ou `$XDG_CACHE_HOME/rclone/bisync`, se essa variável estiver definida)
  - Flatpak: `~/.var/app/app.brisasync.BrisaSync/cache/rclone/bisync`
  - Windows: `%LOCALAPPDATA%\rclone\bisync`

  Nos testes abaixo, `$BISYNC` é essa pasta.

---

## 1. Atualização da rc.4 para a rc.5

Rode em cada formato instalado a partir da rc.4. Pré-requisito: a rc.5 publicada como **versão mais recente** no GitHub (o app consulta `releases/latest`; se ela estiver marcada como pré-lançamento, **Verificar** responde "Você está na versão mais nova.").

- [ ] **1.1 Windows.** **Ajustes → Sobre → Verificar** e depois **Atualizar agora**.
  Esperado: aparece "A versão 1.2.0-rc.5 está disponível.", a atualização roda sem erro de arquivo em uso e o app reabre na 1.2.0-rc.5 (Ajustes → Sobre).
  Obs.:
- [ ] **1.2 `.deb`.** Mesmo caminho.
  Esperado: uma só janela de senha, e o app reabre na 1.2.0-rc.5.
  Obs.:
- [ ] **1.3 AppImage.** Mesmo caminho.
  Esperado: o próprio arquivo do AppImage é atualizado e o app reabre na 1.2.0-rc.5.
  Obs.:
- [ ] **1.4 Arch.** **Verificar**.
  Esperado: **não** aparece "Atualizar agora". Aparece "Instalado pelo gerenciador de pacotes: atualize pelo terminal com o comando abaixo." com `sudo pacman -U https://…/brisasync-1.2.0rc5-1-x86_64.pkg.tar.zst`, e **Copiar comando** mostra "Comando copiado.". Defeito conhecido da rc.4: o pacman recusa instalar pela URL porque o pacote não tem assinatura GPG. Atualize baixando antes, que é o formato que a rc.5 passa a mostrar:
  ```bash
  cd /tmp && curl -fL -o brisasync-1.2.0rc5-1-x86_64.pkg.tar.zst https://github.com/fabio-agreles/BrisaSync/releases/download/v1.2.0-rc.5/brisasync-1.2.0rc5-1-x86_64.pkg.tar.zst && sudo pacman -U ./brisasync-1.2.0rc5-1-x86_64.pkg.tar.zst
  ```
  O app aberto de novo está na rc.5. Na rc.5 o comando aparece numa linha só, com rolagem (confira quando houver versão mais nova).
  Obs.:
- [ ] **1.5 rpm.** **Verificar**.
  Esperado: igual ao 1.4, com `sudo dnf install https://…/BrisaSync-1.2.0-0.rc.5.x86_64.rpm` (o dnf aceita pela URL). Na rc.5 o comando passa a ser `cd /tmp && curl -fL -o … && sudo dnf install ./…`.
  Obs.:
- [ ] **1.6 Flatpak.** **Verificar**.
  Esperado: só o botão **Baixar**, que abre a página da versão. Sem "Atualizar agora" e sem comando.
  Obs.:
- [ ] **1.7 Atualizar com sincronização em andamento** (Windows, `.deb` ou AppImage). Ponha um arquivo grande em `~/BrisaTeste` e clique em **Atualizar agora** enquanto ele sobe.
  Esperado: o app pergunta "Atualizar agora?" ("…interrompe a sincronização; ela recomeça quando o app abrir de novo"). Ao confirmar, atualiza; depois de reabrir, a pasta sincroniza sem pedir para ressincronizar.
  Obs.:
- [ ] **1.8 Lixeira de antes da atualização.** Se havia item na **Lixeira** na rc.4, anote a data dele antes de atualizar.
  Esperado: depois da atualização, o mesmo item continua com a mesma data.
  Obs.:

## 2. Envio de arquivos (A2)

- [ ] **2.1 Envio de arquivo novo.** Em **Arquivos**, abra `BrisaTeste` e envie um arquivo que ainda não existe lá (botão de envio ou arrastar e soltar).
  Esperado: toast de sucesso, o arquivo aparece na lista e a atividade mostra "Enviado para a nuvem". **Nenhum** erro "outro programa criou … durante o envio".
  Obs.:
- [ ] **2.2 Mesmo teste em outro provedor**, se houver: OneDrive, Dropbox e principalmente Nextcloud/WebDAV, que pode não ter hash comum com o disco.
  Esperado: igual ao 2.1, sem o falso aviso de "arquivo apareceu".
  Obs.:
- [ ] **2.3 Envio sobre arquivo existente.** Envie de novo um arquivo com o mesmo nome de um que já está lá.
  Esperado: o app pergunta antes de substituir. Ao confirmar, o novo fica no lugar e a versão anterior aparece na nuvem em `.brisasync-lixeira/envios/AAAA-MM-DD/…anterior-…`. Essa pasta **não** aparece na lista da raiz em Arquivos.
  Obs.:

## 3. Lixeira local: restaurar e esvaziar (A3, A6)

- [ ] **3.1 Gerar um item na lixeira.** Apague `b.txt` **pela web do provedor** e espere a pasta sincronizar.
  Esperado: `b.txt` some de `~/BrisaTeste` e aparece na tela **Lixeira** (barra lateral), em "Lixeira e versões anteriores".
  Obs.:
- [ ] **3.2 Restaurar com o nome ocupado.** Crie à mão um `~/BrisaTeste/b.txt` com outro conteúdo ("do usuário"). Restaure o item da lixeira para `~/BrisaTeste`.
  Esperado: restaura como `b 2.txt`. O `b.txt` "do usuário" fica **intacto** e o item sai da lixeira.
  Obs.:
- [ ] **3.3 Restaurar durante uma sincronização.** Gere outro item (repita o 3.1 com `a.txt`). Clique em sincronizar a pasta e, enquanto ela roda, tente restaurar para `~/BrisaTeste`.
  Esperado: aviso de que a pasta está sincronizando ("aguarde terminar"). Depois que a rodada termina, a restauração funciona.
  Obs.:
- [ ] **3.4 Esvaziar com a lixeira ilegível** (só Linux). Com pelo menos um item na lixeira:
  ```bash
  chmod 000 "$DADOS/lixeira"
  ```
  Clique em **Esvaziar lixeira** e confirme.
  Esperado: toast de **erro** "não foi possível esvaziar a lixeira: …", que fica na tela até você fechar. A lista **não** some e **não** aparece "Lixeira esvaziada.". Depois, desfaça:
  ```bash
  chmod 700 "$DADOS/lixeira"
  ```
  Obs.:
- [ ] **3.5 Esvaziar normal.** Clique de novo em **Esvaziar lixeira** e confirme.
  Esperado: "Lixeira esvaziada." e a lista vazia. O contador da Lixeira na barra lateral some.
  Obs.:

## 4. Conflitos (A4, A5, A9)

- [ ] **4.1 `.conflict1` avulso não é conflito.** Crie `~/BrisaTeste/relatorio.conflict1` (sem `relatorio` nem `relatorio.conflict2`). Abra **Conflitos**.
  Esperado: **nenhum** conflito listado para `relatorio`, e o contador da barra lateral não sobe.
  Obs.:
- [ ] **4.2 Conflito real continua aparecendo.** Edite `foto.jpg` (ou um `.txt`) **ao mesmo tempo** no computador e na web, sem deixar sincronizar entre as duas edições. Depois sincronize.
  Esperado: o conflito aparece em **Conflitos** com as duas versões (nuvem e este computador). Resolver mantendo uma delas funciona, e a outra vai para a Lixeira (o contador da Lixeira sobe sem reabrir o app). Guarde um conflito sem resolver para o teste 15.5, se puder.
  Obs.:
- [ ] **Antes do 4.3:** pause a sincronização (para a árvore de teste não subir para a nuvem e a pasta fechada não gerar erro de rodada). Retome depois do 4.4, com tudo limpo.
- [ ] **4.3 Pasta funda demais** (só Linux):
  ```bash
  cd ~/BrisaTeste && mkdir -p "$(printf 'd/%.0s' $(seq 1 66))" \
    && touch "$(printf 'd/%.0s' $(seq 1 66))x.txt..path1"
  ```
  Abra **Conflitos** (ou espere uma sincronização terminar).
  Esperado: em **Atividade**, uma entrada "Conflitos: parte das pastas não pôde ser verificada", **uma vez só**, sem repetir a cada varredura. Depois apague a árvore `d/`.
  Obs.:
- [ ] **4.4 Pasta ilegível** (só Linux): `mkdir ~/BrisaTeste/fechada && chmod 000 ~/BrisaTeste/fechada`. Abra **Conflitos**.
  Esperado: o mesmo aviso de varredura parcial, citando a pasta. Depois: `chmod 700 ~/BrisaTeste/fechada && rmdir ~/BrisaTeste/fechada`.
  Obs.:
- [ ] **4.5 Abertura não espera os conflitos.** Feche o app (Sair) e abra de novo.
  Esperado: a tela principal aparece logo, e o contador de conflitos chega um pouco depois. Nada fica travado em "carregando".
  Obs.:

## 5. Aba Arquivos: navegação e tamanho (A8)

- [ ] **5.1 Navegação rápida.** Na raiz de uma conta com bastante conteúdo, entre e saia de 5 ou 6 pastas em sequência, rápido.
  Esperado: cada lista aparece logo. O tamanho total só aparece para a pasta em que você **parou** (cerca de 1 s depois). Nenhum erro, e a sincronização em andamento não fica visivelmente mais lenta.
  Obs.:
- [ ] **5.2 Raiz sem a lixeira do app.** Na raiz da conta, `.brisasync-lixeira` não aparece na lista. No OneDrive, o "Cofre Pessoal" também não aparece.
  Obs.:

## 6. Relatório de diagnóstico (A7)

- [ ] **6.1 Gerar.** **Ajustes → Sobre → Relatório de diagnóstico → Salvar.**
  Esperado: a pasta abre com `diagnostico-….txt`.
  Obs.:
- [ ] **6.2 Conferir o conteúdo.**
  Esperado: os caminhos locais aparecem como `~/BrisaTeste` (sem `/home/<seu usuário>` ou `C:\Users\<você>`), inclusive o caminho do rclone. Não aparece nenhum `access_token`, `refresh_token`, `client_secret` nem senha. Linux:
  ```bash
  grep -Eic 'access_token|refresh_token|client_secret|bearer [a-z0-9]|/home/' "$DADOS"/diagnostico-*.txt
  ```
  Deve dar `0`.
  Obs.:
- [ ] **6.3 Proxy com senha (opcional).** Em **Ajustes**, ponha o proxy `http://ana:segredo123@127.0.0.1:9`, salve, gere o relatório e **volte o proxy ao valor anterior** logo depois.
  Esperado: o relatório mostra `http://ana:***@127.0.0.1:9`, sem `segredo123`.
  Obs.:

## 7. Ajustes e contas (A10, A13)

- [ ] **7.1 Novo client_id exige client_secret.** Em **Ajustes → Contas e Avançado → Avançado · Google Drive**, com um par já salvo (se não houver, salve um par de teste qualquer), troque só o **client_id** e deixe o segredo como está (mascarado). Salve.
  Esperado: erro "o client_id mudou: informe o client_secret correspondente". Nada é salvo. Volte ao par original, ou apague os dois campos se era um par de teste.
  Obs.:
- [ ] **7.2 Mesmo teste no Dropbox** (app key / app secret, na mesma aba).
  Esperado: erro equivalente.
  Obs.:
- [ ] **7.3 Aviso ao remover conta.** Na **Visão geral → Contas**, clique em **Remover conta** numa conta **sem pastas**, e **cancele**.
  Esperado: o diálogo mostra "Esta conexão fica na configuração do rclone deste computador e é compartilhada com ele: …".
  Obs.:

## 8. Login e motor (A15, A16)

- [ ] **8.1 Conectar uma conta.** Conecte (ou reconecte) uma conta de teste (**Visão geral → Contas → Conectar conta**).
  Esperado: o navegador abre, a autorização termina e a página de sucesso aparece logo. A conta surge na Visão geral.
  Obs.:
- [ ] **8.2 Cancelar a autorização.** Comece a conectar e clique em cancelar no app antes de autorizar.
  Esperado: o app desiste na hora, com "a autorização foi cancelada — nada foi alterado".
  Obs.:
- [ ] **8.3 Status durante a subida do motor.** Saia do app e abra de novo, navegando logo entre as telas.
  Esperado: as telas respondem. Nenhuma trava de vários segundos enquanto o motor sobe.
  Obs.:

## 9. Flatpak (A14) — só na instalação Flatpak

- [ ] **9.1 Manifesto sem segredo.**
  ```bash
  flatpak run --command=cat app.brisasync.BrisaSync /app/manifest.json | grep -c CLIENT_SECRET
  ```
  Esperado: `0`.
  Obs.:
- [ ] **9.2 Projeto OAuth embutido.** No relatório de diagnóstico (6.1), a linha `credenciais OAuth:` diz **projeto do BrisaSync**, e não o do rclone.
  Obs.:

## 10. Itens da rc.4

- [ ] **10.1 Aviso do Dropbox.** Em **Visão geral → Contas → Conectar conta**, escolha **Dropbox**.
  Esperado: aparece o aviso do limite de 500 contas. **Como contornar** abre **Ajustes → Contas e Avançado** já na seção do app próprio do Dropbox (Avançado). Com o Google Drive, o mesmo botão leva à seção do Google.
  Obs.:
- [ ] **10.2 Lixeira na barra lateral.** Confira o item **Lixeira** entre Conflitos e Ajustes.
  Esperado: a contagem aparece com itens e some com a lixeira vazia. Resolver um conflito com "Manter da nuvem" faz a contagem subir sem reabrir o app. A tela Conflitos não mostra a lixeira. (Os atalhos estão no 15.6.)
  Obs.:
- [ ] **10.3 Download do OneDrive.** Sincronize uma pasta do OneDrive com muitos arquivos pequenos.
  Esperado: a velocidade é boa (bem acima da rc.3, se você tiver essa referência). O Google Drive continua sem erros de limite de pedidos.
  Obs.:

---

## 11. Interrupção e ressincronização só com confirmação (novo na rc.5)

Uma rodada interrompida agora é retomada na rodada seguinte. Quando o motor ainda exige ressincronizar, a pasta espera a sua confirmação, porque a ressincronização traz de volta o que foi apagado.

- [ ] **11.1 Pausar no meio.** Crie um arquivo grande na pasta (Linux: `head -c 400M /dev/urandom > ~/BrisaTeste/grande1.bin`; no Windows, copie qualquer arquivo de algumas centenas de MB). Quando a Visão geral mostrar "Sincronizando agora" com o envio em andamento, clique em **Pausar tudo**. Espere alguns segundos e clique em **Retomar**.
  Esperado: pausa sem erro. Depois de retomar, a rodada segue e `grande1.bin` chega à nuvem. A pasta **não** fica com "Precisa refazer a comparação" nem "precisa ressincronizar", e nenhum arquivo apagado antes volta.
  Obs.:
- [ ] **11.2 Sair no meio.** Repita com `grande2.bin`. Durante o envio, saia pela bandeja (**Sair**) e, em "Sair do BrisaSync?", escolha **Sair e interromper**. Abra o app de novo.
  Esperado: a próxima rodada (automática ou por **Sincronizar agora**) termina normalmente, `grande2.bin` chega à nuvem e a pasta fica "em dia", sem pedir para ressincronizar. Depois apague `grande1.bin` e `grande2.bin` do computador.
  Obs.:
- [ ] **11.3 Provocar o pedido de ressincronização.** Crie `~/BrisaTeste/volta.txt` e deixe sincronizar (confira que ele está na nuvem). Saia do app pela bandeja (**Sair**) e confira que o motor parou (Linux: `pgrep -a rclone` não mostra nada). Com o app **fechado**, apague `volta.txt` só do computador e **mova** (não apague) as listas do bisync desta pasta para uma reserva:
  ```bash
  rm ~/BrisaTeste/volta.txt
  ls "$BISYNC" | grep '_BrisaTeste\.'          # deve listar só arquivos desta pasta
  mkdir -p ~/bisync-reserva && mv "$BISYNC"/*_BrisaTeste.* ~/bisync-reserva/
  ```
  No Windows (PowerShell): `Get-ChildItem "$env:LOCALAPPDATA\rclone\bisync" -Filter '*_BrisaTeste.*' | Move-Item -Destination "$HOME\bisync-reserva"` (crie a pasta antes). Os nomes seguem `<conta>_BrisaTeste..<caminho local>.path1.lst` / `.path2.lst` (e cópias `-old`/`-new`). Se `$BISYNC` não existir ou não tiver arquivos de `BrisaTeste`, **não continue**: anote em Obs. e pule para o 11.7.
  Abra o app e clique em **Sincronizar agora** (ou espere a rodada automática).
  Esperado: a rodada falha e a pasta passa a esperar: em **Pastas**, o selo "Precisa refazer a comparação" com a dica "Ressincronizar compara as duas pastas do zero. Arquivos apagados desde a última sincronização voltam."; na Visão geral, o banner de erro (15.1). `volta.txt` continua fora do computador e continua na nuvem. Esperando duas rodadas automáticas, nada roda nessa pasta.
  Obs.:
- [ ] **11.4 "Sincronizar agora" pula a pasta.** Na Visão geral, clique em **Sincronizar agora**.
  Esperado: aviso "Pastas que esperam uma decisão sua ficaram de fora. Decida em Pastas." (com outras pastas ativas, também "Sincronização iniciada." para elas). No cartão de pastas da Visão geral, o botão de sincronizar **desta** pasta mostra o erro "esta pasta precisa ser ressincronizada; confirme em Pastas" e nada começa.
  Obs.:
- [ ] **11.5 O botão da pasta abre o diálogo; Cancelar não faz nada.** Em **Pastas**, clique no selo da pasta (ou no botão de sincronizar dela).
  Esperado: abre "Ressincronizar BrisaTeste?" com os textos "O BrisaSync perdeu a base de comparação desta pasta…" e "Arquivos apagados de um lado desde a última sincronização voltam a aparecer. Quando um arquivo difere, fica a versão mais nova, e a outra vai para a lixeira." Clique em **Cancelar** (repita com **Esc**): o diálogo fecha, nada começa e o selo continua.
  Obs.:
- [ ] **11.6 Ressincronizar resolve.** Abra o diálogo de novo e clique em **Ressincronizar**.
  Esperado: "Sincronização iniciada.", a rodada termina e a pasta fica "em dia"; o banner da Visão geral volta ao normal. `volta.txt` **volta** para `~/BrisaTeste` (é o comportamento avisado no diálogo). Nada é apagado na nuvem. As próximas rodadas seguem normais. Depois, apague `~/bisync-reserva`.
  Obs.:
- [ ] **11.7 Só se o 11.3 foi pulado:** anote aqui por quê (pasta não encontrada, nomes diferentes etc.) para conferirmos o caminho.
  Obs.:

## 12. Erros: tentar de novo e autorização (novo na rc.5)

- [ ] **12.1 Erro comum só tenta de novo.** Desligue a internet e clique em **Sincronizar agora**.
  Esperado: a pasta fica com um selo de erro (normalmente "Sem conexão com a nuvem"). Clicar no selo **só tenta de novo**: nunca abre "Ressincronizar …?". Religue a internet e clique no selo: a pasta sincroniza e fica "em dia". Se em algum momento aparecer um selo com o começo de um texto técnico (causa desconhecida), a dica dele diz "Clique para tentar de novo." e o clique também só tenta de novo; anote o texto em Obs.
  Obs.:
- [ ] **12.2 Nextcloud com senha de aplicativo revogada** (só com conta Nextcloud). Na web do Nextcloud, **Configurações pessoais → Segurança → Dispositivos e sessões**, revogue a senha de aplicativo usada pelo BrisaSync. No app, sincronize a pasta do Nextcloud.
  Esperado: selo **"Autorização expirada"** com a dica "Remova as pastas desta conta, depois remova a conta em Visão geral → Contas e conecte de novo." e o botão **Ir para Contas**. Clicar no selo leva à Visão geral (Contas), sem diálogo de ressincronizar. Para voltar ao normal, siga a dica com uma senha de aplicativo nova.
  Obs.:

- [ ] **12.3 Google com acesso revogado** (conta de teste do Google Drive com uma pasta sincronizada e "em dia"). Em [myaccount.google.com/permissions](https://myaccount.google.com/permissions), remova o acesso do BrisaSync. Deixe o app aberto na Visão geral, **sem clicar em nada**, por até 1 minuto.
  Esperado: sem esperar a próxima sincronização, a pasta passa a mostrar **"Autorização expirada"** em Pastas, a conta na Visão geral mostra "atenção" em vermelho, o banner fica vermelho e a Atividade ganha "Autorização da conta recusada", uma vez só. Na aba **Arquivos**, a conta mostra "Autorização expirada. Remova as pastas…" com o botão **Ir para Contas**, sem o texto do `googleapi`. **Sincronizar agora** não muda o selo para outro erro. Nada é apagado no computador. Para voltar, remova a pasta e a conta e conecte de novo.
  Obs.:

## 13. Data da lixeira local (novo na rc.5)

- [ ] **13.1 Apagado de novo, data nova.** Crie `~/BrisaTeste/data.txt` com "versão 1" e deixe sincronizar. Apague-o **pela web** e sincronize: ele entra na **Lixeira**; anote a data e hora mostradas. Espere pelo menos 5 minutos **sem restaurar**. Crie de novo `~/BrisaTeste/data.txt` com outro conteúdo ("versão 2, mais longa"), sincronize, apague-o pela web outra vez e sincronize.
  Esperado: a Lixeira mostra `data.txt` uma vez só, com a data e hora da **segunda** exclusão (há poucos minutos), e não a anotada. Restaurar traz a "versão 2".
  Obs.:
- O prazo de 30 dias contado a partir dessa data não dá para testar à mão: está coberto pelos testes automáticos.

## 14. Ícone da janela no Wayland (novo na rc.5)

Confira que a sessão é Wayland: `echo $XDG_SESSION_TYPE` deve dar `wayland`. No KDE, olhe a barra de título, a barra de tarefas e o Alt+Tab; no GNOME (que não põe ícone na barra de título), o dash, a visão geral de atividades e o Alt+Tab.

- [ ] **14.1 Arch (.pkg.tar.zst).** Esperado: o ícone do BrisaSync e o nome "BrisaSync", não o "W" genérico do Wayland.
  Obs.:
- [ ] **14.2 `.deb`.** Esperado: igual ao 14.1.
  Obs.:
- [ ] **14.3 `.rpm`.** Esperado: igual ao 14.1.
  Obs.:
- [ ] **14.4 Flatpak.** Esperado: igual ao 14.1.
  Obs.:
- [ ] **14.5 X11 (opcional).** Numa sessão X11, o ícone continua certo na barra de tarefas.
  Obs.:

O AppImage não faz parte deste teste (o ícone dele depende da integração com o sistema).

## 15. Interface: ajustes da auditoria de UI/UX (novo na rc.5)

- [ ] **15.1 Banner de erro na Visão geral.** Provoque um erro numa pasta (o 11.3 ou o 12.1 servem) e abra a **Visão geral**.
  Esperado: o banner fica **vermelho** (não verde), com ícone de alerta, título "Uma pasta com erro" (ou "N pastas com erro") e "Veja o motivo em Pastas.". A pílula da barra superior diz o mesmo. O botão **Ver o problema** abre Pastas. Repita no tema escuro. Com o erro resolvido, o banner volta a "Tudo em dia".
  Obs.:
- [ ] **15.2 Toast de erro fica até fechar.** Com a internet desligada, clique em **Ajustes → Sobre → Verificar**.
  Esperado: toast de erro "não foi possível consultar a atualização: …" que **continua na tela depois de 15 s** e só sai pelo **×** ("Dispensar aviso"). Um toast comum (ex.: "Sincronização pausada.") some sozinho em uns 4 s. Religue a internet.
  Obs.:
- [ ] **15.3 Leitor de tela (opcional).** Com Orca (Linux) ou NVDA (Windows) ligado, repita o 15.2.
  Esperado: o erro é lido assim que aparece; os avisos comuns também são lidos.
  Obs.:
- [ ] **15.4 Contraste no tema claro.** Troque para o tema claro (botão de tema na barra superior). Olhe os selos em **Pastas** e na Visão geral ("em dia · …", "sincronizando", "desativada", "erro"), os contadores e o item ativo da barra lateral, os links e os botões sobre o banner.
  Esperado: todo texto se lê sem esforço; o texto dos selos verde, âmbar, vermelho e azul é escuro o bastante sobre o fundo claro do selo. No tema escuro nada piorou.
  Obs.:
- [ ] **15.5 Conflitos sem termos técnicos à vista.** Com um conflito na tela (4.2), abra **Conflitos**.
  Esperado: o texto diz "O mesmo arquivo mudou nos dois lados. As duas versões foram guardadas: escolha qual fica.", sem "bisync" nem `..path1`/`..path2` à vista. Cada lado tem **Detalhes técnicos** fechado; ao abrir, aparece o caminho com `..path1` (nuvem) ou `..path2` (este computador). Os botões **Manter da nuvem**, **Manter deste computador** e **Manter as duas** têm o mesmo peso (nenhum destacado). Na barra lateral, com o motor funcionando, não aparece cartão "rclone conectado".
  Obs.:
- [ ] **15.6 Atalhos Alt+1…Alt+7.** Fora de campos de texto, aperte Alt+1 a Alt+7.
  Esperado: abrem, nessa ordem, Visão geral, Arquivos, Pastas, Atividade, Conflitos, Lixeira e Ajustes. As teclas 1–7 **sozinhas** não fazem nada. A dica ao parar o mouse num item da barra lateral e a paleta (**Ctrl+K**) mostram `Alt+N`. Com um diálogo aberto (a própria paleta ou "Remover pasta?", cancelado depois), Alt+3 não troca de tela. Se o sistema capturar algum Alt+número, anote qual.
  Obs.:
- [ ] **15.7 Menus pelo teclado.** Na Visão geral, chegue com **Tab** em **Pausar por…** e aperte Enter.
  Esperado: o menu abre com o foco em "15 min"; ↓ e ↑ percorrem os itens (do último volta ao primeiro); Home e End vão ao primeiro e ao último; **Esc** fecha e devolve o foco ao botão; Tab fecha. Escolher "15 min" com Enter pausa (depois clique em **Retomar**). Repita no **⋯** de uma pasta em **Pastas** ("Mais ações de …"), sem escolher **Remover**.
  Obs.:
- [ ] **15.8 Data da Lixeira sem repetição.** Com um item recente na **Lixeira**.
  Esperado: a linha mostra tamanho · origem · "há N min (DD/MM/AAAA HH:MM)". Opcional, para um item com mais de 7 dias: com o app **fechado**, em `$DADOS/lixeira-indice.json`, subtraia `691200000` (8 dias) do campo `em` desse item, sem mexer em `tamanho` e `modificado`, e abra o app. A linha passa a mostrar só "DD/MM/AAAA HH:MM", sem repetir a data.
  Obs.:

## 16. Site (novo na rc.5)

- [ ] **16.1 Links da rc.5.** Em [brisasync.com.br](https://brisasync.com.br/), seção de download: o aviso de versão candidata aparece. Em cada pacote, clique em **Baixar** e confira que o arquivo baixado tem o nome mostrado e vem de `…/releases/download/v1.2.0-rc.5/`:
  - Windows: `BrisaSync_1.2.0-rc.5_x64-setup.exe`
  - `.deb`: `BrisaSync_1.2.0-rc.5_amd64.deb`
  - `.rpm`: `BrisaSync-1.2.0-0.rc.5.x86_64.rpm`
  - Arch: `brisasync-1.2.0rc5-1-x86_64.pkg.tar.zst` (e **Ver PKGBUILD** abre o PKGBUILD)
  - Flatpak: `BrisaSync-v1.2.0-rc.5-x86_64.flatpak`
  - AppImage: `BrisaSync_1.2.0-rc.5_amd64.AppImage`

  Esperado: nenhum 404, e o comando copiado de cada pacote cita o mesmo arquivo. "Todas as versões e notas de lançamento" abre a página de versões. Se o site ainda mostrar a rc.4, anote: a publicação do site está pendente.
  Obs.:
- [ ] **16.2 Instalar o `.rpm` do site** (Fedora ou outra distro com dnf): `cd ~/Downloads && sudo dnf install ./BrisaSync-1.2.0-0.rc.5.x86_64.rpm`.
  Esperado: instala, e o app abre na 1.2.0-rc.5.
  Obs.:
- [ ] **16.3 Só na 1.2.0:** o link do `.rpm` baixa `BrisaSync-1.2.0-1.x86_64.rpm`.
  Obs.:

## 17. Regressão geral

- [ ] **17.1 Ida e volta.** Crie, edite e apague um arquivo no computador e outro na web.
  Esperado: tudo chega ao outro lado na próxima rodada.
  Obs.:
- [ ] **17.2 Trava de pasta vazia.** Esvazie `BrisaTeste` **na web** (mova o conteúdo para a lixeira do provedor) e sincronize.
  Esperado: a sincronização é **barrada** com "a pasta na nuvem está vazia…" e nada é apagado no computador. Depois restaure o conteúdo na web.
  Obs.:
- [ ] **17.3 Windows:** o instalador da rc.5 roda numa máquina sem o app (o SmartScreen avisar é esperado, porque o pacote não é assinado) e o app sincroniza a pasta de teste.
  Obs.:

---

## Fora do roteiro manual

Cobertos só pelos testes automáticos que passaram no CI:

- **A1** (rodada sem identificador que não reinicia o motor): depende de uma falha de tempo difícil de provocar à mão.
- **A11 e A12** (validação de caminhos): só alcançáveis com a interface comprometida.
- **Lixeira local:** o prazo de 30 dias contado da data de exclusão e a troca de data só quando muda o tamanho ou a data de modificação do arquivo (`commands/files.rs`).
- **Resultado de rodada:** resync exigido pelo rclone espera a confirmação, resync pedido que falha não pede confirmação de novo, resultado de uma configuração antiga não apaga o pedido de resync (`monitor/mod.rs`).
- **Causas de erro:** classificação do texto do rclone, inclusive `401 Unauthorized` do WebDAV como autorização, e erro de causa desconhecida que só tenta de novo (`monitor/texto.rs`, `src/__tests__/erros.test.ts`, `src/__tests__/folders.test.tsx`).
- **Interface:** contraste calculado dos tokens nos dois temas, escala de fontes e raios (`contraste.test.ts`); toast de erro em `role="alert"` e tempo dos avisos (`toasts.test.tsx`); barra lateral sem "rclone" com o motor ok (`sidebar.test.tsx`).
- **Ícone no Wayland:** o nome do programa bate com o `.desktop` de cada pacote (`src-tauri/src/lib.rs`).
- **Site:** nomes dos arquivos e versões do rpm e do Arch (`site/src/lib/release.test.ts`).
- Arquivo preso por outro programa no meio de uma rodada (também retomado sem resync) não tem passo manual confiável.

## Resultado

- Testes que falharam (número + resumo):
- Decisão: ☐ seguir para a 1.2.0 (depende ainda da decisão sobre a verificação do projeto OAuth do Google) ☐ corrigir e soltar uma rc.6
