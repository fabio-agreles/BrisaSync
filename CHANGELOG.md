# Histórico de versões

Notas de cada versão do BrisaSync, da mais nova para a mais antiga. O mesmo texto vai no metainfo do Flatpak (`app/flatpak/app.brisasync.BrisaSync.metainfo.xml`), que é a fonte: ao lançar uma versão, acrescente a entrada lá e aqui. No metainfo a pré-release leva `~` no lugar do `-` (`1.2.0~rc.8` para a tag `v1.2.0-rc.8`), para a AppStream ordená-la antes da `1.2.0`.

## 1.3.0 — 2027-01-01

Backup em um só sentido, prévia do que vai mudar, versões anteriores de cada arquivo e cópia entre duas nuvens, com correções importantes contra perda de arquivos.

- Backup em um só sentido, escolhido ao adicionar a pasta: só do computador para a nuvem ou só da nuvem para o computador. O que você apaga na origem continua na cópia, e o que é trocado fica 30 dias na lixeira.
- Ver o que vai mudar: em Pastas, o app mostra o que seria enviado, baixado e apagado, sem mexer em nada. Ao adicionar uma pasta, Adicionar e ver antes faz o mesmo antes da primeira sincronização.
- Versões anteriores: na aba Arquivos, o relógio ao lado de cada arquivo das suas pastas mostra as versões guardadas nos últimos 30 dias, no computador e na nuvem, e dá para restaurar uma delas como cópia ou escolher onde pôr. Neste computador ficam até 20 por arquivo; na nuvem, uma por dia. A Lixeira lista as deste computador.
- Copiar para outra nuvem: na aba Arquivos, copie um arquivo ou uma pasta de uma conta para outra. Nada é apagado nem substituído no destino, e no fim o app confere o que chegou.
- Quando sincronizar sozinho: só num horário, só na tomada quando a bateria está baixa e, no Linux, fora de redes limitadas. Sincronizar agora funciona sempre.
- Limite de exclusões de uma vez: além de mais da metade da pasta, o app passa a perguntar antes de apagar mais de 500 arquivos. O número muda em Ajustes → Sincronização.
- Exportar e importar ajustes, regras e pastas em um arquivo, sem senhas nem acessos das contas. As pastas importadas entram desativadas.
- Espaço das contas: aviso de nuvem quase cheia, número que se atualiza depois de cada mudança e botão para ler na hora. A tela Atividade mostra os dados copiados por dia.
- Modelos prontos de regras de ignorar (temporários, programação e Office) e um passo a passo mais claro para conectar o Google Drive.
- Correção importante: parar uma sincronização no meio (pausa, saída, queda) podia fazer a seguinte mandar arquivos bons do computador para a lixeira. Existia na 1.2.1.
- Correção importante: resolver um conflito não apaga mais nada da nuvem. A versão que sai vai para a lixeira na nuvem por 30 dias, mesmo que alguém a tenha acabado de salvar lá; antes ela sumia de vez. Existia na 1.2.1.
- Uma pasta cujo disco de rede parou de responder não prende mais as outras depois que você pausa; restos de cópias interrompidas (.partial) não entram mais na sincronização; e o que há dentro de links de pasta não é mais apagado da nuvem.
- A janela não ganha mais uma segunda barra de rolagem. Contribuição de Emerson Comar (#9).

## 1.3.0-rc.1 — 2026-12-30

Primeira versão candidata (Release Candidate) da 1.3.0: backup em um só sentido, prévia do que vai mudar, versões anteriores de cada arquivo e cópia entre duas nuvens.

- Backup em um só sentido, escolhido ao adicionar a pasta: só do computador para a nuvem ou só da nuvem para o computador. O que você apaga na origem continua na cópia, e o que é trocado fica 30 dias na lixeira.
- Ver o que vai mudar: em Pastas, o app mostra o que seria enviado, baixado e apagado, sem mexer em nada. Ao adicionar uma pasta, Adicionar e ver antes faz o mesmo antes da primeira sincronização.
- Versões anteriores: na aba Arquivos, o relógio ao lado de cada arquivo das suas pastas mostra as versões guardadas nos últimos 30 dias, no computador e na nuvem, e dá para restaurar uma delas como cópia ou escolher onde pôr. Neste computador ficam até 20 por arquivo; na nuvem, uma por dia. A Lixeira lista as deste computador.
- Copiar para outra nuvem: na aba Arquivos, copie um arquivo ou uma pasta de uma conta para outra. Nada é apagado nem substituído no destino, e no fim o app confere o que chegou.
- Quando sincronizar sozinho: só num horário, só na tomada quando a bateria está baixa e fora de redes limitadas. Sincronizar agora funciona sempre.
- Limite de exclusões de uma vez: além de mais da metade da pasta, o app passa a perguntar antes de apagar mais de 500 arquivos. O número muda em Ajustes → Sincronização.
- Exportar e importar ajustes, regras e pastas em um arquivo, sem senhas nem acessos das contas. As pastas importadas entram desativadas.
- Aviso de nuvem quase cheia, dados copiados por dia, modelos prontos de regras de ignorar e um passo a passo mais claro para conectar o Google Drive.
- Correção importante: parar uma sincronização no meio (pausa, saída, queda) podia fazer a seguinte mandar arquivos bons do computador para a lixeira. Existia na 1.2.1.
- Correção importante: resolver um conflito não apaga mais nada da nuvem. A versão que sai vai para a lixeira na nuvem por 30 dias, mesmo que alguém a tenha acabado de salvar lá; antes ela sumia de vez. Existia na 1.2.1.
- Uma pasta cujo disco de rede parou de responder não prende mais as outras depois que você pausa; restos de cópias interrompidas (.partial) não entram mais na sincronização; e o que há dentro de links de pasta não é mais apagado da nuvem.

## 1.2.1 — 2026-12-20

Lixeira na nuvem: veja quanto a .brisasync-lixeira ocupa em cada conta e esvazie quando quiser.

- Na aba Lixeira, a seção Lixeira na nuvem mostra, para cada conta, quanto espaço ocupam as cópias de arquivos apagados ou substituídos guardadas na pasta .brisasync-lixeira, e o botão Esvaziar libera esse espaço sem esperar os 30 dias.
- No Google Drive e no OneDrive, esvaziar apaga de vez, sem passar pela lixeira do provedor, que continuaria ocupando a cota. Se a conta não tiver essa permissão, como num drive compartilhado, os arquivos vão para a lixeira do provedor, e o app avisa.
- No Dropbox, os arquivos vão para a área de excluídos, que não conta na cota; no Nextcloud, vão para os arquivos excluídos do servidor, que também não contam na cota.
- Pastas que estiverem sincronizando e envios em andamento ficam para depois: nada é apagado no meio de uma sincronização. A cota da conta é atualizada depois de esvaziar.
- A limpeza automática de 30 dias e o esvaziar nunca seguem atalhos do Google Drive nem pastas compartilhadas do OneDrive, e só recorrem à lixeira do provedor quando falta permissão para apagar de vez.

## 1.2.0 — 2026-12-19

Versão estável: sincronização mais segura contra perda de arquivos, assistentes para conectar o Google Drive e o Dropbox com um projeto próprio, motor de sincronização rclone 1.76.1 e uma tela Atividade mais completa. Reúne as versões de teste 1.2.0-beta.1 a 1.2.0-rc.8.

- Arquivos apagados não voltam sozinhos e nada some sem aviso: quando uma sincronização apagaria mais da metade de uma pasta, ou quando todos os arquivos de um lado aparecem alterados de uma vez, o app para e pergunta o que fazer.
- Uma ressincronização sempre espera a sua confirmação e mantém a versão mais nova de cada arquivo; uma sincronização interrompida (pausa, saída, atualização, queda de rede) é retomada na rodada seguinte, sem ressincronizar.
- Pastas que se sobrepõem são recusadas, uma pasta em disco desconectado não é recriada vazia, e envios, downloads e restaurações nunca substituem um arquivo que apareceu durante a operação.
- Lixeira local de 30 dias, com item próprio na barra lateral. Na nuvem, o que é apagado ou substituído fica 30 dias na pasta .brisasync-lixeira; depois disso o app apaga de vez no Google Drive e no OneDrive quando a conta permite, para não ocupar a cota, e no Dropbox e no Nextcloud os arquivos passam para a área de excluídos do provedor.
- Ao conectar o Google Drive, um assistente guia a criação de um projeto OAuth próprio, e no Dropbox dá para usar um app próprio, cada conta com a própria cota. Login do Google e da Microsoft com PKCE.
- Motor de sincronização rclone 1.76.1, exigido pelo OneDrive for Business e pelo SharePoint a partir de 1º de abril de 2027.
- Tela Atividade com filtro por conta, contagens reais, nomes que podem ser copiados, botão Mostrar mais e o motivo real quando uma sincronização para.
- Proxy, limite de banda em cada sentido e regras de ignorar que valem de fato. O app avisa quando há versão nova; no Arch e no rpm ele mostra o comando para atualizar pelo terminal.
- Linux: o .deb e o .rpm usam a biblioteca Ayatana para o ícone da bandeja e instalam no Debian 12 e 13, no Ubuntu 24.04 e no Fedora; o AppImage cria o próprio atalho; a janela mostra o ícone do BrisaSync no Wayland.
- Interface com atalhos Alt+1 a Alt+7, navegação por teclado, melhor contraste, leitor de tela e textos completos em inglês. O relatório de diagnóstico remove senhas, tokens e o nome da pasta pessoal.
- Desde a rc.8: envios pela aba Arquivos reservam a pasta certa no OneDrive e no Dropbox mesmo com maiúsculas diferentes no caminho, e a cota de contas que não informam o espaço usado mostra “uso não informado”.
- Quem instalou uma versão de teste (beta ou rc) pelo .deb: o atualizador do app instala a 1.2.0 normalmente. Ao instalar o .deb à mão, o apt pode avisar que é uma versão anterior (downgrade); pode confirmar, ou usar sudo apt install --allow-downgrades com o arquivo.

## 1.2.0-rc.8 — 2026-12-18

Oitava versão candidata (Release Candidate): correções de uma revisão completa antes da versão estável, com o pacote .deb instalável de novo no Debian e no Ubuntu.

- No Linux, o .deb e o .rpm passam a usar a biblioteca Ayatana para o ícone da bandeja. O .deb da rc.7 pedia um pacote que não existe no Debian 12 e 13 nem no Ubuntu 24.04, e a instalação pelo apt travava.
- Na aba Arquivos, o tamanho de uma pasta mede só aquela pasta, e não a conta inteira.
- Quando o motor de sincronização interrompe uma rodada, a Atividade mostra o motivo real, e falhas passageiras de rede são tentadas de novo.
- Quando todos os arquivos de um dos lados aparecem alterados de uma vez (por exemplo, depois de uma mudança de relógio ou de a pasta ser copiada por cima), a pasta para e pergunta se você confirma as alterações ou prefere ressincronizar. Antes, ela falhava em toda rodada.
- Travas deixadas por uma sincronização interrompida voltam a ser removidas sozinhas, também em pastas com { } no nome e quando a variável RCLONE_CACHE_DIR está definida.
- A barra de progresso não soma mais os bytes das sincronizações anteriores.
- Sair do app durante um envio ou download da aba Arquivos pede confirmação antes.
- Cancelar a conexão de uma conta funciona mesmo antes de o navegador abrir, e a cota de uma conta removida some da tela.
- Contas cuja cota não tem total, como alguns servidores Nextcloud, mostram o espaço usado em vez de “lendo…”.
- A tela Conflitos aberta se atualiza quando uma rodada termina.
- Erros do arquivo de credenciais do Google aparecem traduzidos, e com o app em inglês não sobram trechos em português.
- Na Atividade, nomes de arquivo com “ - ” não são mais cortados, e no Windows os caminhos aparecem relativos à pasta.
- Pastas do OneDrive e do Dropbox cujos caminhos diferem só em maiúsculas e minúsculas são reconhecidas como a mesma pasta.
- No AppImage, o atalho do menu funciona mesmo com % no caminho do arquivo.

## 1.2.0-rc.7 — 2026-12-15

Sétima versão candidata (Release Candidate): motor de sincronização atualizado para o rclone 1.76.1.

- O motor de sincronização passa a ser o rclone 1.76.1, a versão exigida para que as contas do OneDrive for Business e do SharePoint continuem funcionando depois de 1º de abril de 2027, quando a Microsoft desativa o método de acesso usado pelas versões anteriores.
- Correções do motor no tratamento de conflitos, que aparecem na tela Conflitos, e correções de segurança.
- Nas regras de ignorar, um padrão com [!…] passa a significar “qualquer caractere exceto estes”. Se você usa esse padrão, confira as regras da pasta.

## 1.2.0-rc.6 — 2026-12-15

Sexta versão candidata (Release Candidate): assistentes para conectar o Google Drive e o Dropbox com um projeto próprio e melhorias na tela Atividade, com a primeira contribuição externa.

- Ao conectar uma conta do Google Drive, um assistente guia a criação de um projeto OAuth seu, no modo pessoal, importando o arquivo de credenciais ou colando os valores. Cada conta fica com o próprio projeto e a própria cota.
- Ao conectar uma conta do Dropbox, dá para escolher entre o app do BrisaSync e um app seu só para aquela conta, com um guia passo a passo.
- Mensagens mais claras quando o Google recusa a autorização, por exemplo quando a conta não pode usar um projeto em modo pessoal.
- Na tela Atividade, listas longas de arquivos ganham o botão Mostrar mais, que revela os nomes aos poucos, de 8 em 8, em cada grupo (enviados, baixados, apagados). Contribuição de Emerson Comar (#7).
- Na tela Atividade e na Visão geral, as contagens mostram o total real de arquivos da sincronização, mesmo quando passa de 80. Os nomes que não cabem no histórico aparecem como "e mais N não listados".
- Na tela Atividade, só o cabeçalho de cada registro abre e fecha os detalhes: dá para selecionar e copiar os nomes dos arquivos sem fechar a linha, e o teclado e o leitor de tela chegam ao botão Mostrar mais.
- A busca da Atividade encontra os registros pelo texto que aparece na tela, também com o app em inglês.
- Na tela Atividade, um seletor ao lado da busca mostra a atividade de uma conta só, e com todas as contas cada registro traz o nome da conta. Envios e Downloads passam a contar as sincronizações que enviaram ou baixaram arquivos.
- Uma sincronização interrompida pelo app (pausa, pasta editada, atualização) ou pelo motor de sincronização não some mais da Atividade: os arquivos que ela já tinha enviado ou baixado entram no registro da rodada seguinte.
- Na Atividade, os nomes dos arquivos aparecem sem o nome interno da conta na frente.
- No AppImage, o BrisaSync cria o próprio atalho no menu de aplicativos, e a janela mostra o ícone do BrisaSync no Wayland em vez do ícone genérico.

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
