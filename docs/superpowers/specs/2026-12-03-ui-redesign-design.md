# Watcher full UI redesign — design specification

**Status:** Approved direction (Variant A). Documentation only; implementation is staged inside `src/ui.html`.

**Reference mockup:** `watcher-redesign-mockups.html` (Variant A chosen; Variant B rejected).

**Base commit for implementation work:** `21d4e95` (PortWatch/BuildWatch sync fixes).

**Branch strategy (orchestrator's call):** Implementation stacks on top of `21d4e95` as one line of **local commits** only. **No publishing** (push, PR, release) until the user explicitly asks.

---

## 1. Intent and why

The owner of Watcher (French-speaking, primary user) wants the window to be **much more readable** and to show **far less information at once**, while keeping **every piece of information and every control reachable**. Ergonomics should favour opening the app after a notification: the screen should answer the urgent questions in seconds, and everything else should be one deliberate step away (detail panel, filters panel, drawers, change log).

**Release target:** Before the next public release.

**Agreed priorities when the window opens:**

1. **What changed since my last visit** — in the **active view only**, up to five net changes per build (rank/score), favourites first (§4.2).
2. **Who leads** — current leader for the active view (Watcher combined ranking, PortWatch VI Lab score, or BuildWatch verified leader).
3. **Which build for my PC** — compact recommendations (tier switch + NVIDIA and AMD top three in the Watcher view; equivalent “best for you” summaries in PW/BW where applicable).

Everything else (full metrics, milestones, pros/cons, method text, full change log, stats grids, waiting list, etc.) is **on demand**, not removed.

---

## 2. Goals, non-goals, anti-goals

### Goals

- Slim top bar; priority blocks visible without scrolling on a typical ~1100×900 window.
- List + detail panel (Variant A) for all three race views.
- Single **Filtres / Filters** entry point summarising active filters and opening the full chip groups.
- Preserve dark HUD visual identity, per-view themes (Watcher purple, PortWatch cyan, BuildWatch gradient).
- Preserve EN/FR via existing `I18N` tables (extended with new keys).
- Staged delivery: each stage is a **testable checkpoint** (builds, runs, inventory rows for that stage verified).

### Non-goals

- No new backend data sources, ranking formulas, or notification rules in Rust (except minimal **`last_window_at`** for “since last visit”).
- **Exception (user decision):** one deliberate **UI-only** feature — Watcher-view GPU brand filter in Filtres (filters on `wt.ranked[].vendors` in the client; no payload change).
- No change to PortWatch/BuildWatch merge or Watcher score logic in `watcher.rs`.
- No JavaScript bundler, no splitting `ui.html` into multiple files (the binary embeds one HTML string).
- No rebrand: colours, wordmark, HUD corners, and site-specific themes stay.

### Anti-goals (failure even if the code works)

- Any information or control from today’s UI becomes unreachable.
- The three priority questions require **more clicks or scrolling** than today (leader and recommendations must stay at most one glance away; “since last visit” is new but must not bury priorities).
- Regressions in: Windows notifications, settings save/load, self-update flow, favourites, unavailable-repos drawer, change log content, EN/FR coverage, link allowlist (`post('open:'+url)`), fatal/offline/release banner behaviour.

---

## 3. Approaches considered

| Approach | Verdict |
|----------|---------|
| **(a) One-shot rewrite of `ui.html`** | **Rejected** — enormous diff, easy to drop card fields or settings; hard to review and test. |
| **(b) Staged rewrite inside the same `ui.html`** | **Chosen** — each stage is a testable checkpoint; inventory rows map to stages; behaviour can be compared incrementally. |
| **(c) Multi-file UI + JS build step** | **Rejected** — adds tooling for a single embedded page; no payoff for this project. |

**Layout variants (mockup):**

- **Variant A — list + detail panel** — **Chosen.** Dense list on the left; selected build on the right with tabs. On narrow width (~800 px), detail stacks below the list (mockup CSS).
- **Variant B — inline expanding cards** — **Rejected by user** — “fits the project better” with separated list/detail; avoids very long cards and matches notification-driven “pick one build” workflow.

---

## 4. Decided design (Variant A)

### 4.1 Top bar

Same responsibilities as today’s `header.nav`, visually slimmer (mockup `topbar`):

- Wordmark **WATCHER**
- View switch: **Watcher** / **PortWatch VI** / **BuildWatch** (`post('view:wt|pw|bw')`, hide PW/BW when disabled in settings)
- **Status:** live dot + checked time + next site check; append **GitHub next** when follow-commits enabled (from payload `checkedAt`, `nextAt`, `githubNextAt`, `busy`, fault/error states)
- **Refresh** → `post('refresh')`
- **Update** button when `update.available` (unchanged IPC)
- **Unavailable repos** icon + count (`unavailable` payload, count excludes `kind === 'private'` as today)
- **Settings** icon → settings drawer

Release alert banners remain **above** the scrollable body (below top bar), not inside it.

### 4.2 “Depuis ta dernière visite” / “Since your last visit” (user decision)

HUD block directly under the top bar (mockup `section.since`). Content is **scoped to the active view only**:

- **Watcher view:** changes in the Watcher ranking (builds in `wt.ranked`), plus commits/releases for those builds.
- **PortWatch VI view:** PortWatch race changes (`ranked` / moves for PW), plus commits/releases for PW builds.
- **BuildWatch view:** BuildWatch race changes (`bw.ranked`), plus commits/releases for BW builds.

**One line per build**, not one line per event. Each line is a single net change since `config.last_window_at` (see §7): combine **rank delta** and **score delta** for that build, computed from the build’s `hist` (score at/after last visit vs now) and the view’s `move` / rank data and filtered `events`. Commits and releases for builds in that view may be folded into the same line or appended as a short suffix when they are the dominant change for that build.

**Ordering:** favourites first, then by **magnitude of change** (largest rank or score move first). **Maximum 5 lines.** **Voir tout / See all** opens or scrolls to the full change log (`#log`, same event list as today for that view’s filter).

**Data limits (existing backend, no new stores):** the change log keeps only the **last 80 events**; move badges expire after **24 h**. If `last_window_at` is older than the oldest available event or the oldest `hist` point usable for comparison, show a short note **« historique partiel » / “partial history”** (i18n keys `since.partial`) under the block. **No new backend data** beyond `last_window_at`.

**First run / missing timestamp:** treat as **last 24 h** for the summary window only.

### 4.3 Leader (one line)

Replace large hero blocks (`#wt-leader-*`, `#leader-*`, `#bw-leader-*`) with a single **leader-line** row: label, name, primary score, optional move badge. Clicking the name selects that build in the list and focuses the detail panel.

Logo frames (`logo-img`, `logo-img-wt`, `logo-img-bw`) move to **on demand** (detail panel “Plus” tab or settings About) — not default-visible (reduces noise; leader name remains the anchor).

### 4.4 Recommendations (Watcher view only)

Keep **Quel build pour ton PC ? / Which build for your PC?** as a compact HUD:

- Tier switch: low / mid / high (same `wtTier` behaviour, data from `wt.recs`)
- Two columns: **NVIDIA top 3**, **AMD top 3** with confidence + score
- Profile one-liner (`wt.profile.*`) collapses to a tooltip or subtitle under the tier switch
- Low-tier “near” builds list (`recs.*_near`) on demand: **Plus** tab of a dedicated “recommendations help” or expandable footnote in the recs block — must remain reachable (today shown inline when empty)

PortWatch and BuildWatch views: no separate recs block; leader line + list suffice.

### 4.5 Filtres / Filters

One full-width button showing **summary** of active filters (e.g. “Tous · Progression · AMD”). Click opens `filters-panel` (mockup) containing **all chip groups** that today sit above each race:

| View | Chip groups in panel |
|------|----------------------|
| Watcher | View (all/fav), Sort (rank/commit), **GPU brand (NVIDIA / AMD / all)** — **user decision:** filter rows where `vendors` includes the chosen brand (client-side only; EN/FR chip labels reuse or extend `f.anyGpu` pattern, e.g. `f.nvidia` / `f.amd`) |
| PortWatch | View, Sort, GPU (NVIDIA/AMD/…), OS (Windows/Linux/…) |
| BuildWatch | Tab (all/low), View, Sort, GPU, OS |

Settings-only filters (**Top N**, **Favourites only** in notifications sense) stay in the settings drawer (`top_n`, `favorites_only` global filter still applies in JS as today).

Race section titles (`race.title`, kickers, long subtitles) become **section heading** only (“Classement Watcher” / “The race”) — subtitle text moves to detail panel empty state or filters help.

### 4.6 List + detail split

**List (left):** For each build in the filtered sorted set:

- Rank (podium styling for top 3)
- Name (+ optional 1–2 tags: move ▲/▼, release, confidence, GPU, verified — **max two visible**; rest in detail)
- Repo slug mono line
- Score (view-appropriate units: PW %, BW %, WT /100)
- Row click selects; keyboard ↑/↓ (§7)

**Detail panel (right):** Header: name, repo, favourite star, GitHub link. Tabs:

| Tab | EN | FR | Content (from today’s cards) |
|-----|----|----|------------------------------|
| Scores | Scores | Scores | Primary score, PW/BW source scores (WT), confidence, score bar, sparkline, progress bar |
| Metrics | Metrics | Métriques | PW: GTA metrics, milestones ladder, RT, testers, render, VRAM, works%, crash/h. BW: story/stability/graphics/fps grid, status, verified/estimated. WT: P/F/S/G/H meas grid, tier scores low/mid/high |
| By config | By PC | Par config | WT tier breakdown; PW/BW runs-on tags with tooltips; BW pros/cons |
| More | More | Plus | Commit line, release tag, blocked/DMCA badges, description, method snippet link, avatar |

**Default selection:** leader (#1 in current sort). **Persist** selection id per view across refresh and view switch (`session` memory in JS; optional config echo later).

**Narrow layout:** `@media (max-width: ~860px)` — list uses full width; selecting a build (click or Enter) opens the detail panel as a **right-side overlay** (~min(420px, 92vw), full height, scrollable) with a **← Back / ← Retour** button, **Esc**, and **scrim tap** to close; focus returns to the selected list row; **↑/↓** while open still changes selection and refreshes the overlay. **Wide layout:** list and detail stay side by side; the detail panel is **sticky** while the list scrolls.

### 4.7 Views-specific retention

- **PortWatch:** Waiting builds section (`#waiting-section`, `show_waiting` setting) stays as a **collapsible block below the split** or inside Filters panel when enabled — not on every card.
- **BuildWatch:** Low-end tab reorders by `lowEnd` place/score; move badges only on “all” tab (unchanged logic).
- **Watcher:** `unavail-sep` separator before unreachable builds; greyed list rows; method `<details id="wt-method">` moves to detail **More** tab or footer link.

### 4.8 Secondary surfaces (unchanged roles, restyled drawers)

- **Change log** (`#log`): full history at bottom or “Voir tout” target; not duplicated in default viewport above the fold.
- **Unavailable drawer** (`#udrawer`): same fields and filters.
- **Settings drawer** (`#drawer`): same fields except **compact** removed (§7).
- **What’s new** (`#whatsnew`): same `WHATS_NEW` + `seen-version`.
- **Fatal** (`#fatal`), **alerts**, **release banners**: same triggers and IPC actions.

### 4.9 Footer

One line data attribution (`footer`, `wt.footer`, `bw.footer`) — stays at bottom of main.

---

## 5. Information inventory

**Verification method:** The table below was built by (1) reading static structure in `src/ui.html` (lines ~452–801, grep for `id="`), (2) reading all render paths: `render()`, `renderWT()`, `renderBW()`, `card()`, `wtCard()`, `bwCard()`, `renderUnavail()`, `renderUpdate()`, `renderWhatsNew()`, `renderReleaseAlerts()`, `fillSettings()`, and (3) cross-checking README feature list and payload fields in `payload()`, `wt_payload()`, `bw_payload()`, `unavailable()` in `src/watcher.rs`. No `id` or card fragment found in grep was omitted.

**Legend — “New location”:** Variant A placement. **Visibility:** `default` = visible without opening panel/drawer; `on-demand` = detail tab, filters panel, drawer, modal, or scroll.

| Element | View(s) | New location | Default / on-demand | Stage |
|---------|---------|--------------|---------------------|-------|
| Wordmark WATCHER | all | Top bar | default | 1 |
| View switch WT / PW / BW | all | Top bar | default | 1 |
| Status: checking | all | Top bar | default | 1 |
| Status: fault / offline | all | Top bar | default | 1 |
| Status: checked at + next check | all | Top bar | default | 1 |
| Status: GitHub next check | all | Top bar | default | 1 |
| Refresh button | all | Top bar | default | 1 |
| Update button + tooltip highlights | all | Top bar | default | 4 |
| Unavailable button + count badge | all | Top bar | default | 4 |
| Settings button | all | Top bar | default | 4 |
| Release alert banner(s) | all | Below top bar | default when alerts | 4 |
| Dismiss / dismiss all release | all | Release banner | default when alerts | 4 |
| Notif blocked alert + open Windows settings | all | Alerts strip | default when blocked | 4 |
| Offline stale data alert | all | Alerts strip | default when offline | 4 |
| Warning / GitHub error alert | pw / all | Alerts strip | default when present | 4 |
| Fatal full-screen (title, msg, hint, since, next) | all | Fatal section | default when fatal | 4 |
| Fatal Retry / Open site / Open log | all | Fatal section | default when fatal | 4 |
| Since last visit summary (per active view; max 5 lines; one net line per build) | all | Block under top bar | default | 1 |
| Since block: partial history note | all | Since block when data truncated | default when needed | 1 |
| Voir tout / See all → change log | all | Since block | default | 1 |
| Leader name | wt / pw / bw | Leader one-line | default | 1 |
| Leader score | wt / pw / bw | Leader one-line | default | 1 |
| Leader repo / by-line | wt / pw / bw | Leader line or detail header | default | 1 |
| Leader meta (PW: step, testers, fps, ref) | pw | Detail Scores/Metrics | on-demand | 2 |
| Leader meta (BW: status, vendors, fps, verified tip) | bw | Detail Scores | on-demand | 3 |
| Leader meta (WT: confidence, PW/BW sources) | wt | Detail Scores | on-demand | 2 |
| Hero progress bar (large) | pw / bw / wt | Detail Scores tab | on-demand | 2–3 |
| PW stats: Lab updated | pw | Detail or Filters help / dropped as duplicate of status | on-demand | 2 |
| PW stats: Tracker updated | pw | on-demand (detail More or log) | on-demand | 2 |
| PW stats: Last commit aggregate | pw | Since block or detail | on-demand | 2 |
| PW stats: Testers/reports totals | pw | Detail Metrics | on-demand | 2 |
| BW stats: updated / verified / commit / playable | bw | Detail or on-demand strip | on-demand | 3 |
| Recs title + tier chips | wt | Compact recs HUD | default | 2 |
| Recs profile text | wt | Recs subtitle/tooltip | default (short) | 2 |
| Recs NVIDIA/AMD lists + scores + conf | wt | Compact recs grid | default | 2 |
| Recs none / noneLow messages | wt | Recs column | default when empty | 2 |
| Recs “near” low-end list | wt | Recs expand or More tab | on-demand | 2 |
| WT method details (`wt-method`) | wt | Detail More tab + link | on-demand | 2 |
| Race section title + subtitle | all | Short section heading; subtitle in help | default (title only) | 1 |
| Filter chips: view all/fav | wt/pw/bw | Filtres panel | on-demand | 1 |
| Filter chips: sort rank/commit | wt/pw/bw | Filtres panel | on-demand | 1 |
| Filter chips: WT GPU brand (NVIDIA/AMD/all, `vendors`) | wt | Filtres panel | on-demand | 2 |
| Filter chips: PW GPU / OS | pw | Filtres panel | on-demand | 2 |
| Filter chips: BW tab all/low | bw | Filtres panel | on-demand | 3 |
| Filter chips: BW GPU / OS | bw | Filtres panel | on-demand | 3 |
| Filtres summary line on button | all | Filtres button | default | 1 |
| List: rank | all | List row | default | 1 |
| List: build name + link | all | List row | default | 1 |
| List: repo slug | all | List row | default | 1 |
| List: primary score | all | List row | default | 1 |
| List: move badge ▲/▼ NEW | all | List row (1 tag max) | default | 1 |
| List: favourite star | all | List row or detail header | default | 1–2 |
| List: release tag (abbrev) | all | List row tag slot | default if fresh | 2 |
| List: confidence / verified tag | wt/bw | List row tag slot | default | 2–3 |
| List: GPU/vendor tag | pw/bw/wt | List row tag slot | default | 2–3 |
| Detail: avatar | all | Detail header | on-demand | 2 |
| Detail: fav toggle | all | Detail header | on-demand | 1 |
| Detail: GitHub badge / open repo | all | Detail More | on-demand | 2 |
| Detail: sparkline + delta | all | Detail Scores | on-demand | 2 |
| Detail: score history tooltip | all | Detail Scores | on-demand | 2 |
| PW card: lab score % | pw | List + Detail Scores | default / on-demand | 2 |
| PW card: reached step | pw | Detail Scores | on-demand | 2 |
| PW card: progress bar + ticks | pw | Detail Scores | on-demand | 2 |
| PW card: milestone ladder | pw | Detail Metrics | on-demand | 2 |
| PW card: RT ON/OFF tag | pw | Detail Metrics | on-demand | 2 |
| PW card: testers count | pw | Detail Metrics | on-demand | 2 |
| PW card: FPS, render%, VRAM, works%, crash/h | pw | Detail Metrics | on-demand | 2 |
| PW card: runs-on GPU/OS tags + tooltips | pw | Detail Par config | on-demand | 2 |
| PW card: commit line + tracker/github | pw | Detail Plus | on-demand | 2 |
| PW card: DMCA/gone badge | pw | List tag + Detail Plus | on-demand | 2 |
| PW card: flash on score change | pw | List row CSS | default | 2 |
| WT card: combined score /100 | wt | List + Detail | default | 2 |
| WT card: PW/BW source tags | wt | Detail Scores | on-demand | 2 |
| WT card: conf tag + % tooltip | wt | List + Detail | default / on-demand | 2 |
| WT card: P/F/S/G/H bars | wt | Detail Metrics | on-demand | 2 |
| WT card: tier low/mid/high scores | wt | Detail Metrics / Par config | on-demand | 2 |
| WT card: vendor tags | wt | Detail Par config | on-demand | 2 |
| WT card: VRAM tag | wt | Detail Metrics | on-demand | 2 |
| WT card: unavailable sep + grey rows | wt | List behaviour | default | 2 |
| WT card: unavail reason badge | wt | Detail Plus | on-demand | 2 |
| BW card: score % | bw | List + Detail | default | 3 |
| BW card: status small + tag | bw | List + Detail Metrics | default / on-demand | 3 |
| BW card: verified/estimated | bw | List tag + Detail | default | 3 |
| BW card: vendor + OS tags | bw | List + Par config | default | 3 |
| BW card: low-end # tag | bw | List when low tab | default | 3 |
| BW card: metrics grid | bw | Detail Metrics | on-demand | 3 |
| BW card: description | bw | Detail Plus | on-demand | 3 |
| BW card: pros/cons details | bw | Detail Par config | on-demand | 3 |
| BW card: sparkline (all tab only) | bw | Detail Scores | on-demand | 3 |
| BW card: releases link when no repo | bw | Detail More | on-demand | 3 |
| Release tag on card | all | List + Detail Plus | on-demand | 2 |
| Waiting list: name, meter, testers/25, commit | pw | Section below split (if `show_waiting`) | on-demand | 3 |
| Waiting empty state | pw | Same section | on-demand | 3 |
| Change log list (time, kind, message) | all | Bottom section / Voir tout | on-demand | 4 |
| Change log empty | all | Same | on-demand | 4 |
| Footer data sources text | all | Footer | default | 4 |
| View logos (PW/BW/WT images) | pw/bw/wt | About or detail (not hero) | on-demand | 4 |
| What’s new modal | all | Modal | on-demand | 4 |
| What’s new OK + seen-version | all | Modal | on-demand | 4 |
| Unavail drawer: intro, filter chips, list | all | Drawer | on-demand | 4 |
| Unavail item: kind, name, repo, sites, note, links | all | Drawer | on-demand | 4 |
| Settings: all fieldsets (general → about) | all | Settings drawer | on-demand | 4 |
| Settings: save/cancel/foot saved toast | all | Settings drawer | on-demand | 4 |
| Settings: test notification + result | all | Settings drawer | on-demand | 4 |
| Settings: update check + status line | all | Settings About | on-demand | 4 |
| Settings: open data folder, reset history/settings, quit | all | Settings Data | on-demand | 4 |
| Settings: glow / animations | all | Settings Display | on-demand | 4 |
| Settings: compact mode | all | **Removed** (tolerant ignore in config) | — | 4 |
| Settings: show waiting section | all | Settings Display | on-demand | 4 |
| Tray: open, check, mute, quit | n/a (Rust) | Unchanged tray menu | outside web UI | — |
| Busy overlay on body | all | `body.busy` during check | default | 1 |
| Theme class `theme-wt` / `theme-bw` | wt / bw | `body` class on view switch | default | 2–3 |
| Logo bar reference image (PW embed) | pw | Optional About | on-demand | 4 |
| i18n strings for all labels above | all | `I18N` en/fr | default | 1–4 |

**Dropped / merged (justified):**

- **Duplicate hero + first list row:** Leader appears once in leader-line; list row #1 is the same build — not duplicate information, different affordances (selection vs scan).
- **Large kickers (`///` blocks) on every section:** Replaced by single headings; kickers removed as pure chrome (text moved to tooltips or i18n help where substantive).
- **Compact mode:** Obsolete when list is already dense; setting removed (§7).
- **PW stats row as always-visible four tiles:** Partially redundant with status line and detail; moved on-demand to avoid clutter (anti-goal: do not hide unique totals — testers/reports remain in detail Metrics).

---

## 6. Implementation stages (orchestrator's call)

Stages are **internal checkpoints**, not user-facing releases. Between stages, views may be **half-migrated** (e.g. new shell while only Watcher list/detail is wired). **Do not** keep old `card()` / `wtCard()` / `bwCard()` renderers alive beside the new list/detail shell — replace in place per stage. **One user release** at the end when the user chooses to publish.

Each stage ends with: **`cargo build`**, app runs, inventory rows for that stage checked, **local git commit**, and **orchestrator review** before the next stage.

| Stage | Scope | Acceptance |
|-------|--------|------------|
| **1 — Foundation** | Slim top bar; since-last-visit block per §4.2 (+ Rust `last_window_at`); leader line; list+detail component shell; Filtres button/panel; keyboard selection skeleton; footer retained | Testable checkpoint; smoke test view switch; inventory rows stage **1** |
| **2 — Watcher view** | WT list rows, detail tabs from former `wtCard` data; compact recs; WT Filtres **GPU brand** filter; method in More; unavail sep | WT leader + recs + filter + full detail; stage **2** rows |
| **3 — PortWatch VI & BuildWatch** | PW/BW list+detail; waiting section; BW low tab + pros/cons in Par config; PW ladder/metrics | View-specific inventory rows stage **3** |
| **4 — Secondary surfaces** | Unavail drawer polish; change log placement; settings minus compact; what’s new; update flow; alerts/fatal/release; responsive pass; complete EN/FR keys | Full inventory verified; ready for single end release |

Each stage: no regression on IPC listed in §8; manual check EN + FR.

---

## 7. Builder’s calls (orchestrator’s call — user may override)

| Topic | Decision |
|-------|----------|
| **Since last visit** | **User decision:** rules in §4.2. **Orchestrator's call:** persist `last_window_at` when the window is **shown** (WebView created or window visible); via `settings:` / optional `window-shown` IPC. Fallback window 24 h if unset. |
| **Watcher GPU filter** | **User decision:** NVIDIA/AMD/all in Filtres; filter `vendors` in JS; i18n en/fr. |
| **Default list selection** | Leader (rank 1 in current filter/sort). Remember `selectedId` per `wt`/`pw`/`bw` across refresh and view changes. |
| **Keyboard** | ↑/↓ change selection; Enter opens/focuses detail; Esc closes filters panel, settings, unavail; `/` or `F` toggles Filtres (when not typing in input). |
| **Compact setting** | Remove from settings UI; `readSettings` / Rust merge **ignore** unknown `compact` in old config files. Ladder/tags always available in detail (replaces compact hide). |
| **Animations / glow** | Keep `glow` and `animations` settings and `applyDisplay()`. |
| **Builder discretion** | Exact CSS tokens, tab internal ordering, icon SVGs, precise breakpoint (800 vs 860 px), whether waiting section is collapsed by default. |

---

## 8. Constraints and integration

### Platform

- Windows **WebView2**; window default 1100×900, min 560×420 (`main.rs`).

### Data

- Payload JSON from `payload()` remains the contract; **only additive change:** expose `last_window_at` (and possibly accept updates) in `config` public object.
- Key arrays/objects unchanged: `ranked`, `waiting`, `events`, `wt`, `bw`, `unavailable`, `releaseAlerts`, `update`, etc.

### IPC (from UI via `post(message)`)

| Message | Handler (unchanged unless noted) |
|---------|----------------------------------|
| `ready` | Push `last` JSON to `window.pw.update` |
| `refresh` | `Cmd::Refresh` |
| `view:wt\|pw\|bw` | Save `config.view` |
| `settings:{json}` | `merge_settings` + apply |
| `fav:{id}` | Toggle favourites |
| `open:{url}` | `open_url` allowlist |
| `open-data`, `open-site`, `open-notif-settings` | OS actions |
| `update-check`, `update-install` | Updater |
| `seen-version` | Set `last_version` |
| `dismiss-release:{url\|all}` | Dismiss alerts |
| `reset-history`, `reset-settings`, `quit` | Worker / exit |
| `test-toast` | Test notification |
| *New optional* `window-shown` | Set `last_window_at = now()` |

### i18n

- Add keys e.g. `since.title`, `since.seeAll`, `since.partial`, `filters.btn`, `f.nvidia`, `f.amd`, `detail.tab.scores`, leader label, filter summary fragments — **both** `en` and `fr` in `I18N`.

### Links

- All external navigation stays `post('open:'+href)`; no raw `window.open` for http(s).

---

## 9. Payload reference (builder)

Fields the UI already consumes (no redesign change except config):

- **Root:** `busy`, `checkedAt`, `nextAt`, `githubAt`, `githubNextAt`, `githubError`, `error`, `fault`, `warning`, `lang`, `okAt`, `communityUpdated`, `trackerUpdated`, `totals`, `reference`, `ranked`, `waiting`, `events`, `config`, `dataDir`, `version`, `toastsBlocked`, `bw`, `wt`, `unavailable`, `releaseAlerts`, `update`.
- **Build (PW):** `id`, `name`, `repo`, `rank`, `testers`, `lab.score`, `lab.reached`, `gta`, `runsOn`, `rt`, `worksShare`, `crashesPerHour`, `hist`, `move`, `commit`, `repoBlocked`, `release`.
- **WT entry:** `score`, `conf`, `rank`, `m`, `tiers`, `pw`, `bw`, `vendors`, `vram`, `unavailable`, `hist`, `move`, `commit`, `repoBlocked`, `release`, etc.
- **BW entry:** `score`, `rank`, `status`, `verified`, `vendor`, `os`, `metrics`, `pros`, `cons`, `desc`, `lowEnd`, `hist`, `move`, `commit`, `release`, `releasesUrl`, …
- **`unavailable[]`:** `name`, `repo`, `kind`, `sites`, `note`, `notice`, `code`, `since`, `at`, `lastCommit`.

---

## 10. Document history

| Date | Event |
|------|--------|
| 2026-12-03 | Initial design spec for staged Variant A redesign |
| 2026-12-03 | User decisions: per-view since block, WT GPU Filtres; orchestrator: branch stack on 21d4e95, stage checkpoints |