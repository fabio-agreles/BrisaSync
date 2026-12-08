import { describe, expect, it } from "vitest";
import { PACKAGES, PKGBUILD_URL, RELEASE_BASE, VERSION, archVersion, formatSize, rpmVersion } from "./release";

describe("release", () => {
  it("converte a versão para o formato rpm", () => {
    expect(rpmVersion("1.2.0-rc.5")).toBe("1.2.0-0.rc.5");
    // Versão estável: o rpm do Tauri sai com release 1 (BrisaSync-1.2.0-1.x86_64.rpm).
    expect(rpmVersion("1.2.0")).toBe("1.2.0-1");
  });
  it("formata tamanhos por idioma", () => {
    expect(formatSize(34.2, "pt")).toBe("34,2 MB");
    expect(formatSize(34.2, "en")).toBe("34.2 MB");
  });
  it("lista os pacotes na ordem esperada", () => {
    expect(VERSION).toBe("1.2.0-rc.5");
    expect(PACKAGES.map((p) => p.id)).toEqual(["exe", "deb", "rpm", "arch", "flatpak", "appimage"]);
  });
  it("usa os nomes de arquivo reais do release", () => {
    const f = (id: string) => PACKAGES.find((p) => p.id === id)!.file;
    expect(f("exe")).toBe("BrisaSync_1.2.0-rc.5_x64-setup.exe");
    expect(f("deb")).toBe("BrisaSync_1.2.0-rc.5_amd64.deb");
    expect(f("rpm")).toBe("BrisaSync-1.2.0-0.rc.5.x86_64.rpm");
    expect(f("flatpak")).toBe("BrisaSync-v1.2.0-rc.5-x86_64.flatpak");
    expect(f("appimage")).toBe("BrisaSync_1.2.0-rc.5_amd64.AppImage");
  });
  it("archVersion converte a versão para o pkgver do PKGBUILD", () => {
    expect(archVersion("1.2.0-rc.5")).toBe("1.2.0rc5");
    expect(archVersion("1.2.0")).toBe("1.2.0");
    expect(archVersion("1.3.0-rc.32")).toBe("1.3.0rc32");
  });
  it("arch aponta para o pacote pré-construído e usa pacman -U", () => {
    const arch = PACKAGES.find((p) => p.id === "arch")!;
    expect(arch.file).toBe("brisasync-1.2.0rc5-1-x86_64.pkg.tar.zst");
    expect(arch.href).toBe("https://github.com/fabio-agreles/BrisaSync/releases/download/v1.2.0-rc.5/brisasync-1.2.0rc5-1-x86_64.pkg.tar.zst");
    expect(arch.href.endsWith(".pkg.tar.zst")).toBe(true);
    expect(arch.cmd).toBe("cd ~/Downloads && sudo pacman -U ./brisasync-1.2.0rc5-1-x86_64.pkg.tar.zst");
    expect(arch.cmd).not.toContain("makepkg");
  });
  it("PKGBUILD_URL fica como link secundário", () => {
    expect(PKGBUILD_URL).toBe("https://github.com/fabio-agreles/BrisaSync/blob/main/packaging/arch/PKGBUILD");
  });
  it("todos os href começam por RELEASE_BASE", () => {
    for (const p of PACKAGES) expect(p.href.startsWith(RELEASE_BASE)).toBe(true);
  });
  it("tamanhos e comando do exe", () => {
    expect(PACKAGES.map((p) => p.sizeMB)).toEqual([23.7, 34.3, 34.3, 32.6, 24.2, 109.2]);
    expect(PACKAGES[0].cmd).toBeNull();
  });
  it("nenhum campo contém beta", () => {
    expect(JSON.stringify(PACKAGES).toLowerCase()).not.toContain("beta");
  });
});
