# Histórico de versões

Notas de cada versão do BrisaSync, da mais nova para a mais antiga. O mesmo texto vai no metainfo do Flatpak (`app/flatpak/app.brisasync.BrisaSync.metainfo.xml`), que é a fonte: ao lançar uma versão, acrescente a entrada lá e aqui.

## 1.2.0-rc.5 — 2026-12-08

Quinta versão candidata (Release Candidate): correções de uma nova auditoria de lançamento e da revisão de interface.

- Uma sincronização interrompida (pausa, saída, atualização, arquivo preso por outro programa) é retomada na rodada seguinte, sem precisar ressincronizar.
- Quando o motor ainda exige uma ressincronização, a pasta espera a sua confirmação: nenhuma rodada automática traz de volta arquivos que você apagou.
- Uma sincronização pedida na tela que não consegue começar deixa o erro no cartão da pasta, e não só num aviso.
- Toda ressincronização pedida na tela mostra antes o que vai acontecer. Um erro de causa desconhecida só tenta de novo.
- Acesso revogado no Google e senha de aplicativo do Nextcloud recusada aparecem como autorização expirada, com o caminho para reconectar a conta: nas pastas em até um minuto, sem esperar a próxima sincronização, e também na aba Arquivos e ao escolher a pasta na nuvem.
- No Arch e no rpm, o comando de atualização baixa o pacote antes de instalar: o pacman recusava instalar direto do endereço por falta de assinatura.
- Na lixeira local, um arquivo apagado de novo no mesmo caminho recebe a data da nova exclusão e fica 30 dias a partir dela.
- No Wayland (KDE e GNOME), a janela mostra o ícone do BrisaSync em vez do ícone genérico.
- Erros ganham destaque na Visão geral, com o botão Ver o problema, e os avisos de erro ficam na tela até você fechar e são lidos pelo leitor de tela.
- Melhor contraste no tema claro, termos técnicos de Conflitos reunidos em Detalhes técnicos e menus navegáveis pelo teclado.
- Os atalhos das seções passam a ser Alt+1 a Alt+7.
- Atualização de dependências com correções de segurança.

## 1.2.0-rc.4 — 2026-12-07

Quarta versão candidata (Release Candidate): ajustes pedidos depois da rc.3.

- A Lixeira ganhou um item próprio na barra lateral, com a contagem de itens e o atalho 6. Ajustes passa para o atalho 7.
- Ao conectar uma conta do Dropbox, o app avisa sobre o limite de contas do app no Dropbox e mostra como usar um app próprio.
- O limite de pedidos por segundo agora vale só para o Google Drive, e o OneDrive, o Dropbox e o Nextcloud deixam de ser freados por ele.
- Quem instalou pelo pacman (Arch) ou pelo rpm agora recebe o comando para atualizar pelo terminal, no lugar do botão Atualizar agora.
- Nas instalações com atualização automática, o motor de sincronização para antes de a nova versão ser instalada.

## 1.2.0-rc.3 — 2026-12-06

Terceira versão candidata (Release Candidate): correções de mais duas auditorias independentes, com foco em não perder nem sobrescrever arquivos.

- Uma sincronização que o motor não confirmou não derruba mais o motor enquanto há envios, downloads ou outras pastas sincronizando.
- Envios pela aba Arquivos nunca substituem um arquivo que apareceu na nuvem durante a transferência.
- Restaurar da lixeira nunca substitui um arquivo existente e espera a pasta terminar de sincronizar.
- Arquivos comuns terminados em .conflict1 não aparecem mais como conflito, e o app avisa quando não conseguiu verificar parte das pastas.
- Esvaziar a lixeira informa o erro quando não consegue ler a pasta, em vez de dizer que esvaziou.
- O relatório de diagnóstico remove senhas e tokens das mensagens de erro e mostra a pasta pessoal como ~.
- Navegar pela aba Arquivos ficou mais leve: o tamanho da pasta é calculado só para a pasta em que você parou e ignora a lixeira.
- Trocar o client_id próprio exige informar o client_secret correspondente.
- Remover uma conta avisa que a conexão é compartilhada com outros programas que usam o rclone.
- A abertura do app e o login não ficam mais esperando tarefas lentas.

## 1.2.0-rc.2 — 2026-12-06

Segunda versão candidata (Release Candidate): correções de estabilidade e segurança de dados apontadas em auditorias independentes.

- Pausar, atualizar ou fechar o app só considera uma sincronização parada quando o motor confirma, e uma tarefa de um motor reiniciado nunca é confundida com outra.
- Uma sincronização não começa depois da pausa, da atualização ou de uma edição da pasta ou das regras de ignorar feita durante a preparação.
- Uma sincronização iniciada sem resposta do motor é reencontrada em vez de ficar escondida.
- Downloads pela aba Arquivos nunca substituem um arquivo que apareceu durante a transferência, e envios e downloads em andamento impedem a atualização.
- Uma falha na listagem da nuvem adia a sincronização com o erro real; autorização expirada pede reconexão e tenta reparar a conta.
- Mudanças locais e da nuvem detectadas não se perdem quando a preparação falha.
- Fechar o app enquanto o motor está iniciando o encerra corretamente.

## 1.2.0-rc.1 — 2026-12-04

Primeira versão candidata (Release Candidate): correções de uma auditoria completa do app.

