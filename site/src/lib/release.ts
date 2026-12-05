export const VERSION = "1.2.0-rc.1";

export const RELEASE_BASE = `https://github.com/fabio-agreles/BrisaSync/releases/download/v${VERSION}/`;

const PKGBUILD_URL = "https://github.com/fabio-agreles/BrisaSync/blob/main/packaging/arch/PKGBUILD";
const PKGBUILD_RAW = "https://raw.githubusercontent.com/fabio-agreles/BrisaSync/main/packaging/arch/PKGBUILD";

/** "1.2.0-rc.1" -> "1.2.0-0.rc.1" (pré-lançamento no formato rpm). */
export function rpmVersion(v: string): string {
  const i = v.indexOf("-");
  return i === -1 ? v : `${v.slice(0, i)}-0.${v.slice(i + 1)}`;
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
const flatpak = `BrisaSync-v${VERSION}-x86_64.flatpak`;
const appimage = `BrisaSync_${VERSION}_amd64.AppImage`;

export const PACKAGES: Pkg[] = [
  { id: "exe", os: "windows", file: exe, href: RELEASE_BASE + exe, sizeMB: 23.6, cmd: null },
  { id: "deb", os: "linux", file: deb, href: RELEASE_BASE + deb, sizeMB: 34.2, cmd: `cd ~/Downloads && sudo apt install ./${deb}` },
  { id: "rpm", os: "linux", file: rpm, href: RELEASE_BASE + rpm, sizeMB: 34.2, cmd: `cd ~/Downloads && sudo dnf install ./${rpm}` },
  {
    id: "arch",
    os: "linux",
    file: "PKGBUILD",
    href: PKGBUILD_URL,
    sizeMB: 26.5,
    cmd: `mkdir -p ~/brisasync-arch && cd ~/brisasync-arch && curl -LO ${PKGBUILD_RAW} && makepkg -si`,
  },
  { id: "flatpak", os: "linux", file: flatpak, href: RELEASE_BASE + flatpak, sizeMB: 24.1, cmd: `cd ~/Downloads && flatpak install ${flatpak}` },
  {
    id: "appimage",
    os: "linux",
    file: appimage,
    href: RELEASE_BASE + appimage,
    sizeMB: 109.1,
    cmd: `cd ~/Downloads && chmod +x ${appimage} && ./${appimage}`,
  },
];
