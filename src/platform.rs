//! Platform glue: always-on-top toggle, hiding stickies from the taskbar, opening URLs,
//! registering the Google OAuth redirect scheme so the browser can hand the code back to us.

use fltk::prelude::*;
use fltk::window::Window;
use std::process::Command;

#[cfg(windows)]
mod win {
    use std::os::raw::c_void;
    extern "system" {
        pub fn SetWindowPos(h: *mut c_void, after: isize, x: i32, y: i32, cx: i32, cy: i32, f: u32) -> i32;
        pub fn ShowWindow(h: *mut c_void, cmd: i32) -> i32;
        pub fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        pub fn LoadImageW(inst: *mut c_void, name: *const u16, kind: u32, cx: i32, cy: i32, flags: u32) -> *mut c_void;
        pub fn GetSystemMetrics(idx: i32) -> i32;
        pub fn SendMessageW(h: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
        pub fn LoadLibraryW(name: *const u16) -> *mut c_void;
        pub fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
        #[cfg(target_pointer_width = "64")]
        pub fn GetWindowLongPtrW(h: *mut c_void, idx: i32) -> isize;
        #[cfg(target_pointer_width = "64")]
        pub fn SetWindowLongPtrW(h: *mut c_void, idx: i32, v: isize) -> isize;
        #[cfg(target_pointer_width = "32")]
        pub fn GetWindowLongW(h: *mut c_void, idx: i32) -> i32;
        #[cfg(target_pointer_width = "32")]
        pub fn SetWindowLongW(h: *mut c_void, idx: i32, v: i32) -> i32;
    }
    pub const GWL_EXSTYLE: i32 = -20;
    pub const WS_EX_TOOLWINDOW: isize = 0x80;
    pub const WS_EX_APPWINDOW: isize = 0x40000;

    pub unsafe fn get_ex(h: *mut c_void) -> isize {
        #[cfg(target_pointer_width = "64")]
        return GetWindowLongPtrW(h, GWL_EXSTYLE);
        #[cfg(target_pointer_width = "32")]
        return GetWindowLongW(h, GWL_EXSTYLE) as isize;
    }
    pub unsafe fn set_ex(h: *mut c_void, v: isize) {
        #[cfg(target_pointer_width = "64")]
        SetWindowLongPtrW(h, GWL_EXSTYLE, v);
        #[cfg(target_pointer_width = "32")]
        SetWindowLongW(h, GWL_EXSTYLE, v as i32);
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod x11 {
    use std::os::raw::{c_char, c_int, c_long, c_ulong, c_void};
    #[repr(C)]
    pub struct ClientMessage {
        pub kind: c_int,
        pub serial: c_ulong,
        pub send_event: c_int,
        pub display: *mut c_void,
        pub window: c_ulong,
        pub message_type: c_ulong,
        pub format: c_int,
        pub data: [c_long; 5],
        pub _pad: [c_long; 12], // XEvent is 24 longs
    }
    extern "C" {
        pub fn XInternAtom(d: *mut c_void, name: *const c_char, only_if_exists: c_int) -> c_ulong;
        pub fn XDefaultRootWindow(d: *mut c_void) -> c_ulong;
        pub fn XSendEvent(d: *mut c_void, w: c_ulong, propagate: c_int, mask: c_long, ev: *mut ClientMessage) -> c_int;
        pub fn XFlush(d: *mut c_void) -> c_int;
    }
    pub const CLIENT_MESSAGE: c_int = 33;
    pub const SUBSTRUCTURE: c_long = (1 << 19) | (1 << 20);

    /// action: 0 remove, 1 add
    pub unsafe fn net_wm_state(xid: c_ulong, action: c_long, prop: &str, prop2: Option<&str>) {
        let d = fltk::app::display();
        if d.is_null() || xid == 0 {
            return;
        }
        let atom = |s: &str| {
            let c = std::ffi::CString::new(s).unwrap();
            XInternAtom(d, c.as_ptr(), 0)
        };
        let mut ev = ClientMessage {
            kind: CLIENT_MESSAGE,
            serial: 0,
            send_event: 1,
            display: d,
            window: xid,
            message_type: atom("_NET_WM_STATE"),
            format: 32,
            data: [action, atom(prop) as c_long, prop2.map(|p| atom(p) as c_long).unwrap_or(0), 1, 0],
            _pad: [0; 12],
        };
        XSendEvent(d, XDefaultRootWindow(d), 0, SUBSTRUCTURE, &mut ev);
        XFlush(d);
    }
}

pub fn set_topmost(w: &mut Window, on: bool) {
    if !w.shown() {
        return;
    }
    #[cfg(windows)]
    unsafe {
        let h = w.raw_handle() as *mut std::os::raw::c_void;
        win::SetWindowPos(h, if on { -1 } else { -2 }, 0, 0, 0, 0, 0x1 | 0x2 | 0x10);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    unsafe {
        x11::net_wm_state(w.raw_handle() as _, if on { 1 } else { 0 }, "_NET_WM_STATE_ABOVE", None);
    }
}

/// Sticky notes should not clutter the taskbar (like the classic Sticky Notes).
pub fn hide_from_taskbar(w: &mut Window) {
    if !w.shown() {
        return;
    }
    #[cfg(windows)]
    unsafe {
        let h = w.raw_handle() as *mut std::os::raw::c_void;
        let ex = win::get_ex(h);
        win::ShowWindow(h, 0);
        win::set_ex(h, (ex | win::WS_EX_TOOLWINDOW) & !win::WS_EX_APPWINDOW);
        win::ShowWindow(h, 4); // SW_SHOWNOACTIVATE
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    unsafe {
        x11::net_wm_state(w.raw_handle() as _, 1, "_NET_WM_STATE_SKIP_TASKBAR", Some("_NET_WM_STATE_SKIP_PAGER"));
    }
}

#[cfg(windows)]
fn hidden(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
#[allow(dead_code)]
fn hidden(cmd: &mut Command) -> &mut Command {
    cmd
}

pub fn open_url(url: &str) {
    #[cfg(windows)]
    {
        let _ = hidden(Command::new("rundll32").args(["url.dll,FileProtocolHandler", url])).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

/// Registers `scheme:` URLs to start this executable with the URL as its argument.
pub fn register_url_scheme(scheme: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().to_string();
    #[cfg(windows)]
    {
        let base = format!("HKCU\\Software\\Classes\\{}", scheme);
        let cmd = format!("\"{}\" \"%1\"", exe);
        let runs: Vec<Vec<String>> = vec![
            vec!["add".into(), base.clone(), "/ve".into(), "/d".into(), "URL:GrayscaleNote login".into(), "/f".into()],
            vec!["add".into(), base.clone(), "/v".into(), "URL Protocol".into(), "/d".into(), "".into(), "/f".into()],
            vec!["add".into(), format!("{}\\shell\\open\\command", base), "/ve".into(), "/d".into(), cmd, "/f".into()],
        ];
        for a in runs {
            let st = hidden(Command::new("reg").args(&a)).status().map_err(|e| e.to_string())?;
            if !st.success() {
                return Err(format!("reg {:?} failed", a));
            }
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var("HOME").map_err(|e| e.to_string())?;
        let apps = std::path::PathBuf::from(home).join(".local/share/applications");
        std::fs::create_dir_all(&apps).map_err(|e| e.to_string())?;
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName=GrayscaleNote (login)\nExec=\"{}\" %u\nNoDisplay=true\nTerminal=false\nMimeType=x-scheme-handler/{};\n",
            exe, scheme
        );
        std::fs::write(apps.join("grayscalenote-oauth.desktop"), desktop).map_err(|e| e.to_string())?;
        let _ = Command::new("xdg-mime")
            .args(["default", "grayscalenote-oauth.desktop", &format!("x-scheme-handler/{}", scheme)])
            .status();
        let _ = Command::new("update-desktop-database").arg(apps).status();
        Ok(())
    }
}

// ------------------------------------------------------------------ autostart
#[cfg(not(windows))]
fn autostart_file() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
    Some(base.join("autostart").join("grayscalenote.desktop"))
}

pub fn autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        hidden(Command::new("reg").args(["query", "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run", "/v", "GrayscaleNote"]))
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        autostart_file().map(|p| p.exists()).unwrap_or(false)
    }
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().to_string();
    #[cfg(windows)]
    {
        let key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
        let cmd = format!("\"{}\" --autostart", exe);
        let args: Vec<&str> = if on {
            vec!["add", key, "/v", "GrayscaleNote", "/d", cmd.as_str(), "/f"]
        } else {
            vec!["delete", key, "/v", "GrayscaleNote", "/f"]
        };
        let st = hidden(Command::new("reg").args(&args)).status().map_err(|e| e.to_string())?;
        if st.success() { Ok(()) } else { Err("reg.exe failed".into()) }
    }
    #[cfg(not(windows))]
    {
        let p = autostart_file().ok_or("no config dir")?;
        if on {
            std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
            let d = format!("[Desktop Entry]\nType=Application\nName=GrayscaleNote\nExec=\"{}\" --autostart\nX-GNOME-Autostart-enabled=true\n", exe);
            std::fs::write(&p, d).map_err(|e| e.to_string())
        } else {
            let _ = std::fs::remove_file(&p);
            Ok(())
        }
    }
}

/// Gives a window the app icon. On Windows the icon is loaded straight from the .exe resource
/// (id 1, see assets/grayscalenote.rc) and set with WM_SETICON for both title bar and taskbar,
/// which is more reliable than FLTK's own icon handling.
pub fn apply_app_icon(w: &mut Window) {
    round_corners(w);
    #[cfg(windows)]
    unsafe {
        if !w.shown() {
            return;
        }
        let h = w.raw_handle() as *mut std::os::raw::c_void;
        let inst = win::GetModuleHandleW(std::ptr::null());
        let id = 1usize as *const u16; // MAKEINTRESOURCE(1)
        // ICON_BIG = 1 (SM_CXICON 11), ICON_SMALL = 0 (SM_CXSMICON 49)
        for (which, metric) in [(1usize, 11i32), (0usize, 49i32)] {
            let sz = win::GetSystemMetrics(metric);
            let ico = win::LoadImageW(inst, id, 1 /* IMAGE_ICON */, sz, sz, 0);
            if !ico.is_null() {
                win::SendMessageW(h, 0x0080 /* WM_SETICON */, which, ico as isize);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = w;
    }
}

/// Set once DWM accepted the corner preference (Windows 11+): DWM then draws the rounded
/// outline itself, so stickies skip their own 1px border.
pub static DWM_ROUNDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Windows 11: ask DWM for rounded corners (DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND),
/// and on Windows 10/11 a dark title bar in dark mode (DWMWA_USE_IMMERSIVE_DARK_MODE).
/// dwmapi is resolved at runtime; on Windows 7/8.1/10 the attribute is simply rejected and
/// nothing changes. No-op on Linux.
pub fn round_corners(w: &mut Window) {
    #[cfg(windows)]
    unsafe {
        if !w.shown() {
            return;
        }
        type SetAttr = unsafe extern "system" fn(*mut std::os::raw::c_void, u32, *const std::os::raw::c_void, u32) -> i32;
        static mut FUNC: Option<SetAttr> = None;
        static INIT: std::sync::Once = std::sync::Once::new();
        INIT.call_once(|| {
            let name: Vec<u16> = "dwmapi.dll\0".encode_utf16().collect();
            let m = win::LoadLibraryW(name.as_ptr());
            if !m.is_null() {
                let p = win::GetProcAddress(m, b"DwmSetWindowAttribute\0".as_ptr());
                if !p.is_null() {
                    FUNC = Some(std::mem::transmute::<*mut std::os::raw::c_void, SetAttr>(p));
                }
            }
        });
        if let Some(f) = FUNC {
            const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
            const DWMWCP_ROUND: u32 = 2;
            let pref = DWMWCP_ROUND;
            let h = w.raw_handle() as *mut std::os::raw::c_void;
            let hr = f(h, DWMWA_WINDOW_CORNER_PREFERENCE, &pref as *const u32 as *const _, 4);
            if hr == 0 {
                DWM_ROUNDED.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            // Windows 10 1809+ / 11: dark title bar in dark mode (attribute 20; 19 on early builds)
            let dark: i32 = if crate::theme::is_dark() { 1 } else { 0 };
            let p = &dark as *const i32 as *const _;
            if f(h, 20, p, 4) != 0 {
                f(h, 19, p, 4);
            }
            // repaint the non-client area so the change shows immediately
            win::SetWindowPos(h, 0, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0004 | 0x0010 | 0x0020);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = w;
    }
}
