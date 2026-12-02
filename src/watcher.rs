//! Background worker: polls PortWatch VI, BuildWatch and GitHub, diffs against the
//! last saved state, raises Windows toasts and hands a JSON payload to the UI.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use crate::i18n::{self, Msg};

const BASE: &str = "https://portwatch-vi.xyz/data/";

/// Data URL, overridable with WATCHER_DATA_BASE (for testing error screens).
fn base() -> String {
    std::env::var("WATCHER_DATA_BASE").unwrap_or_else(|_| BASE.to_string())
}
const BW_URL: &str = "https://buildwatch.online/builds.js";

/// BuildWatch data URL, overridable with WATCHER_BW_URL (for testing error screens).
fn bw_url() -> String {
    std::env::var("WATCHER_BW_URL").unwrap_or_else(|_| BW_URL.to_string())
}
const UA: &str = "watcher/1.1";
const PW_NAME: &str = "PortWatch VI";
const BW_NAME: &str = "BuildWatch";
/// Testers a build needs in one ray-tracing mode before that mode is ranked (site: LAB_MIN_TESTERS).
const MIN_TESTERS: f64 = 25.0;
const MAX_EVENTS: usize = 80;
/// Smallest score move that is logged (notifications use `score_threshold`).
const LOG_SCORE_DELTA: f64 = 0.05;
/// How long a rank/score move stays visible in the UI.
const MOVE_TTL: u64 = 24 * 3600;

pub enum Cmd {
    Refresh,
    /// Ask GitHub for the latest Watcher release now.
    UpdateCheck,
    /// Hide an in-app release banner (by release URL, or "all").
    DismissRelease(String),
    /// Download, verify and hand over the latest release (see `run`'s `restart`).
    UpdateInstall,
    /// The GitHub token was set or removed: forget the last GitHub error and check right away.
    GithubNow,
    ConfigChanged,
    ResetHistory,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("PortWatchWatcher");
    let _ = fs::create_dir_all(&dir);
    dir
}

// ---------- config ----------

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    // checks
    pub interval_min: u64,
    pub github_enabled: bool,
    pub github_interval_min: u64,
    pub github_token: Option<String>,
    // notifications
    pub notify: bool,
    pub notify_rank: bool,
    pub notify_score: bool,
    pub score_threshold: f64,
    pub notify_new: bool,
    pub notify_left: bool,
    pub notify_commits: bool,
    pub notify_every_update: bool,
    pub top_n: usize,
    pub favorites_only: bool,
    pub favorites: Vec<String>,
    /// "" = silent, else Default / IM / Mail / Reminder / SMS.
    pub sound: String,
    /// Toasts stay on screen until dismissed.
    pub persistent: bool,
    // window
    pub autostart: bool,
    pub start_minimized: bool,
    pub close_to_tray: bool,
    // display
    pub compact: bool,
    pub animations: bool,
    pub glow: bool,
    pub show_waiting: bool,
    /// "auto" (Windows language), "en" or "fr".
    pub language: String,
    // sources
    /// Follow PortWatch VI / BuildWatch at all.
    pub pw_enabled: bool,
    pub bw_enabled: bool,
    /// Send notifications for each site.
    pub notify_pw: bool,
    pub notify_bw: bool,
    /// Notify when the Watcher ranking (both sites combined) changes.
    pub notify_wt: bool,
    /// View shown in the window: "wt" (Watcher ranking), "pw" or "bw".
    pub view: String,
    /// Look for a new Watcher release at start and every few hours.
    pub check_updates: bool,
    /// Version whose "what's new" was last shown ("0": an install that predates this setting).
    pub last_version: String,
    /// Builds' own releases: "fav" (favourites, shown on screen), "all" or "off".
    pub notify_releases: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            interval_min: 15,
            github_enabled: true,
            github_interval_min: 15,
            github_token: None,
            notify: true,
            notify_rank: true,
            notify_score: true,
            score_threshold: 0.1,
            notify_new: true,
            notify_left: true,
            notify_commits: true,
            notify_every_update: false,
            top_n: 0,
            favorites_only: false,
            favorites: Vec::new(),
            sound: "Default".into(),
            persistent: false,
            autostart: false,
            start_minimized: false,
            close_to_tray: true,
            compact: false,
            animations: true,
            glow: true,
            show_waiting: true,
            language: "auto".into(),
            pw_enabled: true,
            bw_enabled: true,
            notify_pw: true,
            notify_bw: true,
            notify_wt: false,
            view: "wt".into(),
            check_updates: true,
            last_version: String::new(),
            notify_releases: "fav".into(),
        }
    }
}

impl Config {
    fn path() -> PathBuf {
        data_dir().join("config.json")
    }
    pub fn load() -> Self {
        let Ok(raw) = fs::read_to_string(Self::path()) else {
            let c = Config::default();
            c.save();
            return c;
        };
        // Notepad and PowerShell may add a UTF-8 BOM, which serde_json rejects.
        match serde_json::from_str::<Config>(raw.trim_start_matches('\u{feff}')) {
            Ok(c) => c.sanitized(),
            Err(e) => {
                // Keep the broken file for the user instead of silently overwriting it.
                log_line(&format!("config.json unreadable ({e}), saved as config.bad.json, using defaults"));
                let _ = fs::rename(Self::path(), data_dir().join("config.bad.json"));
                let c = Config::default();
                c.save();
                c
            }
        }
    }
    pub fn save(&self) {
        let _ = fs::write(Self::path(), serde_json::to_string_pretty(self).unwrap_or_default());
    }
    /// Clamp values the UI or a hand edit could set out of range.
    pub fn sanitized(mut self) -> Self {
        self.interval_min = self.interval_min.clamp(1, 1440);
        self.github_interval_min = self.github_interval_min.clamp(5, 1440);
        self.score_threshold = if self.score_threshold.is_finite() { self.score_threshold.clamp(0.0, 100.0) } else { 0.1 };
        self.top_n = self.top_n.min(100);
        if !["", "Default", "IM", "Mail", "Reminder", "SMS"].contains(&self.sound.as_str()) {
            self.sound = "Default".into();
        }
        self.github_token = self.github_token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        if !self.pw_enabled && !self.bw_enabled {
            self.pw_enabled = true;
        }
        if !["wt", "pw", "bw"].contains(&self.view.as_str()) {
            self.view = "wt".into();
        }
        if self.view == "pw" && !self.pw_enabled {
            self.view = "bw".into();
        }
        if self.view == "bw" && !self.bw_enabled {
            self.view = "pw".into();
        }
        if !["fav", "all", "off"].contains(&self.notify_releases.as_str()) {
            self.notify_releases = "fav".into();
        }
        if !["auto", "en", "fr"].contains(&self.language.as_str()) {
            self.language = "auto".into();
        }
        self.favorites.sort();
        self.favorites.dedup();
        self
    }
    /// The config as the UI sees it: the token never leaves the process.
    pub fn public(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Some(o) = v.as_object_mut() {
            o.remove("github_token");
            o.insert("has_token".into(), json!(self.github_token.is_some()));
        }
        v
    }
}

pub type SharedConfig = Arc<Mutex<Config>>;

// ---------- persisted state ----------

