use crate::colornote::{self, Client};
use crate::msg::Msg;
use crate::platform;
use crate::store::{list_join, list_items, Sticky, Store};
use crate::theme;
use crate::ui_login::LoginWin;
use crate::ui_main::MainWin;
use crate::ui_sticky::StickyWin;
use crate::util::{fmt_local, hex_encode, random_bytes};
use fltk::{app, dialog, enums::*, prelude::*};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct App {
    s: app::Sender<Msg>,
    store: Arc<Mutex<Store>>,
    main: MainWin,
    stickies: HashMap<String, StickyWin>,
    login: Option<LoginWin>,
    pending: HashMap<String, Instant>,
    syncing: bool,
    logging_in: bool,
    last_gen: u64,
    oauth_state: String,
    log: Arc<Mutex<Vec<String>>>,
    last_edit: Option<Instant>,
    next_auto: Instant,
    status_msg: Option<(String, Instant)>,
    tray: bool,
}

impl App {
    pub fn new(s: app::Sender<Msg>, store: Store, autostart: bool) -> App {
        let geom = store.settings.main_geom;
        theme::set_dark(store.settings.dark);
        theme::apply_globals();
        let mut main = MainWin::new(s.clone(), geom);
        // after an autostart with "only sticky notes" the main window stays hidden (tray icon / run again to show)
        let hide_main = autostart && store.settings.autostart_notes_only;
        if !hide_main {
            main.win.show();
            platform::apply_app_icon(&mut main.win);
        }
        // refresh the autostart entry (exe path may have moved, older entries lack --autostart)
        if platform::autostart_enabled() {
            std::thread::spawn(|| {
                let _ = platform::set_autostart(true);
            });
        }
        let store = Arc::new(Mutex::new(store));
        let mut a = App {
            s,
            store,
            main,
            stickies: HashMap::new(),
            login: None,
            pending: HashMap::new(),
            syncing: false,
            logging_in: false,
            last_gen: 0,
            oauth_state: String::new(),
            log: Arc::new(Mutex::new(Vec::new())),
            last_edit: None,
            next_auto: Instant::now() + Duration::from_secs(2),
            status_msg: None,
            tray: false,
        };
        a.tray = crate::tray::start(a.s.clone());
        // restore stickies that were open last time
        let open: Vec<String> = {
            let st = a.store.lock().unwrap();
            st.notes.values().filter(|n| n.state == "normal" && n.sticky.as_ref().map(|s| s.open).unwrap_or(false)).map(|n| n.uuid.clone()).collect()
        };
        for u in open {
            a.open_sticky(&u);
        }
        a.refresh(true);
        a
    }

