//! Notification-area (tray) icon with a small menu: Show notes / New note / Sync now / Quit.
//!  * Windows: native Shell_NotifyIconW + TrackPopupMenu (no extra dependencies)
//!  * Linux:   StatusNotifierItem over D-Bus (KDE, GNOME with AppIndicator, Xfce, ...)

use crate::msg::Msg;
use fltk::app;

fn send(s: &app::Sender<Msg>, m: Msg) {
    s.send(m);
    app::awake();
}

// ============================================================ Windows
#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::raw::c_void;
    use std::sync::OnceLock;

    type Hwnd = *mut c_void;

    #[repr(C)]
    struct WndClassW {
        style: u32,
        wnd_proc: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize,
        cls_extra: i32,
        wnd_extra: i32,
        instance: *mut c_void,
        icon: *mut c_void,
        cursor: *mut c_void,
        background: *mut c_void,
        menu_name: *const u16,
        class_name: *const u16,
    }

    #[repr(C)]
    struct NotifyIconDataW {
        cb_size: u32,
        hwnd: Hwnd,
        id: u32,
        flags: u32,
        callback_message: u32,
        icon: *mut c_void,
        tip: [u16; 128],
        state: u32,
        state_mask: u32,
        info: [u16; 256],
        timeout_or_version: u32,
        info_title: [u16; 64],
        info_flags: u32,
        guid: [u8; 16],
        balloon_icon: *mut c_void,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconW(msg: u32, data: *mut NotifyIconDataW) -> i32;
    }
    extern "system" {
        fn RegisterClassW(c: *const WndClassW) -> u16;
        fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Hwnd, menu: *mut c_void, inst: *mut c_void, param: *mut c_void) -> Hwnd;
        fn DefWindowProcW(h: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn LoadImageW(inst: *mut c_void, name: *const u16, kind: u32, cx: i32, cy: i32, flags: u32) -> *mut c_void;
        fn GetSystemMetrics(idx: i32) -> i32;
        fn RegisterWindowMessageW(name: *const u16) -> u32;
        fn CreatePopupMenu() -> *mut c_void;
        fn AppendMenuW(menu: *mut c_void, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(menu: *mut c_void, flags: u32, x: i32, y: i32, r: i32, h: Hwnd, rect: *const c_void) -> i32;
        fn DestroyMenu(menu: *mut c_void) -> i32;
        fn GetCursorPos(p: *mut Point) -> i32;
        fn SetForegroundWindow(h: Hwnd) -> i32;
        fn PostMessageW(h: Hwnd, msg: u32, wp: usize, lp: isize) -> i32;
    }

    const WM_APP_TRAY: u32 = 0x8000 + 1;
    const NIM_ADD: u32 = 0;
    const NIM_DELETE: u32 = 2;
    const NIF_MESSAGE: u32 = 1;
    const NIF_ICON: u32 = 2;
    const NIF_TIP: u32 = 4;

    struct State {
        sender: app::Sender<Msg>,
        hwnd: usize,
        taskbar_created: u32,
    }
    static STATE: OnceLock<State> = OnceLock::new();

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn icon_data(hwnd: Hwnd) -> NotifyIconDataW {
        let mut d: NotifyIconDataW = std::mem::zeroed();
        d.cb_size = std::mem::size_of::<NotifyIconDataW>() as u32;
        d.hwnd = hwnd;
        d.id = 1;
        d
    }

    unsafe fn add_icon(hwnd: Hwnd) {
        let mut d = icon_data(hwnd);
        d.flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.callback_message = WM_APP_TRAY;
        let sz = GetSystemMetrics(49); // SM_CXSMICON
        d.icon = LoadImageW(GetModuleHandleW(std::ptr::null()), 1usize as *const u16, 1, sz, sz, 0);
        for (i, ch) in "GrayscaleNote".encode_utf16().enumerate() {
            d.tip[i] = ch;
        }
        Shell_NotifyIconW(NIM_ADD, &mut d);
    }

    unsafe fn show_menu(hwnd: Hwnd, s: &app::Sender<Msg>) {
        let m = CreatePopupMenu();
        let items = [(1usize, "Show notes"), (2, "New note"), (3, "Sync now"), (0, ""), (4, "Quit")];
        for (id, label) in items {
            if id == 0 {
                AppendMenuW(m, 0x800, 0, std::ptr::null()); // MF_SEPARATOR
            } else {
                let w = wide(label);
                AppendMenuW(m, 0, id, w.as_ptr()); // MF_STRING
            }
        }
        let mut p = Point { x: 0, y: 0 };
        GetCursorPos(&mut p);
        // documented pattern: foreground + WM_NULL so the menu closes when clicking elsewhere
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(m, 0x0100 | 0x0002 | 0x0020, p.x, p.y, 0, hwnd, std::ptr::null()); // RETURNCMD|RIGHTBUTTON|BOTTOMALIGN
        PostMessageW(hwnd, 0, 0, 0);
        DestroyMenu(m);
        match cmd {
            1 => send(s, Msg::ShowMain),
            2 => send(s, Msg::NewNote("text")),
            3 => send(s, Msg::SyncNow),
            4 => send(s, Msg::Quit),
            _ => {}
        }
    }

    unsafe extern "system" fn wnd_proc(h: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
        if let Some(st) = STATE.get() {
            if msg == WM_APP_TRAY {
                match (lp as u32) & 0xffff {
                    0x0202 | 0x0203 => send(&st.sender, Msg::ShowMain), // WM_LBUTTONUP / DBLCLK
                    0x0205 | 0x007B => show_menu(h, &st.sender),        // WM_RBUTTONUP / WM_CONTEXTMENU
                    _ => {}
                }
                return 0;
            }
            if st.taskbar_created != 0 && msg == st.taskbar_created {
                add_icon(h); // Explorer restarted
                return 0;
            }
        }
        DefWindowProcW(h, msg, wp, lp)
    }

    pub fn start(s: app::Sender<Msg>) -> bool {
        unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let class = wide("GrayscaleNoteTray");
            let wc = WndClassW {
                style: 0,
                wnd_proc,
                cls_extra: 0,
                wnd_extra: 0,
                instance: inst,
                icon: std::ptr::null_mut(),
                cursor: std::ptr::null_mut(),
                background: std::ptr::null_mut(),
                menu_name: std::ptr::null(),
                class_name: class.as_ptr(),
            };
            RegisterClassW(&wc);
            let title = wide("GrayscaleNote tray");
            // hidden top-level window (never shown) so it also receives the TaskbarCreated broadcast
            let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null_mut());
            if hwnd.is_null() {
                return false;
            }
            let tc = wide("TaskbarCreated");
            let _ = STATE.set(State { sender: s, hwnd: hwnd as usize, taskbar_created: RegisterWindowMessageW(tc.as_ptr()) });
            add_icon(hwnd);
            true
        }
    }

    pub fn available() -> bool {
        STATE.get().is_some()
    }

    pub fn stop() {
        if let Some(st) = STATE.get() {
            unsafe {
                let mut d = icon_data(st.hwnd as Hwnd);
                Shell_NotifyIconW(NIM_DELETE, &mut d);
            }
        }
    }
}