#[derive(Serialize, Deserialize, Clone)]
struct Commit {
    sha: String,
    date: String,
    message: String,
    url: String,
    etag: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
struct Rank {
    rank: usize,
    score: f64,
}

#[derive(Serialize, Deserialize, Clone)]
struct Move {
    prev_rank: Option<usize>,
    prev_score: Option<f64>,
    at: u64,
}

#[derive(Serialize, Deserialize, Clone)]
struct Ev {
    t: u64,
    kind: String,
    text: String,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    /// "pw" or "bw" ("" = a shared event, such as a commit).
    #[serde(default = "default_src")]
    src: String,
}

fn default_src() -> String {
    "pw".into()
}

#[derive(Serialize, Deserialize, Clone)]
struct BwRank {
    rank: usize,
    score: f64,
    #[serde(default)]
    status: String,
}

/// Everything Watcher keeps about BuildWatch.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct BwState {
    etag: Option<String>,
    /// Parsed builds.js, without the heavy fields (images, long details).
    data: Option<Value>,
    ranks: HashMap<String, BwRank>,
    moves: HashMap<String, Move>,
    checked_at: u64,
    ok_at: u64,
    error_msg: Option<Msg>,
    fault: Option<Fault>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Fault {
    #[serde(default)]
    msg: Msg,
    since: u64,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Saved {
    community_etag: Option<String>,
    community: Option<Value>,
    tracker_etag: Option<String>,
    tracker_updated: Option<String>,
    /// lowercase repo -> stats.pushedAt from tracker.json (fallback when GitHub is not checked yet).
    pushed: HashMap<String, String>,
    commits: HashMap<String, Commit>,
    ranks: HashMap<String, Rank>,
    moves: HashMap<String, Move>,
    events: Vec<Ev>,
    checked_at: u64,
    github_at: u64,
    github_msg: Option<Msg>,
    error_msg: Option<Msg>,
    /// Blocking problem: the site's data can no longer be read (format changed, file gone, access refused).
    fault: Option<Fault>,
    /// Non-blocking problem (tracker.json unreadable).
    warning_msg: Option<Msg>,
    /// Last successful read of the site's data.
    ok_at: u64,
    bw: BwState,
    /// Score history: "pw:<id>", "bw:<...>", "wt:<...>" -> [[unix time, score], ...], one point per change.
    hist: HashMap<String, Vec<[f64; 2]>>,
    wt_ranks: HashMap<String, Rank>,
    wt_moves: HashMap<String, Move>,
    /// Sites that fed the last Watcher ranking ("pw+bw", "pw", "bw"): a change resets the comparison.
    wt_sig: String,
    /// lowercase repo -> last time GitHub was asked about it (rotation when the request budget is short).
    gh_seen: HashMap<String, u64>,
    /// lowercase repo -> taken down (HTTP 451, usually DMCA) or gone (404 / 410). Re-checked once a day.
    gh_blocked: HashMap<String, Blocked>,
    /// PortWatch tracker entries that are taken down, gone or have no public code (from tracker.json).
    pw_gone: Vec<Value>,
    update: UpdateInfo,
    /// lowercase repo -> latest release seen (from github.com/<repo>/releases.atom).
    releases: HashMap<String, Release>,
    /// Releases of favourite builds not dismissed yet: banners in the window.
    release_alerts: Vec<ReleaseAlert>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Release {
    id: String,
    title: String,
    url: String,
    date: String,
    etag: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
struct ReleaseAlert {
    name: String,
    repo: String,
    title: String,
    url: String,
    date: String,
    t: u64,
}

/// The latest Watcher release on GitHub, and where an install stands.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct UpdateInfo {
    checked_at: u64,
    latest: Option<String>,
    page: Option<String>,
    asset: Option<String>,
    sha256: Option<String>,
    notified: Option<String>,
    /// Bold headlines of the release's "## New" section, for the update button's tooltip.
    highlights: Vec<String>,
    /// "", "downloading" or "error" (not kept across launches).
    #[serde(skip)]
    state: String,
    #[serde(skip)]
    error: Option<Msg>,
}

const UPDATE_REPO: &str = "KatanaCZ/Watcher";
const UPDATE_EVERY: u64 = 6 * 3600;

/// "1.4.0" < "1.10.0": compare numerically, ignoring a leading "v".
fn newer(latest: &str, current: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> { v.trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0)).collect() };
    parts(latest) > parts(current)
}

fn check_update(agent: &ureq::Agent, cfg: &Config, st: &mut Saved) {
    st.update.checked_at = now();
    let url = format!("https://api.github.com/repos/{UPDATE_REPO}/releases/latest");
    let Ok(Some((body, _))) = get(agent, &url, None, cfg.github_token.as_deref()) else {
        return;
    };
    let Ok(rel) = serde_json::from_str::<Value>(&body) else { return };
    let Some(tag) = rel["tag_name"].as_str() else { return };
    let asset = rel["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["name"].as_str() == Some("Watcher.exe"))
        .and_then(|a| a["browser_download_url"].as_str())
        .filter(|u| u.starts_with(&format!("https://github.com/{UPDATE_REPO}/releases/download/")))
        .map(String::from);
    // The release notes end with "SHA-256 of `Watcher.exe`: `<64 hex>`".
    let notes = rel["body"].as_str().unwrap_or("");
    let sha256 = notes.find("SHA-256 of `Watcher.exe`: `").and_then(|i| {
        let h = &notes[i + "SHA-256 of `Watcher.exe`: `".len()..];
        let h = &h[..h.find('`')?];
        (h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_lowercase())
    });
    // Headlines: the **bold** lead of each line in the "## New" section, at most five.
    let new_section = notes.find("## New").map(|i| &notes[i..]).map(|s| match s[3..].find("\n## ") {
        Some(j) => &s[..j + 3],
        None => s,
    });
    st.update.highlights = new_section
        .unwrap_or("")
        .split("**")
        .skip(1)
        .step_by(2)
        .map(|h| h.trim().trim_end_matches(':').to_string())
        .filter(|h| !h.is_empty() && h.len() < 120)
        .take(5)
        .collect();
    st.update.latest = Some(tag.trim_start_matches('v').to_string());
    st.update.page = rel["html_url"].as_str().filter(|u| u.starts_with("https://github.com/")).map(String::from);
    st.update.asset = asset;
    st.update.sha256 = sha256;
    let available = newer(tag, env!("CARGO_PKG_VERSION"));
    if available && st.update.notified.as_deref() != Some(tag) && cfg.notify {
        st.update.notified = Some(tag.to_string());
        let _ = toast(cfg, &i18n::t("toast.update"), &[i18n::ta("toast.update.body", [tag.trim_start_matches('v')])]);
    }
}

/// Downloads the release, checks its SHA-256 against the release notes and writes it next to the
/// running exe as Watcher.new.exe. Returns that path.
fn download_update(agent: &ureq::Agent, st: &Saved) -> Result<PathBuf, Msg> {
    use sha2::{Digest, Sha256};
    let (Some(url), Some(expected)) = (st.update.asset.clone(), st.update.sha256.clone()) else {
        return Err(Msg::plain("upd.err.nohash"));
    };
    let mut resp = agent.get(&url).header("User-Agent", UA).call().map_err(|e| Msg::new("upd.err.download", [e.to_string()]))?;
    if resp.status().as_u16() >= 400 {
        return Err(Msg::new("upd.err.download", [format!("HTTP {}", resp.status().as_u16())]));
    }
    let bytes = resp.body_mut().with_config().limit(64 * 1024 * 1024).read_to_vec().map_err(|e| Msg::new("upd.err.download", [e.to_string()]))?;
    let got: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if got != expected {
        log_line(&format!("update: SHA-256 mismatch (expected {expected}, got {got})"));
        return Err(Msg::plain("upd.err.hash"));
    }
    let exe = std::env::current_exe().map_err(|e| Msg::new("upd.err.write", [e.to_string()]))?;
    let new = exe.with_file_name("Watcher.new.exe");
    fs::write(&new, &bytes).map_err(|e| Msg::new("upd.err.write", [e.to_string()]))?;
    log_line(&format!("update: {} bytes downloaded and verified", bytes.len()));
    Ok(new)
}

#[derive(Serialize, Deserialize, Clone)]
struct Blocked {
    code: u16,
    since: u64,
    /// GitHub's page for the takedown notice (451 answers carry it).
    #[serde(default)]
    notice: Option<String>,
    #[serde(default)]
    reason: Option<String>,
}

/// How often a taken-down or missing repository is asked about again.
const BLOCKED_RECHECK: u64 = 24 * 3600;

impl Saved {
    fn path() -> PathBuf {
        data_dir().join("state.json")
    }
    fn load() -> Self {
        fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    fn save(&self) {
        if let Ok(s) = serde_json::to_string(self) {
            let tmp = Self::path().with_extension("tmp");
            if fs::write(&tmp, s).is_ok() {
                let _ = fs::rename(&tmp, Self::path());
            }
        }
    }
    fn log(&mut self, kind: &str, id: Option<&str>, msg: Msg) {
        self.log_src("pw", kind, id, msg);
    }
    fn log_src(&mut self, src: &str, kind: &str, id: Option<&str>, msg: Msg) {
        self.events.insert(0, Ev { t: now(), kind: kind.into(), text: msg.text, id: id.map(String::from), code: Some(msg.code), args: msg.args, src: src.into() });
        self.events.truncate(MAX_EVENTS);
    }
}

// ---------- HTTP ----------

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        // A renamed GitHub repository answers with a redirect to the same API host. By default the token
        // would be dropped on the way, and the anonymous request then hits the 60/h limit. Keep it, but only
        // when the redirect stays on the same host, so it is never sent anywhere else.
        .redirect_auth_headers(ureq::config::RedirectAuthHeaders::SameHost)
        // Error answers come back as responses so their body can be read (see LAST_ERROR_BODY).
        .http_status_as_error(false)
        .build()
        .into()
}

thread_local! {
    /// Body of the last error answer on this thread (the worker): GitHub explains a 451 there.
    static LAST_ERROR_BODY: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn last_error_body() -> String {
    LAST_ERROR_BODY.with(|b| b.borrow().clone())
}

/// GET with If-None-Match. Ok(None) on 304.
fn get(agent: &ureq::Agent, url: &str, etag: Option<&str>, token: Option<&str>) -> Result<Option<(String, Option<String>)>, String> {
    let mut req = agent.get(url).header("User-Agent", UA);
    if let Some(e) = etag {
        req = req.header("If-None-Match", e);
    }
    if url.starts_with("https://api.github.com/") {
        req = req.header("Accept", "application/vnd.github+json");
        if let Some(t) = token {
            req = req.header("Authorization", &format!("Bearer {t}"));
        }
    }
    let mut resp = match req.call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(code)) => return Err(format!("HTTP {code}")),
        Err(e) => return Err(e.to_string()),
    };
    let status = resp.status().as_u16();
    if status == 304 {
        return Ok(None);
    }
    if status >= 400 {
        let body = resp.body_mut().with_config().limit(64 * 1024).read_to_string().unwrap_or_default();
        LAST_ERROR_BODY.with(|b| *b.borrow_mut() = body);
        return Err(format!("HTTP {status}"));
    }
    let et = resp.headers().get("etag").and_then(|v| v.to_str().ok()).map(String::from);
    let body = resp.body_mut().with_config().limit(32 * 1024 * 1024).read_to_string().map_err(|e| e.to_string())?;
    Ok(Some((body, et)))
}

fn valid_repo(r: &str) -> bool {
    let mut parts = r.split('/');
    let ok = |p: Option<&str>| p.is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)));
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

// ---------- ranking (mirrors the site's labViews('')) ----------

