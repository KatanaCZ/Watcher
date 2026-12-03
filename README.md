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
  <img src="docs/screenshot-watcher.png" alt="Watcher view: live top-3 podium, recommendations by PC type and the Watcher ranking" width="860">
</p>

## Overview

Two sites keep public leaderboards of the community builds trying to run GTA VI on PC. [PortWatch VI](https://portwatch-vi.xyz/) ranks them with scores reported by its Lab testers; [BuildWatch](https://buildwatch.online/) tests them on its own PC and scores them its way. Watcher reads the data each site uses, ranks the builds the same way they do, and runs quietly in the notification area. When a build changes rank, gains or loses score, enters or leaves a race, or when its repository gets a new commit, you get a Windows notification.

The window opens on a **live top-3 podium** (2nd, 1st and 3rd with gold, silver and bronze styling, following the active view’s ranking and filters), then your **which build for your PC** recommendations, and the full race as a **list with a detail panel**: pick a build—or click a podium place—to see scores, metrics, PC fit and more in tabs. On a narrow window the detail opens as an overlay; on a wide one it stays beside the list. **↑** and **↓** move the selection, **Enter** opens the detail overlay, **Esc** closes it, and **F** opens **Filters**.

The two sites score builds in different ways, so their numbers can't be compared directly. Watcher keeps a view for each site as it publishes it, and adds a third one: its own **Watcher ranking**, which brings both sites' measures onto one scale, combines them according to how much each can be trusted, and recommends builds for low-end, mid-range and high-end PCs.

It is a single 2.6 MB executable. There is nothing to install, no background service, and no account to create.

## Features

- **Watcher ranking** — one score per build, computed from both sites' measures (progress, frame rate, stability, graphics, story) with a confidence level, and each site's own score shown next to it. [How it is calculated](#the-watcher-score).
- **Live top-3 podium** — the top three builds in the current view (gold, silver and bronze, with a live badge), respecting GPU and other filters; click a place to select that build, or use **See full ranking** to jump to the list.
- **Recommendations by PC** — the best builds for low-end (8 GB VRAM), mid-range (12 GB) and high-end (16 GB+) PCs, separately for NVIDIA and AMD, in a compact block under the podium. When no build has been tested for a combination, Watcher says so instead of guessing.
- **Score history** — every score change is kept, and the detail panel shows a small line of how the build has moved, in all three views.
- **Three views, one at a time** — a switch at the top moves between the Watcher, PortWatch VI and BuildWatch views. Each site keeps its own ranking, change log, error handling and colour scheme, and Watcher remembers which view you had open.
- **List and detail** — the race is a scrollable list; the detail panel shows the selected build's scores, metrics, PC compatibility, releases, commits and change log in tabs.
- **PortWatch VI view** — every build being tested in PortWatch Lab, ranked by community score; the detail panel has progress, milestones (exe runs → playable), frame rate, render quality, VRAM use and crash rate.
- **Filters** — one **Filters** button opens GPU brand and system choices. In the Watcher view you can limit the race to NVIDIA or AMD builds. In PortWatch VI and BuildWatch, show only builds that run on AMD or NVIDIA, Windows or Linux. PortWatch builds use the site's own "runs on" rule (5+ reports, at least half the best frame rate); a brand where a build runs badly is shown struck through.
- **Builds' own releases** — the detail panel shows the build's latest GitHub release, with a link to it. When a build you starred publishes a new one, Watcher tells you clearly: a notification that stays on screen with a "See the release" button, and a banner at the top of the window until you dismiss it. Releases are read from GitHub's public release feed, so they don't count against the API's hourly limit.
- **Taken-down repositories** — when GitHub blocks a build's repository (HTTP 451, usually a DMCA takedown) or it disappears, the list marks it and the change log records it; Watcher then checks it only once a day.
- **One-click updates** — Watcher checks GitHub for a new release at start and every 6 hours. The "Update" button at the top downloads it, checks it against the SHA-256 published with the release (nothing is installed if it doesn't match), replaces the executable and restarts. After each update, a short window sums up what's new.
- **Unavailable repositories panel** — a button in the top bar (with a count) opens the list of every build whose code can't be reached: DMCA takedowns, removals for GitHub Terms of Service violations, deleted or private repositories, and builds that were never published. It combines what Watcher sees on GitHub (with a link to GitHub's DMCA notice when there is one), what PortWatch VI's tracker documents (including projects outside the race, with its own explanation) and BuildWatch's builds without a repository, and it updates at every check.
- **BuildWatch view** — the site's builds ranked by its score; the detail panel shows status, GPU vendor, *verified* or *estimated* label, story / stability / graphics / FPS metrics, pros and cons, and a link to the build's Releases page on BuildWatch. Tabs for All, NVIDIA, AMD and the site's low-end ranking.
- **Last commit per build** — date, hash and message of the latest commit on each build's GitHub repository, colour-coded by freshness, in the detail panel. Sort the race by most recent commit from **Filters**.
- **Notifications** — native Windows notifications for rank changes, score changes, status changes (BuildWatch), new builds, builds leaving the race and new commits. Choose which sites send them, turn each kind on or off, and filter by minimum score change, top N or favourites. Each notification names its site.
- **Favourites** — star the builds you care about and filter both the view and the notifications.
- **Change log** — a history of everything that moved (rank, score, new builds, releases), with a badge on each list row for 24 hours after a change and the full history in the detail panel.
- **Light on your PC** — conditional requests (`ETag`) mean an unchanged check costs almost nothing, for the sites and for your connection. When the window is closed to the tray, its web engine is shut down entirely, so Watcher runs in about 30 MB of memory in the background.
- **Clear error handling** — a temporary network problem keeps the last data on screen with an "offline" notice. If the site's data format changes, Watcher stops, says so plainly and does not send false alerts.
- **English and French** — follows the Windows display language by default, switchable in Settings.
- **Tray app** — starts with Windows if you want, runs minimised, and only one instance can run at a time.

## Preview

The screenshot at the top shows the Watcher view. The PortWatch VI view follows that site's own ranking:

<p align="center">
  <img src="docs/screenshot-main.png" alt="Watcher PortWatch VI view with the live podium and the race" width="860">
</p>

The BuildWatch view takes on that site's purple-to-orange palette:

<p align="center">
  <img src="docs/screenshot-buildwatch.png" alt="Watcher BuildWatch view with the live podium and the BuildWatch race" width="860">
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

From version 1.5.0 on, Watcher updates itself: when a new release is out, click **Update** at the top of the window. Keep `Watcher.exe` in a folder you can write to (not `Program Files`) so it can replace itself; if it can't, it tells you and links to the release instead.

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
| Follow a build | Click the star next to its name in the list |
| Open build detail | Click a row, or **↑** / **↓** then **Enter** on a narrow window |
| Close detail overlay | **Esc** or **← Back** |
| Filters and sort | **F** or the **Filters** button |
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
| `notify_wt` | `false` | Notify when a build moves in the Watcher ranking |
| `view` | `wt` | View shown in the window: `wt` (Watcher), `pw` or `bw` |
| `check_updates` | `true` | Look for a new Watcher release at start and every 6 hours |
| `notify_releases` | `fav` | Builds' new releases: `fav` (favourites, on screen), `all` or `off` |
| `interval_min` | `15` | Minutes between checks of the site's data |
| `github_enabled` | `true` | Read the last commit of each build's repository |
| `github_interval_min` | `15` | Minutes between GitHub checks (minimum 5) |
| `github_token` | none | Optional GitHub token, see below (not needed) |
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
| `animations`, `glow`, `show_waiting` | | Display options |

### GitHub token

You don't need a GitHub account. Without a token, Watcher reads each repository's public commit and release feeds on github.com, which have no hourly limit, so it works the same for everyone.

A personal access token with **no scopes** is optional. With one, Watcher reads commits through the GitHub API instead (5,000 requests per hour), which also gives it the link to GitHub's DMCA notice when a repository is taken down. Create one under GitHub → Settings → Developer settings → Personal access tokens, and paste it in Settings. It is stored only in your local `config.json` and is never shown back in the window.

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

### The Watcher score

Both sites' measures are first brought onto the same 0 to 1 scale:

| Measure | PortWatch VI | BuildWatch |
| --- | --- | --- |
| **P** progress | Furthest step reached: Playable 1, in the world 0.8, main menu 0.6 | Playable 1, In-Game 0.8 |
| **F** frame rate | Average FPS ÷ 30, capped at 1 | Average FPS ÷ 30, capped at 1 |
| **S** stability | Share of testers for whom it works ÷ (1 + crashes per hour ÷ 2) | Stability |
| **G** graphics | Graphical fidelity | Graphics |
| **H** story | — | Story progress |

Each measure is then averaged across the two sites, weighted by confidence: PortWatch weighs from 0 to 1 with its number of testers (full weight from 100), BuildWatch weighs 1 for a verified build and 0.5 for an estimated one. A measure a site doesn't have counts as 0, so a build with few tests can't jump to the top. The score is:

```
Watcher = 30·P + 70·P·(0.35·F + 0.30·S + 0.25·G + 0.10·H)
```

The first 30 points stand for reaching Playable, as on PortWatch; within the other 70, frame rate and stability count the most, which is what BuildWatch says it favours. Each build also gets a confidence level from the total weight behind it.

Recommendations reuse the same measures for three kinds of PC:

- **Low-end** (8 GB VRAM, 16 GB RAM): BuildWatch's low-end score when there is one, blended with the Watcher score; otherwise the score is marked down above 8 GB of VRAM. Only builds tested by BuildWatch on such a PC, or measured by PortWatch using 8 GB of VRAM at most, are recommended; when a brand has none, Watcher lists the least demanding builds measured for it instead, greyed out and with their video memory, so it is clear they are not recommendations.
- **Mid-range** (12 GB VRAM, 32 GB RAM, PortWatch's reference PC): the Watcher score, marked down above 12 GB of VRAM and 32 GB of RAM.
- **High-end** (16 GB VRAM or more): graphics weigh 35% instead of 25%, and memory is no limit.

A build is listed for NVIDIA or AMD when BuildWatch tested it on that brand, or when PortWatch's players report it works there (at least half the frame rate of its best brand, as the site labels it). In each brand's column, PortWatch's frame rate on that brand replaces its overall one once it has 5 reports.

A build is only recommended with a confidence of at least 0.4: about 60 PortWatch testers, or one verified BuildWatch test. Between equal scores, the higher confidence comes first.

### Project layout

```
src/
├── main.rs      Window, tray icon, settings, links between the page and the worker
├── watcher.rs   Polling of both sites, rankings, Watcher score, history, notifications, saved state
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
