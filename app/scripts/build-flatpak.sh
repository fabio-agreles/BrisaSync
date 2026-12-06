#!/usr/bin/env bash
# Build do Flatpak com o projeto OAuth do BrisaSync embutido.
#
# As credenciais (de `.env.oauth`) vão para `flatpak/oauth.env` (0600), que o
# manifesto temporário carrega só durante o `cargo build`; nenhum valor entra
# no manifesto, então o `manifest.json` publicado dentro do Flatpak não os traz.
# Os dois arquivos temporários são apagados ao terminar. O segredo do Google
# ainda fica embutido no binário (extraível dele, por natureza; ver SECURITY.md).
#
# Uso:
#   scripts/build-flatpak.sh            # build + instala + gera o .flatpak
#   scripts/build-flatpak.sh --sem-bundle
set -euo pipefail

raiz="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
manifesto="$raiz/flatpak/app.brisasync.BrisaSync.json"
temporario="$raiz/flatpak/app.brisasync.BrisaSync.build.json"
repo="$raiz/../flatpak-repo"
builddir="$raiz/../builddir"
versao="$(python3 -c 'import json;print(json.load(open("'"$raiz"'/package.json"))["version"])')"
bundle="$raiz/../BrisaSync-$versao-x86_64.flatpak"

limpar() { rm -f "$temporario" "$raiz/flatpak/oauth.env"; }
trap limpar EXIT

# Par do projeto (opcional: sem ele o build sai com o projeto do rclone).
if [[ -f "$raiz/.env.oauth" ]]; then
  # shellcheck disable=SC1091
  set -a; source "$raiz/.env.oauth"; set +a
fi
par_id="${BRISASYNC_GOOGLE_CLIENT_ID:-}"; par_segredo="${BRISASYNC_GOOGLE_CLIENT_SECRET:-}"

python3 "$raiz/scripts/manifesto-flatpak-oauth.py" "$manifesto" "$temporario" "$raiz/flatpak"

if [[ -n "$par_id" && -n "$par_segredo" ]]; then
  echo "build-flatpak: embutindo o projeto OAuth ${par_id:0:14}…"
else
  echo "build-flatpak: sem par do .env.oauth — o app vai usar o projeto do rclone."
fi

rm -rf "$builddir/.flatpak-builder"
flatpak run --user org.flatpak.Builder \
  --force-clean --user --install \
  --install-deps-from=flathub \
  --repo="$repo" \
  "$builddir" "$temporario"

if [[ "${1:-}" != "--sem-bundle" ]]; then
  rm -f "$bundle"
  flatpak build-bundle --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo \
    "$repo" "$bundle" app.brisasync.BrisaSync master
  ls -lh "$bundle"
fi
