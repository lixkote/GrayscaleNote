<p align="left">
    <img alt="GrayscaleNote" src="https://raw.githubusercontent.com/lixkote/GrayscaleNote/refs/heads/main/banner.png">
</p>

Lightweight desktop note taking app for **Windows 7 / 8.1 / 10 / 11** and **Linux**, synced with the
**ColorNote** cloud (the same Google account you use in ColorNote on your android), with
**floating sticky-note windows**.

Written in Rust + FLTK: one small native executable, no embedded cef engine turd like el*ctron

## Features

- Notes list in ColorNote style: color-tinted rows, **Notes / Archive / Trash** tabs,
  search, filter by color, sort by modified / created / title / color
- Text notes and **checklists** (`[ ]` / `[V]` lines, same format as ColorNote)
- All 9 ColorNote colors
- Every note opens as a **floating sticky window**: borderless, drag by the header,
  resize from the corner, **always-on-top** pin, hidden from the taskbar.
  Open stickies come back where you left them after restart.
- **Two-way sync with ColorNote**: pull, push, conflict handling (both versions are kept,
  the local one as "… (conflict)"), archive/trash/delete propagate
- Works offline; changes are uploaded on the next sync (auto sync after edits and every
  5 / 15 / 60 min, or F5)
- Optional start with the system

## Signing in

Menu → **Connect to ColorNote…** → **Sign in with Google**.
Your browser opens Google's sign-in. When it finishes, the browser asks to open
GrayscaleNote (the app registers a handler for ColorNote's redirect address) and you are
signed in. If your browser does not hand it over, copy the final address
(`com.googleusercontent.apps.908669027715:/sync_activity?...code=...`) and paste it into
the login window.

ColorNote e-mail accounts are supported too.

## How sync works (reverse-engineered from ColorNote for Android)

- JSON-RPC over HTTPS: `POST https://api-dot-colornote-server.appspot.com/api/v1/jsonrpc/{method}`
- Google OAuth (ColorNote's own client id) → `login` → device token + note encryption key (`nek`)
- `sync` exchanges "checkins" (local changes) and "checkouts" (server changes since the last revision)
- Note title and content are encrypted with AES-128-CBC using the account key; the
  server only stores ciphertext

This is an **unofficial** client and is not affiliated with ColorNote. Password-locked
notes are shown read-only (their inner encryption is not broken). Reminders are kept
as-is but not editable.

## Data

- Windows: `%APPDATA%\GrayscaleNote\`
- Linux: `~/.config/grayscalenote/`

`notes.json`, `account.json`, `settings.json` (with `.bak` copies). Menu → **Sync log**
shows the requests of the current session (tokens, keys and note bodies are hidden).

## Building

### Windows (runs on 7 / 8.1 / 10 / 11)

Install [rustup](https://rustup.rs), Visual Studio Build Tools (C++ workload) and CMake, then:

```
build-windows.cmd          # 64-bit
build-windows.cmd x86      # 32-bit
```

The script uses Rust **1.75** on purpose: it is the last Rust release whose Windows
targets still support Windows 7 and 8.1. The C runtime is linked statically, so no
VC++ redistributable is needed. Output: `dist\GrayscaleNote.exe`.

Or cross-compile from Linux with `./build-windows-cross.sh` (x86_64 + i686 `win7-windows-gnu`
targets, std rebuilt with `-Zbuild-std`, statically linked).

Or push the repo to GitHub: `.github/workflows/build.yml` builds the Windows x64/x86
`.exe` and the Linux binary as downloadable artifacts.

### Linux

```
./build-linux.sh             # builds dist/grayscalenote
./build-linux.sh --install   # + installs to ~/.local/bin with a menu entry
```

Package list for Arch/CachyOS and Debian/Ubuntu is at the top of the script.

### Tests

`cargo test` runs an end-to-end sync test against a fake ColorNote server
(first download, upload, second device, phone edit, conflict, delete).

## License

GPLv2