    fn st(&self) -> std::sync::MutexGuard<'_, Store> {
        self.store.lock().unwrap()
    }

    // ------------------------------------------------------------ dispatcher
    pub fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Tick => self.tick(),
            Msg::NewNote(kind) => {
                let id = self.st().new_note(kind, None);
                if self.main.tab != "normal" {
                    self.main.set_tab("normal");
                }
                self.open_sticky(&id);
                if let Some(sw) = self.stickies.get_mut(&id) {
                    if kind == "list" {
                        let _ = sw.add_input.take_focus();
                    } else {
                        let _ = sw.editor.take_focus();
                    }
                }
                self.edited();
            }
            Msg::Open(u) => self.open_sticky(&u),
            Msg::Context(u) => self.context_menu(&u),
            Msg::Tab(t) => {
                self.main.set_tab(t);
                self.refresh(true);
            }
            Msg::ColorFilter(col) => {
                self.main.set_color_filter(col);
                self.refresh(true);
            }
            Msg::Search => {
                if app::event_key() == Key::from_char('f') && app::is_event_ctrl() {
                    let _ = self.main.search.take_focus();
                }
                self.refresh(true);
            }
            Msg::MainMenu => self.main_menu(),
            Msg::SyncNow => self.start_sync("manual"),
            Msg::StatusClick => {
                if !self.st().account.logged_in() {
                    self.show_login();
                } else {
                    self.start_sync("manual");
                }
            }
            Msg::StickyClose(u) => self.close_sticky(&u),
            Msg::StickyMenu(u) => self.sticky_menu(&u),
            Msg::StickyColorMenu(u) => self.color_menu(&u),
            Msg::StickyPin(u) => {
                if let Some(sw) = self.stickies.get_mut(&u) {
                    let on = !sw.pinned.get();
                    sw.set_pinned(on);
                }
                self.save_sticky_geom(&u, true);
            }
            Msg::StickyTitle(u) | Msg::StickyText(u) | Msg::ListEdit(u, _) => {
                self.pending.insert(u, Instant::now());
            }
            Msg::ListToggle(u, i) => self.list_op(&u, |items| {
                if let Some(it) = items.get_mut(i) {
                    it.0 = !it.0;
                }
            }),
            Msg::ListDelete(u, i) => self.list_op(&u, |items| {
                if i < items.len() {
                    items.remove(i);
                }
            }),
            Msg::ListAdd(u) => {
                let txt = self.stickies.get(&u).map(|s| s.add_input.value()).unwrap_or_default();
                if !txt.trim().is_empty() {
                    let lines: Vec<String> = txt.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
                    self.list_op(&u, |items| {
                        for l in lines {
                            items.push((false, l));
                        }
                    });
                    if let Some(sw) = self.stickies.get_mut(&u) {
                        sw.add_input.set_value("");
                        let _ = sw.add_input.take_focus();
                    }
                }
            }
            Msg::SetColor(u, col) => {
                self.flush(&u);
                self.st().edit(&u, false, |n| n.color = col);
                self.edited();
            }
            Msg::SetState(u, state) => {
                self.flush(&u);
                self.st().edit(&u, false, |n| n.state = state.into());
                if state != "normal" {
                    self.close_sticky(&u);
                }
                self.edited();
            }
            Msg::ToggleKind(u) => {
                self.flush(&u);
                self.st().edit(&u, true, |n| {
                    if n.kind == "list" {
                        n.content = list_items(&n.content).into_iter().map(|(_, t)| t).collect::<Vec<_>>().join("\n");
                        n.kind = "text".into();
                    } else {
                        let items: Vec<(bool, String)> = n.content.lines().filter(|l| !l.trim().is_empty()).map(|l| (false, l.trim().to_string())).collect();
                        n.content = list_join(&items);
                        n.kind = "list".into();
                    }
                });
                self.edited();
            }
            Msg::DeleteForever(u) => {
                if dialog::choice2_default("Delete this note forever?\nThis cannot be undone.", "Cancel", "Delete", "") == Some(1) {
                    self.close_sticky(&u);
                    self.st().delete_forever(&u);
                    self.edited();
                }
            }
            Msg::EmptyTrash => {
                if dialog::choice2_default("Empty the trash?\nNotes will also be deleted from the cloud.", "Cancel", "Empty", "") == Some(1) {
                    self.st().empty_trash();
                    self.edited();
                }
            }
            Msg::Login => self.show_login(),
            Msg::LoginGoogle => self.login_google(),
            Msg::LoginPaste => {
                let t = self.login.as_ref().map(|l| l.paste.value()).unwrap_or_default();
                self.handle_redirect(&t);
            }
            Msg::LoginEmail => {
                if let Some(l) = &self.login {
                    let (e, p) = (l.email.value(), l.password.value());
                    if !e.is_empty() && !p.is_empty() {
                        self.spawn_login(move |c, acct| c.login(acct, "email", serde_json::json!({"email": e, "password": p}), false));
                    }
                }
            }
            Msg::LoginDone(r) => {
                self.logging_in = false;
                match r {
                    Ok(who) => {
                        if let Some(mut l) = self.login.take() {
                            l.win.hide();
                        }
                        self.flash(&format!("Signed in: {}", who));
                        self.start_sync("login");
                    }
                    Err(e) => {
                        if let Some(l) = self.login.as_mut() {
                            l.set_status(&e, true);
                            l.win.show();
                        } else {
                            dialog::alert_default(&e);
                        }
                    }
                }
            }
            Msg::Logout => {
                let who = self.st().account.identity.clone();
                if dialog::choice2_default(&format!("Sign out of ColorNote ({})?\nYour notes stay on this computer.", who), "Cancel", "Sign out", "") == Some(1) {
                    let acct = self.st().account.clone();
                    let log = self.log.clone();
                    std::thread::spawn(move || {
                        let mut a2 = acct.clone();
                        let mut c = Client::new(&mut a2);
                        c.log = log;
                        c.logout(&acct);
                    });
                    let mut st = self.st();
                    st.account.device_token = None;
                    st.account.nek = None;
                    st.account.revision = 0;
                    st.account.account_id = None;
                    st.save();
                }
            }
            Msg::SyncDone(r) => {
                self.syncing = false;
                match r {
                    Ok(s) => self.flash(&s),
                    Err(e) => {
                        self.flash(&format!("Sync failed: {}", e));
                        if e.contains("Login required") {
                            self.show_login();
                        }
                    }
                }
                self.refresh(false);
            }
            Msg::Ipc(line) => {
                let line = line.trim().to_string();
                self.show_main();
                if line.starts_with(colornote::GOOGLE_SCHEME) {
                    self.show_login();
                    self.handle_redirect(&line);
                }
            }
            Msg::Sort(k) => {
                self.st().settings.sort = k.into();
                self.st().save();
            }
            Msg::DefaultColor(col) => {
                self.st().settings.default_color = col;
                self.st().save();
            }
            Msg::AutoSync(m) => {
                self.st().settings.auto_sync_minutes = m;
                self.st().save();
                self.next_auto = Instant::now() + Duration::from_secs(m.max(1) as u64 * 60);
            }
            Msg::ShowLog => self.show_log(),
            Msg::ToggleDark => self.toggle_dark(),
            Msg::AutostartNotesOnly => {
                let on = {
                    let mut st = self.st();
                    st.settings.autostart_notes_only = !st.settings.autostart_notes_only;
                    st.write_files();
                    st.settings.autostart_notes_only
                };
                self.flash(if on {
                    "Autostart will open only your sticky notes"
                } else {
                    "Autostart will open the main window too"
                });
            }
            Msg::Autostart => {
                let on = !platform::autostart_enabled();
                if let Err(e) = platform::set_autostart(on) {
                    dialog::alert_default(&format!("Could not change autostart: {}", e));
                } else {
                    self.flash(if on { "GrayscaleNote will start with the system" } else { "Autostart disabled" });
                }
            }
            Msg::About => self.show_about(),
            Msg::ShowMain => self.show_main(),
            Msg::MainClosed => {
                // with a tray icon the app keeps running (tray menu -> Quit)
                if self.stickies.is_empty() && !(self.tray && crate::tray::available()) {
                    self.quit();
                } else {
                    self.save_main_geom();
                    self.main.win.hide();
                }
            }
            Msg::Quit => self.quit(),
        }
    }

    // ------------------------------------------------------------ periodic work
    fn tick(&mut self) {
        // flush typed text ~0.5 s after the last keystroke
        let due: Vec<String> = self.pending.iter().filter(|(_, t)| t.elapsed() > Duration::from_millis(500)).map(|(u, _)| u.clone()).collect();
        for u in due {
            self.flush(&u);
        }
        // geometry of stickies
        let ids: Vec<String> = self.stickies.keys().cloned().collect();
        for u in ids {
            self.save_sticky_geom(&u, false);
        }
        // UI refresh when data changed (local or from sync thread)
        let gen = self.st().generation;
        if gen != self.last_gen {
            self.refresh(false);
        }
        // auto sync: shortly after edits, and every N minutes
        let (logged, minutes) = {
            let st = self.st();
            (st.account.logged_in(), st.settings.auto_sync_minutes)
        };
        if logged && !self.syncing {
            if let Some(t) = self.last_edit {
                if t.elapsed() > Duration::from_secs(8) && self.pending.is_empty() {
                    self.last_edit = None;
                    self.start_sync("edit");
                }
            }
            if minutes > 0 && Instant::now() >= self.next_auto {
                self.next_auto = Instant::now() + Duration::from_secs(minutes as u64 * 60);
                self.start_sync("daily");
            }
        }
        if let Some((_, t)) = &self.status_msg {
            if t.elapsed() > Duration::from_secs(6) {
                self.status_msg = None;
                self.update_status();
            }
        }
    }

    fn edited(&mut self) {
        self.last_edit = Some(Instant::now());
        self.refresh(false);
    }

    /// Write the sticky's editor content into the store.
    fn flush(&mut self, u: &str) {
        self.pending.remove(u);
        let Some(sw) = self.stickies.get_mut(u) else { return };
        let title = sw.title.value();
        let mut st = self.store.lock().unwrap();
        let Some(n) = st.notes.get(u) else { return };
        if n.locked != "none" {
            return;
        }
        let content = if n.kind == "list" { list_join(&sw.list_from_ui(&n.content)) } else { sw.buf.text() };
        sw.shown_title = title.clone();
        sw.shown_content = content.clone();
        let changed = st.edit(u, true, |n| {
            n.title = title;
            n.content = content;
        });
        drop(st);
        if changed {
            self.last_edit = Some(Instant::now());
        }
    }

    fn list_op<F: FnOnce(&mut Vec<(bool, String)>)>(&mut self, u: &str, f: F) {
        self.flush(u);
        self.st().edit(u, true, |n| {
            let mut items = list_items(&n.content);
            f(&mut items);
            n.content = list_join(&items);
        });
        self.edited();
    }

    fn refresh(&mut self, force_list: bool) {
        let st = self.store.lock().unwrap();
        let gen = st.generation;
        if force_list || gen != self.last_gen {
            self.main.rebuild(&st);
        }
        self.last_gen = gen;
        // update open stickies with remote/other changes; close removed/archived ones
        let mut to_close = Vec::new();
        for (u, sw) in self.stickies.iter_mut() {
            match st.notes.get(u) {
                Some(n) if n.state == "normal" => {
                    let typing = self.pending.contains_key(u);
                    if !typing {
                        sw.load(n, false);
                    } else if sw.color != n.color || sw.kind != n.kind {
                        sw.load(n, false);
                    }
                }
                _ => to_close.push(u.clone()),
            }
        }
        drop(st);
        for u in to_close {
            if let Some(mut sw) = self.stickies.remove(&u) {
                sw.win.hide();
                fltk::window::Window::delete(sw.win);
            }
        }
        self.update_status();
    }

    fn flash(&mut self, msg: &str) {
        self.status_msg = Some((msg.to_string(), Instant::now()));
        self.update_status();
    }

    fn update_status(&mut self) {
        if let Some((m, _)) = &self.status_msg {
            let m = m.clone();
            self.main.set_status(&m);
            return;
        }
        let st = self.st();
        let dirty = st.notes.values().filter(|n| n.dirty != 0).count();
        let txt = if self.syncing {
            "Syncing…".to_string()
        } else if !st.account.logged_in() {
            "Local only · click to connect to ColorNote".to_string()
        } else {
            let when = if st.account.last_sync > 0 { fmt_local(st.account.last_sync, true) } else { "never".into() };
            let pend = if dirty > 0 { format!(" · {} to upload", dirty) } else { String::new() };
            format!("{} · sync {}{}", st.account.identity, when, pend)
        };
        drop(st);
        self.main.set_status(&txt);
    }

    // ------------------------------------------------------------ stickies
    fn open_sticky(&mut self, u: &str) {
        if let Some(sw) = self.stickies.get_mut(u) {
            sw.win.show();
            return;
        }
        let note = match self.st().notes.get(u) {
            Some(n) => n.clone(),
            None => return,
        };
        // cascade new windows
        let k = self.stickies.len() as i32;
        let at = Some((self.main.win.x() + self.main.win.w() + 20 + k * 24, self.main.win.y() + 20 + k * 24));
        let sw = StickyWin::new(&note, self.s.clone(), at);
        let g = sw.geom();
        self.stickies.insert(u.to_string(), sw);
        let on = note.sticky.as_ref().map(|s| s.ontop).unwrap_or(false);
        self.st().set_sticky(u, Some(Sticky { open: true, x: g.0, y: g.1, w: g.2, h: g.3, ontop: on }));
        self.refresh(true);
    }

    fn close_sticky(&mut self, u: &str) {
        self.flush(u);
        if let Some(mut sw) = self.stickies.remove(u) {
            let g = sw.geom();
            let on = sw.pinned.get();
            sw.win.hide();
            fltk::window::Window::delete(sw.win);
            self.st().set_sticky(u, Some(Sticky { open: false, x: g.0, y: g.1, w: g.2, h: g.3, ontop: on }));
            // an empty new note is discarded
            let empty = self.st().notes.get(u).map(|n| n.revision == 0 && n.title.trim().is_empty() && n.content.trim().is_empty()).unwrap_or(false);
            if empty {
                self.st().notes.remove(u);
                self.st().save();
            }
        }
        if !self.main.win.shown() && self.stickies.is_empty() && !(self.tray && crate::tray::available()) {
            self.show_main();
        }
        self.refresh(true);
    }

    fn save_sticky_geom(&mut self, u: &str, force: bool) {
        let Some(sw) = self.stickies.get_mut(u) else { return };
        let g = sw.geom();
        if force || g != sw.last_geom {
            sw.last_geom = g;
            let on = sw.pinned.get();
            self.st().set_sticky(u, Some(Sticky { open: true, x: g.0, y: g.1, w: g.2, h: g.3, ontop: on }));
        }
    }

    fn save_main_geom(&mut self) {
        let w = &self.main.win;
        let g = (w.x(), w.y(), w.w(), w.h());
        let mut st = self.st();
        st.settings.main_geom = Some(g);
        st.write_files();
    }

    /// Switch light/dark: rebuild the main window and reopen the open stickies in place.
    fn toggle_dark(&mut self) {
        let ids: Vec<String> = self.pending.keys().cloned().collect();
        for u in ids {
            self.flush(&u);
        }
        let dark = !theme::is_dark();
        theme::set_dark(dark);
        theme::apply_globals();
        {
            let mut st = self.st();
            st.settings.dark = dark;
            st.write_files();
        }
        // stickies: remember geometry, close, reopen with the new colors
        let open: Vec<String> = self.stickies.keys().cloned().collect();
        for u in &open {
            self.save_sticky_geom(u, true);
            if let Some(mut sw) = self.stickies.remove(u) {
                sw.win.hide();
                fltk::window::Window::delete(sw.win);
            }
        }
        if let Some(mut l) = self.login.take() {
            l.win.hide();
        }
        // main window
        let was_shown = self.main.win.shown();
        let geom = (self.main.win.x(), self.main.win.y(), self.main.win.w(), self.main.win.h());
        let tab = self.main.tab;
        let q = self.main.search.value();
        self.main.win.hide();
        let old = std::mem::replace(&mut self.main, MainWin::new(self.s.clone(), Some(geom)));
        fltk::window::Window::delete(old.win);
        self.main.set_tab(tab);
        self.main.search.set_value(&q);
        if was_shown || open.is_empty() {
            self.show_main();
        }
        for u in &open {
            self.open_sticky(u);
        }
        self.refresh(true);
        self.flash(if dark { "Dark mode on" } else { "Dark mode off" });
    }

    fn show_main(&mut self) {
        self.main.win.show();
        platform::apply_app_icon(&mut self.main.win);
    }

    fn quit(&mut self) {
        let ids: Vec<String> = self.pending.keys().cloned().collect();
        for u in ids {
            self.flush(&u);
        }
        let ids: Vec<String> = self.stickies.keys().cloned().collect();
        for u in ids {
            self.save_sticky_geom(&u, true);
        }
        if self.main.win.shown() {
            self.save_main_geom();
        }
        self.st().write_files();
        crate::tray::stop();
        app::quit();
        std::process::exit(0);
    }

    // ------------------------------------------------------------ menus
    fn context_menu(&mut self, u: &str) {
        let (state, color) = match self.st().notes.get(u) {
            Some(n) => (n.state.clone(), n.color),
            None => return,
        };
        let s = self.s.clone();
        let m = &mut self.main.menu;
        m.clear();
        m.add_emit("Open as sticky note", Shortcut::None, menu_flag(false), s.clone(), Msg::Open(u.into()));
        add_color_items(m, "Color/", u, color, s.clone());
        match state.as_str() {
            "normal" => {
                m.add_emit("Archive", Shortcut::None, menu_flag(false), s.clone(), Msg::SetState(u.into(), "archived"));
                m.add_emit("Move to trash", Shortcut::None, menu_flag(false), s.clone(), Msg::SetState(u.into(), "recyclebin"));
            }
            "archived" => {
                m.add_emit("Unarchive", Shortcut::None, menu_flag(false), s.clone(), Msg::SetState(u.into(), "normal"));
                m.add_emit("Move to trash", Shortcut::None, menu_flag(false), s.clone(), Msg::SetState(u.into(), "recyclebin"));
            }
            _ => {
                m.add_emit("Restore", Shortcut::None, menu_flag(false), s.clone(), Msg::SetState(u.into(), "normal"));
                m.add_emit("Delete forever…", Shortcut::None, menu_flag(false), s.clone(), Msg::DeleteForever(u.into()));
            }
        }
        self.main.popup_menu();
    }

    fn sticky_menu(&mut self, u: &str) {
        let Some(n) = self.st().notes.get(u).cloned() else { return };
        let s = self.s.clone();
        let Some(sw) = self.stickies.get_mut(u) else { return };
        let m = &mut sw.menu;
        m.clear();
        m.add_emit(if n.kind == "list" { "Convert to text note" } else { "Convert to checklist" }, Shortcut::None, menu_flag(false), s.clone(), Msg::ToggleKind(u.into()));
        m.add_emit("Archive", Shortcut::None, menu_flag(false), s.clone(), Msg::SetState(u.into(), "archived"));
        m.add_emit("Move to trash", Shortcut::None, menu_flag(true), s.clone(), Msg::SetState(u.into(), "recyclebin"));
        m.add_emit("Show note list", Shortcut::None, menu_flag(false), s.clone(), Msg::ShowMain);
        sw.popup_menu();
    }

    fn color_menu(&mut self, u: &str) {
        let color = self.st().notes.get(u).map(|n| n.color).unwrap_or(3);
        let s = self.s.clone();
        let Some(sw) = self.stickies.get_mut(u) else { return };
        sw.menu.clear();
        add_color_items(&mut sw.menu, "", u, color, s.clone());
        sw.popup_menu();
    }

    fn main_menu(&mut self) {
        let notes_only = self.st().settings.autostart_notes_only;
        let (logged, who, sort, defc, auto) = {
            let st = self.st();
            (st.account.logged_in(), st.account.identity.clone(), st.settings.sort.clone(), st.settings.default_color, st.settings.auto_sync_minutes)
        };
        let s = self.s.clone();
        let m = &mut self.main.menu;
        m.clear();
        if logged {
            m.add_emit("Sync now\tF5", Shortcut::None, menu_flag(false), s.clone(), Msg::SyncNow);
            m.add_emit(&format!("Sign out ({})", who.replace('/', "\\/").replace('&', "&&")), Shortcut::None, menu_flag(true), s.clone(), Msg::Logout);
        } else {
            m.add_emit("Connect to ColorNote…", Shortcut::None, menu_flag(true), s.clone(), Msg::Login);
        }
        for (k, l) in [("modified", "Date modified"), ("created", "Date created"), ("title", "Title"), ("color", "Color")] {
            m.add_emit(&format!("Sort by/{}", l), Shortcut::None, radio(sort == k), s.clone(), Msg::Sort(k));
        }
        for i in 1..=9i64 {
            m.add_emit(&format!("Default color/{}", theme::color_name(i)), Shortcut::None, radio(defc == i), s.clone(), Msg::DefaultColor(i));
        }
        for (v, l) in [(0u32, "Off"), (5, "Every 5 minutes"), (15, "Every 15 minutes"), (60, "Every hour")] {
            m.add_emit(&format!("Auto sync/{}", l), Shortcut::None, radio(auto == v), s.clone(), Msg::AutoSync(v));
        }
        m.add_emit("Dark mode", Shortcut::None, check(theme::is_dark()), s.clone(), Msg::ToggleDark);
        m.add_emit("Autostart: only sticky notes", Shortcut::None, check(notes_only), s.clone(), Msg::AutostartNotesOnly);
        m.add_emit("Start with system", Shortcut::None, check(platform::autostart_enabled()), s.clone(), Msg::Autostart);
        m.add_emit("Empty trash…", Shortcut::None, menu_flag(true), s.clone(), Msg::EmptyTrash);
        m.add_emit("Sync log", Shortcut::None, menu_flag(false), s.clone(), Msg::ShowLog);
        m.add_emit("About", Shortcut::None, menu_flag(true), s.clone(), Msg::About);
        m.add_emit("Quit", Shortcut::None, menu_flag(false), s.clone(), Msg::Quit);
        self.main.popup_menu();
    }

    // ------------------------------------------------------------ sync & login
    fn start_sync(&mut self, motive: &'static str) {
        if self.syncing {
            return;
        }
        let ids: Vec<String> = self.pending.keys().cloned().collect();
        for u in ids {
            self.flush(&u);
        }
        if !self.st().account.logged_in() {
            if motive == "manual" {
                self.show_login();
            }
            return;
        }
        self.syncing = true;
        self.update_status();
        let store = self.store.clone();
        let log = self.log.clone();
        let s = self.s.clone();
        std::thread::spawn(move || {
            let mut acct = store.lock().unwrap().account.clone();
            let mut c = Client::new(&mut acct);
            c.log = log;
            {
                let mut st = store.lock().unwrap();
                st.account.device_id = acct.device_id.clone();
                st.account.client_id = acct.client_id.clone();
            }
            let r = c.sync(&store, motive).map(|st| {
                let mut parts = vec!["Synced".to_string()];
                if st.received > 0 {
                    parts.push(format!("{} received", st.received));
                }
                if st.sent > 0 {
                    parts.push(format!("{} sent", st.sent));
                }
                if st.conflicts > 0 {
                    parts.push(format!("{} conflicts", st.conflicts));
                }
                if st.errors > 0 {
                    parts.push(format!("{} errors (see log)", st.errors));
                }
                parts.join(" · ")
            });
            s.send(Msg::SyncDone(r.map_err(|e| e.to_string())));
            app::awake();
        });
    }

    fn show_login(&mut self) {
        if self.login.is_none() {
            let mut l = LoginWin::new(self.s.clone());
            l.win.set_pos(self.main.win.x() + 20, self.main.win.y() + 40);
            self.login = Some(l);
        }
        if let Some(l) = self.login.as_mut() {
            l.win.show();
            platform::apply_app_icon(&mut l.win);
        }
    }

    fn login_google(&mut self) {
        self.oauth_state = hex_encode(&random_bytes(12));
        if let Err(e) = platform::register_url_scheme(colornote::GOOGLE_SCHEME) {
            if let Some(l) = self.login.as_mut() {
                l.set_status(&format!("Could not register the login handler ({}). Paste the address instead.", e), true);
            }
        }
        platform::open_url(&colornote::google_auth_url(&self.oauth_state));
        if let Some(l) = self.login.as_mut() {
            l.set_status("Waiting for sign-in in your browser…", false);
        }
    }

    fn handle_redirect(&mut self, text: &str) {
        let (code, state, err) = colornote::parse_redirect(text);
        if let Some(e) = err {
            self.show_login();
            if let Some(l) = self.login.as_mut() {
                l.set_status(&format!("Google: {}", e), true);
            }
            return;
        }
        let Some(code) = code else { return };
        if let Some(st) = state {
            if !self.oauth_state.is_empty() && st != self.oauth_state {
                if let Some(l) = self.login.as_mut() {
                    l.set_status("Login state mismatch, please try again.", true);
                }
                return;
            }
        }
        self.spawn_login(move |c, acct| {
            let cred = colornote::google_exchange_code(&code)?;
            c.login(acct, "google", cred, false)
        });
    }

    fn spawn_login<F>(&mut self, f: F)
    where
        F: FnOnce(&Client, &mut crate::store::Account) -> Result<(), colornote::SyncError> + Send + 'static,
    {
        if self.logging_in {
            return;
        }
        self.logging_in = true;
        if let Some(l) = self.login.as_mut() {
            l.set_status("Signing in…", false);
        }
        let store = self.store.clone();
        let log = self.log.clone();
        let s = self.s.clone();
        std::thread::spawn(move || {
            let mut acct = store.lock().unwrap().account.clone();
            let mut c = Client::new(&mut acct);
            c.log = log;
            let r = f(&c, &mut acct).map(|_| {
                let who = acct.identity.clone();
                let mut st = store.lock().unwrap();
                st.account = acct;
                st.save();
                who
            });
            s.send(Msg::LoginDone(r.map_err(|e| e.to_string())));
            app::awake();
        });
    }

    fn show_about(&mut self) {
        let dir = self.st().dir.display().to_string();
        let mut w = crate::ui_about::about_window(&dir);
        w.set_pos(self.main.win.x() + 30, self.main.win.y() + 80);
        w.show();
        platform::apply_app_icon(&mut w);
    }

    fn show_log(&mut self) {
        let txt = self.log.lock().map(|l| l.join("\n")).unwrap_or_default();
        fltk::group::Group::set_current(None::<&fltk::group::Group>);
        let mut w = fltk::window::Window::default().with_size(640, 420).with_label("Sync log");
        let mut buf = fltk::text::TextBuffer::default();
        buf.set_text(if txt.is_empty() { "(empty – the log shows requests since the app started)" } else { &txt });
        let mut d = fltk::text::TextDisplay::default_fill();
        d.set_buffer(buf);
        d.set_text_font(Font::Courier);
        d.set_text_size(12);
        w.end();
        w.resizable(&d);
        w.show();
        if let Some(ic) = theme::app_icon() {
            w.set_icon(Some(ic));
        }
        platform::apply_app_icon(&mut w);
    }
}

fn menu_flag(divider: bool) -> fltk::menu::MenuFlag {
    if divider { fltk::menu::MenuFlag::MenuDivider } else { fltk::menu::MenuFlag::Normal }
}
fn check(on: bool) -> fltk::menu::MenuFlag {
    if on { fltk::menu::MenuFlag::Toggle | fltk::menu::MenuFlag::Value } else { fltk::menu::MenuFlag::Toggle }
}
fn radio(on: bool) -> fltk::menu::MenuFlag {
    if on { fltk::menu::MenuFlag::Radio | fltk::menu::MenuFlag::Value } else { fltk::menu::MenuFlag::Radio }
}

fn add_color_items(m: &mut fltk::menu::MenuButton, prefix: &str, u: &str, current: i64, s: app::Sender<Msg>) {
    for i in 1..=9i64 {
        let label = format!("{}{}", prefix, theme::color_name(i));
        let idx = m.add_emit(&label, Shortcut::None, radio(current == i), s.clone(), Msg::SetColor(u.into(), i));
        if let Some(mut it) = m.at(idx) {
            it.set_label_color(if i == 9 { theme::c(0x888888) } else { theme::note_accent(i) });
            it.set_label_font(theme::FONT_B);
        }
    }
}