fn f(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

/// One build in one RT mode, or None when that mode has no testers.
fn mode_view(id: &str, b: &Value, mode: &str) -> Option<Value> {
    let m = b.get("modes").and_then(|m| m.get(mode));
    let mut v = b.as_object()?.clone();
    v.insert("id".into(), json!(id));
    v.remove("modes");
    if b.get("rt").and_then(Value::as_str) == Some(mode) {
        let t = m.and_then(|m| f(&m["testers"])).or_else(|| f(&b["testers"])).unwrap_or(0.0);
        v.insert("testers".into(), json!(t));
    } else {
        let m = m?;
        let t = f(&m["testers"]).unwrap_or(0.0);
        if t <= 0.0 {
            return None;
        }
        if m.get("lab").is_some() {
            for (k, val) in m.as_object()? {
                v.insert(k.clone(), val.clone());
            }
        } else {
            let score = f(&m["score"])?;
            v.insert("short".into(), json!(true));
            v.insert("withEvidence".into(), Value::Null);
            v.insert("gta".into(), json!({ "fps": m["fps"], "render": m["render"] }));
            v.insert("lab".into(), json!({ "score": score, "reached": if score >= 30.0 { json!("playable") } else { Value::Null } }));
        }
        v.insert("testers".into(), json!(t));
        v.insert("rt".into(), json!(mode));
    }
    f(&v.get("lab")?["score"])?;
    Some(Value::Object(v))
}

// ---------- where a PortWatch build runs (mirrors the site's labGpus / labSystems) ----------

/// Reports a brand or system needs before it is labelled (site: LAB_GPU_MIN_REPORTS).
const PW_MIN_REPORTS: f64 = 5.0;
/// It "works" at this share of the best brand's / system's frame rate or more (site: LAB_GPU_SHARE).
const PW_WORKS_SHARE: f64 = 0.5;
/// Builds that run on one system only, whatever the reports say (site: LAB_PLATFORMS).
const PW_ONLY_ON: [(&str, &str); 2] = [("victory-xmem", "Linux"), ("vktory", "Linux")];

/// One label per brand or system with enough reports: judged with RT off when it has enough reports
/// there, else with RT on, against the best one in that same mode.
fn pw_runs_on_key(b: &Value, key: &str, names: &[&str]) -> Vec<Value> {
    let mut rows: Vec<(&str, Vec<(&str, f64, f64)>)> = Vec::new();
    let mut best: HashMap<&str, f64> = HashMap::new();
    for m in ["off", "on"] {
        let src = if b["rt"].as_str() == Some(m) { b } else { &b["modes"][m] };
        let mut row = Vec::new();
        for n in names {
            let x = &src[key][*n];
            if let (Some(r), Some(fps)) = (f(&x["reports"]), f(&x["fps"])) {
                if r >= PW_MIN_REPORTS {
                    row.push((*n, fps, r));
                    let e = best.entry(m).or_insert(fps);
                    if fps > *e {
                        *e = fps;
                    }
                }
            }
        }
        rows.push((m, row));
    }
    let mut out: Vec<(bool, f64, Value)> = Vec::new();
    for n in names {
        if let Some((m, (_, fps, reports))) = rows.iter().find_map(|(m, row)| row.iter().find(|(x, ..)| x == n).map(|r| (*m, *r))) {
            let works = fps >= best.get(m).copied().unwrap_or(0.0) * PW_WORKS_SHARE;
            out.push((works, reports, json!({ "name": n, "works": works, "fps": fps, "reports": reports })));
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
    out.into_iter().map(|(_, _, v)| v).collect()
}

/// `{ gpus: [...], systems: [...] }` for a PortWatch build. A build with no measured Windows label is
/// assumed to be a Windows build, as on the site.
fn pw_runs_on(b: &Value, id: &str) -> Value {
    let gpus = pw_runs_on_key(b, "byVendor", &["AMD", "NVIDIA", "Intel"]);
    let systems = match PW_ONLY_ON.iter().find(|(k, _)| *k == id) {
        Some((_, only)) => vec![json!({ "name": only, "works": true, "only": true })],
        None => {
            let mut v = pw_runs_on_key(b, "byOs", &["Windows", "Linux"]);
            if !v.iter().any(|x| x["name"] == "Windows") {
                v.insert(0, json!({ "name": "Windows", "works": true, "assumed": true }));
            }
            v
        }
    };
    json!({ "gpus": gpus, "systems": systems })
}

fn score_of(v: &Value) -> f64 {
    f(&v["lab"]["score"]).unwrap_or(0.0)
}
fn testers_of(v: &Value) -> f64 {
    f(&v["testers"]).unwrap_or(0.0)
}
fn id_of(v: &Value) -> String {
    v["id"].as_str().unwrap_or_default().to_string()
}
fn name_of(v: &Value) -> String {
    v["name"].as_str().or(v["id"].as_str()).unwrap_or("?").to_string()
}
fn repo_of(v: &Value) -> Option<String> {
    v["repo"].as_str().filter(|r| valid_repo(r)).map(String::from)
}

fn rank_builds(c: &Value) -> (Vec<Value>, Vec<Value>) {
    let mut ranked = Vec::new();
    let mut waiting = Vec::new();
    let Some(builds) = c.get("builds").and_then(Value::as_object) else { return (ranked, waiting) };
    let by_score = |a: &Value, b: &Value| score_of(b).total_cmp(&score_of(a)).then(testers_of(b).total_cmp(&testers_of(a)));
    for (id, b) in builds {
        if b.get("status").and_then(Value::as_str).unwrap_or("testing") != "testing" {
            continue;
        }
        let runs_on = pw_runs_on(b, id);
        let views: Vec<Value> = ["on", "off"]
            .iter()
            .filter_map(|m| mode_view(id, b, m))
            .map(|mut v| {
                v["runsOn"] = runs_on.clone();
                v
            })
            .collect();
        let mut enough: Vec<&Value> = views.iter().filter(|v| testers_of(v) >= MIN_TESTERS).collect();
        enough.sort_by(|a, b| by_score(a, b));
        if let Some(best) = enough.first() {
            ranked.push((*best).clone());
        } else {
            let mut w = b.as_object().cloned().unwrap_or_default();
            w.insert("id".into(), json!(id));
            w.insert("runsOn".into(), runs_on.clone());
            w.remove("modes");
            w.insert("testers".into(), json!(views.iter().map(testers_of).fold(0.0, f64::max)));
            waiting.push(Value::Object(w));
        }
    }
    ranked.sort_by(by_score);
    waiting.sort_by(|a, b| testers_of(b).total_cmp(&testers_of(a)));
    (ranked, waiting)
}

// ---------- notifications ----------

#[derive(PartialEq)]
enum Kind {
    Move,
    New,
    Left,
    Commit,
}

/// One change, with what the notification filters need.
struct Change {
    /// Sites this change belongs to ("pw", "bw"; a commit can belong to both).
    srcs: Vec<&'static str>,
    id: String,
    kind: Kind,
    msg: Msg,
    rank: Option<usize>,
    prev_rank: Option<usize>,
    rank_moved: bool,
    score_delta: f64,
}

fn wanted(cfg: &Config, c: &Change) -> bool {
    let by_kind = match c.kind {
        Kind::Move => (c.rank_moved && cfg.notify_rank) || (cfg.notify_score && c.score_delta.abs() >= cfg.score_threshold.max(LOG_SCORE_DELTA)),
        Kind::New => cfg.notify_new,
        Kind::Left => cfg.notify_left,
        Kind::Commit => cfg.notify_commits,
    };
    let fav = !cfg.favorites_only || cfg.favorites.contains(&c.id);
    let best = match (c.rank, c.prev_rank) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let top = cfg.top_n == 0 || best.is_some_and(|r| r <= cfg.top_n);
    let site = c.srcs.iter().any(|s| match *s {
        "pw" => cfg.notify_pw && cfg.pw_enabled,
        "bw" => cfg.notify_bw && cfg.bw_enabled,
        "wt" => cfg.notify_wt,
        _ => true,
    });
    by_kind && fav && top && site
}

/// Appends one line to watcher.log in the data folder.
pub fn log_line(msg: &str) {
    use std::io::Write;
    let path = data_dir().join("watcher.log");
    // Keep the log small: start over past 256 KB.
    if fs::metadata(&path).map(|m| m.len() > 256 * 1024).unwrap_or(false) {
        let _ = fs::remove_file(&path);
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{}] {msg}", now());
    }
}

/// Our own AppUserModelID, registered under HKCU so toasts show "Watcher" and its icon.
pub const APP_ID: &str = "PortWatch.Watcher";

/// Called when the user clicks a toast (set by main to show the window).
pub static ON_TOAST_CLICK: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> = std::sync::OnceLock::new();

pub fn toast(cfg: &Config, title: &str, lines: &[String]) -> Result<(), String> {
    use std::str::FromStr;
    use tauri_winrt_notification::{Scenario, Sound, Toast};
    if !cfg.notify || lines.is_empty() {
        return Ok(());
    }
    let mut body: Vec<String> = lines.iter().take(4).cloned().collect();
    if lines.len() > 4 {
        body.push(i18n::ta("toast.more", [lines.len() - 4]));
    }
    // First line as the main text, the rest below it.
    let (first, rest) = body.split_first().map(|(f, r)| (f.clone(), r.join("\n"))).unwrap_or_default();
    let mut t = Toast::new(APP_ID)
        .title(title)
        .text1(&first)
        .sound(if cfg.sound.is_empty() { None } else { Sound::from_str(&cfg.sound).ok() })
        .on_activated(|_| {
            if let Some(f) = ON_TOAST_CLICK.get() {
                f();
            }
            Ok(())
        });
    if !rest.is_empty() {
        t = t.text2(&rest);
    }
    // No picture in the body: text only. The small header icon comes from the registered app id.
    if cfg.persistent {
        t = t.scenario(Scenario::Reminder);
    }
    let r = t.show().map_err(|e| e.to_string());
    match &r {
        Ok(()) => log_line(&format!("toast ok: {title}")),
        Err(e) => log_line(&format!("toast error: {title}: {e}")),
    }
    r
}

/// "PortWatch VI · Le classement a bougé"
fn src_title(site: &str, key: &str) -> String {
    format!("{site} · {}", i18n::t(key))
}

/// Called with a toast button's action (a release URL) when it is clicked.
pub static ON_TOAST_ACTION: std::sync::OnceLock<Box<dyn Fn(String) + Send + Sync>> = std::sync::OnceLock::new();

/// A release toast with a "See the release" button. `sticky`: stays on screen until dismissed.
fn toast_release(cfg: &Config, name: &str, title: &str, url: &str, sticky: bool) {
    use std::str::FromStr;
    use tauri_winrt_notification::{Scenario, Sound, Toast};
    if !cfg.notify {
        return;
    }
    let head = if sticky { format!("★ {}", i18n::ta("toast.release", [name])) } else { i18n::ta("toast.release", [name]) };
    let mut t = Toast::new(APP_ID)
        .title(&head)
        .text1(title)
        .sound(if cfg.sound.is_empty() { None } else { Sound::from_str(&cfg.sound).ok() })
        .add_button(&i18n::t("toast.release.open"), url)
        .on_activated(|action| {
            match action.filter(|a| a.starts_with("https://github.com/")) {
                Some(u) => {
                    if let Some(f) = ON_TOAST_ACTION.get() {
                        f(u);
                    }
                }
                None => {
                    if let Some(f) = ON_TOAST_CLICK.get() {
                        f();
                    }
                }
            }
            Ok(())
        });
    if sticky || cfg.persistent {
        t = t.scenario(Scenario::Reminder);
    }
    match t.show() {
        Ok(()) => log_line(&format!("toast ok: release {name}")),
        Err(e) => log_line(&format!("toast error: release {name}: {e}")),
    }
}

fn toast_changes(cfg: &Config, title: &str, changes: &[Change]) {
    let lines: Vec<String> = changes.iter().filter(|c| wanted(cfg, c)).map(|c| c.msg.text.clone()).collect();
    let _ = toast(cfg, title, &lines);
}

fn pct(x: f64) -> String {
    let s = format!("{:.1}", x);
    s.trim_end_matches(".0").to_string()
}

// ---------- one check ----------

/// What went wrong during a check.
enum Failure {
    /// Temporary: offline, timeout, server error. The last data stays on screen.
    Network(Msg),
    /// Blocking: the data can no longer be read. Nothing is shown until it is fixed.
    Format(Msg),
}

fn classify(file: &str, e: String) -> Failure {
    match e.strip_prefix("HTTP ").and_then(|c| c.parse::<u16>().ok()) {
        Some(code @ (404 | 410)) => Failure::Format(Msg::new("err.notfound", [file.to_string(), code.to_string()])),
        Some(code @ (401 | 403)) => Failure::Format(Msg::new("err.forbidden", [file.to_string(), code.to_string()])),
        Some(code) => Failure::Network(Msg::new("err.server", [code])),
        None => {
            let host = if file == "builds.js" { "buildwatch.online" } else { "portwatch-vi.xyz" };
            Failure::Network(Msg::new("err.unreachable", [host.to_string(), e]))
        }
    }
}

/// Checks that community.json still has the shape Watcher reads.
fn validate_community(c: &Value) -> Result<(), Msg> {
    let builds = c
        .get("builds")
        .and_then(Value::as_object)
        .filter(|b| !b.is_empty())
        .ok_or_else(|| Msg::plain("err.nobuilds"))?;
    let scored = builds
        .values()
        .filter(|b| f(&b["lab"]["score"]).is_some() || b["modes"].as_object().is_some_and(|m| m.values().any(|m| f(&m["score"]).is_some())))
        .count();
    if scored == 0 {
        return Err(Msg::plain("err.noscore"));
    }
    let (ranked, waiting) = rank_builds(c);
    if ranked.is_empty() && waiting.is_empty() {
        return Err(Msg::plain("err.nousable"));
    }
    Ok(())
}

fn check_data(agent: &ureq::Agent, cfg: &Config, st: &mut Saved) -> Result<(), Failure> {
    // community.json: the race. Nothing is saved (not even the ETag) until it validates.
    let fetched = get(agent, &format!("{}community.json", base()), st.community_etag.as_deref(), None).map_err(|e| classify("community.json", e))?;
    if let Some((body, etag)) = fetched {
        let new: Value = serde_json::from_str(&body).map_err(|e| Failure::Format(Msg::new("err.json", ["community.json".to_string(), e.to_string()])))?;
        validate_community(&new).map_err(Failure::Format)?;
        let old_updated = st.community.as_ref().and_then(|c| c["updated"].as_str().map(String::from));
        let new_updated = new["updated"].as_str().map(String::from);
        st.community_etag = etag;
        let first_run = st.ranks.is_empty();
        let (ranked, _) = rank_builds(&new);
        // Half the race gone at once is almost always a data problem, not real news: no toasts.
        let mass_change = st.ranks.len() >= 4 && ranked.len() * 2 < st.ranks.len();
        let mut changes = Vec::new();
        let t = now();
        let mut new_ranks = HashMap::new();
        for (i, v) in ranked.iter().enumerate() {
            let id = id_of(v);
            let (rank, score) = (i + 1, score_of(v));
            let name = name_of(v);
            match st.ranks.get(&id).copied() {
                None if !first_run => {
                    changes.push(Change {
                        srcs: vec!["pw"],
                        id: id.clone(),
                        kind: Kind::New,
                        msg: Msg::new("rank.new", [name.clone(), rank.to_string(), pct(score)]),
                        rank: Some(rank),
                        prev_rank: None,
                        rank_moved: true,
                        score_delta: score,
                    });
                    st.moves.insert(id.clone(), Move { prev_rank: None, prev_score: None, at: t });
                }
                Some(p) if p.rank != rank || (p.score - score).abs() >= LOG_SCORE_DELTA => {
                    let mut parts = Vec::new();
                    if p.rank != rank {
                        parts.push(format!("#{} → #{}", p.rank, rank));
                    }
                    if (p.score - score).abs() >= LOG_SCORE_DELTA {
                        parts.push(format!("{}% → {}%", pct(p.score), pct(score)));
                    }
                    changes.push(Change {
                        srcs: vec!["pw"],
                        id: id.clone(),
                        kind: Kind::Move,
                        msg: Msg::new("rank.move", [name.clone(), parts.join(", ")]),
                        rank: Some(rank),
                        prev_rank: Some(p.rank),
                        rank_moved: p.rank != rank,
                        score_delta: score - p.score,
                    });
                    st.moves.insert(id.clone(), Move { prev_rank: Some(p.rank), prev_score: Some(p.score), at: t });
                }
                _ => {}
            }
            new_ranks.insert(id, Rank { rank, score });
        }
        if let Some(old) = &st.community {
            let old_names: HashMap<String, String> = rank_builds(old).0.iter().map(|v| (id_of(v), name_of(v))).collect();
            for (id, r) in &st.ranks {
                if !new_ranks.contains_key(id) {
                    let name = old_names.get(id).cloned().unwrap_or_else(|| id.clone());
                    changes.push(Change {
                        srcs: vec!["pw"],
                        id: id.clone(),
                        kind: Kind::Left,
                        msg: Msg::new("rank.left", [name.clone(), r.rank.to_string()]),
                        rank: None,
                        prev_rank: Some(r.rank),
                        rank_moved: true,
                        score_delta: 0.0,
                    });
                }
            }
        }
        for c in &changes {
            st.log("rank", Some(&c.id), c.msg.clone());
        }
        if old_updated.is_some() && old_updated != new_updated {
            st.log("update", None, Msg::plain("update.lab"));
            if changes.is_empty() && cfg.notify_every_update && cfg.notify_pw {
                let _ = toast(cfg, &src_title(PW_NAME, "toast.data"), &[i18n::t("toast.data.body")]);
            }
        }
        if mass_change {
            st.log("error", None, Msg::plain("mass"));
            log_line(&format!("mass change: {} ranked builds before, {} now", st.ranks.len(), ranked.len()));
        } else {
            toast_changes(cfg, &src_title(PW_NAME, "toast.moved"), &changes);
        }
        st.ranks = new_ranks;
        st.community = Some(new);
    }

    // tracker.json: hand-set data, refreshed ~every 3 h; used for its update time and pushedAt.
    // A problem here is not blocking: only the push dates and the tracker time are lost.
    let tr = match get(agent, &format!("{}tracker.json", base()), st.tracker_etag.as_deref(), None) {
        Ok(Some((body, etag))) => match serde_json::from_str::<Value>(&body) {
            Ok(tr) if tr["efforts"].is_array() => Some((tr, etag)),
            _ => {
                st.warning_msg = Some(Msg::plain("warn.tracker"));
                None
            }
        },
        Ok(None) => None,
        Err(e) => {
            if let Some(code) = e.strip_prefix("HTTP ").filter(|c| ["404", "410", "401", "403"].contains(c)) {
                st.warning_msg = Some(Msg::new("warn.tracker_http", [code]));
            }
            None
        }
    };
    if let Some((tr, etag)) = tr {
        st.warning_msg = None;
        st.tracker_etag = etag;
        let upd = tr["updated"].as_str().map(String::from);
        if st.tracker_updated.is_some() && st.tracker_updated != upd {
            st.log("update", None, Msg::plain("update.tracker"));
            if cfg.notify_every_update && cfg.notify_pw {
                let _ = toast(cfg, &src_title(PW_NAME, "toast.site"), &[i18n::t("toast.site.body")]);
            }
        }
        st.tracker_updated = upd;
        st.pw_gone = tr["efforts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| !e["nuked"].is_null() || e["stats"]["missing"].as_bool() == Some(true) || e["repo"].as_str().is_none())
            .map(|e| {
                json!({
                    "id": e["id"], "name": e["name"], "repo": e["repo"], "tier": e["tier"],
                    "at": e["nuked"]["at"], "note": e["nuked"]["note"],
                    "missing": e["stats"]["missing"].as_bool() == Some(true),
                })
            })
            .collect();
        st.pushed.clear();
        for e in tr["efforts"].as_array().into_iter().flatten() {
            if let (Some(r), Some(p)) = (e["repo"].as_str(), e["stats"]["pushedAt"].as_str()) {
                st.pushed.insert(r.to_lowercase(), p.to_string());
            }
        }
    }
    Ok(())
}

// ---------- BuildWatch ----------

/// "https://github.com/owner/repo[/...]" -> "owner/repo".
fn repo_from_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://github.com/")?;
    let mut parts = rest.split('/');
    let (owner, name) = (parts.next()?, parts.next()?.trim_end_matches(".git"));
    let repo = format!("{owner}/{name}");
    valid_repo(&repo).then_some(repo)
}

/// Stable id of a BuildWatch build: its repository, or its name when it has none.
fn bw_id(p: &Value) -> String {
    match p["url"].as_str().and_then(repo_from_url) {
        Some(r) => format!("bw:{}", r.to_lowercase()),
        None => format!("bw:n:{}", p["name"].as_str().unwrap_or("?").to_lowercase()),
    }
}

/// builds.js is `window.BUILDWATCH_DATA = { ...JSON... };`: take the object and check its shape.
fn bw_parse(body: &str) -> Result<Value, Msg> {
    let start = body.find("BUILDWATCH_DATA").map_or(0, |i| i);
    let json_err = |e: String| Msg::new("err.json", ["builds.js".to_string(), e]);
    let (Some(a), Some(b)) = (body[start..].find('{').map(|i| i + start), body.rfind('}')) else {
        return Err(json_err("no JSON object".into()));
    };
    if b < a {
        return Err(json_err("no JSON object".into()));
    }
    let mut v: Value = serde_json::from_str(&body[a..=b]).map_err(|e| json_err(e.to_string()))?;
    let projects = v
        .get_mut("projects")
        .and_then(Value::as_array_mut)
        .filter(|p| !p.is_empty())
        .ok_or_else(|| Msg::plain("err.bw.noprojects"))?;
    for p in projects.iter_mut() {
        if let Some(o) = p.as_object_mut() {
            o.remove("images");
            o.remove("details");
        }
    }
    if !projects.iter().any(|p| f(&p["score"]).is_some()) {
        return Err(Msg::plain("err.bw.noscore"));
    }
    Ok(v)
}

/// Builds ranked by score, as on the site's "All" tab, each with its id and repository.
fn bw_ranked(v: &Value) -> Vec<Value> {
    let mut list: Vec<Value> = v["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| f(&p["score"]).is_some())
        .map(|p| {
            let mut p = p.clone();
            let id = bw_id(&p);
            let repo = p["url"].as_str().and_then(repo_from_url);
            if let Some(o) = p.as_object_mut() {
                o.insert("id".into(), json!(id));
                o.insert("repo".into(), json!(repo));
            }
            p
        })
        .collect();
    // Stable sort: equal scores keep the site's order.
    list.sort_by(|a, b| f(&b["score"]).unwrap_or(0.0).total_cmp(&f(&a["score"]).unwrap_or(0.0)));
    list
}

fn check_bw(agent: &ureq::Agent, cfg: &Config, st: &mut Saved) -> Result<(), Failure> {
    let fetched = get(agent, &bw_url(), st.bw.etag.as_deref(), None).map_err(|e| classify("builds.js", e))?;
    let Some((body, etag)) = fetched else { return Ok(()) };
    let new = bw_parse(&body).map_err(Failure::Format)?;
    st.bw.etag = etag;
    let old_updated = st.bw.data.as_ref().and_then(|d| d["updated"].as_str().map(String::from));
    let new_updated = new["updated"].as_str().map(String::from);
    let ranked = bw_ranked(&new);
    let first_run = st.bw.ranks.is_empty();
    let mass_change = st.bw.ranks.len() >= 4 && ranked.len() * 2 < st.bw.ranks.len();
    let t = now();
    let mut changes = Vec::new();
    let mut new_ranks = HashMap::new();
    for (i, v) in ranked.iter().enumerate() {
        let id = v["id"].as_str().unwrap_or_default().to_string();
        let (rank, score) = (i + 1, f(&v["score"]).unwrap_or(0.0));
        let status = v["status"].as_str().unwrap_or_default().to_string();
        let name = v["name"].as_str().unwrap_or("?").to_string();
        match st.bw.ranks.get(&id).cloned() {
            None if !first_run => {
                changes.push(Change {
                    srcs: vec!["bw"],
                    id: id.clone(),
                    kind: Kind::New,
                    msg: Msg::new("rank.new", [name.clone(), rank.to_string(), pct(score)]),
                    rank: Some(rank),
                    prev_rank: None,
                    rank_moved: true,
                    score_delta: score,
                });
                st.bw.moves.insert(id.clone(), Move { prev_rank: None, prev_score: None, at: t });
            }
            Some(p) if p.rank != rank || (p.score - score).abs() >= LOG_SCORE_DELTA || (!p.status.is_empty() && p.status != status) => {
                let mut parts = Vec::new();
                if p.rank != rank {
                    parts.push(format!("#{} → #{}", p.rank, rank));
                }
                if (p.score - score).abs() >= LOG_SCORE_DELTA {
                    parts.push(format!("{}% → {}%", pct(p.score), pct(score)));
                }
                let status_moved = !p.status.is_empty() && p.status != status;
                if status_moved {
                    parts.push(format!("{} → {}", p.status, status));
                }
                changes.push(Change {
                    srcs: vec!["bw"],
                    id: id.clone(),
                    kind: Kind::Move,
                    msg: Msg::new("rank.move", [name.clone(), parts.join(", ")]),
                    rank: Some(rank),
                    prev_rank: Some(p.rank),
                    rank_moved: p.rank != rank || status_moved,
                    score_delta: score - p.score,
                });
                st.bw.moves.insert(id.clone(), Move { prev_rank: Some(p.rank), prev_score: Some(p.score), at: t });
            }
            _ => {}
        }
        new_ranks.insert(id, BwRank { rank, score, status });
    }
    let old_names: HashMap<String, String> = st
        .bw
        .data
        .as_ref()
        .map(|d| bw_ranked(d).iter().map(|v| (v["id"].as_str().unwrap_or_default().to_string(), v["name"].as_str().unwrap_or("?").to_string())).collect())
        .unwrap_or_default();
    for (id, r) in &st.bw.ranks {
        if !new_ranks.contains_key(id) {
            let name = old_names.get(id).cloned().unwrap_or_else(|| id.clone());
            changes.push(Change {
                srcs: vec!["bw"],
                id: id.clone(),
                kind: Kind::Left,
                msg: Msg::new("rank.left", [name, r.rank.to_string()]),
                rank: None,
                prev_rank: Some(r.rank),
                rank_moved: true,
                score_delta: 0.0,
            });
        }
    }
    for c in &changes {
        st.log_src("bw", "rank", Some(&c.id), c.msg.clone());
    }
    if old_updated.is_some() && old_updated != new_updated {
        st.log_src("bw", "update", None, Msg::plain("update.bw"));
        if changes.is_empty() && cfg.notify_every_update && cfg.notify_bw {
            let _ = toast(cfg, &src_title(BW_NAME, "toast.data"), &[i18n::t("toast.bw.body")]);
        }
    }
    if mass_change {
        st.log_src("bw", "error", None, Msg::plain("mass"));
        log_line(&format!("buildwatch mass change: {} ranked builds before, {} now", st.bw.ranks.len(), ranked.len()));
    } else {
        toast_changes(cfg, &src_title(BW_NAME, "toast.moved"), &changes);
    }
    st.bw.ranks = new_ranks;
    st.bw.data = Some(new);
    Ok(())
}

/// One repository to check, with the builds (from either site) that point at it.
struct RepoRef {
    repo: String,
    id: String,
    name: String,
    rank: Option<usize>,
    srcs: Vec<&'static str>,
}

fn check_github(agent: &ureq::Agent, cfg: &Config, st: &mut Saved) {
    let mut repos: Vec<RepoRef> = Vec::new();
    let mut add = |repo: String, id: String, name: String, rank: Option<usize>, src: &'static str| {
        match repos.iter_mut().find(|r| r.repo.eq_ignore_ascii_case(&repo)) {
            Some(r) => {
                if !r.srcs.contains(&src) {
                    r.srcs.push(src);
                }
                r.rank = match (r.rank, rank) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
            }
            None => repos.push(RepoRef { repo, id, name, rank, srcs: vec![src] }),
        }
    };
    if cfg.pw_enabled {
        if let Some(c) = st.community.as_ref() {
            let (ranked, waiting) = rank_builds(c);
            let entries = ranked.iter().enumerate().map(|(i, v)| (v, Some(i + 1))).chain(waiting.iter().map(|v| (v, None)));
            for (v, rank) in entries {
                if let Some(r) = repo_of(v) {
                    add(r, id_of(v), name_of(v), rank, "pw");
                }
            }
        }
    }
    if cfg.bw_enabled {
        if let Some(d) = st.bw.data.as_ref() {
            for (i, v) in bw_ranked(d).iter().enumerate() {
                if let Some(r) = v["repo"].as_str() {
                    add(r.to_string(), v["id"].as_str().unwrap_or_default().to_string(), v["name"].as_str().unwrap_or("?").to_string(), Some(i + 1), "bw");
                }
            }
        }
    }
    // With a token, commits come from the GitHub API (5,000 requests an hour, and its 451 answers link
    // the DMCA notice). Without one, from each repository's public commits.atom feed: the API would only
    // allow 60 requests an hour for the whole connection, which a few dozen repositories use up.
    let use_api = cfg.github_token.is_some();
    // Taken-down or missing repositories are only asked about again once a day.
    let t0 = now();
    repos.retain(|r| {
        let key = r.repo.to_lowercase();
        let age = t0.saturating_sub(st.gh_seen.get(&key).copied().unwrap_or(0));
        match st.gh_blocked.get(&key) {
            None => true,
            // A takedown seen before notices were kept: ask again after an hour to get the notice link.
            Some(b) if b.code == 451 && b.notice.is_none() && use_api => age >= 3600,
            Some(_) => age >= BLOCKED_RECHECK,
        }
    });
    repos.sort_by_key(|r| st.gh_seen.get(&r.repo.to_lowercase()).copied().unwrap_or(0));
    let mut news = Vec::new();
    st.github_msg = None;
    for RepoRef { repo, id, name, rank, srcs } in repos {
        let key = repo.to_lowercase();
        st.gh_seen.insert(key.clone(), now());
        let etag = st.commits.get(&key).and_then(|c| c.etag.clone());
        let url = if use_api { format!("https://api.github.com/repos/{repo}/commits?per_page=1") } else { format!("https://github.com/{repo}/commits.atom") };
        match get(agent, &url, etag.as_deref(), cfg.github_token.as_deref()) {
            Ok(None) => {
                if st.gh_blocked.remove(&key).is_some() {
                    st.log_src("", "commit", Some(&id), Msg::new("repo.back", [name.clone()]));
                }
            }
            Ok(Some((body, etag))) => {
                if st.gh_blocked.remove(&key).is_some() {
                    st.log_src("", "commit", Some(&id), Msg::new("repo.back", [name.clone()]));
                }
                let commit = if use_api {
                    let Ok(arr) = serde_json::from_str::<Value>(&body) else { continue };
                    let Some(c) = arr.get(0) else { continue };
                    Commit {
                        sha: c["sha"].as_str().unwrap_or_default().to_string(),
                        date: c["commit"]["committer"]["date"].as_str().or(c["commit"]["author"]["date"].as_str()).unwrap_or_default().to_string(),
                        message: c["commit"]["message"].as_str().unwrap_or_default().lines().next().unwrap_or_default().to_string(),
                        url: c["html_url"].as_str().unwrap_or_default().to_string(),
                        etag,
                    }
                } else {
                    let Some(c) = parse_commit_feed(&body, etag) else {
                        log_line(&format!("github {repo}: commits feed not understood"));
                        continue;
                    };
                    c
                };
                // A feed answer from before a switch of source (API <-> feed) is the same commit.
                if st.commits.get(&key).is_some_and(|o| o.sha.starts_with(&commit.sha) || commit.sha.starts_with(&o.sha)) {
                    st.commits.insert(key, commit);
                    continue;
                }
                if let Some(old) = st.commits.get(&key) {
                    if old.sha != commit.sha {
                        let msg = Msg::new("commit", [name.clone(), commit.message.clone()]);
                        st.log_src("", "commit", Some(&id), msg.clone());
                        news.push(Change { srcs, id: id.clone(), kind: Kind::Commit, msg, rank, prev_rank: None, rank_moved: false, score_delta: 0.0 });
                    }
                }
                st.commits.insert(key, commit);
            }
            Err(e) => {
                log_line(&format!("github {repo}: {e} (token: {})", cfg.github_token.is_some()));
                // 403/429 = rate limit: stop for this round.
                if e.contains("403") || e.contains("429") {
                    st.github_msg = Some(Msg::plain(if use_api { "gh.ratelimit" } else { "gh.busy" }));
                    break;
                }
                if e.contains("401") {
                    st.github_msg = Some(Msg::plain("gh.badtoken"));
                    break;
                }
                // 451: blocked for legal reasons (usually a DMCA takedown); 404 / 410: deleted or made private.
                // That is news about the build, not a Watcher problem: mark the repository, no banner.
                let code = e.strip_prefix("HTTP ").and_then(|c| c.parse::<u16>().ok());
                match code {
                    Some(c @ (451 | 404 | 410)) => {
                        // Already known: fill in the takedown notice if an older version didn't keep it.
                        if let Some(b) = st.gh_blocked.get_mut(&key) {
                            if b.notice.is_none() {
                                let body: Value = serde_json::from_str(&last_error_body()).unwrap_or(Value::Null);
                                b.notice = body["block"]["html_url"].as_str().filter(|u| u.starts_with("https://github.com/")).map(String::from);
                                b.reason = body["block"]["reason"].as_str().map(String::from);
                            }
                        }
                        if !st.gh_blocked.contains_key(&key) {
                            let msg = if c == 451 { Msg::new("repo.blocked", [name.clone()]) } else { Msg::new("repo.gone", [name.clone(), c.to_string()]) };
                            st.log_src("", "error", Some(&id), msg.clone());
                            // Notify only a takedown that happened while Watcher was following it, not old ones.
                            if st.commits.contains_key(&key) {
                                news.push(Change { srcs: srcs.clone(), id: id.clone(), kind: Kind::Commit, msg, rank, prev_rank: None, rank_moved: false, score_delta: 0.0 });
                            }
                            let body: Value = serde_json::from_str(&last_error_body()).unwrap_or(Value::Null);
                            st.gh_blocked.insert(
                                key.clone(),
                                Blocked {
                                    code: c,
                                    since: now(),
                                    notice: body["block"]["html_url"].as_str().filter(|u| u.starts_with("https://github.com/")).map(String::from),
                                    reason: body["block"]["reason"].as_str().map(String::from),
                                },
                            );
                        }
                    }
                    Some(409) => {} // empty repository
                    _ => st.github_msg = Some(Msg::new("gh.other", [e])),
                }
            }
        }
    }
    st.github_at = now();
    toast_changes(cfg, &i18n::t("toast.commit"), &news);
}

// ---------- Watcher score: both sites combined ----------
//
// Each site's measures are brought to 0..1 with one definition, merged with a confidence weight,
// then scored like PortWatch's ladder (30 points to reach Playable) with BuildWatch's priorities
// (frame rate and stability first):
//   Watcher = 30·P + 70·P·(0.35·F + 0.30·S + 0.25·G + 0.10·H)
// P progress, F fps/30, S stability, G graphics, H story (BuildWatch only). A missing measure counts 0.
// PortWatch weighs min(1, testers/100); BuildWatch 1 when verified, 0.5 when estimated.

const WT_BASE: [f64; 4] = [0.35, 0.30, 0.25, 0.10]; // F, S, G, H
const WT_HIGH: [f64; 4] = [0.30, 0.25, 0.35, 0.10]; // high-end PCs: graphics weigh more
/// Least confidence for a recommendation: about 60 PortWatch testers, or one verified BuildWatch test.
const WT_REC_CONF: f64 = 0.4;

/// One site's view of a build, on the common 0..1 scale.
#[derive(Clone, Copy)]
struct Side {
    w: f64,
    p: f64,
    f: f64,
    s: f64,
    g: f64,
    h: Option<f64>,
}

#[derive(Default)]
struct Merged {
    name: String,
    repo: Option<String>,
    pw: Option<(Side, Value)>,
    bw: Option<(Side, Value)>,
    vram: Option<f64>,
    ram: Option<f64>,
    vendors: Vec<String>,
    /// PortWatch's frame rate on each GPU brand with enough reports to be labelled (as on the site).
    fps_by: Vec<(String, f64)>,
    low: Option<f64>,
}

fn pct_str(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().trim_end_matches('%').trim().parse().ok(),
        _ => None,
    }
}

/// 1 up to `lim`, sliding down to 0.4 at `zero` and beyond (memory a PC tier may not have).
fn mem_fit(v: Option<f64>, lim: f64, zero: f64) -> f64 {
    match v {
        Some(v) if v > lim => (1.0 - 0.6 * (v - lim) / (zero - lim)).max(0.4),
        _ => 1.0,
    }
}

fn wt_merge(st: &Saved, cfg: &Config) -> Vec<Merged> {
    let mut all: Vec<Merged> = Vec::new();
    let key_of = |repo: &Option<String>, name: &str| repo.clone().map(|r| r.to_lowercase()).unwrap_or_else(|| format!("n:{}", name.to_lowercase()));
    let mut keys: Vec<String> = Vec::new();
    if cfg.pw_enabled {
        if let Some(c) = st.community.as_ref() {
            for v in rank_builds(c).0 {
                let g = &v["gta"];
                let fps = f(&g["fps"]);
                let works = f(&v["worksShare"]).unwrap_or(0.0);
                let crash = f(&v["crashesPerHour"]).unwrap_or(0.0);
                let reached = v["lab"]["reached"].as_str().unwrap_or("");
                let p = match reached {
                    "playable" | "complete" => 1.0,
                    "world" => 0.8,
                    "menu" => 0.6,
                    "boots" => 0.4,
                    "loads" => 0.2,
                    _ => 0.0,
                };
                let side = Side {
                    w: (testers_of(&v) / 100.0).min(1.0),
                    p,
                    f: fps.map_or(0.0, |x| (x / 30.0).min(1.0)),
                    s: works / (1.0 + crash / 2.0),
                    g: f(&g["render"]).unwrap_or(0.0),
                    h: None,
                };
                // Brands it works on, as the site labels them (at least half the best brand's frame rate).
                let vendors: Vec<String> = v["runsOn"]["gpus"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|x| x["works"].as_bool() == Some(true))
                    .filter_map(|x| x["name"].as_str().filter(|n| *n == "NVIDIA" || *n == "AMD").map(String::from))
                    .collect();
                let fps_by: Vec<(String, f64)> = v["byVendor"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(_, x)| f(&x["reports"]).unwrap_or(0.0) >= PW_MIN_REPORTS)
                    .filter_map(|(k, x)| Some((k.clone(), f(&x["fps"]).filter(|fps| *fps > 0.0)?)))
                    .collect();
                let repo = repo_of(&v);
                let key = key_of(&repo, &name_of(&v));
                keys.push(key);
                all.push(Merged { name: name_of(&v), repo, vram: f(&g["vramGb"]), ram: f(&g["ramGb"]), vendors, fps_by, pw: Some((side, v)), ..Default::default() });
            }
        }
    }
    if cfg.bw_enabled {
        if let Some(d) = st.bw.data.as_ref() {
            let low: Vec<(String, f64)> = d["lowEndRanking"].as_array().into_iter().flatten().filter_map(|e| Some((e["url"].as_str()?.to_string(), f(&e["score"])?))).collect();
            for v in bw_ranked(d) {
                let m = &v["metrics"];
                let side = Side {
                    w: if v["verified"].as_bool() == Some(true) { 1.0 } else { 0.5 },
                    p: if v["status"].as_str() == Some("Playable") { 1.0 } else { 0.8 },
                    f: pct_str(&m["fps"]).map_or(0.0, |x| (x / 30.0).min(1.0)),
                    s: pct_str(&m["stability"]).map_or(0.0, |x| x / 100.0),
                    g: pct_str(&m["graphics"]).map_or(0.0, |x| x / 100.0),
                    h: pct_str(&m["story"]).map(|x| x / 100.0),
                };
                let repo = v["repo"].as_str().map(String::from);
                let name = v["name"].as_str().unwrap_or("?").to_string();
                let key = key_of(&repo, &name);
                let url = v["url"].as_str().unwrap_or_default().to_string();
                let low_score = low.iter().find(|(u, _)| *u == url).map(|(_, s)| *s);
                let vendor = match v["vendor"].as_str() {
                    Some("amd") => Some("AMD"),
                    Some("nvidia") => Some("NVIDIA"),
                    _ => None,
                };
                let entry = match keys.iter().position(|k| *k == key) {
                    Some(i) => &mut all[i],
                    None => {
                        keys.push(key);
                        all.push(Merged { name: name.clone(), repo: repo.clone(), ..Default::default() });
                        all.last_mut().unwrap()
                    }
                };
                // BuildWatch's names are the authors' own; its vendor is what it was tested on, added to
                // the brands PortWatch's players found it works on.
                entry.name = name;
                if entry.repo.is_none() {
                    entry.repo = repo;
                }
                if let Some(vd) = vendor {
                    if !entry.vendors.iter().any(|x| x == vd) {
                        entry.vendors.push(vd.to_string());
                    }
                }
                entry.low = low_score;
                entry.bw = Some((side, v));
            }
        }
    }
    all
}

/// Scores of one merged build: (base, high, mid, low, tested on a small PC, confidence, measures).
/// `pw_fps`: PortWatch's frame rate on one GPU brand, in place of its overall one.
fn wt_scores(m: &Merged, pw_fps: Option<f64>) -> (f64, f64, f64, f64, bool, f64, [f64; 5]) {
    let pw = m.pw.as_ref().map(|x| match pw_fps {
        Some(fps) => Side { f: (fps / 30.0).min(1.0), ..x.0 },
        None => x.0,
    });
    let sides: Vec<Side> = [pw, m.bw.as_ref().map(|x| x.0)].into_iter().flatten().collect();
    let wsum: f64 = sides.iter().map(|s| s.w).sum::<f64>().max(1e-9);
    let avg = |get: &dyn Fn(&Side) -> f64| sides.iter().map(|s| s.w * get(s)).sum::<f64>() / wsum;
    let (p, fv, sv, gv) = (avg(&|s| s.p), avg(&|s| s.f), avg(&|s| s.s), avg(&|s| s.g));
    let story: Vec<(f64, f64)> = sides.iter().filter_map(|s| s.h.map(|h| (s.w, h))).collect();
    let hv = if story.is_empty() { None } else { Some(story.iter().map(|(w, h)| w * h).sum::<f64>() / story.iter().map(|(w, _)| w).sum::<f64>()) };
    let q = |w: [f64; 4]| -> f64 {
        let (num, den) = match hv {
            Some(h) => (w[0] * fv + w[1] * sv + w[2] * gv + w[3] * h, 1.0),
            None => (w[0] * fv + w[1] * sv + w[2] * gv, w[0] + w[1] + w[2]),
        };
        num / den
    };
    let base = 30.0 * p + 70.0 * p * q(WT_BASE);
    let high = 30.0 * p + 70.0 * p * q(WT_HIGH);
    let mid = base * mem_fit(m.vram, 12.0, 20.0) * mem_fit(m.ram, 32.0, 64.0);
    // Tested by BuildWatch on a small PC, or measured using no more than its 8 GB of VRAM.
    let tested_low = m.low.is_some() || m.vram.is_some_and(|v| v <= 8.0);
    let low = match m.low {
        Some(l) => 0.6 * l + 0.4 * base,
        None => base * mem_fit(m.vram, 8.0, 16.0) * mem_fit(m.ram, 16.0, 48.0) * if tested_low { 1.0 } else { 0.6 },
    };
    let conf = (sides.iter().map(|s| s.w).sum::<f64>() / 1.5).min(1.0);
    let r1 = |x: f64| (x * 10.0).round() / 10.0;
    (r1(base), r1(high), r1(mid), r1(low), tested_low, (conf * 100.0).round() / 100.0, [p, fv, sv, gv, hv.unwrap_or(-1.0)])
}

/// Why a build's code can't be downloaded: "dmca", "removed" or "private" (no public repository).
fn wt_unavailable(st: &Saved, repo: Option<&str>) -> Option<&'static str> {
    let Some(repo) = repo else { return Some("private") };
    let key = repo.to_lowercase();
    if let Some(b) = st.gh_blocked.get(&key) {
        return Some(if b.code == 451 { "dmca" } else { "removed" });
    }
    // PortWatch's tracker may know before Watcher's next GitHub check.
    let gone = st.pw_gone.iter().find(|e| e["repo"].as_str().is_some_and(|r| r.eq_ignore_ascii_case(repo)))?;
    let note = gone["note"].as_str().unwrap_or("");
    if gone["note"].is_null() && gone["missing"].as_bool() != Some(true) {
        return None;
    }
    Some(if note.contains("DMCA") && !note.contains("No DMCA") { "dmca" } else { "removed" })
}

