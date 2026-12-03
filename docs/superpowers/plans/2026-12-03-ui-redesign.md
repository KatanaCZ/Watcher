# Watcher UI redesign (Variant A) — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the current card-heavy `src/ui.html` with the approved list + detail layout in four staged checkpoints, with `last_window_at` in Rust and browser harness verification before each orchestrator review.

**Architecture:** Single embedded `src/ui.html`; staged in-place rewrites per view (no parallel `card()` / `wtCard()` / `bwCard()` after a stage lands). Shared shell (`#redesign-shell`, `.split-a`, `.filters-panel`, `.detail-panel`) in stage 1; pure JS helpers at top of script IIFE; Rust adds only `Config.last_window_at` + `window-shown` IPC. Dev harness under `tools/ui-harness/` (not embedded, not referenced from shipped `ui.html`).

**Tech Stack:** Rust 2021, WebView2/`wry`, vanilla JS/CSS in `ui.html`, `serde_json` payload, Windows tray app.

**Spec:** `docs/superpowers/specs/2026-12-03-ui-redesign-design.md` (approved commit `11d9acf`). Base implementation stack: `21d4e95`+, local commits only until user publishes.

## Global Constraints

- One file UI: `src/ui.html` only; binary embeds HTML via `include_str!` — no bundler, no multi-file UI in the exe.
- Payload JSON shapes unchanged except `config.last_window_at` (u64 seconds, serde default `0`).
- Links: `post('open:'+url)` only; IPC names unchanged except new `window-shown`.
- EN + FR for every new `I18N` key; `lang` from payload drives `applyStatic()`.
- Views may be half-migrated between stages; one user-facing release at the end.
- Remove `compact` from settings UI; tolerate `compact` in old `config.json`.
- Anti-goals: no unreachable controls; no regression on notifications, settings, update, favourites, unavail drawer, change log, fatal/alerts.
- WT GPU filter: client-side on `vendors` only (spec exception).

## Review Focus

| Risk | Expected behaviour | Owning task / test |
|------|-------------------|-------------------|
| Old config without `last_window_at` | Deserializes as `0`; UI uses 24 h fallback for since block | Task 1.1 `config_deserialize_without_last_window_at` |
| `window-shown` while settings JSON in flight | `last_window_at` still updates; no panic on merge | Task 1.2 manual + Task 1.1 `touch_last_window_at` |
| Since block with `last_window_at` before oldest `hist` point | Shows `since.partial` note, still ≤5 lines | Task 1.4 harness vectors `sinceNetLines_partial` |
| Favourites-first with <5 changes | Favourites appear even if smaller delta | Task 1.4 vector `sinceNetLines_fav_first` |
| WT GPU filter + sort commit | List + summary text include GPU chip | Task 2.3 harness + inventory row |
| PW view while stage 2 only WT migrated | PW still renders (legacy or minimal list) until stage 3 | Stage 2 checkpoint smoke |
| Narrow ~800 px | `.split-a` stacks; detail below list | Stage 4 checkpoint harness |
| `compact: true` in saved config | Ignored; detail shows ladder/tags | Stage 4 checkpoint |

## Dev harness (all stages)

**Not shipped.** `src/ui.html` must not reference `tools/` or query flags.

| Artifact | Purpose |
|----------|---------|
| `src/watcher.rs` test `write_ui_fixture_json` | Writes `target/ui-fixture.json` via `payload(&Config::default(), &Saved::default(), false)` (extend `Saved` with minimal ranked rows as test grows) |
| `tools/ui-harness/mock-ipc.js` | `window.ipc = { postMessage(m) { window.__ipcLog = (window.__ipcLog\|\|[]).concat(m); console.log('ipc', m); } }` |
| `tools/ui-harness/patch-ui.ps1` | Reads `src/ui.html`, injects `<script src="/tools/ui-harness/mock-ipc.js"></script>` after `<body>`, writes `target/harness-ui.html` (gitignored) |
| `tools/ui-harness/harness.html` | Loads `mock-ipc.js`, fetches `../../target/ui-fixture.json`, sets iframe `target/harness-ui.html`, calls `iframe.contentWindow.pw.update(fixture)` |
| `tools/ui-harness/pure-vectors.js` | `console.assert` blocks for pure helpers (duplicated expected outputs; sync with `ui.html` when implementing) |
| `tools/ui-harness/README.md` | `cargo test write_ui_fixture_json`, `patch-ui.ps1`, `python -m http.server 8765` from repo root, open `http://localhost:8765/tools/ui-harness/harness.html` |

---

## Stage 1 — Foundation

