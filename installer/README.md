# Multi-Scrobbler Windows installer

A lightweight Setup wizard for running **Multi-Scrobbler** natively on Windows 11 (x64) without Docker, built with [Inno Setup](https://jrsoftware.org/isinfo.php).

It is a **per-user install**: no administrator prompt, nothing outside your own user profile.

## Prerequisite

- **Node.js 24+** installed from [nodejs.org](https://nodejs.org/) (not bundled, to keep the installer small).

## What the wizard does

- Installs the built frontend, backend source, Windows x64 production `node_modules`, icon, and `ms-launcher.exe` to `%LOCALAPPDATA%\Programs\Multi-Scrobbler`.
- Asks for the dashboard **port (default `9078`)** and checks that Windows allows binding it before installing.
- Writes `PORT=<port>` to `%LOCALAPPDATA%\MultiScrobbler\.env` (preserving any existing settings on upgrade).
- Adds a single **Multi-Scrobbler** shortcut directly in the Start Menu (no folder), an optional desktop icon, and optionally starts Multi-Scrobbler automatically when you sign in.

## How it runs

`ms-launcher.exe` launches your installed `node.exe` against `app\src\backend\index.ts` hidden as your signed-in user, logs output to `%LOCALAPPDATA%\MultiScrobbler\logs\multi-scrobbler.log`, and hosts a lightweight system tray icon (`ms-launcher.exe --tray`):

- **Double-click** the tray icon (or right-click > **Open Multi-Scrobbler**) to open `http://127.0.0.1:<port>/`.
- **Right-click > Stop Multi-Scrobbler and exit** to stop only this Multi-Scrobbler Node server and remove the tray icon.

Note: Linux-only sources such as **MPRIS** (`dbus-ts`) are not supported on Windows.

## Silent install

```powershell
Multi-Scrobbler-Setup-0.21.7-x64.exe /VERYSILENT /PORT=9078
```

## Files and logs

| Path | Contents |
| --- | --- |
| `%LOCALAPPDATA%\Programs\Multi-Scrobbler` | app files, launcher, icon |
| `%LOCALAPPDATA%\MultiScrobbler\.env` | `PORT` and any custom environment variables |
| `%LOCALAPPDATA%\MultiScrobbler\` | config (`config.json`), database, and cache |
| `%LOCALAPPDATA%\MultiScrobbler\logs\multi-scrobbler.log` | server output |

## Uninstall

Use **Settings > Apps**. The uninstaller stops Multi-Scrobbler and its tray icon, removes the sign-in entry, and asks whether to also delete `%LOCALAPPDATA%\MultiScrobbler` (default: keep).

## Building in GitHub Actions

1. On GitHub, open the **Actions** tab of this fork and run the **Windows installer** workflow (select the `windows-installer` branch).
2. Download the `Multi-Scrobbler-Setup-Windows-x64` artifact (zip containing the `.exe`).
3. Alternatively, push a tag matching `v*` to attach the installer to a GitHub release.