/// The Watcher ranking, best first, as UI cards (without history and commits).
/// Builds that can't be downloaded come after all the others.
fn wt_ranked(st: &Saved, cfg: &Config) -> Vec<Value> {
    let mut out: Vec<Value> = wt_merge(st, cfg)
        .into_iter()
        .map(|m| {
            let (base, high, mid, low, tested_low, conf, ms) = wt_scores(&m, None);
            // Each brand's tiers, with PortWatch's frame rate on that brand when it has enough reports.
            let by_vendor: Map<String, Value> = m
                .vendors
                .iter()
                .map(|vd| {
                    let fps = m.fps_by.iter().find(|(k, _)| k == vd).map(|(_, x)| *x);
                    let (_, h, md, l, ..) = if fps.is_some() { wt_scores(&m, fps) } else { (base, high, mid, low, tested_low, conf, ms) };
                    (vd.clone(), json!({ "high": h, "mid": md, "low": l }))
                })
                .collect();
            let key = m.repo.clone().map(|r| r.to_lowercase()).unwrap_or_else(|| format!("n:{}", m.name.to_lowercase()));
            let pw = m.pw.as_ref().map(|(_, v)| json!({ "id": v["id"], "score": score_of(v), "testers": testers_of(v), "rt": v["rt"] }));
            let bw = m.bw.as_ref().map(|(_, v)| json!({ "id": v["id"], "score": v["score"], "verified": v["verified"], "status": v["status"] }));
            json!({
                "id": format!("wt:{key}"),
                "name": m.name,
                "repo": m.repo,
                "score": base,
                "tiers": { "high": high, "mid": mid, "low": low, "testedLow": tested_low },
                "tiersBy": by_vendor,
                "conf": conf,
                "pw": pw,
                "bw": bw,
                "vendors": m.vendors,
                "vram": m.vram,
                "ram": m.ram,
                "lowEnd": m.low,
                "unavailable": wt_unavailable(st, m.repo.as_deref()),
                "m": { "p": ms[0], "f": ms[1], "s": ms[2], "g": ms[3], "h": if ms[4] < 0.0 { Value::Null } else { json!(ms[4]) } },
            })
        })
        .collect();
    out.sort_by(|a, b| {
        let (sa, sb) = (f(&a["score"]).unwrap_or(0.0), f(&b["score"]).unwrap_or(0.0));
        a["unavailable"]
            .is_string()
            .cmp(&b["unavailable"].is_string())
            .then(sb.total_cmp(&sa))
            .then(f(&b["conf"]).unwrap_or(0.0).total_cmp(&f(&a["conf"]).unwrap_or(0.0)))
    });
    out
}

