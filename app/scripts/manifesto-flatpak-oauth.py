#!/usr/bin/env python3
"""Gera o manifesto de build do Flatpak com as credenciais OAuth fora dele.

Uso: manifesto-flatpak-oauth.py <origem.json> <destino.json> <pasta-oauth-env>

Lê BRISASYNC_{GOOGLE,DROPBOX}_CLIENT_{ID,SECRET} do ambiente e grava
`oauth.env` (modo 0600) em <pasta-oauth-env>, só com os pares completos. O
manifesto de destino ganha `oauth.env` como fonte do módulo `brisasync` e o
cargo passa a rodar depois de carregar esse arquivo; nenhum valor entra no
manifesto (nem no `manifest.json` publicado dentro do Flatpak).
"""
import json
import os
import sys

PARES = (
    ("BRISASYNC_GOOGLE_CLIENT_ID", "BRISASYNC_GOOGLE_CLIENT_SECRET"),
    ("BRISASYNC_DROPBOX_CLIENT_ID", "BRISASYNC_DROPBOX_CLIENT_SECRET"),
)
CARGO = "cargo --offline build"


def main(origem, destino, pasta):
    manifesto = json.load(open(origem))
    linhas = []
    for par in PARES:
        if all(os.environ.get(chave) for chave in par):
            linhas += [f"{chave}='{os.environ[chave]}'\n" for chave in par]
    # O arquivo nasce 0600: não há janela de leitura para outros usuários.
    descritor = os.open(os.path.join(pasta, "oauth.env"), os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    os.fchmod(descritor, 0o600)
    with os.fdopen(descritor, "w") as arquivo:
        arquivo.writelines(linhas)

    for modulo in manifesto["modules"]:
        if isinstance(modulo, dict) and modulo.get("name") == "brisasync":
            modulo["sources"].append({"type": "file", "path": "oauth.env"})
            modulo["build-commands"] = [
                "sh -c 'set -a; [ -f oauth.env ] && . ./oauth.env; set +a; exec " + comando + "'"
                if comando.startswith(CARGO)
                else comando
                for comando in modulo["build-commands"]
            ]
    json.dump(manifesto, open(destino, "w"), indent=2, ensure_ascii=False)


if __name__ == "__main__":
    main(*sys.argv[1:4])
