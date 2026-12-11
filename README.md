# DuoCap

**English** · [简体中文](README.zh-CN.md)

![Platform](https://img.shields.io/badge/platform-Windows-0078D4)
![Rust](https://img.shields.io/badge/rust-1.77%2B-orange)
![License](https://img.shields.io/badge/license-MIT-green)

A minimal, offline screenshot tool for Windows. Press a hotkey and the frame lands on disk — no preview window, no popups, just a soft click.

![DuoCap settings (dark theme, Ocean palette)](docs/preview-en.png)

## What it does

DuoCap lives in the system tray. Press the hotkey (Ctrl + Alt + A by default) and the screenshot is encoded and written straight to disk. Success and failure are reported by different sounds; every capture goes into a log you can open from the tray.

- **Hotkey only** — default `Ctrl + Alt + A`. F1–F24 can be used alone, other keys need Ctrl / Alt / Shift / Win. Record a new combination in settings, check whether it is already taken, and the hotkey is re-registered automatically after sleep.
- **Capture** — all screens stitched into one image, the screen under the cursor, or the primary screen. Per-monitor DPI aware, so mixed scaling and negative coordinates stay aligned. HDR desktops (10-bit or FP16) are converted to sRGB.
- **Saving** — PNG, JPG (quality 1–100) and WebP. Naming pattern with `{prefix}` `{date}` `{time}` `{ms}` `{screen}`. Existing files are never overwritten: `_1`, `_2` are appended instead.
- **Fallback** — if the chosen folder disappears (deleted, USB drive unplugged) or is not writable, the shot goes to `Pictures\DuoCap` and the fallback is logged with a failure sound.
- **Sound** — crisp / soft / camera shutter / none for success, low tone / warning double beep for failure, each with its own volume.
- **Tray** — left click opens settings. The icon flashes on success and shows a red dot when the hotkey is unavailable or the startup entry was disabled in Task Manager.
- **Launch at login** — a per-user registry entry, no administrator rights needed. The entry is refreshed to the current executable path at every start; if it is missing or disabled in Task Manager, the settings window says so instead of failing silently.
- **Log** — JSON Lines, at most 1000 entries or 30 days. “Copy diagnostics” produces an environment report for bug reports.
- **Look** — one-click day / night switch (follows the Windows app theme on first run, then remembers your choice) and 7 palettes: Violet, Ocean, Teal, Forest, Amber, Rose and Graphite, each with matching light and dark values. The save status, theme toggle, palette picker and the GitHub link all live in the left rail.
- **Language** — Chinese / English. Follows the Windows display language on first run and can be switched at the top of the left rail; the tray menu switches with it.
- **No network** — the app makes no network requests at all.

## Requirements

- Windows 10 or 11 (64-bit)
- WebView2 runtime (included in Windows 11; usually already present on Windows 10)
- For building: Rust 1.77+ and the Tauri 2 CLI. Node.js is not needed — the frontend is plain HTML/CSS/JS.

## Build from source

```powershell
git clone https://github.com/KaltKeep/DuoCap.git
cd DuoCap/src-tauri
cargo install tauri-cli --version "^2"   # once
cargo tauri build
```

The executable and installers are written to `src-tauri/target/release/bundle/`.
For development, run `cargo tauri dev` from the same directory.

Prebuilt binaries are not published yet.

## Releasing

1. Bump the version in `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`.
2. Add release notes at `docs/release-notes/vX.Y.Z.md`.
3. Commit, then push a tag:

```powershell
git tag v0.2.0
git push origin v0.2.0
```

The `Release` workflow builds the MSI/NSIS installers on `windows-latest` and publishes a GitHub Release using that notes file. Running the workflow manually from the Actions tab only uploads the bundles as artifacts.

Every push and pull request on `main` runs `cargo check` on Windows through the `CI` workflow.

## How to use

1. Start DuoCap. It stays in the tray and shows no window.
2. Press **Ctrl + Alt + A** (or your own hotkey) to capture.
3. Find the file in `Pictures\DuoCap` or the folder you picked in settings.
4. Right-click the tray icon to open settings, open the screenshot folder, or quit.

## Files on disk

| Path | Content |
| --- | --- |
| `%APPDATA%\DuoCap\config.json` | Settings (written atomically; a corrupt file is backed up as `.corrupt-*`) |
| `%APPDATA%\DuoCap\screenshot.log.jsonl` | One JSON entry per capture |
| `%USERPROFILE%\Pictures\DuoCap` | Default screenshot folder |

## Limitations

- Windows only; capture is built on DXGI Desktop Duplication.
- DRM-protected content cannot be captured (the API masks it out).
- The lock screen and the secure desktop cannot be captured.
- Only Chinese and English UI are available.

## License

[MIT](LICENSE)
