#!/usr/bin/env bash
# Corrige o control do .deb gerado pelo Tauri:
#   - remove duplicatas em Depends (o bundler mescla o autodetectado com o configurado);
#   - troca qualquer nome solto da bandeja pela alternativa
#     `libayatana-appindicator3-1 | libappindicator3-1`: `libappindicator3-1` não
#     existe nas distros novas (Ubuntu 24.04+) e `libayatana` sozinho não cobre as
#     antigas. Como a biblioteca é opcional no código, `Recommends` não basta —
#     `dpkg -i`/GDebi não instalam e a bandeja fica sem ícone;
#   - garante no Depends as bibliotecas que o binário usa em runtime: libsecret
#     (cofre de credenciais), fuse3 (montagem do bisync) e xdg-utils (abrir links).
#
# Uso: scripts/fix-deb.sh [caminho/do/arquivo.deb]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
deb="${1:-}"

# Sem argumento, pega o .deb mais recente do bundle — o nome carrega a versão,
# então não dá para fixar `BrisaSync_0.1.0_amd64.deb` aqui.
if [[ -z "$deb" ]]; then
  deb="$(ls -t "$root"/src-tauri/target/release/bundle/deb/*.deb 2>/dev/null | head -1)"
fi

if [[ -z "$deb" || ! -f "$deb" ]]; then
  echo "fix-deb: nenhum .deb em src-tauri/target/release/bundle/deb/ (rode 'npx tauri build --bundles deb')" >&2
  exit 1
fi

# O script troca de pasta (mktemp) mais adiante: um caminho relativo deixaria de
# valer justamente na hora de abrir o .deb.
deb="$(cd "$(dirname "$deb")" && pwd)/$(basename "$deb")"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"

ar x "$deb"
mkdir -p control
tar xzf control.tar.gz -C control

python3 - "$work" <<'PY'
import pathlib, sys

base = pathlib.Path(sys.argv[1]) / "control"
path = base / "control"
lines = path.read_text().splitlines()

# Nomes soltos saem do Depends: `libappindicator3-1` não existe no Ubuntu 24.04+
# e `libayatana-appindicator3-1` sozinho não satisfaz as bases antigas.
OPTIONAL = {"libappindicator3-1", "libayatana-appindicator3-1"}

# O binário linka libsecret em runtime e o motor bisync monta via FUSE; sem eles
# o app abre mas quebra ao guardar credenciais ou montar as pastas. A bandeja
# entra como alternativa: uma das duas serve para o dlopen do libappindicator-sys.
REQUIRED = [
    "libsecret-1-0",
    "fuse3 | fuse",
    "xdg-utils",
    "libayatana-appindicator3-1 | libappindicator3-1",
]


def clean(value, drop_optional):
    deps, seen = [], set()
    for dep in (part.strip() for part in value.split(",")):
        if not dep or dep in seen:
            continue
        if drop_optional and dep in OPTIONAL:
            continue
        seen.add(dep)
        deps.append(dep)
    return deps


def with_required(deps):
    for need in REQUIRED:
        if need not in deps:
            deps.append(need)
    return deps


depends, recommends = [], []
out, emitted = [], set()
for line in lines:
    key = line.split(":", 1)[0] if ":" in line and not line.startswith(" ") else None
    if key == "Depends":
        depends = with_required(clean(line.split(":", 1)[1], drop_optional=True))
        if "Depends" not in emitted and depends:
            emitted.add("Depends")
            out.append("Depends: " + ", ".join(depends))
        continue
    if key == "Recommends":
        # A bandeja vai no Depends como alternativa; um `Recommends` com o mesmo
        # nome só confunde quem lê o control.
        recommends = clean(line.split(":", 1)[1], drop_optional=True)
        if "Recommends" not in emitted and recommends:
            emitted.add("Recommends")
            out.append("Recommends: " + ", ".join(recommends))
        continue
    out.append(line)

if "Depends" not in emitted:
    out.append("Depends: " + ", ".join(with_required(depends)))

path.write_text("\n".join(out) + "\n")

# Mantém o pacote limpo do ambiente de build.
junk = base / "md5sums"
if junk.exists():
    junk.unlink()
PY

tar --owner=0 --group=0 -czf control.tar.gz -C control .
ar rc "$deb.new" debian-binary control.tar.gz data.tar.gz
mv "$deb.new" "$deb"

echo "fix-deb: $deb"
sed -n '/^Depends:/p;/^Recommends:/p' control/control
