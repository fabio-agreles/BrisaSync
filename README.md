# BrisaSync

[![Latest release](https://img.shields.io/github/v/release/fabio-agreles/BrisaSync?include_prereleases&label=release)](https://github.com/fabio-agreles/BrisaSync/releases/latest)
[![CI](https://github.com/fabio-agreles/BrisaSync/actions/workflows/ci.yml/badge.svg)](https://github.com/fabio-agreles/BrisaSync/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![Linux and Windows](https://img.shields.io/badge/platform-Linux%20%7C%20Windows-informational)

Two-way sync between folders on your computer and **Google Drive**, **OneDrive**, **Dropbox**, or **Nextcloud**, with a clean, focused interface instead of a cluttered control panel. Built with [Tauri 2](https://tauri.app) (Rust + React), with the [rclone bisync](https://rclone.org/bisync/) engine bundled inside every package.

**Website:** [brisasync.com.br](https://brisasync.com.br/) · **English** · [Português](README.pt-BR.md)

![BrisaSync overview in the dark theme](app/docs/previews/en/preview-dark.png)

## Highlights

- **Real two-way sync**: changes made locally and in the cloud travel both ways automatically, not a one-way mirror.
- **One-way backup, per folder**: copy only from the computer to the cloud, or only from the cloud to the computer. What you delete at the source stays in the copy.
- **Four cloud providers** in one place: Google Drive, OneDrive, Dropbox, and Nextcloud, with the option to use your own Google or Dropbox app credentials.
- **Fast cloud change detection**: light polling of the Google Drive, OneDrive, and Dropbox change APIs every 30 seconds (and of the account root on Nextcloud). Only the folder that contains the change runs.
- **Safe by default**:
  - if one side becomes empty while the other is not, sync stops instead of wiping the full side;
  - when a sync would delete more than half of a folder, or more than 500 files (adjustable), the app asks first;
  - resyncing (which would bring back deleted files) only happens after you confirm;
  - replaced or deleted files are kept for 30 days in a trash, on your computer and in your cloud.
- **Preview before syncing**: see what would be uploaded, downloaded and deleted, without touching anything.
- **Previous versions**: restore a version kept in the last 30 days, as a copy.
- **Copy between clouds**: take a file or folder from one account to another, without deleting or replacing anything.
- **Side-by-side conflicts**: compare both versions and pick which one stays.
- **Visual selective sync**: choose which cloud subfolders to sync, without writing filter rules.
- **Cloud file browser** with drag and drop to upload files and folders.
- **Desktop integration**: tray icon with live speed and progress, autostart, native notifications, bandwidth limits, hours, battery and metered network, ignore rules, proxy support, light and dark themes, keyboard shortcuts, and a built-in updater.
- **Portuguese and English**, switched in Settings → General → Language, no restart.
- **No server and no telemetry**: files go straight between your computer and your cloud provider. The only other request is a release check to `api.github.com` (on launch and once a day), which you can turn off in Settings → About.

## Screenshots

| | |
| --- | --- |
| ![Overview](app/docs/previews/en/preview-dashboard.png) | ![Folders](app/docs/previews/en/preview-folders.png) |
| ![Cloud file browser](app/docs/previews/en/preview-files.png) | ![Conflicts side by side](app/docs/previews/en/preview-conflicts.png) |
| ![Trash and previous versions](app/docs/previews/en/preview-trash.png) | ![Settings](app/docs/previews/en/preview-settings.png) |

## Install

Download from [Releases](https://github.com/fabio-agreles/BrisaSync/releases/latest) or from the [website](https://brisasync.com.br/#baixar):

| Package | For |
| --- | --- |
| `BrisaSync_x.y.z_amd64.deb` | Debian, Ubuntu, Mint: `sudo apt install ./*.deb` |
| `BrisaSync-x.y.z-*.x86_64.rpm` | Fedora, RHEL, openSUSE: `sudo dnf install ./*.rpm` |
| `brisasync-*-x86_64.pkg.tar.zst` | Arch, Manjaro, EndeavourOS: `sudo pacman -U ./*.pkg.tar.zst`, or build it with the [`PKGBUILD`](packaging/arch/PKGBUILD) (`makepkg -si`) |
| `BrisaSync_x.y.z_amd64.AppImage` | Any Linux, no install (uses the system WebKitGTK) |
| `BrisaSync-vx.y.z-x86_64.flatpak` | Flatpak (`app.brisasync.BrisaSync`), sandboxed |
| `BrisaSync_x.y.z_x64-setup.exe` | Windows 10/11 (NSIS installer, not code-signed) |

rclone ships inside every package: you don't need to install it separately.

**Updates:** on Windows, `.deb`, and AppImage the app updates itself (Settings → About). For Arch and rpm installs it shows the terminal command to run, and Flatpak links to the release page.

## Privacy and security

- [Privacy policy](PRIVACIDADE.md) (in Portuguese, with an English summary at the end; also on the [website](https://brisasync.com.br/privacidade.html)).
- [Security policy](SECURITY.md): how to report a vulnerability privately (never in a public issue).

## Documentation

- [`CHANGELOG.md`](CHANGELOG.md): release notes (in Portuguese; short English history on the [website](https://brisasync.com.br/#novidades)).
- [`app/README.md`](app/README.md): architecture, running from source, and known limits (in Portuguese).
- [`app/flatpak/README.md`](app/flatpak/README.md): offline Flatpak build and manifest details (in Portuguese).
- [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD): Arch Linux package recipe (repackages the release `.deb`).

## Status

Runs on Linux (Flatpak, `.deb`, `.rpm`, Arch package, AppImage) and Windows. Stable version: **1.2.1**. In testing: **1.3.0-rc.1**; see the [CHANGELOG](CHANGELOG.md) for what it brings.

Known limitations:
- packages are not code-signed, so SmartScreen warns on Windows;
- the AppImage does not bundle WebKitGTK;
- Google Drive accounts connect through a Google Cloud project of your own (the app walks you through creating it when you connect). Since that project is yours and unverified, Google shows an "unverified app" warning during sign-in; files still go straight between your computer and your account.

Found a bug? [Open an issue](https://github.com/fabio-agreles/BrisaSync/issues). License: [MIT](LICENSE).