/// Top 3 builds per PC tier and GPU brand, among those with enough evidence.
fn wt_recs(ranked: &[Value]) -> Value {
    let mut out = Map::new();
    for tier in ["low", "mid", "high"] {
        let mut by_vendor = Map::new();
        for vendor in ["NVIDIA", "AMD"] {
            let score = |v: &Value| f(&v["tiersBy"][vendor][tier]).or(f(&v["tiers"][tier])).unwrap_or(0.0);
            let mut list: Vec<&Value> = ranked
                .iter()
                .filter(|v| v["unavailable"].is_null())
                .filter(|v| f(&v["conf"]).unwrap_or(0.0) >= WT_REC_CONF)
                .filter(|v| v["vendors"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str() == Some(vendor))))
                .filter(|v| tier != "low" || v["tiers"]["testedLow"].as_bool() == Some(true))
                .collect();
            list.sort_by(|a, b| score(b).total_cmp(&score(a)).then(f(&b["conf"]).unwrap_or(0.0).total_cmp(&f(&a["conf"]).unwrap_or(0.0))));
            let top: Vec<Value> = list.iter().take(3).map(|v| json!({ "id": v["id"], "name": v["name"], "repo": v["repo"], "score": score(v), "conf": v["conf"] })).collect();
            // Low-end with nothing tested for this brand: the least demanding builds measured, shown apart
            // (never as recommendations) so the user sees how far they are from an 8 GB card.
            if tier == "low" && top.is_empty() {
                let mut near: Vec<&Value> = ranked
                    .iter()
                    .filter(|v| v["unavailable"].is_null())
                    .filter(|v| v["vendors"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str() == Some(vendor))))
                    .filter(|v| f(&v["vram"]).is_some())
                    .collect();
                near.sort_by(|a, b| f(&a["vram"]).unwrap_or(99.0).total_cmp(&f(&b["vram"]).unwrap_or(99.0)));
                let near: Vec<Value> = near.iter().take(3).map(|v| json!({ "id": v["id"], "name": v["name"], "repo": v["repo"], "vram": v["vram"] })).collect();
                by_vendor.insert(format!("{vendor}_near"), json!(near));
            }
            by_vendor.insert(vendor.into(), json!(top));
        }
        out.insert(tier.into(), Value::Object(by_vendor));
    }
    Value::Object(out)
}

