# gdown-click

**English** · [Português](README.pt-BR.md)

A native-feeling desktop app built with **Tauri v2 + Rust + React** for downloading Google Drive folders and files with [gdown](https://github.com/wkentaro/gdown). No background Python HTTP server is needed — the Rust core manages the download queue, process durability, cookies, and browser extension bridge inside a single `.app` bundle.

- **Paste a public link (`⌘V` / `⌘N`)** → choose a folder via native `NSOpenPanel` → download (`--no-cookies`).
- **Private folder** → click the **gdown-click** icon in Brave/Chrome: the browser extension sends the link **and your session cookies** through the Rust Native Messaging Host directly to the app.
- **Live transfer metrics per job**: total size, downloaded size, remaining size, file counter (`X/Y files`), %, speed, and ETA — with **Pause / Resume / Restart / Cancel / Reveal in Finder**.
- **Minimizable bottom "Show Log" console**: unified real-time stream across all jobs/processes with process filtering, drag-to-resize, copy, and clear, plus per-job raw log viewer.
- **macOS integration**: translucent sidebar (`window-vibrancy`), unified overlay titlebar, automatic Light/Dark mode, Menu Bar / System Tray status icon, native menus (`⌘N`, `⌘,`, `⌘⇧V`), and right-click context menus.
- **Bilingual UI**: English and Portuguese (`EN` / `PT-BR`).

The Chromium extension (`extension/`) is **optional**: it is only needed to forward private Drive links + session cookies with a single click.

![gdown-click main window](docs/screenshot-en.png)

*Live queue with size / downloaded / remaining, speed and ETA per job, a unified log console, and
Menu Bar status. The screenshot uses fictional demo data.*

---

## Requirements

- **macOS 11+** (Apple Silicon or Intel). The Rust core (`crates/gdown-core` + `crates/gdown-click-host`) and Tauri v2 frontend are also structured for Windows and Linux builds.
- **No Python needed.** The `.app` embeds a standalone CPython runtime (`Contents/Resources/python`) plus the `gdown` wheels, and provisions its own virtualenv on first launch — offline.
- **For building from source**: Rust (`rustup` / `cargo`), Node.js 20+, and Xcode Command Line Tools.

---

## Install

### Standalone DMG (self-contained)

Drag **gdown-click.app** to `/Applications`. Nothing else to run: on first launch the app

1. creates `~/.local/share/gdown-click/venv` from the Python runtime **inside the bundle**,
2. installs `gdown` from the bundled wheels (no network needed; falls back to PyPI only if the wheels are missing),
3. registers the Native Messaging Host for Brave/Chrome under `~/Library/Application Support/…/NativeMessagingHosts/`,
4. and asks for the macOS permissions it needs (notifications + browser data).

Progress is shown in a window that only appears on that first run; **Settings → Advanced → Reinstall gdown** repeats it any time (it recreates the venv from the bundle). Moving the app to another folder makes the next launch rebuild the venv automatically, since the interpreter path lives inside the bundle.

The DMG is **ad-hoc signed, not notarized**: on another Mac, right-click → **Open** on first launch.

### Build & Install from Source

```bash
./install.sh
```

This script checks the `gdown` venv (the app provisions it), builds `gdown-click.app` (with `gdown-click-host` and the Python runtime embedded), installs it at `~/Applications/gdown-click.app`, registers the Native Messaging Host (`com.lulamov.gdownhost`) for Brave and Google Chrome, and writes default settings to `~/.config/gdown-click/config.json` (preserving any existing config).

To load the browser extension in `brave://extensions` or `chrome://extensions`:
1. Enable **Developer mode**.
2. Click **Load unpacked** → select the `extension/` directory.
3. Confirm the extension ID is `khhjlgempgpjlegjiinfjnodkknjodcd`.

### Build Standalone DMG

```bash
./scripts/build-dmg.sh
# → dist/gdown-click-3.1.0.dmg
```

`scripts/fetch-runtime.sh` (called by the DMG/app build) downloads the standalone CPython
(`PY_VERSION`/`PBS_TAG`) and the `gdown` wheels (`GDOWN_VERSION`) into `vendor/`; both are
embedded into the bundle and are **not** versioned in git.

### Build Extension Packages

```bash
./scripts/build-extension.sh
```

Outputs `dist/gdown-click-extension-<version>.zip` (Chrome Web Store) and `dist/gdown-click-extension-<version>-dev.zip` (local unpacked).

---

## Durability

| Event | What happens to active downloads |
| :--- | :--- |
| Minimize or close to background | Downloads continue normally; progress is visible in the Menu Bar tray icon. |
| Quit the app (`⌘Q`) | The app exits cleanly **without killing running `gdown` processes**, which keep writing directly to `~/.config/gdown-click/logs/<id>.log`. |
| Reopen the app | `gdown-core` **re-adopts** any live `gdown` PID + log file automatically; Pause / Resume / Cancel continue working seamlessly. |
| Network drop or `gdown` crash | Automatically retries up to `tries` times (waiting `wait_secs`), or resumes on next launch with `--continue` when `auto_resume` is enabled. |

---

## macOS permissions

Downloading with your Google session means reading the cookie database inside another app's
data folder (`~/Library/Application Support/BraveSoftware/…`). macOS gates that with TCC and
gdown reports the block as the misleading `could not find brave cookies database`.

**Settings → Permissions** shows what the app can actually read and opens the right System
Settings pane. The same panel appears automatically on first launch (one-time setup, stored in
`config.json` as `onboarded`), so a fresh install can grant both permissions before the first
download:

- **Full Disk Access** — the most reliable fix. Drag `gdown-click.app` into the list
  (**Show app in Finder** is right there), allow it, then reopen the app.
- **App Data** — on macOS 14+ the same read may raise *“gdown-click would like to access data
  from other apps”*. Choose **Allow**; the app ships `NSAppDataUsageDescription` so the dialog
  explains why.
- **Notifications** — request the permission and send a test notification from this tab.
  Finished and failed downloads then post a banner (toggle in Settings → Downloads).

No permission at all? Click the gdown-click button in Brave/Chrome instead: the extension
sends fresh session cookies through the native host, so private folders download without
Full Disk Access.

---

## Configuration & Storage

All runtime files live under `~/.config/gdown-click/` (override with `GDOWN_CLICK_HOME`):

- `config.json`: default destination, retries (`tries`, `wait_secs`, `timeout`), custom `gdown_path`, local bridge `port` (default `8765`), `focus_on_request`, `auto_resume`, `cookies_from_browser`, `notifications`.
- `jobs.json`: persisted download queue and history.
- `logs/<job-id>.log`: raw `gdown` output per job.
- `cookies/<job-id>.txt`: per-job Netscape cookies (`0600` permissions on Unix, deleted when the job is removed). Public links always run with `--no-cookies`.

---

## Architecture

```text
crates/gdown-core/        Multiplatform Rust core: sequential job queue, detached process-group
                          spawning, orphan PID re-adoption, tqdm/byte parser, unified log buffer,
                          Netscape cookie writer, and atomic JSON persistence.
crates/gdown-click-host/  Rust Chrome Native Messaging Host (4-byte LE JSON over stdio): wakes
                          gdown-click.app if closed and forwards extension requests to 127.0.0.1:8765.
src-tauri/                Tauri v2 shell: macOS window vibrancy, native menus & shortcuts, System Tray,
                          commands (native NSOpenPanel dialog & Finder reveal), and embedded axum bridge.
src/                      React + TypeScript + Tailwind CSS v4 frontend following Apple macOS HIG.
extension/                Manifest V3 Chromium extension (sends Drive URL + tab title + session cookies).
```

---

## Development & Tests

```bash
npm run tauri dev          # live development window
npm run build              # TypeScript check + Vite frontend bundle
cargo test --workspace     # unit, protocol, bridge, and fake_gdown integration tests
```

---

## License

MIT — see [LICENSE](LICENSE).
