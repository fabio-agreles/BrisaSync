# Roteiro de teste manual — BrisaSync 1.3.0-rc.1

Os testes automáticos usaram o rclone 1.76.1 com pastas e servidores no próprio computador. Este roteiro cobre o que eles não alcançam: contas de verdade, os pacotes instalados e o Windows. Marque `[x]` quando passar e anote em **Obs.** o que fugir do esperado.

**Testador:** ______  **Data:** ______

## Preparação

- [ ] Usar só pastas de teste: `~/BrisaTeste` no computador e `BrisaTeste` em cada conta. Nada que não possa ser perdido.
- [ ] Numa das máquinas, manter a 1.2.1 instalada com uma pasta de teste já sincronizada, para o bloco 1.
- [ ] Instalar a rc.1 como AppImage, como Flatpak e no Windows. Os blocos **1, 2 e 9** valem para os três; os outros, uma vez, em qualquer um.

## 1. Atualizar da 1.2.1 (AppImage, Flatpak, Windows)

- [ ] **1.1** Abrir a rc.1 por cima da 1.2.1.
  Esperado: contas, pastas, ajustes e regras iguais. A pasta sincroniza sem pedir ressincronização.
  Obs.:
- [ ] **1.2** Apagar um arquivo de teste no computador e sincronizar.
  Esperado: sai da nuvem, conta na Lixeira na nuvem e não volta.
  Obs.:
- [ ] **1.3** Ajustes → Sobre.
  Esperado: versão 1.3.0-rc.1 e rclone 1.76.1.
  Obs.:

## 2. Parar no meio (AppImage, Flatpak, Windows)

- [ ] **2.1** Pôr uns 300 arquivos na pasta de dois sentidos, sincronizar e pausar na metade. Continuar.
  Esperado: tudo termina de subir; nenhum arquivo some do computador nem vai para a Lixeira.
  Obs.:
- [ ] **2.2** O mesmo, mas encerrando o BrisaSync à força (no Windows, pelo Gerenciador de Tarefas), com uma pasta de **backup** cujos arquivos foram alterados.
  Esperado: ao reabrir, o backup termina. Nenhum arquivo do destino fica faltando.
  Obs.:
- [ ] **2.3** Só com uma conta **Nextcloud**: em Ajustes, limitar o envio a `500k`. Pôr um arquivo de 5 a 9 MB na pasta de dois sentidos, sincronizar e pausar no meio do envio. Olhar a pasta pelo site do Nextcloud, antes de continuar.
  Esperado: o arquivo não aparece no site, nem pela metade. Se aparecer menor que o original, anotar o tamanho e **não** continuar: é o limite descrito no `app/README.md`, em "O que a sincronização nos dois sentidos não faz". No fim, tirar o limite e continuar.
  Obs.:

## 3. Backup em um só sentido

- [ ] **3.1** Adicionar pasta → Backup do computador na nuvem. Copiar alguns arquivos e apagar um deles no computador.
  Esperado: o arquivo apagado continua na nuvem.
  Obs.:
- [ ] **3.2** Mudar um arquivo no computador e deixar o backup rodar.
  Esperado: a nuvem recebe a versão nova; a antiga aparece em Arquivos, no relógio ao lado do arquivo (Versões anteriores).
  Obs.:
- [ ] **3.3** Adicionar pasta → Backup da nuvem no computador, e mudar um arquivo pelo site do provedor.
  Esperado: a mudança desce. O que você muda no computador não sobe.
  Obs.:

## 4. Prévia e limite de exclusões

- [ ] **4.1** Numa pasta sincronizada, criar, mudar e apagar um arquivo. Em Pastas, "Ver o que vai mudar".
  Esperado: os três aparecem no lugar certo e nada muda nos dois lados. "Sincronizar agora" faz o que a prévia mostrou.
  Obs.:
- [ ] **4.2** Ajustes → Sincronização: pôr o limite em 100 arquivos. Numa pasta com mais de 250, apagar 110.
  Esperado: o app para, não apaga nada na nuvem e pergunta.
  Obs.:

