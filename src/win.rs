//! Small Win32 helpers: single instance, registry reads.

use std::ffi::c_void;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

/// Native error dialog, usable even when the UI cannot start.
pub fn error_box(title: &str, text: &str) {
    let (t, m) = (wide(title), wide(text));
    unsafe { MessageBoxW(std::ptr::null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONERROR) };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Makes this the only running Watcher.
/// Returns false when another instance already runs: it has been asked to show its window,
/// and this process should exit. Otherwise `on_show` is called each time a later launch asks.
pub fn single_instance(on_show: impl Fn() + Send + 'static, wait_for_previous: bool) -> bool {
    let name = wide(r"Local\PortWatchWatcher.Show");
    // Right after an update the previous Watcher is still closing: give it a few seconds.
    let mut tries = if wait_for_previous { 40 } else { 1 };
    let handle = loop {
        // Auto-reset event: one SetEvent wakes the first instance once.
        let handle = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
        if handle.is_null() {
            return true; // Cannot tell: let it run rather than refuse to start.
        }
        if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            break handle;
        }
        tries -= 1;
        if tries == 0 {
            unsafe { SetEvent(handle) };
            return false;
        }
        unsafe { windows_sys::Win32::Foundation::CloseHandle(handle) };
        std::thread::sleep(std::time::Duration::from_millis(250));
    };
    // The handle lives for the whole process; pass it to the thread as an integer.
    let raw = handle as usize;
    std::thread::spawn(move || loop {
        if unsafe { WaitForSingleObject(raw as *mut c_void, INFINITE) } != 0 {
            break;
        }
        on_show();
    });
    true
}

/// Reads a DWORD under HKEY_CURRENT_USER.
fn hkcu_dword(subkey: &str, value: &str) -> Option<u32> {
    let (k, v) = (wide(subkey), wide(value));
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let rc = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut data as *mut u32 as *mut c_void, &mut size)
    };
    (rc == 0).then_some(data)
}

/// Why Windows would hide our toasts: "global" (all notifications off) or "app" (Watcher turned off).
pub fn toasts_blocked(app_id: &str) -> Option<&'static str> {
    let base = r"Software\Microsoft\Windows\CurrentVersion";
    if hkcu_dword(&format!(r"{base}\PushNotifications"), "ToastEnabled") == Some(0) {
        return Some("global");
    }
    if hkcu_dword(&format!(r"{base}\Notifications\Settings"), "NOC_GLOBAL_SETTING_TOASTS_ENABLED") == Some(0) {
        return Some("global");
    }
    if hkcu_dword(&format!(r"{base}\Notifications\Settings\{app_id}"), "Enabled") == Some(0) {
        return Some("app");
    }
    None
}