**Inventory rows:** spec §5 stage **1** (top bar, since block, leader line, filtres shell, list/detail shell, keyboard, footer, busy).

### Task 1.1: `last_window_at` on `Config` (TDD)

**Files:**
- Modify: `src/watcher.rs` (`Config`, `Default`, `sanitized`, `public` — field auto in JSON)
- Test: `src/watcher.rs` `mod tests`

**Interfaces:**
- Produces: `Config.last_window_at: u64` (Unix seconds), default `0`, in `cfg.public()` JSON as `last_window_at`
- Consumes: Task 1.2 sets field; UI reads `data.config.last_window_at`

- [ ] **Step 1: Write failing tests**

```rust
#[test]
fn config_default_last_window_at_zero() {
    assert_eq!(Config::default().last_window_at, 0);
}

#[test]
fn config_deserialize_without_last_window_at() {
    let c: Config = serde_json::from_str(r#"{"interval_min":15}"#).unwrap();
    assert_eq!(c.last_window_at, 0);
}

#[test]
fn touch_last_window_at_updates_only_field() {
    let mut c = Config::default();
    c.last_window_at = 1_700_000_000;
    c.save(); // skip if test uses temp dir — prefer in-memory: assert public JSON contains key
    let v = c.public();
    assert_eq!(v["last_window_at"].as_u64(), Some(1_700_000_000));
}
```

- [ ] **Step 2: Run** `cargo test config_default_last_window_at config_deserialize_without_last_window_at touch_last_window_at -- --nocapture` → FAIL (field missing)

- [ ] **Step 3: Add** `pub last_window_at: u64` to `Config`, `#[serde(default)]` already on struct; `Default::default()` → `0`

- [ ] **Step 4: Run tests** → PASS

- [ ] **Step 5: Commit** `feat(config): add last_window_at for since-last-visit UI`

---

### Task 1.2: `window-shown` IPC

**Files:**
- Modify: `src/main.rs` (`UserEvent::Ipc` match, `show()` closure ~line 270)
- Modify: `src/ui.html` (call `post('window-shown')` when `window.pw.update` first runs after visible, debounced once per show)

**Interfaces:**
- Consumes: `Config.last_window_at`, `apply()`, `watcher::now()` or `std::time::SystemTime`
- Produces: IPC message `window-shown` (no payload); handler sets `config.last_window_at = now_secs`, `apply(c)`

- [ ] **Step 1: Write failing test** `window_shown_sets_last_window_at` in `src/watcher.rs` — extract `fn set_last_window_shown(c: &mut Config, now: u64) { c.last_window_at = now; }` and test it (main.rs stays thin)

- [ ] **Step 2: Run test** → FAIL

- [ ] **Step 3: Implement** `set_last_window_shown` + `main.rs` arm `"window-shown"` calling it + `apply`

- [ ] **Step 4: In `ui.html`**, after `post('ready')`, on first `pw.update` when `!document.hidden`, `post('window-shown')` once per visibility cycle (store `let shownPinged = false` reset on `visibilitychange` to visible)

- [ ] **Step 5: Commit** `feat: persist last window shown via window-shown IPC`

---

### Task 1.3: UI fixture writer test

**Files:**
- Modify: `src/watcher.rs` `mod tests`
- Create: `tools/ui-harness/README.md` (stub)

**Interfaces:**
- Produces: `target/ui-fixture.json` on disk when test runs

- [ ] **Step 1: Add test** `write_ui_fixture_json` writing `target/ui-fixture.json`, assert file contains `"last_window_at"` and `"wt"`

- [ ] **Step 2: Run** `cargo test write_ui_fixture_json` → PASS

- [ ] **Step 3: Commit** `test: dump ui payload fixture for harness`

---

### Task 1.4: Pure helpers — `sinceNetLines`, `filterSummaryText`

**Files:**
- Modify: `src/ui.html` (functions inside IIFE, before `render`)
- Create: `tools/ui-harness/pure-vectors.js`

**Interfaces:**
- Produces:
  - `sinceNetLines(opts) -> { lines: string[], partial: boolean }` where `opts = { src, lastAt, nowMs, favorites, builds, events, isFav(id) }`
  - `filterSummaryText(src, state) -> string` where `state` holds `view`, `sort`, `wtGpu`, `pwGpu`, `pwOs`, `bwTab`, `bwGpu`, `bwOs`
- Consumes: Task 1.5 `renderSinceBlock`, Task 1.6 Filtres button label; Stage 2 `applyWtVendorFilter`

**Harness vectors** (`pure-vectors.js`):

