export const VERSION = "1.2.0-rc.5";

/** Versão candidata (RC): o site mostra o selo e o aviso de pré-lançamento. */
export const IS_RC = VERSION.includes("-rc.");

export const RELEASE_BASE = `https://github.com/fabio-agreles/BrisaSync/releases/download/v${VERSION}/`;

export const PKGBUILD_URL = "https://github.com/fabio-agreles/BrisaSync/blob/main/packaging/arch/PKGBUILD";

/**
 * Versão e release do rpm, como no nome do arquivo publicado.
 * Pré-lançamento: "1.2.0-rc.1" -> "1.2.0-0.rc.1" (o `release.yml` gera o rpm com
 * release "0.rc.1"). Estável: "1.2.0" -> "1.2.0-1" (o release padrão do Tauri).
 */
export function rpmVersion(v: string): string {
  const i = v.indexOf("-");
  return i === -1 ? `${v}-1` : `${v.slice(0, i)}-0.${v.slice(i + 1)}`;
}

/** "1.2.0-rc.1" -> "1.2.0rc1" (pkgver do PKGBUILD: sem hífen, sem ponto depois do rc). */
export function archVersion(v: string): string {
  return v.replace("-", "").replace(/(rc)\./, "$1");
}

export function formatSize(mb: number, lang: "pt" | "en"): string {
  const n = mb.toFixed(1);
  return `${lang === "pt" ? n.replace(".", ",") : n} MB`;
}

export type Pkg = {
  id: "exe" | "deb" | "rpm" | "arch" | "flatpak" | "appimage";
  os: "windows" | "linux";
  file: string;
  href: string;
  sizeMB: number;
  cmd: string | null;
};

const exe = `BrisaSync_${VERSION}_x64-setup.exe`;
const deb = `BrisaSync_${VERSION}_amd64.deb`;
const rpm = `BrisaSync-${rpmVersion(VERSION)}.x86_64.rpm`;
const arch = `brisasync-${archVersion(VERSION)}-1-x86_64.pkg.tar.zst`;
const flatpak = `BrisaSync-v${VERSION}-x86_64.flatpak`;
const appimage = `BrisaSync_${VERSION}_amd64.AppImage`;

export const PACKAGES: Pkg[] = [
  { id: "exe", os: "windows", file: exe, href: RELEASE_BASE + exe, sizeMB: 23.6, cmd: null },
  { id: "deb", os: "linux", file: deb, href: RELEASE_BASE + deb, sizeMB: 34.2, cmd: `cd ~/Downloads && sudo apt install ./${deb}` },
  { id: "rpm", os: "linux", file: rpm, href: RELEASE_BASE + rpm, sizeMB: 34.3, cmd: `cd ~/Downloads && sudo dnf install ./${rpm}` },
  { id: "arch", os: "linux", file: arch, href: RELEASE_BASE + arch, sizeMB: 32.6, cmd: `cd ~/Downloads && sudo pacman -U ./${arch}` },
  { id: "flatpak", os: "linux", file: flatpak, href: RELEASE_BASE + flatpak, sizeMB: 24.0, cmd: `cd ~/Downloads && flatpak install ${flatpak}` },
  {
    id: "appimage",
    os: "linux",
    file: appimage,
    href: RELEASE_BASE + appimage,
    sizeMB: 109.2,
    cmd: `cd ~/Downloads && chmod +x ${appimage} && ./${appimage}`,
  },
];