/// After a check: diff the Watcher ranking, record history for the three rankings.
/// Returns the history keys of every build currently listed.
fn wt_update(st: &mut Saved, cfg: &Config) -> Vec<String> {
    let ranked = wt_ranked(st, cfg);
    let t = now();
    // Turning a site on or off reshuffles the whole ranking: start the comparison over, quietly.
    let sig = match (cfg.pw_enabled, cfg.bw_enabled) {
        (true, true) => "pw+bw",
        (true, false) => "pw",
        _ => "bw",
    };
    if st.wt_sig != sig {
        st.wt_sig = sig.into();
        st.wt_ranks.clear();
        st.wt_moves.clear();
    }
    let first_run = st.wt_ranks.is_empty();
    let mut changes = Vec::new();
    let mut new_ranks = HashMap::new();
    for (i, v) in ranked.iter().enumerate() {
        let id = v["id"].as_str().unwrap_or_default().to_string();
        let (rank, score) = (i + 1, f(&v["score"]).unwrap_or(0.0));
        let name = v["name"].as_str().unwrap_or("?").to_string();
        match st.wt_ranks.get(&id).copied() {
            None if !first_run => {
                changes.push(Change {
                    srcs: vec!["wt"],
                    id: id.clone(),
                    kind: Kind::New,
                    msg: Msg::new("rank.new", [name, rank.to_string(), pct(score)]),
                    rank: Some(rank),
                    prev_rank: None,
                    rank_moved: true,
                    score_delta: score,
                });
                st.wt_moves.insert(id.clone(), Move { prev_rank: None, prev_score: None, at: t });
            }
            Some(p) if p.rank != rank || (p.score - score).abs() >= 0.5 => {
                let mut parts = Vec::new();
                if p.rank != rank {
                    parts.push(format!("#{} → #{}", p.rank, rank));
                }
                if (p.score - score).abs() >= 0.5 {
                    parts.push(format!("{} → {}", pct(p.score), pct(score)));
                }
                changes.push(Change {
                    srcs: vec!["wt"],
                    id: id.clone(),
                    kind: Kind::Move,
                    msg: Msg::new("rank.move", [name, parts.join(", ")]),
                    rank: Some(rank),
                    prev_rank: Some(p.rank),
                    rank_moved: p.rank != rank,
                    score_delta: score - p.score,
                });
                st.wt_moves.insert(id.clone(), Move { prev_rank: Some(p.rank), prev_score: Some(p.score), at: t });
            }
            _ => {}
        }
        new_ranks.insert(id, Rank { rank, score });
    }
    // Only rank moves are logged for the Watcher ranking: score drift follows the two sites.
    for c in changes.iter().filter(|c| c.rank_moved) {
        st.log_src("wt", "rank", Some(&c.id), c.msg.clone());
    }
    let moved: Vec<Change> = changes.into_iter().filter(|c| c.rank_moved).collect();
    toast_changes(cfg, &format!("Watcher · {}", i18n::t("toast.moved")), &moved);
    st.wt_ranks = new_ranks;

    // History: one point per score change, for the three rankings.
    let mut points: Vec<(String, f64)> = ranked.iter().map(|v| (v["id"].as_str().unwrap_or_default().to_string(), f(&v["score"]).unwrap_or(0.0))).collect();
    if let Some(c) = st.community.as_ref() {
        points.extend(rank_builds(c).0.iter().map(|v| (format!("pw:{}", id_of(v)), score_of(v))));
    }
    if let Some(d) = st.bw.data.as_ref() {
        points.extend(bw_ranked(d).iter().map(|v| (v["id"].as_str().unwrap_or_default().to_string(), f(&v["score"]).unwrap_or(0.0))));
    }
    let present: Vec<String> = points.iter().map(|(k, _)| k.clone()).collect();
    for (key, value) in points {
        let h = st.hist.entry(key).or_default();
        if h.last().is_none_or(|last| (last[1] - value).abs() >= 0.05) {
            h.push([t as f64, value]);
            if h.len() > HIST_MAX {
                h.drain(..h.len() - HIST_MAX);
            }
        }
    }
    present
}

const HIST_MAX: usize = 200;
/// History of a build that left every ranking is dropped after this long.
const HIST_KEEP: u64 = 30 * 24 * 3600;

/// Drops what can no longer be shown: expired move badges, history and commits of long-gone builds.
fn prune(st: &mut Saved, present: &[String]) {
    let t = now();
    for moves in [&mut st.moves, &mut st.bw.moves, &mut st.wt_moves] {
        moves.retain(|_, m| t.saturating_sub(m.at) < MOVE_TTL);
    }
    st.hist.retain(|k, h| present.contains(k) || h.last().is_some_and(|p| t.saturating_sub(p[0] as u64) < HIST_KEEP));
    let seen = st.gh_seen.clone();
    st.commits.retain(|repo, _| seen.get(repo).is_none_or(|at| t.saturating_sub(*at) < HIST_KEEP));
    st.gh_seen.retain(|_, at| t.saturating_sub(*at) < HIST_KEEP);
}