## 5. Copiar entre duas nuvens (Google Drive e OneDrive)

**Condição para o recurso ficar na 1.3.0.** Se falhar, ele sai e fica para a 1.4.

- [ ] **5.1** Em Arquivos, copiar uma pasta com uns 50 arquivos do Google Drive para o OneDrive, com acentos e espaços nos nomes e um Documento Google dentro.
  Esperado: chega tudo, com os mesmos nomes; o Documento Google vira `.docx`; a conferência do fim não acusa diferença.
  Obs.:
- [ ] **5.2** Repetir a mesma cópia.
  Esperado: nada é duplicado nem substituído. Documentos Google podem aparecer como "não dá para saber se é igual".
  Obs.:
- [ ] **5.3** Fazer o caminho contrário e cancelar no meio.
  Esperado: nenhum arquivo pela metade no destino. Repetir completa o que faltou.
  Obs.:

## 6. Versões anteriores

- [ ] **6.1** Mudar o mesmo arquivo na nuvem três vezes, sincronizando a cada vez. Em Arquivos, abrir as versões dele pelo relógio.
  Esperado: as três versões antigas aparecem, com data. "Restaurar como cópia" cria outro arquivo e não troca o atual.
  Obs.:
- [ ] **6.2** O mesmo, mudando no computador, em dois dias diferentes, no Google Drive e no OneDrive.
  Esperado: na nuvem aparece uma versão por dia, e restaurar funciona. Depois das 21h, o dia pode aparecer como o seguinte.
  Obs.:
- [ ] **6.3** "Escolher onde pôr", em outra pasta do computador.
  Esperado: o arquivo vai para lá, e a versão continua guardada.
  Obs.:

## 7. Exportar e importar

- [ ] **7.1** Exportar e abrir o arquivo num editor de texto.
  Esperado: nenhuma senha, token ou chave de conta.
  Obs.:
- [ ] **7.2** Importar em outro computador, com as contas já conectadas. De preferência, de Linux para Windows.
  Esperado: a tela mostra o que muda antes de aceitar. As pastas entram desativadas.
  Obs.:

## 8. Horário, bateria e rede

- [ ] **8.1** "Só neste horário" com um período que já passou. Mudar um arquivo.
  Esperado: a pasta mostra que espera o horário. "Sincronizar agora" funciona mesmo assim.
  Obs.:
- [ ] **8.2** Num notebook fora da tomada, com o limite de bateria acima da carga atual.
  Esperado: espera, e sincroniza ao ligar na tomada.
  Obs.:
- [ ] **8.3** Marcar a rede como limitada no sistema (ou usar o celular como internet), com "Esperar em rede limitada".
  Esperado: espera, e sincroniza ao trocar de rede. No Flatpak, conferir com atenção: não foi testado.
  Obs.:

## 9. Telas (AppImage, Flatpak, Windows)

- [ ] **9.1** Passar por todas as abas e por Ajustes, em português e em inglês, com a janela pequena e grande.
  Esperado: nada cortado, e a rolagem acontece só no conteúdo; a barra lateral fica parada.
  Obs.:
- [ ] **9.2** Conectar uma conta do Google do zero, seguindo o assistente.
  Esperado: dá para concluir sem procurar ajuda fora do app.
  Obs.:
- [ ] **9.3** Abrir as janelas de exportar, importar e escolher pasta.
  Esperado: a janela do sistema abre, inclusive no Flatpak.
  Obs.:

## Limites conhecidos, que não são falhas deste roteiro

- Salvar um arquivo num lado enquanto a mesma rodada está trazendo outra versão dele do outro lado pode perder o que acabou de ser salvo. É do rclone e já era assim na 1.2.1.
- Um conflito novo em cima de outro ainda não resolvido pode perder a versão antiga da nuvem.
- A lixeira da nuvem guarda uma versão de cada arquivo por dia.

Mais detalhes em `app/README.md`.