// ============================================================ Linux
#[cfg(target_os = "linux")]
mod imp {
    use super::*;

    struct Tray {
        s: app::Sender<Msg>,
        icons: Vec<ksni::Icon>,
    }

    impl ksni::Tray for Tray {
        fn id(&self) -> String {
            "grayscalenote".into()
        }
        fn title(&self) -> String {
            "GrayscaleNote".into()
        }
        fn icon_name(&self) -> String {
            "grayscalenote".into()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            self.icons.iter().map(|i| ksni::Icon { width: i.width, height: i.height, data: i.data.clone() }).collect()
        }
        fn activate(&mut self, _x: i32, _y: i32) {
            send(&self.s, Msg::ShowMain);
        }
        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            use ksni::menu::StandardItem;
            let item = |label: &str, m: Msg| -> ksni::MenuItem<Self> {
                StandardItem {
                    label: label.into(),
                    activate: Box::new(move |t: &mut Self| send(&t.s, m.clone())),
                    ..Default::default()
                }
                .into()
            };
            vec![
                item("Show notes", Msg::ShowMain),
                item("New note", Msg::NewNote("text")),
                item("Sync now", Msg::SyncNow),
                ksni::MenuItem::Separator,
                item("Quit", Msg::Quit),
            ]
        }
    }

    /// PNG -> ARGB32 (network byte order) as required by StatusNotifierItem
    fn argb(png: &[u8]) -> Option<ksni::Icon> {
        use fltk::prelude::ImageExt;
        let img = fltk::image::PngImage::from_data(png).ok()?;
        let (w, h) = (img.data_w(), img.data_h());
        let rgba = img.to_rgb_data();
        let depth = rgba.len() / (w * h) as usize;
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for px in rgba.chunks(depth) {
            let a = if depth == 4 { px[3] } else { 255 };
            data.extend_from_slice(&[a, px[0], px[1], px[2]]);
        }
        Some(ksni::Icon { width: w, height: h, data })
    }

    pub fn start(s: app::Sender<Msg>) -> bool {
        let icons: Vec<ksni::Icon> = [
            &include_bytes!("../assets/icon-24.png")[..],
            &include_bytes!("../assets/icon-32.png")[..],
            &include_bytes!("../assets/icon-48.png")[..],
            &include_bytes!("../assets/icon-64.png")[..],
        ]
        .iter()
        .filter_map(|p| argb(p))
        .collect();
        // never use TrayService::spawn(): it unwraps D-Bus errors in its thread, and with
        // panic = "abort" that would take the whole app down when there is no session bus
        if dbus::blocking::Connection::new_session().is_err() {
            return false;
        }
        let svc = ksni::TrayService::new(Tray { s, icons });
        std::thread::spawn(move || {
            let _ = svc.run(); // keeps running; registers whenever a tray host (panel) appears
        });
        STARTED.store(true, std::sync::atomic::Ordering::Relaxed);
        true
    }

    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// Is there a tray host right now (KDE/Xfce panel, GNOME AppIndicator extension, ...)?
    pub fn available() -> bool {
        if !STARTED.load(std::sync::atomic::Ordering::Relaxed) {
            return false;
        }
        let Ok(c) = dbus::blocking::Connection::new_session() else { return false };
        let p = c.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", std::time::Duration::from_millis(800));
        let r: Result<(bool,), dbus::Error> = p.method_call("org.freedesktop.DBus", "NameHasOwner", ("org.kde.StatusNotifierWatcher",));
        r.map(|(b,)| b).unwrap_or(false)
    }

    pub fn stop() {}
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::*;
    pub fn start(_s: app::Sender<Msg>) -> bool {
        false
    }
    pub fn available() -> bool {
        false
    }
    pub fn stop() {}
}

pub use imp::{available, start, stop};