/// Adds `repoBlocked` to a card whose repository GitHub took down or no longer has.
fn mark_blocked(st: &Saved, repo: Option<&str>, o: &mut Map<String, Value>) {
    if let Some(b) = repo.and_then(|r| st.gh_blocked.get(&r.to_lowercase())) {
        o.insert("repoBlocked".into(), json!({ "code": b.code, "since": b.since }));
    }
}

/// Every repository that can't be reached, merged from what Watcher saw on GitHub, what PortWatch's
/// tracker says, and builds with no public code. Newest first.
fn unavailable(st: &Saved) -> Value {
    let mut out: Vec<Map<String, Value>> = Vec::new();
    let find = |out: &mut Vec<Map<String, Value>>, repo: Option<&str>, name: &str| -> usize {
        let key = repo.map(str::to_lowercase);
        let i = out.iter().position(|o| match (&key, o.get("repo").and_then(Value::as_str)) {
            (Some(k), Some(r)) => r.to_lowercase() == *k,
            (None, _) => o.get("repo").is_none_or(Value::is_null) && o.get("name").and_then(Value::as_str).is_some_and(|n| n.eq_ignore_ascii_case(name)),
            _ => false,
        });
        match i {
            Some(i) => i,
            None => {
                let mut o = Map::new();
                o.insert("repo".into(), json!(repo));
                o.insert("name".into(), json!(name));
                o.insert("sites".into(), json!([]));
                out.push(o);
                out.len() - 1
            }
        }
    };
    let add_site = |o: &mut Map<String, Value>, site: &str| {
        if let Some(a) = o.get_mut("sites").and_then(Value::as_array_mut) {
            if !a.iter().any(|x| x == site) {
                a.push(json!(site));
            }
        }
    };
    // Names and sites of the builds Watcher follows, by repository.
    // (lowercase repo, build name, site, repo as the site writes it)
    let mut followed: Vec<(String, String, &str, String)> = Vec::new();
    if let Some(c) = st.community.as_ref() {
        let (r, w) = rank_builds(c);
        for v in r.iter().chain(w.iter()) {
            if let Some(repo) = repo_of(v) {
                followed.push((repo.to_lowercase(), name_of(v), "pw", repo.clone()));
            }
        }
    }
    if let Some(d) = st.bw.data.as_ref() {
        for v in bw_ranked(d) {
            match v["repo"].as_str() {
                Some(repo) => followed.push((repo.to_lowercase(), v["name"].as_str().unwrap_or("?").to_string(), "bw", repo.to_string())),
                None => {
                    // BuildWatch build with no public repository.
                    let name = v["name"].as_str().unwrap_or("?");
                    let i = find(&mut out, None, name);
                    add_site(&mut out[i], "bw");
                    out[i].entry("kind").or_insert(json!("private"));
                }
            }
        }
    }
    // 1. What Watcher saw on GitHub.
    for (repo, b) in &st.gh_blocked {
        let known = followed.iter().find(|(r, ..)| r == repo);
        let name = known.map(|(_, n, ..)| n.clone()).unwrap_or_else(|| repo.clone());
        let shown = known.map(|(.., orig)| orig.as_str()).unwrap_or(repo);
        let i = find(&mut out, Some(shown), &name);
        let o = &mut out[i];
        o.insert("code".into(), json!(b.code));
        o.insert("since".into(), json!(b.since));
        o.insert("notice".into(), json!(b.notice));
        o.insert("kind".into(), json!(if b.code == 451 { "dmca" } else { "removed" }));
        if let Some(c) = st.commits.get(repo) {
            o.insert("lastCommit".into(), json!(c.date));
        }
        for (r, _, site, _) in &followed {
            if r == repo {
                add_site(o, site);
            }
        }
    }
    // 2. What PortWatch's tracker says (also projects outside the race).
    for e in &st.pw_gone {
        let repo = e["repo"].as_str();
        let name = e["name"].as_str().unwrap_or("?");
        let i = find(&mut out, repo, name);
        let o = &mut out[i];
        let note = e["note"].as_str().unwrap_or("");
        if !note.is_empty() {
            o.insert("note".into(), json!(note));
        }
        if let Some(at) = e["at"].as_str() {
            o.insert("at".into(), json!(at));
        }
        add_site(o, if e["tier"].as_str() == Some("watchlist") { "pw-watch" } else { "pw-tracker" });
        if !o.contains_key("kind") {
            let kind = if note.contains("DMCA") && !note.contains("No DMCA") {
                "dmca"
            } else if note.contains("Terms of Service") {
                "tos"
            } else if repo.is_none() && note.is_empty() {
                "private"
            } else {
                "removed"
            };
            o.insert("kind".into(), json!(kind));
        }
    }
    // Newest first: detection time, else the tracker's date.
    let when = |o: &Map<String, Value>| -> String {
        o.get("at").and_then(Value::as_str).map(String::from).unwrap_or_else(|| {
            o.get("since").and_then(Value::as_u64).map(|t| format!("{}", t / 86400)).unwrap_or_default()
        })
    };
    out.sort_by(|a, b| when(b).cmp(&when(a)).then_with(|| a.get("name").and_then(Value::as_str).cmp(&b.get("name").and_then(Value::as_str))));
    json!(out)
}

fn hist_of(st: &Saved, key: &str) -> Value {
    json!(st.hist.get(key).cloned().unwrap_or_default())
}

fn wt_payload(st: &Saved, cfg: &Config, t: u64) -> Value {
    let ranked: Vec<Value> = wt_ranked(st, cfg)
        .into_iter()
        .enumerate()
        .map(|(i, mut v)| {
            let id = v["id"].as_str().unwrap_or_default().to_string();
            let repo = v["repo"].as_str().map(str::to_lowercase);
            let o = v.as_object_mut().unwrap();
            o.insert("rank".into(), json!(i + 1));
            o.insert("hist".into(), hist_of(st, &id));
            mark_blocked(st, repo.as_deref(), o);
            mark_release(st, repo.as_deref(), o);
            if let Some(m) = st.wt_moves.get(&id).filter(|m| t.saturating_sub(m.at) < MOVE_TTL) {
                o.insert("move".into(), json!({ "prevRank": m.prev_rank, "prevScore": m.prev_score, "at": m.at }));
            }
            if let Some(c) = repo.and_then(|r| st.commits.get(&r)) {
                o.insert("commit".into(), json!({ "date": c.date, "sha": c.sha, "message": c.message, "url": c.url, "src": "github" }));
            }
            v
        })
        .collect();
    let recs = wt_recs(&ranked);
    json!({ "ranked": ranked, "recs": recs })
}

// ---------- builds' own releases ----------

/// Repositories of every build followed: (lowercase repo, repo as written, build name, sites).
fn followed_repos(st: &Saved, cfg: &Config) -> Vec<(String, String, String, Vec<&'static str>)> {
    let mut out: Vec<(String, String, String, Vec<&'static str>)> = Vec::new();
    let mut add = |repo: &str, name: String, site: &'static str| {
        let key = repo.to_lowercase();
        match out.iter_mut().find(|(k, ..)| *k == key) {
            Some(e) => {
                if !e.3.contains(&site) {
                    e.3.push(site);
                }
            }
            None => out.push((key, repo.to_string(), name, vec![site])),
        }
    };
    if cfg.bw_enabled {
        if let Some(d) = st.bw.data.as_ref() {
            for v in bw_ranked(d) {
                if let Some(r) = v["repo"].as_str() {
                    add(r, v["name"].as_str().unwrap_or("?").to_string(), "bw");
                }
            }
        }
    }
    if cfg.pw_enabled {
        if let Some(c) = st.community.as_ref() {
            let (r, w) = rank_builds(c);
            for v in r.iter().chain(w.iter()) {
                if let Some(repo) = repo_of(v) {
                    add(&repo, name_of(v), "pw");
                }
            }
        }
    }
    out
}

/// Lowercase repositories of the builds starred in any view.
fn favourite_repos(st: &Saved, cfg: &Config) -> Vec<String> {
    let mut out = Vec::new();
    for fav in &cfg.favorites {
        let repo = if let Some(r) = fav.strip_prefix("wt:").or_else(|| fav.strip_prefix("bw:")) {
            (!r.starts_with("n:")).then(|| r.to_lowercase())
        } else {
            st.community.as_ref().and_then(|c| c["builds"][fav.as_str()]["repo"].as_str().map(str::to_lowercase))
        };
        if let Some(r) = repo {
            if !out.contains(&r) {
                out.push(r);
            }
        }
    }
    out
}

