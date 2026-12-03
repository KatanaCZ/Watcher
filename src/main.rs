#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod watcher;
mod win;

use serde_json::Value;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{mpsc, Arc, Mutex};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use watcher::{Cmd, Config};
use wry::{WebView, WebViewBuilder};

const HTML: &str = include_str!("ui.html");
const LOGO_B64: &str = include_str!("../assets/logo.b64");
const MARK_PNG: &[u8] = include_bytes!("../assets/mark.png");
const ICON_RGBA: &[u8] = include_bytes!("../assets/icon32.rgba");
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

enum UserEvent {
    Data(String),
    /// A verified update is ready at this path: swap the exe and restart.
    ApplyUpdate(std::path::PathBuf),
    Eval(String),
    Show,
    Ipc(String),
    Tray(TrayIconEvent),
    Menu(MenuEvent),
}

/// Opens a link in the default browser when the URL passes the shared allowlist.
fn open_url(url: &str) {
    if watcher::link_allowed(url) {
        let _ = Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    }
}

/// Adds or removes the "start with Windows" entry (current user only).
fn set_autostart(on: bool) {
    let mut cmd = Command::new("reg");
    if on {
        let Ok(exe) = std::env::current_exe() else { return };
        let value = format!("\"{}\" --minimized", exe.display());
        cmd.args(["add", RUN_KEY, "/v", "PortWatchWatcher", "/t", "REG_SZ", "/d", &value, "/f"]);
    } else {
        cmd.args(["delete", RUN_KEY, "/v", "PortWatchWatcher", "/f"]);
    }
    let _ = cmd.creation_flags(CREATE_NO_WINDOW).status();
}

