# Site BrisaSync: design do Replit (Revamp) com os pacotes da 1.2.0-rc.1

Aprovado em 2026-12-05.

## Intenção
Publicar o site no design do modelo feito no Replit (app "BrisaSync Revamp"), com os pacotes da versão 1.2.0-rc.1.

## Objetivos
- Site em português e inglês, com seletor de idioma.
- Pacotes da rc.1: Windows (.exe), .deb, .rpm, Arch (PKGBUILD + makepkg), Flatpak, AppImage.
- Aviso de versão candidata no lugar do aviso de beta; seção "Novidades da 1.2.0-rc.1".

## Não objetivos
- Alterar o app do Replit.
- Fazer commit (o usuário revisa antes).

## Abordagens consideradas
1. Tradução dentro do app React (dicionário PT/EN + seletor). **Escolhida.**
2. Duas páginas separadas (/ e /en/): duplica código.
3. Copiar o visual para o HTML estático: perde as animações do modelo.

## Decisões
- Código do Revamp copiado para `site/` no repositório.
- Versão em uma constante única (1.2.0-rc.1); nomes de arquivo derivados dela, inclusive o .rpm (`BrisaSync-1.2.0-0.rc.1.x86_64.rpm`).
- Tamanhos e textos em inglês reaproveitados do `docs/index.html` atual.
- Build estático gerado em `docs/`, preservando `CNAME`, `.nojekyll`, imagens, privacidade e guias OAuth (inglês só onde já existir).
- Verificação: abrir o build, conferir os links de download contra os arquivos do release e testar a troca de idioma.
