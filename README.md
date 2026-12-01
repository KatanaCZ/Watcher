<div align="center">

<img src="docs/logo.png" alt="Watcher logo" width="160">

# Watcher

**A small Windows tray app that follows the [PortWatch VI](https://portwatch-vi.xyz/) and [BuildWatch](https://buildwatch.online/) leaderboards<br>and tells you when the race moves.**

[![Latest release](https://img.shields.io/github/v/release/KatanaCZ/Watcher?style=flat-square&color=00b8c4&label=release)](https://github.com/KatanaCZ/Watcher/releases/latest)
[![License: GPL-3.0](https://img.shields.io/github/license/KatanaCZ/Watcher?style=flat-square&color=9b4dff)](LICENSE)
[![Platform: Windows](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0a1220?style=flat-square)](#requirements)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-0a1220?style=flat-square&logo=rust)](https://www.rust-lang.org/)

[Download](https://github.com/KatanaCZ/Watcher/releases/latest) · [Features](#features) · [Configuration](#configuration) · [Build from source](#build-from-source)

</div>

<br>

<p align="center">
  <img src="docs/screenshot-main.png" alt="Watcher main window showing the current leader and the race" width="860">
</p>

## Overview

Two sites keep public leaderboards of the community builds trying to run GTA VI on PC. [PortWatch VI](https://portwatch-vi.xyz/) ranks them with scores reported by its Lab testers; [BuildWatch](https://buildwatch.online/) tests them on its own PC and scores them its way. Watcher reads the data each site uses, ranks the builds the same way they do, and runs quietly in the notification area. When a build changes rank, gains or loses score, enters or leaves a race, or when its repository gets a new commit, you get a Windows notification.

The two leaderboards use different scoring methods, so Watcher shows them side by side rather than merged: one view per site, a switch at the top to go from one to the other.

It is a single 2.4 MB executable. There is nothing to install, no background service, and no account to create.

## Features

- **Two leaderboards, one at a time** — a switch at the top moves between the PortWatch VI and BuildWatch views. Each keeps its own ranking, change log, error handling and colour scheme, and Watcher remembers which one you had open.
- **PortWatch VI view** — every build being tested in PortWatch Lab, ranked by community score, with its progress bar, milestones (exe runs → playable), frame rate, render quality, VRAM use and crash rate.
- **BuildWatch view** — the site's builds ranked by its score, with status, GPU vendor, *verified* or *estimated* label, story / stability / graphics / FPS metrics and the pros and cons the site lists. Tabs for All, NVIDIA, AMD and the site's low-end ranking.
- **Last commit per build** — date, hash and message of the latest commit on each build's GitHub repository, colour-coded by freshness. Sort the race by most recent commit in one click.
- **Notifications** — native Windows notifications for rank changes, score changes, status changes (BuildWatch), new builds, builds leaving the race and new commits. Choose which sites send them, turn each kind on or off, and filter by minimum score change, top N or favourites. Each notification names its site.
- **Favourites** — star the builds you care about and filter both the view and the notifications.
- **Change log** — a history of everything that moved, with a badge on each card for 24 hours after a change.
- **Lightweight polling** — conditional requests (`ETag`) mean an unchanged check costs almost nothing, for the site and for your connection.
- **Clear error handling** — a temporary network problem keeps the last data on screen with an "offline" notice. If the site's data format changes, Watcher stops, says so plainly and does not send false alerts.
- **English and French** — follows the Windows display language by default, switchable in Settings.
- **Tray app** — starts with Windows if you want, runs minimised, and only one instance can run at a time.

## Preview

The screenshot at the top shows the PortWatch VI view. The BuildWatch view takes on that site's purple-to-orange palette:

<p align="center">
  <img src="docs/screenshot-buildwatch.png" alt="Watcher BuildWatch view showing the best verified build and the BuildWatch race" width="860">
</p>

Every option lives in a side panel:

<p align="center">
  <img src="docs/screenshot-settings.png" alt="Watcher settings panel with language, check, GitHub and notification options" width="860">
</p>

## Getting started

1. Download `Watcher.exe` from the [latest release](https://github.com/KatanaCZ/Watcher/releases/latest).
2. Put it anywhere you like, for example in a `Watcher` folder in your Documents, and run it.
3. The window opens with the current race. Close it and Watcher keeps running in the notification area; click its icon to bring the window back.

> [!NOTE]
> The executable is not code-signed, so Windows SmartScreen may show "Windows protected your PC" the first time. Click **More info**, then **Run anyway**.

To check that notifications reach you, open **Settings → Notifications → Send a test notification**. If notifications are turned off in Windows, Watcher shows a banner with a shortcut to the right settings page. If they are on and still nothing appears, check *Do not disturb* in the Windows notification settings.

## Requirements

- Windows 10 or Windows 11, 64-bit.
- [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). It ships with Windows 11 and with up-to-date Windows 10. If it is missing, Watcher tells you at startup.
- An internet connection to reach `portwatch-vi.xyz` and `api.github.com`.

No Visual C++ redistributable is needed: the C runtime is linked into the executable.

## Usage

| Action | How |
| --- | --- |
| Open the window | Left-click the tray icon, or run `Watcher.exe` again |
| Check right away | **Refresh** button, or tray menu → *Check now* |
| Mute notifications | Tray menu → *Mute notifications* |
| Follow a build | Click the star next to its name |
| Sort by activity | **Last commit** chip above the race |
| Quit | Tray menu → *Quit* |

Clicking a notification brings the window to the front. Links in the window (repositories, commits) open in your default browser.

### Command-line options

| Option | Effect |
| --- | --- |
| `--minimized` | Start hidden in the notification area (used by *Start with Windows*) |
| `--test-toast` | Send one sample notification and exit |

## Configuration

Everything is editable from the **Settings** panel. Settings are stored in `%APPDATA%\PortWatchWatcher\config.json`.

| Setting | Default | Description |
| --- | --- | --- |
| `language` | `auto` | `auto` (Windows language), `en` or `fr` |
| `pw_enabled` / `bw_enabled` | `true` | Follow PortWatch VI / BuildWatch (at least one stays on) |
| `notify_pw` / `notify_bw` | `true` | Sites that send notifications |
| `view` | `pw` | Site shown in the window: `pw` or `bw` |
| `interval_min` | `15` | Minutes between checks of the site's data |
| `github_enabled` | `true` | Read the last commit of each build's repository |
| `github_interval_min` | `30` | Minutes between GitHub checks (minimum 5) |
| `github_token` | none | Optional GitHub token, see below |
| `notify` | `true` | Master switch for notifications |
| `notify_rank` / `notify_score` | `true` | Rank and score changes |
| `score_threshold` | `0.1` | Smallest score change, in points, that triggers a notification |
| `notify_new` / `notify_left` | `true` | Builds entering or leaving the race |
| `notify_commits` | `true` | New commits |
| `notify_every_update` | `false` | Notify on every data refresh, even with no change |
| `top_n` | `0` | Only notify about the top N builds of each site (`0` = all) |
| `favorites_only` | `false` | Only notify about starred builds |
| `sound` | `Default` | `Default`, `IM`, `Mail`, `Reminder`, `SMS`, or empty for silent |
| `persistent` | `false` | Keep notifications on screen until dismissed |
| `autostart` | `false` | Start with Windows |
| `start_minimized` | `false` | Start hidden in the notification area |
| `close_to_tray` | `true` | The close button hides the window instead of quitting |
| `compact`, `animations`, `glow`, `show_waiting` | | Display options |

### GitHub token

Without a token, the GitHub API allows 60 requests per hour, which is why commits are checked every 30 minutes by default. A personal access token with **no scopes** raises the limit to 5,000 requests per hour, so you can check every 5 minutes. Create one under GitHub → Settings → Developer settings → Personal access tokens, and paste it in Settings. It is stored only in your local `config.json` and is never shown back in the window.

### Files and uninstalling

Watcher keeps its data in `%APPDATA%\PortWatchWatcher\`:

| File | Content |
| --- | --- |
| `config.json` | Your settings |
| `state.json` | Last known data, ranks, commits and the change log |
| `watcher.log` | Notifications sent and errors |
| `toast-icon.png` | Icon shown in notifications |

It also writes two entries under `HKEY_CURRENT_USER` (no admin rights involved): `Software\Classes\AppUserModelId\PortWatch.Watcher`, so notifications are labelled "Watcher", and, only if *Start with Windows* is on, a `PortWatchWatcher` value under `Software\Microsoft\Windows\CurrentVersion\Run`.

To uninstall, turn off *Start with Windows*, quit Watcher, then delete the executable, the `%APPDATA%\PortWatchWatcher` folder and the `PortWatch.Watcher` registry key.

## How it works

Watcher reads public files from both sites and one GitHub endpoint per repository:

- `portwatch-vi.xyz/data/community.json` — PortWatch Lab scores. This drives the PortWatch VI race, as it does on the site.
- `portwatch-vi.xyz/data/tracker.json` — the PortWatch tracker, used for its update time and as a fallback for repository push dates.
- `buildwatch.online/builds.js` — BuildWatch's build list, scores and low-end ranking. Watcher reads the JSON object inside it; the screenshots and long write-ups are left out.
- `api.github.com/repos/{owner}/{repo}/commits?per_page=1` — the latest commit of each build. A repository listed on both sites is checked once.

Each ranking follows its site's rules. On PortWatch VI, a build is shown in whichever ray-tracing mode scores better among the modes with at least 25 testers, sorted by score, then by number of testers; builds below that threshold are listed under *Not enough testers yet*. On BuildWatch, builds are sorted by score, and the best *verified* build leads, as on the site.

After each check, Watcher compares each new ranking with the last saved one, writes the differences to the change log and sends the notifications your filters allow. If a site's data no longer has the expected shape, nothing is overwritten and no notification is sent for it; that site's view shows an error screen while the other keeps working, and Watcher resumes normally once the data is readable again.

### Project layout

```
src/
├── main.rs      Window, tray icon, settings, links between the page and the worker
├── watcher.rs   Polling of both sites, ranking, change detection, notifications, saved state
├── i18n.rs      English and French texts, Windows language detection
├── win.rs       Single instance, registry reads, native error dialogs
└── ui.html      The whole interface (HTML, CSS, JS), embedded in the executable
assets/          Logo and icons embedded at build time
build.rs         Adds the icon and version information to the executable
```

The window is a [wry](https://github.com/tauri-apps/wry) webview inside a [tao](https://github.com/tauri-apps/tao) window, the tray icon uses [tray-icon](https://github.com/tauri-apps/tray-icon), HTTP goes through [ureq](https://github.com/algesten/ureq), and notifications use the Windows toast API through [tauri-winrt-notification](https://github.com/tauri-apps/winrt-notification). There is no async runtime: a single worker thread does the polling.

## Build from source

You need:

- [Rust](https://www.rust-lang.org/tools/install) 1.85 or newer (the crate uses the 2024 edition), with the `x86_64-pc-windows-msvc` toolchain.
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the *Desktop development with C++* workload, which includes the MSVC linker and the Windows SDK.

```powershell
git clone https://github.com/KatanaCZ/Watcher.git
cd Watcher
cargo build --release
```

The executable is written to `target\release\Watcher.exe`. The release profile is tuned for size (`opt-level = "z"`, LTO, stripped symbols), and `.cargo/config.toml` links the C runtime statically.

For a debug build with a console window for logs, use `cargo run`.

## Contributing

Bug reports and pull requests are welcome. If the site changes its data format and Watcher shows its "can no longer read the site's data" screen, please open an issue and attach the relevant lines from `watcher.log`.

When contributing:

- Keep it small. Watcher is meant to stay a single, lightweight executable; new dependencies need a good reason.
- New user-facing text goes in both languages: `src/i18n.rs` for text produced by Rust (notifications, log, dialogs) and the `I18N` table in `src/ui.html` for the interface.
- Run `cargo build --release` and check the window before opening a pull request.

## Acknowledgements

- [PortWatch VI](https://portwatch-vi.xyz/) and the PortWatch Lab testers, and [BuildWatch](https://buildwatch.online/), who produce the data Watcher displays.
- The [Tauri](https://github.com/tauri-apps) team for tao, wry, tray-icon and tauri-winrt-notification.
- [ureq](https://github.com/algesten/ureq), [serde](https://serde.rs/) and [windows-sys](https://github.com/microsoft/windows-rs).

## Disclaimer

Watcher is an independent project. It is not affiliated with, endorsed by or connected to PortWatch VI or BuildWatch. It only reads data that these sites and GitHub publish openly, and it does not host, link to or distribute any game files. All data belongs to its respective authors.

## License

Watcher is released under the [GNU General Public License v3.0](LICENSE).
