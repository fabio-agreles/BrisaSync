# Roteiro de teste manual — BrisaSync 1.2.0-rc.3

Tarefa 15 do plano `superpowers/plans/2026-12-06-correcoes-auditorias-rc2.md`. Cada teste diz o que fazer e o resultado esperado. Marque `[x]` quando passar e anote em **Obs.** o que fugir do esperado.

**Testador:** ______  **Data:** ______  **Sistema:** ☐ Linux .deb ☐ Flatpak ☐ AppImage ☐ Windows

## Preparação (uma vez)

- [ ] Instalar a 1.2.0-rc.3 a partir da [página da versão](https://github.com/fabio-agreles/BrisaSync/releases/tag/v1.2.0-rc.3).
- [ ] Usar uma **conta de teste** (Google Drive é o principal; OneDrive, Dropbox ou Nextcloud se houver) e uma **pasta descartável**: `~/BrisaTeste` ligada a `BrisaTeste` na nuvem. Nunca rode os testes com `chmod` em pastas com dados reais.
- [ ] Deixar a pasta sincronizada uma vez, com 3 ou 4 arquivos pequenos (`a.txt`, `b.txt`, `foto.jpg`).
- [ ] Anotar onde ficam os dados do app neste sistema:
  - Linux (.deb/AppImage): `~/.config/app.brisasync.BrisaSync`
  - Flatpak: `~/.var/app/app.brisasync.BrisaSync/config/app.brisasync.BrisaSync`
  - Windows: `%APPDATA%\app.brisasync.BrisaSync`

  Nos testes abaixo, `$DADOS` é essa pasta.

---

## 1. Envio de arquivos (A2)

- [ ] **1.1 Envio de arquivo novo.** Em **Arquivos**, abra `BrisaTeste` e envie um arquivo que ainda não existe lá (botão de envio ou arrastar e soltar).
  Esperado: toast de sucesso, o arquivo aparece na lista e a atividade mostra "Enviado para a nuvem". **Nenhum** erro "outro programa criou … durante o envio".
  Obs.:
- [ ] **1.2 Mesmo teste em outro provedor**, se houver: OneDrive, Dropbox e principalmente Nextcloud/WebDAV, que pode não ter hash comum com o disco.
  Esperado: igual ao 1.1, sem o falso aviso de "arquivo apareceu".
  Obs.:
- [ ] **1.3 Envio sobre arquivo existente.** Envie de novo um arquivo com o mesmo nome de um que já está lá.
  Esperado: o app pergunta antes de substituir. Ao confirmar, o novo fica no lugar e a versão anterior aparece na nuvem em `.brisasync-lixeira/envios/AAAA-MM-DD/…anterior-…`. Essa pasta **não** aparece na lista da raiz em Arquivos.
  Obs.:

## 2. Lixeira local: restaurar e esvaziar (A3, A6)

- [ ] **2.1 Gerar um item na lixeira.** Apague `b.txt` **pela web do provedor** e espere a pasta sincronizar.
  Esperado: `b.txt` some de `~/BrisaTeste` e aparece em **Conflitos → Lixeira e versões anteriores**.
  Obs.:
- [ ] **2.2 Restaurar com o nome ocupado.** Crie à mão um `~/BrisaTeste/b.txt` com outro conteúdo ("do usuário"). Restaure o item da lixeira para `~/BrisaTeste`.
  Esperado: restaura como `b 2.txt`. O `b.txt` "do usuário" fica **intacto** e o item sai da lixeira.
  Obs.:
- [ ] **2.3 Restaurar durante uma sincronização.** Gere outro item (repita o 2.1 com `a.txt`). Clique em sincronizar a pasta e, enquanto ela roda, tente restaurar para `~/BrisaTeste`.
  Esperado: aviso de que a pasta está sincronizando ("aguarde terminar"). Depois que a rodada termina, a restauração funciona.
  Obs.:
- [ ] **2.4 Esvaziar com a lixeira ilegível** (só Linux). Com pelo menos um item na lixeira:
  ```bash
  chmod 000 "$DADOS/lixeira"
  ```
  Clique em **Esvaziar lixeira** e confirme.
  Esperado: toast de **erro** "não foi possível esvaziar a lixeira: …". A lista **não** some e **não** aparece "Lixeira esvaziada.". Depois, desfaça:
  ```bash
  chmod 700 "$DADOS/lixeira"
  ```
  Obs.:
- [ ] **2.5 Esvaziar normal.** Clique de novo em **Esvaziar lixeira**.
  Esperado: "Lixeira esvaziada." e a lista vazia.
  Obs.:

## 3. Conflitos (A4, A5, A9)

- [ ] **3.1 `.conflict1` avulso não é conflito.** Crie `~/BrisaTeste/relatorio.conflict1` (sem `relatorio` nem `relatorio.conflict2`). Abra **Conflitos**.
  Esperado: **nenhum** conflito listado para `relatorio`, e o contador da barra lateral não sobe.
  Obs.:
- [ ] **3.2 Conflito real continua aparecendo.** Edite `foto.jpg` (ou um `.txt`) **ao mesmo tempo** no computador e na web, sem deixar sincronizar entre as duas edições. Depois sincronize.
  Esperado: o conflito aparece em **Conflitos** com as duas versões (nuvem e este computador). Resolver mantendo uma delas funciona, e a outra vai para a lixeira indicada na tela.
  Obs.:
- [ ] **Antes do 3.3:** pause a sincronização (para a árvore de teste não subir para a nuvem e a pasta fechada não gerar erro de rodada). Retome depois do 3.4, com tudo limpo.
- [ ] **3.3 Pasta funda demais** (só Linux):
  ```bash
  cd ~/BrisaTeste && mkdir -p "$(printf 'd/%.0s' $(seq 1 66))" \
    && touch "$(printf 'd/%.0s' $(seq 1 66))x.txt..path1"
  ```
  Abra **Conflitos** (ou espere uma sincronização terminar).
  Esperado: em **Atividade**, uma entrada "Conflitos: parte das pastas não pôde ser verificada", **uma vez só**, sem repetir a cada varredura. Depois apague a árvore `d/`.
  Obs.:
- [ ] **3.4 Pasta ilegível** (só Linux): `mkdir ~/BrisaTeste/fechada && chmod 000 ~/BrisaTeste/fechada`. Abra **Conflitos**.
  Esperado: o mesmo aviso de varredura parcial, citando a pasta. Depois: `chmod 700 ~/BrisaTeste/fechada && rmdir ~/BrisaTeste/fechada`.
  Obs.:
- [ ] **3.5 Abertura não espera os conflitos.** Feche o app (Sair) e abra de novo.
  Esperado: a tela principal aparece logo, e o contador de conflitos chega um pouco depois. Nada fica travado em "carregando".
  Obs.:

## 4. Aba Arquivos: navegação e tamanho (A8)

- [ ] **4.1 Navegação rápida.** Na raiz de uma conta com bastante conteúdo, entre e saia de 5 ou 6 pastas em sequência, rápido.
  Esperado: cada lista aparece logo. O tamanho total só aparece para a pasta em que você **parou** (cerca de 1 s depois). Nenhum erro, e a sincronização em andamento não fica visivelmente mais lenta.
  Obs.:
- [ ] **4.2 Raiz sem a lixeira do app.** Na raiz da conta, `.brisasync-lixeira` não aparece na lista. No OneDrive, o "Cofre Pessoal" também não aparece.
  Obs.:

## 5. Relatório de diagnóstico (A7)

- [ ] **5.1 Gerar.** **Ajustes → Sobre → Relatório de diagnóstico → Salvar.**
  Esperado: a pasta abre com `diagnostico-….txt`.
  Obs.:
- [ ] **5.2 Conferir o conteúdo.**
  Esperado: os caminhos locais aparecem como `~/BrisaTeste` (sem `/home/<seu usuário>` ou `C:\Users\<você>`), inclusive o caminho do rclone. Não aparece nenhum `access_token`, `refresh_token`, `client_secret` nem senha. Linux:
  ```bash
  grep -Eic 'access_token|refresh_token|client_secret|bearer [a-z0-9]|/home/' "$DADOS"/diagnostico-*.txt
  ```
  Deve dar `0`.
  Obs.:
- [ ] **5.3 Proxy com senha (opcional).** Em **Ajustes**, ponha o proxy `http://ana:segredo123@127.0.0.1:9`, salve, gere o relatório e **volte o proxy ao valor anterior** logo depois.
  Esperado: o relatório mostra `http://ana:***@127.0.0.1:9`, sem `segredo123`.
  Obs.:

## 6. Ajustes e contas (A10, A13)

- [ ] **6.1 Novo client_id exige client_secret.** Em **Ajustes → Avançado** (Google), com um par já salvo (se não houver, salve um par de teste qualquer), troque só o **client_id** e deixe o segredo como está (mascarado). Salve.
  Esperado: erro "o client_id mudou: informe o client_secret correspondente". Nada é salvo. Volte ao par original, ou apague os dois campos se era um par de teste.
  Obs.:
- [ ] **6.2 Mesmo teste no Dropbox** (app key / app secret).
  Esperado: erro equivalente.
  Obs.:
- [ ] **6.3 Aviso ao remover conta.** No **Painel**, clique em remover uma conta **sem pastas**, e **cancele**.
  Esperado: o diálogo mostra "Esta conexão fica na configuração do rclone deste computador e é compartilhada com ele: …".
  Obs.:

## 7. Login e motor (A15, A16)

- [ ] **7.1 Conectar uma conta.** Conecte (ou reconecte) uma conta de teste.
  Esperado: o navegador abre, a autorização termina e a página de sucesso aparece logo. A conta surge no Painel.
  Obs.:
- [ ] **7.2 Cancelar a autorização.** Comece a conectar e clique em cancelar no app antes de autorizar.
  Esperado: o app desiste na hora, com "a autorização foi cancelada — nada foi alterado".
  Obs.:
- [ ] **7.3 Status durante a subida do motor.** Saia do app e abra de novo, navegando logo entre as telas.
  Esperado: as telas respondem. Nenhuma trava de vários segundos enquanto o motor sobe.
  Obs.:

## 8. Flatpak (A14) — só na instalação Flatpak

- [ ] **8.1 Manifesto sem segredo.**
  ```bash
  flatpak run --command=cat app.brisasync.BrisaSync /app/manifest.json | grep -c CLIENT_SECRET
  ```
  Esperado: `0`.
  Obs.:
- [ ] **8.2 Projeto OAuth embutido.** No relatório de diagnóstico (5.1), a linha `credenciais OAuth:` diz **projeto do BrisaSync**, e não o do rclone.
  Obs.:

## 9. Regressão geral

- [ ] **9.1 Ida e volta.** Crie, edite e apague um arquivo no computador e outro na web.
  Esperado: tudo chega ao outro lado na próxima rodada.
  Obs.:
- [ ] **9.2 Pausar e retomar.** Pause tudo durante uma sincronização e retome.
  Esperado: para sem erro e retoma.
  Obs.:
- [ ] **9.3 Trava de pasta vazia.** Esvazie `BrisaTeste` **na web** (mova o conteúdo para a lixeira do provedor) e sincronize.
  Esperado: a sincronização é **barrada** com "a pasta na nuvem está vazia…" e nada é apagado no computador. Depois restaure o conteúdo na web.
  Obs.:
- [ ] **9.4 Atualização automática** (se houver uma máquina na rc.2): **Ajustes → Sobre → Verificar**.
  Esperado: oferece a 1.2.0-rc.3, instala e reabre já na rc.3.
  Obs.:
- [ ] **9.5 Windows:** o instalador roda (o SmartScreen avisar é esperado, porque o pacote não é assinado) e o app sincroniza a pasta de teste.
  Obs.:

---

## 10. Ajustes pós-rc.3 (só a partir da rc.4)

- [ ] **10.1 Aviso do Dropbox.** Em **Contas → Adicionar conta**, escolha **Dropbox**.
  Esperado: aparece o aviso do limite de 500 contas. **Como contornar** abre **Ajustes → Contas** já na seção do app próprio do Dropbox (Avançado). Com o Google Drive, o mesmo botão leva à seção do Google.
  Obs.:
- [ ] **10.2 Lixeira na barra lateral.** Confira o item **Lixeira** entre Conflitos e Ajustes.
  Esperado: a tecla **6** abre a Lixeira e a **7** abre Ajustes; a paleta mostra Lixeira com atalho 6. A contagem aparece com itens e some com a lixeira vazia. Resolver um conflito com "Manter da nuvem" faz a contagem subir sem reabrir o app. A tela Conflitos não mostra mais a lixeira.
  Obs.:
- [ ] **10.3 Download do OneDrive.** Sincronize uma pasta do OneDrive com muitos arquivos pequenos.
  Esperado: a velocidade é visivelmente maior que na rc.3. O Google Drive continua sem erros de limite de pedidos.
  Obs.:

## 11. Atualização por formato (só quando sair a versão seguinte à rc.4)

Rode em cada formato instalado a partir da rc.4, com uma versão mais nova publicada.

- [ ] **11.1 Windows.** **Ajustes → Sobre → Atualizar agora**.
  Esperado: atualiza sem erro de arquivo em uso, e o app reabre na versão nova.
  Obs.:
- [ ] **11.2 `.deb`.** Mesmo caminho.
  Esperado: uma só janela de senha, e o app reabre na versão nova.
  Obs.:
- [ ] **11.3 AppImage.** Mesmo caminho.
  Esperado: o arquivo do AppImage é atualizado.
  Obs.:
- [ ] **11.4 Arch.** **Verificar**.
  Esperado: aparece `sudo pacman -U …` (sem "Atualizar agora"), e o comando atualiza.
  Obs.:
- [ ] **11.5 rpm.** **Verificar**.
  Esperado: aparece `sudo dnf install …`, e o comando atualiza.
  Obs.:
- [ ] **11.6 Flatpak.** **Verificar**.
  Esperado: só o link da página de versões.
  Obs.:

---

## Fora do roteiro manual

O item A1 (rodada sem identificador que não reinicia o motor) depende de uma falha de tempo difícil de provocar à mão. Ele está coberto pelos testes automáticos que passaram no CI. A11 e A12 (validação de caminhos) só são alcançáveis com a interface comprometida e também estão cobertos por testes.

## Resultado

- Testes que falharam (número + resumo):
- Decisão: ☐ seguir para a 1.2.0 ☐ corrigir e soltar rc.4