```javascript
// sinceNetLines: 3 builds, fav id 'b' small move 1, id 'a' large move 5 -> lines[0] includes 'b' or fav ordered first
// sinceNetLines: lastAt older than hist[0][0] -> partial === true
// filterSummaryText('wt', { view:'all', sort:'rank', wtGpu:'' }) -> includes EN "All" or FR "Tous"
```

- [ ] **Step 1: Add vectors** (failing until functions exist)

- [ ] **Step 2: Implement signatures** in `ui.html`; max 5 lines; sort favs first then `Math.abs(rankDelta)*1000 + Math.abs(scoreDelta)` desc

- [ ] **Step 3: Open** `pure-vectors.js` in browser console with copied functions OR run vectors after paste — document in README

- [ ] **Step 4: Commit** `feat(ui): since block and filter summary pure helpers`

---

### Task 1.5: Markup + CSS shell

**Files:**
- Modify: `src/ui.html` (HTML in `<main>`, CSS in `<style>`)

**Interfaces:**
- Produces DOM ids/classes:
  - `#since-block`, `.since`, `#since-lines`, `#since-partial`, `#since-see-all`
  - `#leader-line`, `.leader-line`, `#leader-line-name`, `#leader-line-score`
  - `.filters-wrap`, `#btn-filters`, `#filters-panel`, `.btn-filters .summary`
  - `#redesign-split`, `.split-a`, `#build-list` (`.list-a`), `#detail-panel` (`.detail-panel`), `.row-build`, `.row-build.is-sel`, `.detail-tabs`, `.detail-section`
  - Slim top bar: retitle `.nav` → `.topbar` or restyle existing `header.nav`
- Consumes: existing `#src-switch`, `#status`, `#refresh`, `#view-wt|pw|bw` (hide legacy heroes with CSS until stage 2–3 replace content)

- [ ] **Step 1: Add** mockup-aligned CSS (`split-a`, `@media (max-width: 860px)` stack)

- [ ] **Step 2: Insert** shell markup once per active view container (shared blocks above `#view-wt` content)

- [ ] **Step 3: i18n keys** `since.title`, `since.seeAll`, `since.partial`, `filters.btn`, `leader.lbl` (en/fr in `I18N`)

- [ ] **Step 4: Commit** `feat(ui): redesign layout shell and styles`

---

### Task 1.6: Selection, keyboard, `renderShell`

**Files:**
- Modify: `src/ui.html`

**Interfaces:**
- Produces:
  - `const selByView = { wt: null, pw: null, bw: null }` (build id string)
  - `selectBuild(id)`, `renderShellList(builds, cardRenderer)` — stage 2–3 pass view-specific row/detail renderers
  - `renderSinceBlock()`, `renderLeaderLine(leader)`, `toggleFiltersPanel()`, keyboard on `document` (`ArrowUp`, `ArrowDown`, `Enter`, `Escape`, `/`, `f`)
- Consumes: `sinceNetLines`, `filterSummaryText`, `post('view:…')`, existing `src`, `data`

- [ ] **Step 1: Wire** `#since-see-all` → scroll/focus `#log`

- [ ] **Step 2: Implement** selection persistence across `render()` and view switch

- [ ] **Step 3: Default** selection = leader id from current filtered list

- [ ] **Step 4: Commit** `feat(ui): list selection and keyboard skeleton`

---

### Task 1.7: Stage 1 checkpoint

**Files:**
- Create: `tools/ui-harness/harness.html`, `tools/ui-harness/mock-ipc.js`, `tools/ui-harness/patch-ui.ps1`
- Modify: `tools/ui-harness/README.md`

- [ ] **Run** `cargo build --release` and `cargo test` → all pass

- [ ] **Harness:** patch → load fixture → top bar + since block + empty list + filtres toggles; toggle `lang` in fixture object; resize 800px → stacked split

- [ ] **Real app:** open window → `window-shown` once; `config.json` gains `last_window_at`; view switch works

- [ ] **Inventory:** tick spec §5 stage **1** rows

- [ ] **Local commit** `chore(ui): stage 1 foundation checkpoint`

- [ ] **STOP: orchestrator review before stage 2**

---

## Stage 2 — Watcher view

**Inventory rows:** spec §5 stage **2** (WT list/detail, recs, WT GPU filter, method, unavail sep, WT detail tabs).

### Task 2.1: WT list + detail (replace `wtCard`)

**Files:**
- Modify: `src/ui.html` — remove `wtCard` / `#wt-race` card list; implement `renderWtListRow(b)`, `renderWtDetail(b, tab)`