- Segurança: o Nextcloud por http:// só é aceito para um servidor local de verdade, e as senhas OAuth não ficam mais expostas na interface.
- Pastas sobrepostas são recusadas mesmo com atalhos (symlinks) ou subpastas que ainda não existem.
- Envios e downloads pela aba Arquivos esperam a sincronização da mesma pasta terminar, e a cópia de segurança do envio fica fora da pasta sincronizada.
- Fechar o app ou atualizar durante uma sincronização pergunta antes e para as tarefas com calma.
- A observação de pastas ignora node_modules, as regras de ignorar e as subpastas excluídas.
- Esvaziar a lixeira pede confirmação, e a lixeira de pastas removidas expira sozinha em 30 dias.
- Retentativas automáticas mantêm a espera crescente, e falhas aparecem no cartão da pasta.
- Arrastar e soltar estável na aba Arquivos, avisos só depois de o salvamento ser confirmado e mensagens de erro também em inglês.

## 1.2.0-beta.6 — 2026-12-02

Sexta versão de teste (beta): aviso de versão nova e fim de um aviso que se repetia.

- O aviso "Diferença grande entre nuvem e computador" não aparece mais a cada verificação quando a nuvem tem pastas vazias ou o Cofre Pessoal do OneDrive: a conferência conta só o que a sincronização leva.
- O app procura versão nova sozinho, ao abrir e uma vez por dia, e avisa com uma notificação e um selo em Ajustes. Desliga em Ajustes → Sobre.

## 1.2.0-beta.5 — 2026-12-02

Quinta versão de teste (beta): o pacote Flatpak volta a abrir.

- Flatpak: as bibliotecas do ícone da bandeja agora vão para o lugar certo; na beta.3 e na beta.4 o app fechava ao abrir.

## 1.2.0-beta.4 — 2026-12-01

Quarta versão de teste (beta): conta OneDrive que não desconecta e um pente-fino contra perda de arquivos.

- Contas OneDrive não param mais de sincronizar depois de uma hora; as contas já conectadas são reparadas sozinhas.
- Resolver um conflito não libera mais exclusões de outros arquivos, e a versão substituída na nuvem fica guardada por 30 dias na pasta .brisasync-lixeira.
- Uma pasta em disco desconectado não é recriada vazia, e pastas do sistema ou do próprio app não podem ser escolhidas.
- Enviar uma pasta que já existe na nuvem pede confirmação e guarda os arquivos substituídos.
- O limite de banda vale para cada sentido, a pausa para a rodada que está começando e os Ajustes só dizem "salvos" depois de salvar.
- O atualizador alternativo confere a assinatura do pacote e não instala versão mais antiga.
- O selo de cada pasta mostra "sincronizando" e "primeira sincronização", e os erros de conta dizem onde reconectar.

## 1.2.0-beta.3 — 2026-11-29

Terceira versão de teste (beta): app próprio do Dropbox e mais proteções contra perder arquivos.

- App próprio do Dropbox em Ajustes, para a cota de requisições ser só sua; há um guia ilustrado no site.
- Enviar um arquivo que já existe na nuvem pede confirmação, e a versão anterior é guardada.
- Uma pasta não pode mais se sobrepor a outra já cadastrada, e desativar ou remover uma pasta para a sincronização dela na hora.
- O limite de banda passa a valer de verdade, e a pausa é respeitada mesmo durante a preparação.
- Arquivos antigos que acabaram de ir para a lixeira não são mais apagados na hora.

## 1.2.0-beta.2 — 2026-11-29

Segunda versão de teste (beta), focada em não desfazer o que o usuário fez.

- Arquivos apagados não voltam sozinhos: quando a sincronização apagaria mais da metade de uma pasta, o app pergunta se confirma as exclusões ou restaura os arquivos.
- Na ressincronização fica a versão mais nova de cada arquivo, e resolver um conflito numa pasta pequena chega à nuvem.
- Mudança na nuvem só sincroniza a pasta que a contém, e uma edição feita durante uma sincronização longa sobe logo em seguida.
- Campo de proxy em Ajustes, valendo também para a checagem da nuvem, o login e as atualizações.
- Pasta grande demais para o limite do sistema não consome mais CPU sem parar, e o app explica como aumentar o limite.

## 1.2.0-beta.1 — 2026-11-28

Versão de teste (beta) com correções de sincronização e segurança.

- As regras de ignorar e as pastas excluídas passam a valer de fato; ao mudá-las, a pasta é conferida de novo uma vez.
- Login do Google e da Microsoft com PKCE, como o do Dropbox.
- Ajustes separados em abas e navegação por teclado nos modais e nas abas.
- Arquivo de ajustes criado já com permissão restrita e rclone embutido conferido por SHA256.

## 1.0.0 — 2026-11-20

Novos provedores, sincronização seletiva visual, detecção rápida na nuvem e atualizações no app.

- Suporte a contas Dropbox e Nextcloud no fluxo de conexão.
- Sincronização seletiva visual de subpastas por perfil.
- Detecção rápida de alterações remotas no Google Drive e OneDrive.
- Envio múltiplo de arquivos e pastas por arrastar-e-soltar, animações de progresso e velocidade na bandeja.
- Download e instalação de atualizações diretamente pelo aplicativo.
