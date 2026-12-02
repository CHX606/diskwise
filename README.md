<div align="center">

<img src="assets/icon.png" width="96" alt="diskwise icon">

# diskwise

**See what fills your disk, then clean it up safely.**<br>
A fast, free and open-source disk usage analyzer and cleaner for macOS, Windows and Linux.

[![Download for macOS](https://img.shields.io/badge/Download-macOS-1f2329?style=for-the-badge&logo=apple&logoColor=white)](../../releases/latest)
[![Download for Windows](https://img.shields.io/badge/Download-Windows-1f2329?style=for-the-badge&logo=windows&logoColor=white)](../../releases/latest)
[![Download for Linux](https://img.shields.io/badge/Download-Linux-1f2329?style=for-the-badge&logo=linux&logoColor=white)](../../releases/latest)

[![CI](https://github.com/beanzermany-lang/diskwise/actions/workflows/ci.yml/badge.svg)](https://github.com/beanzermany-lang/diskwise/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

<img src="docs/media/demo.gif" width="860" alt="diskwise scanning a home folder, drilling into the treemap and moving caches to the Trash">

</div>

## What it does

- **Maps your disk in seconds.** A parallel Rust scanner reads a home folder with hundreds of thousands of files in seconds and draws it as an interactive treemap. Double-click to open a folder, Backspace to go back.
- **Colours by file type.** Videos, archives, images, documents, code and apps each get their own colour, and folders are tinted by what fills them, so a 40 GB folder of screen recordings is obvious at a glance.
- **Cleans junk you don't need.** App and browser caches, Xcode DerivedData, npm/pip/Cargo/Homebrew/Gradle caches, `node_modules` of projects you haven't touched in a month, old downloads and large files you haven't opened in 90 days.
- **Finds duplicates.** Compares sizes, then the start and end of each file, then the full BLAKE3 hash, and always keeps one copy.
- **Shows you everything first.** Nothing is removed until you've seen the exact list of paths and the total, and removed items go to the Trash.

| Explore | Clean up | Duplicates |
| --- | --- | --- |
| <img src="docs/media/explore-light.png" alt="Treemap of a home folder"> | <img src="docs/media/clean.png" alt="Clean up screen with caches and stale node_modules"> | <img src="docs/media/duplicates.png" alt="Duplicate files grouped, oldest copy kept"> |

## Safety first

diskwise is built to remove things, so it is built to be hard to misuse.

- **Scanning only reads.** Browsing the treemap never changes a file.
- **Nothing is deleted permanently.** Every removal goes to the macOS Trash, Windows Recycle Bin or freedesktop Trash, so you can put it back. diskwise doesn't even empty the Trash for you.
- **You review every removal.** A dialog lists each path and the total size before anything moves. A **dry run** switch writes the log without touching files.
- **A hard denylist in Rust** ([`safety.rs`](src-tauri/src/safety.rs)) refuses, whatever the UI asks:
  - disk roots, mounted drives, your home folder and any folder that contains it
  - system folders: `/System`, `/usr`, `/bin`, `/etc`, `C:\Windows`, `C:\Program Files` and more. If `/bin` is a link to `/usr/bin`, both are blocked.
  - credentials: `~/.ssh`, `~/.gnupg`, keychains, `~/.aws`, `~/.kube` and more
  - app data (`~/Library`, `~/.config`, `%APPDATA%` and so on), except inside cache folders
- **Paths are checked on the Rust side**: parent links are resolved, `..` is refused, and a symlink is removed as a link, never followed.
- **Every action is logged** to a JSON-lines journal you can open from the History tab.
- **Caches are pre-selected. Your files never are.** Large files and old downloads are listed for you to pick one by one.

The safety rules have their own test suite (`cargo test safety cleaner`). It runs on temporary folders with a fake Trash and never touches real data.

## How it compares

|  | diskwise | DaisyDisk | WizTree | ncdu | dust |
| --- | --- | --- | --- | --- | --- |
| Price | Free | Paid, one-time | Free for personal use | Free | Free |
| Open source | Yes (MIT) | No | No | Yes (MIT) | Yes (Apache-2.0) |
| Platforms | macOS, Windows, Linux | macOS | Windows | Linux, macOS, BSD | All |
| Interface | Desktop app, treemap | Desktop app, sunburst | Desktop app, treemap | Terminal | Terminal |
| Removal | To the Trash, after review | Manual | Manual | Permanent delete | None |
| Cache and junk rules | Yes, community-editable | No | No | No | No |
| Duplicate finder | By content (BLAKE3) | No | By name, size and date | No | No |

WizTree reads the NTFS master file table directly, which is faster than any directory walk on Windows. If you only need raw speed on one NTFS drive, it's hard to beat. diskwise is for people who want one tool on every OS that also cleans safely.

## Install

Download the installer for your system from the [latest release](../../releases/latest).

| System | File |
| --- | --- |
| macOS (Apple Silicon) | `diskwise_*_aarch64.dmg` |
| macOS (Intel) | `diskwise_*_x64.dmg` |
| Windows 10/11 | `diskwise_*_x64-setup.exe` or `.msi` |
| Linux | `.AppImage`, `.deb` or `.rpm` |

> **macOS:** builds are not notarized yet. If macOS says the app is damaged, run `xattr -cr /Applications/diskwise.app` once.
> To see folders like Mail or Messages, give diskwise *Full Disk Access* in System Settings → Privacy & Security.
>
> **Windows:** SmartScreen may warn about an unknown publisher. Choose *More info → Run anyway*.

## Build from source

You need [Rust](https://rustup.rs) (stable), Node.js 20+ and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS. On Debian/Ubuntu:

```sh
sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libxdo-dev
```

Then:

```sh
git clone https://github.com/beanzermany-lang/diskwise.git
cd diskwise
npm install
npm run tauri dev       # run the app with hot reload
npm run tauri build     # build an installer for your OS
```

Useful commands:

```sh
npm run dev                                  # UI only, in the browser, with sample data
npm run check                                # type-check the Svelte/TypeScript UI
cd src-tauri && cargo test                   # all Rust tests, including safety
cd src-tauri && cargo clippy --all-targets -- -D warnings
```

### How it's built

- **Rust** ([`src-tauri/src`](src-tauri/src)): a parallel scanner with `rayon` that never follows symlinks, measures on-disk size and counts hard links once. The full tree stays in Rust, and the UI asks for small, pruned views, so the treemap stays smooth with millions of files.
- **Svelte 5 + TypeScript** ([`src`](src)): the treemap is drawn on a canvas with `d3-hierarchy`.
- **Tauri 2** joins the two and uses the system webview, so the app stays small: the Linux `.deb` is about 3 MB.

More in [`docs/PLAN.md`](docs/PLAN.md) and [`docs/DECISIONS.md`](docs/DECISIONS.md).

## Add a cleanup rule

Cleanup rules are data, not code. They live in [`src-tauri/rules/cleanup.toml`](src-tauri/rules/cleanup.toml):

```toml
[[rule]]
id = "dev.gradle-cache"
name = "Gradle caches"
category = "Developer"
description = "Downloaded dependencies and build caches. Gradle re-creates them."
risk = "safe"            # safe = pre-selected, review = the user's own files
mode = "contents"        # every item inside the folder
paths = ["~/.gradle/caches"]
```

Run `cargo test` to validate it, then open a pull request. Rules can only *suggest* paths: every item is still checked by the safety guard. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Roadmap

- Compare two scans to see what grew
- Incremental re-scan after cleaning
- More rules: Android SDK, Unity, JetBrains, Steam shader caches
- Command-line companion (`diskwise scan ~ --json`)
- Signed and notarized builds, auto-update
- Translations

Ideas and votes are welcome in [Discussions](../../discussions).

## License

[MIT](LICENSE) © diskwise contributors