fn xml_text(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

/// The newest `<entry>` of a GitHub Atom feed.
fn first_entry(xml: &str) -> Option<&str> {
    let entry = &xml[xml.find("<entry>")?..];
    Some(&entry[..entry.find("</entry>")?])
}

/// Text between two markers inside an entry.
fn between(entry: &str, a: &str, b: &str) -> Option<String> {
    let i = entry.find(a)? + a.len();
    let j = entry[i..].find(b)? + i;
    Some(entry[i..j].trim().to_string())
}

/// The `href` of an entry's `<link>`, whatever the order of its attributes. GitHub pages only.
fn entry_link(entry: &str) -> Option<String> {
    let tag = &entry[entry.find("<link")?..];
    let tag = &tag[..tag.find('>')?];
    between(tag, "href=\"", "\"").map(|u| xml_text(&u)).filter(|u| u.starts_with("https://github.com/"))
}

/// The newest entry of a GitHub releases.atom feed.
fn parse_release_feed(xml: &str) -> Option<Release> {
    let entry = first_entry(xml)?;
    Some(Release {
        id: between(entry, "<id>", "</id>")?,
        title: xml_text(&between(entry, "<title>", "</title>").unwrap_or_default()),
        url: entry_link(entry)?,
        date: between(entry, "<updated>", "</updated>").unwrap_or_default(),
        etag: None,
    })
}

/// The newest commit of a GitHub commits.atom feed (public, outside the API's hourly limit).
fn parse_commit_feed(xml: &str, etag: Option<String>) -> Option<Commit> {
    let entry = first_entry(xml)?;
    let id = between(entry, "<id>", "</id>")?;
    let sha = id.rsplit('/').next().filter(|s| s.len() >= 7 && s.chars().all(|c| c.is_ascii_hexdigit()))?.to_string();
    let title = xml_text(&between(entry, "<title>", "</title>").unwrap_or_default());
    Some(Commit {
        sha,
        date: between(entry, "<updated>", "</updated>").unwrap_or_default(),
        message: title.lines().next().unwrap_or_default().trim().to_string(),
        url: entry_link(entry).unwrap_or_default(),
        etag,
    })
}

/// Looks for new releases of every followed repository (public feed, outside the API's hourly limit).
fn check_releases(agent: &ureq::Agent, cfg: &Config, st: &mut Saved) {
    let favs = favourite_repos(st, cfg);
    for (key, repo, name, _sites) in followed_repos(st, cfg) {
        if st.gh_blocked.contains_key(&key) {
            continue;
        }
        let etag = st.releases.get(&key).and_then(|r| r.etag.clone());
        let url = format!("https://github.com/{repo}/releases.atom");
        let (body, etag) = match get(agent, &url, etag.as_deref(), None) {
            Ok(Some(x)) => x,
            Ok(None) => continue,
            Err(e) => {
                log_line(&format!("releases {repo}: {e}"));
                continue;
            }
        };
        let Some(mut rel) = parse_release_feed(&body) else {
            // No release yet: remember the feed so an unchanged answer stays cheap.
            st.releases.entry(key).or_default().etag = etag;
            continue;
        };
        rel.etag = etag;
        // Never seen: remember silently. Seen (even with no release yet): a different id is news.
        let is_new = st.releases.get(&key).is_some_and(|p| p.id != rel.id);
        if is_new {
            st.log_src("", "release", None, Msg::new("release", [name.clone(), rel.title.clone()]));
            let fav = favs.contains(&key);
            match cfg.notify_releases.as_str() {
                "fav" | "all" if fav => {
                    toast_release(cfg, &name, &rel.title, &rel.url, true);
                    st.release_alerts.retain(|a| a.url != rel.url);
                    st.release_alerts.insert(0, ReleaseAlert { name: name.clone(), repo: repo.clone(), title: rel.title.clone(), url: rel.url.clone(), date: rel.date.clone(), t: now() });
                    st.release_alerts.truncate(10);
                }
                "all" => toast_release(cfg, &name, &rel.title, &rel.url, false),
                _ => {}
            }
        }
        st.releases.insert(key, rel);
    }
}

/// Adds `release` (latest release of the build's repository) to a card.
fn mark_release(st: &Saved, repo: Option<&str>, o: &mut Map<String, Value>) {
    if let Some(r) = repo.and_then(|r| st.releases.get(&r.to_lowercase())).filter(|r| !r.id.is_empty()) {
        o.insert("release".into(), json!({ "title": r.title, "url": r.url, "date": r.date }));
    }
}

// ---------- payload for the UI ----------

fn payload(cfg: &Config, st: &Saved, busy: bool) -> String {
    let t = now();
    let community = st.community.clone().unwrap_or(Value::Null);
    let (ranked, waiting) = rank_builds(&community);
    let decorate = |mut v: Value, rank: Option<usize>| -> Value {
        let id = id_of(&v);
        let o = v.as_object_mut().unwrap();
        if let Some(r) = rank {
            o.insert("rank".into(), json!(r));
        }
        if let Some(m) = st.moves.get(&id).filter(|m| t.saturating_sub(m.at) < MOVE_TTL) {
            o.insert("move".into(), json!({ "prevRank": m.prev_rank, "prevScore": m.prev_score, "at": m.at }));
        }
        o.insert("hist".into(), hist_of(st, &format!("pw:{id}")));
        let repo = o.get("repo").and_then(Value::as_str).filter(|r| valid_repo(r)).map(str::to_lowercase);
        mark_blocked(st, repo.as_deref(), o);
        mark_release(st, repo.as_deref(), o);
        if let Some(repo) = repo {
            if let Some(c) = st.commits.get(&repo) {
                o.insert("commit".into(), json!({ "date": c.date, "sha": c.sha, "message": c.message, "url": c.url, "src": "github" }));
            } else if let Some(p) = st.pushed.get(&repo) {
                o.insert("commit".into(), json!({ "date": p, "src": "tracker" }));
            }
        } else {
            o.remove("repo");
        }
        v
    };
    let ranked: Vec<Value> = ranked.into_iter().enumerate().map(|(i, v)| decorate(v, Some(i + 1))).collect();
    let waiting: Vec<Value> = waiting.into_iter().map(|v| decorate(v, None)).collect();
    let mut out = Map::new();
    out.insert("busy".into(), json!(busy));
    out.insert("checkedAt".into(), json!(st.checked_at));
    out.insert("nextAt".into(), json!(st.checked_at + cfg.interval_min * 60));
    out.insert("githubAt".into(), json!(st.github_at));
    out.insert("githubNextAt".into(), json!(if cfg.github_enabled { st.github_at + cfg.github_interval_min * 60 } else { 0 }));
    out.insert("githubError".into(), json!(st.github_msg));
    out.insert("error".into(), json!(st.error_msg));
    out.insert("fault".into(), json!(st.fault));
    out.insert("warning".into(), json!(st.warning_msg));
    out.insert("lang".into(), json!(i18n::current().code()));
    out.insert("okAt".into(), json!(st.ok_at));
    out.insert("communityUpdated".into(), community["updated"].clone());
    out.insert("trackerUpdated".into(), json!(st.tracker_updated));
    out.insert("totals".into(), community["totals"].clone());
    out.insert("reference".into(), community["reference"].clone());
    out.insert("ranked".into(), json!(ranked));
    out.insert("waiting".into(), json!(waiting));
    out.insert("events".into(), json!(st.events));
    out.insert("config".into(), cfg.public());
    out.insert("dataDir".into(), json!(data_dir().to_string_lossy()));
    out.insert("version".into(), json!(env!("CARGO_PKG_VERSION")));
    out.insert("toastsBlocked".into(), json!(crate::win::toasts_blocked(APP_ID)));
    out.insert("bw".into(), bw_payload(st, t));
    out.insert("wt".into(), wt_payload(st, cfg, t));
    out.insert("unavailable".into(), unavailable(st));
    out.insert("releaseAlerts".into(), json!(st.release_alerts));
    out.insert(
        "update".into(),
        json!({
            "current": env!("CARGO_PKG_VERSION"),
            "latest": st.update.latest,
            "available": st.update.latest.as_deref().is_some_and(|l| newer(l, env!("CARGO_PKG_VERSION"))),
            "installable": st.update.asset.is_some() && st.update.sha256.is_some(),
            "highlights": st.update.highlights,
            "page": st.update.page,
            "checkedAt": st.update.checked_at,
            "state": st.update.state,
            "error": st.update.error,
        }),
    );
    Value::Object(out).to_string()
}

fn bw_payload(st: &Saved, t: u64) -> Value {
    let data = st.bw.data.clone().unwrap_or(Value::Null);
    // Low-end tab: the site's own order and scores for a few builds.
    let low: Vec<(String, f64)> = data["lowEndRanking"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some((e["url"].as_str()?.to_string(), f(&e["score"]).unwrap_or(0.0))))
        .collect();
    let ranked: Vec<Value> = bw_ranked(&data)
        .into_iter()
        .enumerate()
        .map(|(i, mut v)| {
            let id = v["id"].as_str().unwrap_or_default().to_string();
            let url = v["url"].as_str().unwrap_or_default().to_string();
            let repo = v["repo"].as_str().map(str::to_lowercase);
            let o = v.as_object_mut().unwrap();
            o.insert("rank".into(), json!(i + 1));
            o.insert("hist".into(), hist_of(st, &id));
            mark_blocked(st, repo.as_deref(), o);
            mark_release(st, repo.as_deref(), o);
            if let Some(m) = st.bw.moves.get(&id).filter(|m| t.saturating_sub(m.at) < MOVE_TTL) {
                o.insert("move".into(), json!({ "prevRank": m.prev_rank, "prevScore": m.prev_score, "at": m.at }));
            }
            if let Some(c) = repo.and_then(|r| st.commits.get(&r)) {
                o.insert("commit".into(), json!({ "date": c.date, "sha": c.sha, "message": c.message, "url": c.url, "src": "github" }));
            }
            if let Some(place) = low.iter().position(|(u, _)| *u == url) {
                o.insert("lowEnd".into(), json!({ "place": place + 1, "score": low[place].1 }));
            }
            v
        })
        .collect();
    json!({
        "updated": data["updated"],
        "checkedAt": st.bw.checked_at,
        "okAt": st.bw.ok_at,
        "error": st.bw.error_msg,
        "fault": st.bw.fault,
        "ranked": ranked,
    })
}

// ---------- loop ----------

pub fn run(cfg: SharedConfig, send: impl Fn(String), restart: impl Fn(PathBuf), rx: Receiver<Cmd>) {
    let mut st = Saved::load();
    // The removed / private list comes from tracker.json: read it in full once if it isn't known yet.
    if st.pw_gone.is_empty() {
        st.tracker_etag = None;
    }
    // Older versions showed a taken-down repository (HTTP 451 / 404 / 410) as a GitHub error banner.
    if st.github_msg.as_ref().is_some_and(|m| m.code == "gh.other" && m.args.iter().any(|a| ["HTTP 451", "HTTP 404", "HTTP 410"].contains(&a.as_str()))) {
        st.github_msg = None;
    }
    let agent = agent();
    let snapshot = || cfg.lock().map(|c| c.clone()).unwrap_or_default();
    // A rate-limit message from before a token was added: check GitHub again right away, with the token.
    if snapshot().github_token.is_some() && st.github_msg.as_ref().is_some_and(|m| m.code == "gh.ratelimit") {
        st.github_msg = None;
        st.github_at = 0;
    }
    send(payload(&snapshot(), &st, true));
    let mut fetch = true;
    let mut forced = false;
    loop {
        let c = snapshot();
        if fetch && c.bw_enabled {
            match check_bw(&agent, &c, &mut st) {
                Ok(()) => {
                    if st.bw.fault.take().is_some() {
                        st.log_src("bw", "update", None, Msg::plain("update.recovered"));
                        log_line("buildwatch format fault cleared");
                    }
                    st.bw.error_msg = None;
                    st.bw.ok_at = now();
                }
                Err(Failure::Network(m)) => st.bw.error_msg = Some(m),
                Err(Failure::Format(m)) => {
                    st.bw.error_msg = None;
                    if st.bw.fault.is_none() {
                        log_line(&format!("buildwatch format fault: {}", m.text));
                        st.log_src("bw", "error", None, m.clone());
                        if c.notify_bw {
                            let _ = toast(&c, &src_title(BW_NAME, "toast.fault"), &[m.text.clone(), i18n::t("toast.fault.body")]);
                        }
                    }
                    let since = st.bw.fault.as_ref().map_or(now(), |f| f.since);
                    st.bw.fault = Some(Fault { msg: m, since });
                }
            }
            st.bw.checked_at = now();
        }
        if fetch && !c.pw_enabled {
            st.checked_at = now();
        }
        if fetch && c.pw_enabled {
            match check_data(&agent, &c, &mut st) {
                Ok(()) => {
                    if st.fault.take().is_some() {
                        st.log("update", None, Msg::plain("update.recovered"));
                        log_line("format fault cleared");
                    }
                    st.error_msg = None;
                    st.ok_at = now();
                }
                Err(Failure::Network(m)) => st.error_msg = Some(m),
                Err(Failure::Format(m)) => {
                    st.error_msg = None;
                    if st.fault.is_none() {
                        log_line(&format!("format fault: {}", m.text));
                        st.log("error", None, m.clone());
                        if c.notify_pw {
                            let _ = toast(&c, &src_title(PW_NAME, "toast.fault"), &[m.text.clone(), i18n::t("toast.fault.body")]);
                        }
                    }
                    let since = st.fault.as_ref().map_or(now(), |f| f.since);
                    st.fault = Some(Fault { msg: m, since });
                }
            }
            st.checked_at = now();
        }
        if fetch {
            let gh_due = now().saturating_sub(st.github_at) >= c.github_interval_min * 60;
            // A manual refresh may re-check GitHub, but not more than once every 2 minutes.
            let gh_forced = forced && now().saturating_sub(st.github_at) >= 120;
            let pw_ok = c.pw_enabled && st.fault.is_none();
            let bw_ok = c.bw_enabled && st.bw.fault.is_none();
            if c.github_enabled && (pw_ok || bw_ok) && (gh_due || gh_forced) {
                send(payload(&c, &st, true));
                check_github(&agent, &c, &mut st);
            }
            if c.github_enabled && c.notify_releases != "off" {
                check_releases(&agent, &c, &mut st);
            }
            if c.check_updates && now().saturating_sub(st.update.checked_at) >= UPDATE_EVERY {
                check_update(&agent, &c, &mut st);
            }
            let present = wt_update(&mut st, &c);
            prune(&mut st, &present);
            st.save();
        }
        send(payload(&c, &st, false));
        let next = st.checked_at + c.interval_min * 60;
        let wait = Duration::from_secs(next.saturating_sub(now()).max(1));
        fetch = false;
        forced = false;
        match rx.recv_timeout(wait) {
            Ok(Cmd::Refresh) => {
                while matches!(rx.try_recv(), Ok(Cmd::Refresh)) {}
                fetch = true;
                forced = true;
                send(payload(&c, &st, true));
            }
            Ok(Cmd::ConfigChanged) => {}
            Ok(Cmd::DismissRelease(url)) => {
                if url == "all" {
                    st.release_alerts.clear();
                } else {
                    st.release_alerts.retain(|a| a.url != url);
                }
                st.save();
            }
            Ok(Cmd::UpdateCheck) => {
                check_update(&agent, &c, &mut st);
                st.update.error = None;
                st.save();
            }
            Ok(Cmd::UpdateInstall) => {
                st.update.state = "downloading".into();
                st.update.error = None;
                send(payload(&c, &st, false));
                match download_update(&agent, &st) {
                    Ok(path) => {
                        st.save();
                        restart(path);
                    }
                    Err(m) => {
                        log_line(&format!("update failed: {}", m.text));
                        st.update.state = "error".into();
                        st.update.error = Some(m);
                    }
                }
            }
            Ok(Cmd::GithubNow) => {
                st.github_msg = None;
                st.github_at = 0;
                fetch = true;
                send(payload(&c, &st, true));
            }
            Ok(Cmd::ResetHistory) => {
                st.events.clear();
                st.moves.clear();
                st.bw.moves.clear();
                st.wt_moves.clear();
                st.save();
            }
            Err(RecvTimeoutError::Timeout) => fetch = true,
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}