/// Registers Watcher's AppUserModelID (current user, no admin) so Windows names
/// its toasts "Watcher" with its icon instead of "Windows PowerShell".
fn register_app_id() {
    let key = format!(r"HKCU\Software\Classes\AppUserModelId\{}", watcher::APP_ID);
    let icon = watcher::data_dir().join("toast-icon.png");
    let icon = icon.to_string_lossy();
    let values: [(&str, &str, &str); 3] = [("DisplayName", "REG_SZ", "Watcher"), ("IconUri", "REG_SZ", &icon), ("ShowInSettings", "REG_DWORD", "1")];
    for (name, kind, data) in values {
        let _ = Command::new("reg")
            .args(["add", &key, "/v", name, "/t", kind, "/d", data, "/f"])
            .stdout(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
}

/// Merges the settings the UI sent into the current config.
/// The token is only replaced when a new one is typed, or removed with `clear_token`.
fn merge_settings(current: &Config, json: &str) -> Option<Config> {
    let incoming: Value = serde_json::from_str(json).ok()?;
    let mut base = serde_json::to_value(current).ok()?;
    let (b, inc) = (base.as_object_mut()?, incoming.as_object()?);
    for (k, v) in inc {
        if k != "github_token" && k != "has_token" && k != "clear_token" && b.contains_key(k) {
            b.insert(k.clone(), v.clone());
        }
    }
    if inc.get("clear_token").and_then(Value::as_bool) == Some(true) {
        b.insert("github_token".into(), Value::Null);
    } else if let Some(t) = inc.get("github_token").and_then(Value::as_str).filter(|t| !t.trim().is_empty()) {
        b.insert("github_token".into(), Value::String(t.trim().to_string()));
    }
    serde_json::from_value::<Config>(base).ok().map(Config::sanitized)
}

fn main() {
    // Any crash: log it and tell the user, instead of vanishing.
    std::panic::set_hook(Box::new(|info| {
        watcher::log_line(&format!("panic: {info}"));
        let log = watcher::data_dir().join("watcher.log");
        win::error_box(&i18n::t("box.crash.title"), &i18n::ta("box.crash.text", [info.to_string(), log.display().to_string()]));
    }));
    // Was Watcher already used on this PC? (decides whether a "what's new" can be due)
    let existing_install = watcher::data_dir().join("state.json").exists();
    let config = Arc::new(Mutex::new(Config::load()));
    {
        let mut c = config.lock().unwrap();
        if c.last_version.is_empty() {
            // Fresh install: nothing to announce. Existing install from before this setting: announce
            // this version's news once.
            c.last_version = if existing_install { "0".into() } else { env!("CARGO_PKG_VERSION").into() };
            c.save();
        }
    }
    i18n::set_from_setting(&config.lock().unwrap().language);
    let _ = std::fs::write(watcher::data_dir().join("toast-icon.png"), MARK_PNG);
    register_app_id();
    // `--test-toast`: send one test notification and exit (for checking the setup).
    if std::env::args().any(|a| a == "--test-toast") {
        let mut c = config.lock().unwrap().clone();
        c.notify = true;
        let r = watcher::toast(&c, &i18n::t("toast.moved"), &[i18n::t("toast.sample1"), i18n::ta("rank.move", ["Eikkapine's AMD Victory Build", "65.9% → 64.1%"])]);
        println!("{r:?}");
        std::thread::sleep(std::time::Duration::from_secs(2));
        return;
    }
    // Already running? Bring that window up and quit.
    let show_signal: Arc<Mutex<Option<tao::event_loop::EventLoopProxy<UserEvent>>>> = Arc::new(Mutex::new(None));
    let sig = show_signal.clone();
    // After an update: the previous exe was renamed Watcher.old.exe; wait for it to close, then remove it.
    let after_update = std::env::args().any(|a| a == "--after-update");
    if let Ok(exe) = std::env::current_exe() {
        let old = exe.with_file_name("Watcher.old.exe");
        if old.exists() {
            std::thread::spawn(move || {
                for _ in 0..40 {
                    if std::fs::remove_file(&old).is_ok() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
            });
        }
    }
    if !win::single_instance(move || {
        if let Some(p) = sig.lock().unwrap().as_ref() {
            let _ = p.send_event(UserEvent::Show);
        }
    }, after_update) {
        return;
    }
    // Keep the "start with Windows" entry pointing at this exe, even if it was moved.
    if config.lock().unwrap().autostart {
        set_autostart(true);
    }
    let start_hidden = std::env::args().any(|a| a == "--minimized") || config.lock().unwrap().start_minimized;

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Watcher")
        .with_inner_size(LogicalSize::new(1100.0, 900.0))
        .with_min_inner_size(LogicalSize::new(560.0, 420.0))
        .with_window_icon(Icon::from_rgba(ICON_RGBA.to_vec(), 32, 32).ok())
        .with_visible(!start_hidden)
        .build(&event_loop)
        .expect("window");

    let html = HTML.replace("__LOGO__", LOGO_B64.trim());
    let proxy = event_loop.create_proxy();
    *show_signal.lock().unwrap() = Some(proxy.clone());
    // The page lives only while the window is shown: hiding it in the tray closes WebView2 (a few
    // hundred MB), showing it again builds a fresh one, which asks for the latest data ("ready").
    let make_webview = {
        let proxy = proxy.clone();
        move |w: &tao::window::Window| -> Option<WebView> {
            let p = proxy.clone();
            let built = WebViewBuilder::new()
                .with_html(html.clone())
                .with_background_color((4, 7, 12, 255))
                .with_ipc_handler(move |req| {
                    let _ = p.send_event(UserEvent::Ipc(req.body().clone()));
                })
                .build(w);
            match built {
                Ok(v) => Some(v),
                Err(e) => {
                    watcher::log_line(&format!("webview error: {e}"));
                    win::error_box(&i18n::t("box.webview.title"), &i18n::ta("box.webview.text", [e.to_string()]));
                    None
                }
            }
        }
    };
    let mut webview: Option<WebView> = None;
    if !start_hidden {
        webview = make_webview(&window);
        if webview.is_none() {
            return;
        }
    }

    // Tray: left click opens the window.
    let menu = Menu::new();
    let open_item = MenuItem::new(i18n::t("tray.open"), true, None);
    let check_item = MenuItem::new(i18n::t("tray.check"), true, None);
    let mute_item = MenuItem::new(i18n::t(if config.lock().unwrap().notify { "tray.mute" } else { "tray.unmute" }), true, None);
    let quit_item = MenuItem::new(i18n::t("tray.quit"), true, None);
    let _ = menu.append_items(&[&open_item, &check_item, &mute_item, &PredefinedMenuItem::separator(), &quit_item]);
    let _tray = TrayIconBuilder::new()
        .with_tooltip("Watcher")
        .with_icon(tray_icon::Icon::from_rgba(ICON_RGBA.to_vec(), 32, 32).expect("icon"))
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .expect("tray");
    let p = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |e| {
        let _ = p.send_event(UserEvent::Tray(e));
    }));
    let p = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e| {
        let _ = p.send_event(UserEvent::Menu(e));
    })));

    // Clicking a toast brings the window back.
    let p = proxy.clone();
    // A release toast's "See the release" button opens the release page.
    let _ = watcher::ON_TOAST_ACTION.set(Box::new(|url: String| open_url(&url)));
    let _ = watcher::ON_TOAST_CLICK.set(Box::new(move || { let _ = p.send_event(UserEvent::Show); }));

    // Worker thread.
    let (tx, rx) = mpsc::channel();
    let p = proxy.clone();
    let worker_cfg = config.clone();
    std::thread::spawn(move || {
        let p2 = p.clone();
        watcher::run(
            worker_cfg,
            move |json| { let _ = p.send_event(UserEvent::Data(json)); },
            move |path| { let _ = p2.send_event(UserEvent::ApplyUpdate(path)); },
            rx,
        );
    });

    // Applies a new config: save, autostart, tray label, wake the worker.
    let apply = {
        let config = config.clone();
        let tx = tx.clone();
        let mute_item = mute_item.clone();
        let (open_item, check_item, quit_item) = (open_item.clone(), check_item.clone(), quit_item.clone());
        move |new: Config| {
            i18n::set_from_setting(&new.language);
            open_item.set_text(i18n::t("tray.open"));
            check_item.set_text(i18n::t("tray.check"));
            quit_item.set_text(i18n::t("tray.quit"));
            let autostart_changed = config.lock().unwrap().autostart != new.autostart;
            let token_changed = config.lock().unwrap().github_token != new.github_token;
            new.save();
            if autostart_changed {
                set_autostart(new.autostart);
            }
            mute_item.set_text(i18n::t(if new.notify { "tray.mute" } else { "tray.unmute" }));
            *config.lock().unwrap() = new;
            let _ = tx.send(if token_changed { Cmd::GithubNow } else { Cmd::ConfigChanged });
        }
    };

    // Latest payload from the worker, pushed to the page as soon as there is one.
    let mut last = String::new();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let mut show = |w: &tao::window::Window| {
            if webview.is_none() {
                webview = make_webview(w);
            }
            w.set_visible(true);
            w.set_minimized(false);
            w.set_focus();
        };
        match event {
            // Back in focus: refresh the payload (e.g. notification settings changed meanwhile).
            Event::WindowEvent { event: WindowEvent::Focused(true), .. } => { let _ = tx.send(Cmd::ConfigChanged); }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if config.lock().unwrap().close_to_tray {
                    window.set_visible(false);
                    webview = None;
                } else {
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(UserEvent::Data(json)) => {
                if let Some(w) = &webview {
                    let _ = w.evaluate_script(&format!("window.pw&&window.pw.update({json})"));
                }
                last = json;
            }
            Event::UserEvent(UserEvent::Show) => show(&window),
            // Swap Watcher.exe for the verified download, start it, and quit. A running exe can be
            // renamed but not overwritten, so: Watcher.exe -> Watcher.old.exe, Watcher.new.exe -> Watcher.exe.
            Event::UserEvent(UserEvent::ApplyUpdate(new)) => {
                let swap = || -> std::io::Result<()> {
                    let exe = std::env::current_exe()?;
                    let old = exe.with_file_name("Watcher.old.exe");
                    let _ = std::fs::remove_file(&old);
                    std::fs::rename(&exe, &old)?;
                    if let Err(e) = std::fs::rename(&new, &exe) {
                        let _ = std::fs::rename(&old, &exe);
                        return Err(e);
                    }
                    Command::new(&exe).arg("--after-update").spawn()?;
                    Ok(())
                };
                match swap() {
                    Ok(()) => {
                        watcher::log_line("update: restarting");
                        *control_flow = ControlFlow::Exit;
                    }
                    Err(e) => {
                        watcher::log_line(&format!("update: swap failed: {e}"));
                        let _ = std::fs::remove_file(&new);
                        win::error_box("Watcher", &i18n::ta("upd.err.replace", [e.to_string()]));
                    }
                }
            }
            Event::UserEvent(UserEvent::Eval(js)) => {
                if let Some(w) = &webview {
                    let _ = w.evaluate_script(&js);
                }
            }
            Event::UserEvent(UserEvent::Ipc(msg)) => {
                let (cmd, arg) = msg.split_once(':').unwrap_or((msg.as_str(), ""));
                match cmd {
                    "ready" if !last.is_empty() => {
                        if let Some(w) = &webview {
                            let _ = w.evaluate_script(&format!("window.pw&&window.pw.update({last})"));
                        }
                    }
                    "refresh" => { let _ = tx.send(Cmd::Refresh); }
                    "update-check" => { let _ = tx.send(Cmd::UpdateCheck); }
                    "dismiss-release" if !arg.is_empty() => { let _ = tx.send(Cmd::DismissRelease(arg.to_string())); }
                    "seen-version" => {
                        let mut c = config.lock().unwrap().clone();
                        c.last_version = env!("CARGO_PKG_VERSION").into();
                        apply(c);
                    }
                    "update-install" => { let _ = tx.send(Cmd::UpdateInstall); }
                    "open" => open_url(arg),
                    "fav" if !arg.is_empty() => {
                        let mut c = config.lock().unwrap().clone();
                        if let Some(i) = c.favorites.iter().position(|f| f == arg) {
                            c.favorites.remove(i);
                        } else {
                            c.favorites.push(arg.to_string());
                        }
                        apply(c.sanitized());
                    }
                    "settings" => {
                        let current = config.lock().unwrap().clone();
                        if let Some(c) = merge_settings(&current, arg) {
                            apply(c);
                        }
                    }
                    "reset-settings" => {
                        let current = config.lock().unwrap().clone();
                        apply(watcher::config_after_reset_settings(&current));
                    }
                    "test-toast" => {
                        // Off the UI thread; the result comes back to the settings panel.
                        let mut c = config.lock().unwrap().clone();
                        c.notify = true;
                        let p = proxy.clone();
                        std::thread::spawn(move || {
                            let r = watcher::toast(&c, &i18n::t("toast.test"), &[i18n::t("toast.test.body")]);
                            let js = match r {
                                Ok(()) => "window.pw&&window.pw.toastResult(true,'')".to_string(),
                                Err(e) => format!("window.pw&&window.pw.toastResult(false,{})", serde_json::to_string(&e).unwrap_or_default()),
                            };
                            let _ = p.send_event(UserEvent::Eval(js));
                        });
                    }
                    "reset-history" => { let _ = tx.send(Cmd::ResetHistory); }
                    "open-data" => { let _ = Command::new("explorer").arg(watcher::data_dir()).spawn(); }
                    "open-site" => open_url(if config.lock().unwrap().view == "bw" { "https://buildwatch.online/" } else { "https://portwatch-vi.xyz/" }),
                    // Site shown in the window, remembered between launches.
                    "view" if arg == "wt" || arg == "pw" || arg == "bw" => {
                        let mut c = config.lock().unwrap().clone();
                        if c.view != arg {
                            c.view = arg.to_string();
                            apply(c.sanitized());
                        }
                    }
                    "window-shown" => {
                        let mut c = config.lock().unwrap().clone();
                        watcher::set_last_window_shown(&mut c, watcher::now());
                        apply(c);
                    }
                    "open-notif-settings" => { let _ = Command::new("explorer").arg("ms-settings:notifications").spawn(); }
                    "quit" => *control_flow = ControlFlow::Exit,
                    _ => {}
                }
            }
            Event::UserEvent(UserEvent::Tray(TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. })) => show(&window),
            Event::UserEvent(UserEvent::Menu(e)) => {
                if e.id == open_item.id() {
                    show(&window);
                } else if e.id == check_item.id() {
                    let _ = tx.send(Cmd::Refresh);
                } else if e.id == mute_item.id() {
                    let mut c = config.lock().unwrap().clone();
                    c.notify = !c.notify;
                    apply(c);
                } else if e.id == quit_item.id() {
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
}