**Interfaces:**
- Produces: `renderWtListRow(b) -> string` (rank, name, score, ≤2 tags), `renderWtDetail(b, activeTab)` with tabs `scores|metrics|pc|plus` (i18n `detail.tab.scores`, `detail.tab.metrics`, `detail.tab.pc`, `detail.tab.plus`)
- Consumes: `renderShellList`, `selByView.wt`, data `d.wt.ranked`

- [ ] **Step 1: Port** fields from `wtCard()` into detail tabs per spec §4.6 table

- [ ] **Step 2: Wire** `renderWT(d)` to shell only (no `#wt-race` ol)

- [ ] **Step 3: Commit** `feat(ui): watcher list and detail panel`

---

### Task 2.2: Compact recommendations + leader line

**Files:**
- Modify: `src/ui.html` (`#view-wt` recs section, hide `#wt-leader-name` heroes)

**Interfaces:**
- Consumes: `renderLeaderLine`, `#wt-tier`, `#wt-recs`, `#wt-profile` (short subtitle)

- [ ] **Step 1: Restyle** `.recs-grid` per mockup; keep `wtTier` chip handler

- [ ] **Step 2: Leader line** from `d.wt.ranked[0]`

- [ ] **Step 3: Commit** `feat(ui): compact WT recs and leader line`

---

### Task 2.3: WT GPU filter + `applyWtVendorFilter`

**Files:**
- Modify: `src/ui.html`

**Interfaces:**
- Produces: `let wtGpu = ''` (`'' | 'nvidia' | 'amd'`), chip group `#wt-gpu-filter`, i18n `f.nvidia`, `f.amd`, `applyWtVendorFilter(rows, wtGpu) -> rows` (match `b.vendors` includes brand, case-insensitive)
- Consumes: `filterSummaryText`, `#filters-panel` WT row

- [ ] **Step 1: Add chips** in filters panel (stage 2 only for `src==='wt'`)

- [ ] **Step 2: Harness** vector: `applyWtVendorFilter([{vendors:['nvidia']}], 'amd').length === 0`

- [ ] **Step 3: Commit** `feat(ui): watcher GPU brand filter`

---

### Task 2.4: Method, unavail sep, favourites in detail

**Files:**
- Modify: `src/ui.html`

- [ ] **Step 1: Move** `#wt-method` content to detail tab **plus**

- [ ] **Step 2: Keep** `unavail-sep` list marker when `b.unavailable` boundary in sorted rows

- [ ] **Step 3: Commit** `feat(ui): WT method and unavailable builds in detail`

---

### Task 2.5: Stage 2 checkpoint

- [ ] `cargo build --release` + `cargo test`

- [ ] **Harness:** WT view — select row, tabs switch; GPU filter; since block WT-only lines; EN/FR switch `data.lang`

- [ ] **Real app:** WT full detail; PW/BW may be minimal/broken until stage 3 (expected)

- [ ] **Inventory** stage **2**

- [ ] **Commit** `chore(ui): stage 2 watcher checkpoint`

- [ ] **STOP: orchestrator review before stage 3**

---

## Stage 3 — PortWatch VI & BuildWatch

**Inventory rows:** spec §5 stage **3**.

### Task 3.1: PW list + detail (replace `card`)

**Files:**
- Modify: `src/ui.html` — remove PW `card()` from `#race`; `renderPwListRow(b)`, `renderPwDetail(b, tab)`

**Interfaces:**
- Produces: PW filter chips remain in `#filters-panel` (`#pw-gpu`, `#pw-os` ids or new ids **consume same** `pwGpu`, `pwOs`, `view`, `sort` vars)
- Consumes: `pwFilter`, `renderShellList`, ladder/metrics in detail tabs

- [ ] **Step 1: Migrate** `card()` data to list row + detail

- [ ] **Step 2: Commit** `feat(ui): portwatch list and detail`

---

### Task 3.2: Waiting section

**Files:**
- Modify: `src/ui.html` `#waiting-section`

- [ ] **Step 1: Place** below `#redesign-split` when `src==='pw'` and `config.show_waiting`

- [ ] **Step 2: Commit** `feat(ui): waiting builds section placement`

---

### Task 3.3: BW list + detail (replace `bwCard`)

**Files:**
- Modify: `src/ui.html`

**Interfaces:**
- Produces: `renderBwListRow`, `renderBwDetail`; `bwTab`, `openPc` pros/cons in tab **pc**; low-end tab via existing `bwTab === 'low'`

- [ ] **Step 1: Migrate** `bwCard()` including metrics, desc, pros/cons

- [ ] **Step 2: Commit** `feat(ui): buildwatch list and detail`

