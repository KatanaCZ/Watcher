# Watcher UI harness (not shipped)

Browser checks for the `src/ui.html` redesign without the Rust binary.

## Steps

1. **Fixture** — writes `target/ui-fixture.json` from live PortWatch/BuildWatch files when present:

   ```bash
   cargo test write_ui_fixture_json -- --nocapture
   ```

2. **Patch UI** — injects mock IPC and writes `target/harness-ui.html`:

   ```powershell
   .\tools\ui-harness\patch-ui.ps1
   ```

3. **Serve** from the repository root:

   ```bash
   python -m http.server 8765
   ```

4. **Open** [http://localhost:8765/tools/ui-harness/harness.html](http://localhost:8765/tools/ui-harness/harness.html)

The iframe loads the patched UI; the parent page calls `iframe.contentWindow.pw.update(fixture)`.

### Harness surface toggles (stage 4)

Open `http://localhost:8765/tools/ui-harness/harness.html` (query params optional):

| Toggle / flag | Effect |
|---------------|--------|
| `default` | Unmodified fixture |
| `fatal` | Data fault full-screen |
| `offline` | Stale-data alert (not fatal) |
| `notif` | Notifications blocked warning |
| `warning` | PW warning + GitHub error alerts (`config.view` → pw) |
| `release` | Two favourite release banners + dismiss all |
| `update` | Green update button in the top bar |
| `whatsnew` | What’s new modal (`last_version` 1.0.0 → current 1.6.2) |
| `unavail` | Opens unavailable-repos drawer (sample rows if empty) |
| `settings` | Opens settings drawer |
| FR checkbox | `fixture.lang = fr` |
| compact in config | Sets `config.compact: true` (UI must ignore) |

URL examples: `?surface=fatal`, `?surface=release&lang=fr`, `?surface=settings&compact=1`

| `bare=1` | Hides the harness toolbar (full-height iframe) |
| `view=wt` / `pw` / `bw` | Sets `config.view` before rendering |
| `select=1` | Selects the second build in the race (detail panel filled) |

Screenshot example: `?bare=1&view=wt&select=1`

## Pure helpers

`pure-vectors.js` holds duplicated expected outputs for `sinceNetLines` and `filterSummaryText`. Run in the browser console or with Node:

```bash
node tools/ui-harness/pure-vectors.js
```

Sync vectors when helper logic in `src/ui.html` changes.