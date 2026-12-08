# BrisaSync

Two-way sync between folders on this computer and **Google Drive**, **OneDrive**, **Dropbox**, or **Nextcloud** — with a clean, focused interface instead of a cluttered control panel. Built with [Tauri 2](https://tauri.app) (Rust + React), with the [rclone bisync](https://rclone.org/bisync/) engine bundled inside every package.

**English** · [Português](README.pt-BR.md)

![BrisaSync in the dark theme](app/docs/previews/preview-dark.png)

## What it does

- **Real bisync**: changes made locally and in the cloud travel both ways automatically — not a one-way mirror.
- **Four cloud providers**: connect **Google Drive**, **OneDrive**, **Dropbox**, and **Nextcloud** accounts in one place, with support for your own Google OAuth credentials.
- **Fast cloud change detection**: lightweight polling of the Google Drive, OneDrive, and Dropbox change APIs every 30 seconds (and of the account root listing on Nextcloud), avoiding heavy full scans when nothing changed. On Drive, OneDrive, and Dropbox, only the synced folder that contains the change runs: a new file elsewhere in the account doesn't wake every folder. Local edits made in the middle of a long sync go up right after it finishes.
- **Visual selective sync**: choose which cloud subfolders to sync or ignore per profile without editing filter rules by hand.
- **Drag-and-drop cloud browser**: browse remote folders, download individual files, or drag and drop multiple files and folders to upload.
- **Side-by-side conflict resolution**: compare conflicting versions and pick which one stays, then resume syncing immediately.
- **Safety brake**: if one side becomes empty while the other is not, sync is blocked instead of wiping the full side.
- **Folders that can't be synced**: the root (`/` or `C:\`), your whole home folder, the app's own data folder, and rclone's config and cache folders (or any folder containing or inside them) are refused as the local folder. If a local folder that had already synced disappears (for example an unplugged disk), the app reports it and downloads nothing.
- **Proxy support**: set an `http://` or `https://` proxy in Settings → Sync → Network, or leave it empty to use the system one (`HTTP_PROXY`). It applies to syncing, cloud change checks, sign-in, and updates; the diagnostics report hides its password.
- **Desktop integration**: system tray with live speed and progress, autostart, native notifications, bandwidth limits, ignore rules, light/dark theme, built-in updater, and a secret-free diagnostics report.
- **Portuguese and English**, switched in Settings → General → Language (no restart), with zero telemetry. Besides direct traffic to your cloud provider, the app only asks `api.github.com` for the latest release (on launch and once a day, carrying no files or account data) and downloads the update from GitHub when you choose to install it. The automatic check can be turned off in Settings → About → "Check for updates automatically".
- **Optional Pix donations** in Settings, for anyone who wants to support the project (QR code and copy-and-paste code). No feature depends on it.

## Install

Download from [Releases](https://github.com/fabio-agreles/BrisaSync/releases/latest):

| Package | For |
| --- | --- |
| `BrisaSync_x.y.z_amd64.deb` | Debian, Ubuntu, Mint — `sudo apt install ./*.deb` |
| `BrisaSync-x.y.z-*.x86_64.rpm` | Fedora, RHEL, openSUSE — `sudo dnf install ./*.rpm` |
| `brisasync-*-x86_64.pkg.tar.zst` | Arch, Manjaro, EndeavourOS — `sudo pacman -U ./*.pkg.tar.zst`, or build it yourself with the [`PKGBUILD`](packaging/arch/PKGBUILD) (`makepkg -si`) |
| `BrisaSync_x.y.z_amd64.AppImage` | Any Linux, no install (uses the system WebKitGTK) |
| `BrisaSync-vx.y.z-x86_64.flatpak` | Flatpak (`app.brisasync.BrisaSync`), sandboxed |
| `BrisaSync_x.y.z_x64-setup.exe` | Windows 10/11 (NSIS installer, not code-signed) |

rclone ships inside every package: you don't need to install it separately.

## Documentation

- [`app/README.md`](app/README.md) — architecture, running from source, speed decisions, and known limits.
- [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD) — Arch Linux package recipe (repackages the release `.deb`; rclone included).
- [`app/flatpak/README.md`](app/flatpak/README.md) — offline Flatpak build and Flathub manifest details.
- [`PRIVACIDADE.md`](PRIVACIDADE.md) — privacy policy (English summary at the end).
- [`SECURITY.md`](SECURITY.md) — how to report a vulnerability (never in a public issue) and what to expect.

## Status

Runs on Linux (Flatpak, `.deb`, `.rpm`, Arch package, AppImage) and Windows. Current version: **1.2.0-rc.5** (release candidate). Known limitations: packages are not code-signed (SmartScreen warns on Windows), the AppImage does not bundle WebKitGTK, and the default Google OAuth project is unverified (capped at 100 accounts — you can use your own Google Cloud credentials in Settings → Advanced).

License: [MIT](LICENSE).