---

### Task 3.4: Stage 3 checkpoint

- [ ] `cargo build --release` + `cargo test`

- [ ] **Harness:** all three views; PW waiting toggle in fixture config; BW low tab; filters summary per view

- [ ] **Real app:** smoke all views; favourites; commit line opens via mock ipc log

- [ ] **Inventory** stage **3**

- [ ] **Commit** `chore(ui): stage 3 portwatch and buildwatch checkpoint`

- [ ] **STOP: orchestrator review before stage 4**

---

## Stage 4 — Secondary surfaces

**Inventory rows:** spec §5 stage **4**.

### Task 4.1: Change log placement + alerts/fatal/release

**Files:**
- Modify: `src/ui.html`

- [ ] **Step 1:** `#log` section remains reachable from `#since-see-all`; release/unavail/update paths unchanged

- [ ] **Step 2: Commit** `fix(ui): change log and alert surfaces`

---

### Task 4.2: Settings — remove compact; drawer polish

**Files:**
- Modify: `src/ui.html` (`#compact` row remove; `readSettings` may still read but omit from save)

- [ ] **Step 1: Remove** compact row from `#settings` form and `applyDisplay` compact toggling for ladder (always show in detail)

- [ ] **Step 2: Commit** `refactor(ui): drop compact setting from UI`

---

### Task 4.3: Responsive + i18n sweep + themes

**Files:**
- Modify: `src/ui.html`

- [ ] **Step 1:** Verify `theme-wt` / `theme-bw`, breakpoint ~860px, status line truncation

- [ ] **Step 2: Grep** new keys have `en` + `fr`

- [ ] **Step 3: Commit** `chore(ui): responsive pass and i18n completion`

---

### Task 4.4: Final checkpoint

- [ ] `cargo build --release` + `cargo test`

- [ ] **Harness checklist:** top bar, since (per view, partial note), leader, filtres all views, WT GPU, keyboard, 800px, EN/FR, drawers open (manual in patched harness or app)

- [ ] **Real app:** update flow, settings save, unavail drawer, what's new, favourites, notifications settings untouched

- [ ] **Full inventory** §5

- [ ] **Commit** `chore(ui): stage 4 complete — redesign ready for release`

- [ ] **STOP: orchestrator review; user decides publish**

---

## Cross-stage interface summary

| Name | Type | Introduced | Used by |
|------|------|------------|---------|
| `Config.last_window_at` | `u64` | Task 1.1 | UI, Task 1.2 |
| IPC `window-shown` | message | Task 1.2 | UI ping |
| `sinceNetLines(opts)` | fn → `{lines, partial}` | Task 1.4 | `renderSinceBlock` |
| `filterSummaryText(src, state)` | fn → `string` | Task 1.4 | `#btn-filters .summary` |
| `selByView` | object | Task 1.6 | all renderers |
| `renderShellList` / `selectBuild` | fn | Task 1.6 | Tasks 2.1, 3.1, 3.3 |
| `wtGpu` / `applyWtVendorFilter` | state + fn | Task 2.3 | `renderWT` |
| `renderWtListRow` / `renderWtDetail` | fn | Task 2.1 | `renderWT` |
| `renderPwListRow` / `renderPwDetail` | fn | Task 3.1 | `render()` pw branch |
| `renderBwListRow` / `renderBwDetail` | fn | Task 3.3 | `renderBW` |
| i18n `since.*`, `filters.btn`, `f.nvidia`, `f.amd`, `detail.tab.*` | keys | Tasks 1.5–4 | `applyStatic`, `t()` |

## Self-review (plan vs spec)

- §4.2 since rules → Tasks 1.4, 1.6, harness vectors
- §4.5 WT GPU → Task 2.3
- §6 stages / no dual card renderers → each stage replaces per view
- §7 IPC/settings → Tasks 1.1–1.2, 4.2
- Harness not in binary → `tools/` + `target/harness-ui.html` only

---

## Execution handoff

Plan saved to `docs/superpowers/plans/2026-12-03-ui-redesign.md`. **One worker session per stage** should read this plan + the spec only.

**Task counts:** Stage 1: **7** tasks (6 work + checkpoint) · Stage 2: **5** · Stage 3: **4** · Stage 4: **4** · **Total 20 tasks**.

**Harness:** `cargo test write_ui_fixture_json` → `target/ui-fixture.json`; `patch-ui.ps1` → `target/harness-ui.html` with mocked `window.ipc`; `harness.html` loads fixture into UI for browser checks; `pure-vectors.js` asserts helper outputs without JS test framework.