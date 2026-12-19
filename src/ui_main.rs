use crate::msg::Msg;
use crate::store::{list_items, Note, Store};
use crate::theme::{self, c, Icon};
use crate::util::fmt_local;
use crate::widgets::{flat_input, icon_button, text_button};
use fltk::{app, button::Button, draw, enums::*, frame::Frame, group, input::Input, menu, prelude::*, window::Window};
use std::cell::Cell;
use std::rc::Rc;

pub const ROW_H: i32 = 52;

pub struct MainWin {
    pub win: Window,
    tabs: Vec<(Button, &'static str, &'static str)>,
    pub tab: &'static str,
    pub search: Input,
    color_filter: Rc<Cell<i64>>,
    dots: Vec<Frame>,
    scroll: group::Scroll,
    pack: group::Pack,
    pub status: Frame,
    pub menu: menu::MenuButton,
    s: app::Sender<Msg>,
}

impl MainWin {
    pub fn new(s: app::Sender<Msg>, geom: Option<(i32, i32, i32, i32)>) -> MainWin {
        let (x, y, w, h) = geom.unwrap_or((120, 80, 380, 620));
        let mut win = Window::new(x, y, w.max(300), h.max(360), "GrayscaleNote");
        win.set_color(c(theme::bg()));
        win.set_xclass("grayscalenote");
        if let Some(ic) = theme::app_icon() {
            win.set_icon(Some(ic));
        }

        let mut col = group::Flex::default_fill().column();
        col.set_pad(0);
        col.set_margin(0);

        // ---- header bar
        let mut bar = group::Flex::default().row();
        bar.set_pad(0);
        bar.set_margin(0);
        bar.set_frame(FrameType::FlatBox);
        bar.set_color(c(theme::bar()));
        let mut title = Frame::default().with_label("  GrayscaleNote");
        title.set_label_color(c(theme::bar_title()));
        title.set_label_font(theme::FONT_B);
        title.set_label_size(16);
        title.set_align(Align::Left | Align::Inside);
        let fg = c(theme::bar_fg());
        let bg = c(theme::bar());
        let b1 = icon_button(42, 44, Icon::Plus, fg, bg, "New note (Ctrl+N)", s.clone(), Msg::NewNote("text"));
        let b2 = icon_button(42, 44, Icon::Checklist, fg, bg, "New checklist (Ctrl+L)", s.clone(), Msg::NewNote("list"));
        let b3 = icon_button(42, 44, Icon::Sync, fg, bg, "Sync with ColorNote (F5)", s.clone(), Msg::SyncNow);
        let b4 = icon_button(42, 44, Icon::Menu, fg, bg, "Menu", s.clone(), Msg::MainMenu);
        for b in [&b1, &b2, &b3, &b4] {
            bar.fixed(b, 42);
        }
        bar.end();
        col.fixed(&bar, 44);

        // ---- tabs
        let mut tabrow = group::Flex::default().row();
        tabrow.set_pad(0);
        tabrow.set_frame(FrameType::FlatBox);
        tabrow.set_color(c(theme::panel()));
        let mut tabs = Vec::new();
        for (key, label) in [("normal", "Notes"), ("archived", "Archive"), ("recyclebin", "Trash")] {
            let mut b = text_button(label, c(theme::muted()), c(theme::panel()), false);
            b.emit(s.clone(), Msg::Tab(key));
            tabs.push((b, key, label));
        }
        tabrow.end();
        col.fixed(&tabrow, 34);

        // ---- search
        let mut srow = group::Flex::default().row();
        srow.set_pad(0);
        srow.set_margins(8, 2, 8, 2);
        srow.set_frame(FrameType::FlatBox);
        srow.set_color(c(theme::panel()));
        let mut ico = Frame::default();
        ico.set_frame(FrameType::FlatBox);
        ico.set_color(c(theme::field()));
        ico.draw(|f| theme::draw_icon(Icon::Search, f.x() + 2, f.y(), f.w() - 2, f.h(), c(theme::muted()), f.color(), false));
        srow.fixed(&ico, 28);
        let mut search = Input::default();
        flat_input(&mut search, c(theme::field()), c(theme::text()), 14);
        search.draw(|i| {
            if i.value().is_empty() && !i.has_focus() {
                draw::set_font(theme::FONT, 13);
                draw::set_draw_color(c(theme::muted()));
                draw::draw_text2("Search notes…", i.x() + 4, i.y(), i.w(), i.h(), Align::Left);
            }
        });
        search.set_trigger(CallbackTrigger::Changed);
        search.emit(s.clone(), Msg::Search);
        search.set_tooltip("Search notes");
        srow.end();
        col.fixed(&srow, 34);

        // ---- color filter
        let mut crow = group::Flex::default().row();
        crow.set_pad(2);
        crow.set_margin(6);
        crow.set_frame(FrameType::FlatBox);
        crow.set_color(c(theme::panel()));
        let color_filter = Rc::new(Cell::new(0i64));
        let mut dots = Vec::new();
        for i in 0..=9i64 {
            let mut d = Frame::default();
            let cf = color_filter.clone();
            let s = s.clone();
            d.draw(move |f| {
                let sz = f.h().min(f.w()).min(18);
                let x = f.x() + (f.w() - sz) / 2;
                let y = f.y() + (f.h() - sz) / 2;
                if i == 0 {
                    // "all": tiny 3x3 palette
                    let q = sz / 2;
                    for (k, col) in [1i64, 3, 4, 5].iter().enumerate() {
                        draw::set_draw_color(theme::swatch(*col));
                        draw::draw_pie(x + (k as i32 % 2) * q, y + (k as i32 / 2) * q, q, q, 0.0, 360.0);
                    }
                } else {
                    draw::set_draw_color(theme::swatch(i));
                    draw::draw_pie(x, y, sz, sz, 0.0, 360.0);
                    draw::set_draw_color(theme::shade(theme::swatch(i), 0.75));
                    draw::draw_arc(x, y, sz, sz, 0.0, 360.0);
                }
                if cf.get() == i {
                    draw::set_draw_color(c(theme::text()));
                    draw::set_line_style(draw::LineStyle::Solid, 2);
                    draw::draw_arc(x - 3, y - 3, sz + 6, sz + 6, 0.0, 360.0);
                    draw::set_line_style(draw::LineStyle::Solid, 0);
                }
            });
            d.set_tooltip(if i == 0 { "All colors" } else { theme::color_name(i) });
            d.handle(move |_, ev| {
                if ev == Event::Push {
                    s.send(Msg::ColorFilter(i));
                    return true;
                }
                false
            });
            dots.push(d);
        }
        crow.end();
        col.fixed(&crow, 30);

        let mut sep = Frame::default();
        sep.set_frame(FrameType::FlatBox);
        sep.set_color(c(theme::line()));
        col.fixed(&sep, 1);

        // ---- list
        let mut scroll = group::Scroll::default();
        scroll.set_type(group::ScrollType::Vertical);
        scroll.set_frame(FrameType::FlatBox);
        scroll.set_color(c(theme::bg()));
        scroll.set_scrollbar_size(10);
        let mut sb = scroll.scrollbar();
        sb.set_frame(FrameType::FlatBox);
        sb.set_color(c(theme::bg()));
        sb.set_slider_frame(FrameType::FlatBox);
        sb.set_selection_color(c(theme::line()));
        let mut pack = group::Pack::default();
        pack.set_spacing(3);
        pack.end();
        scroll.end();
        {
            let mut pack = pack.clone();
            scroll.resize_callback(move |s, x, y, w, _h| {
                pack.resize(x, y - s.yposition(), w - 10, pack.h());
            });
        }

        // ---- status bar
        let s_status = s.clone();
        let mut status = Frame::default();
        status.set_frame(FrameType::FlatBox);
        status.set_color(c(theme::status()));
        status.set_label_size(12);
        status.set_label_color(c(theme::muted()));
        status.set_align(Align::Left | Align::Inside);
        status.handle(move |_, ev| {
            if ev == Event::Push {
                s_status.send(Msg::StatusClick);
                return true;
            }
            false
        });
        col.fixed(&status, 24);
        col.end();

        let mut menu = menu::MenuButton::new(0, 0, 0, 0, None);
        style_menu(&mut menu);
        win.end();
        win.resizable(&col);
        win.size_range(300, 360, 0, 0);
        let s_close = s.clone();
        win.set_callback(move |_| {
            if app::event() == Event::Close {
                s_close.send(Msg::MainClosed);
            }
        });
        let s_keys = s.clone();
        win.handle(move |_, ev| {
            if ev == Event::KeyDown && app::is_event_ctrl() {
                let k = app::event_key();
                if k == Key::from_char('n') {
                    s_keys.send(Msg::NewNote("text"));
                } else if k == Key::from_char('l') {
                    s_keys.send(Msg::NewNote("list"));
                } else if k == Key::from_char('f') {
                    s_keys.send(Msg::Search);
                } else {
                    return false;
                }
                return true;
            }
            if ev == Event::KeyDown && app::event_key() == Key::F5 {
                s_keys.send(Msg::SyncNow);
                return true;
            }
            false
        });

        let mut mw = MainWin { win, tabs, tab: "normal", search, color_filter, dots, scroll, pack, status, menu, s };
        mw.update_tabs(&[]);
        mw
    }

    pub fn set_tab(&mut self, tab: &'static str) {
        self.tab = tab;
    }

    pub fn set_color_filter(&mut self, col: i64) {
        self.color_filter.set(if self.color_filter.get() == col { 0 } else { col });
        for d in self.dots.iter_mut() {
            d.redraw();
        }
    }

    fn update_tabs(&mut self, counts: &[(&str, usize)]) {
        for (b, key, label) in self.tabs.iter_mut() {
            let n = counts.iter().find(|(k, _)| k == key).map(|(_, n)| *n).unwrap_or(0);
            let txt = if n > 0 { format!("{} {}", label, n) } else { label.to_string() };
            b.set_label(&txt);
            let on = *key == self.tab;
            b.set_label_color(if on { c(theme::accent()) } else { c(theme::muted()) });
            b.set_label_font(if on { theme::FONT_B } else { theme::FONT });
            b.redraw();
        }
    }

    pub fn rebuild(&mut self, store: &Store) {
        let q = self.search.value().to_lowercase();
        let cf = self.color_filter.get();
        let mut notes: Vec<&Note> = store
            .notes
            .values()
            .filter(|n| n.state == self.tab && (n.kind == "text" || n.kind == "list"))
            .filter(|n| cf == 0 || n.color == cf)
            .filter(|n| q.is_empty() || n.title.to_lowercase().contains(&q) || (n.locked == "none" && n.content.to_lowercase().contains(&q)))
            .collect();
        match store.settings.sort.as_str() {
            "title" => notes.sort_by_key(|n| n.display_title().to_lowercase()),
            "color" => notes.sort_by(|a, b| a.color.cmp(&b.color).then(b.modified.cmp(&a.modified))),
            "created" => notes.sort_by(|a, b| b.created.cmp(&a.created)),
            _ => notes.sort_by(|a, b| b.modified.cmp(&a.modified)),
        }
        let counts: Vec<(&str, usize)> = ["normal", "archived", "recyclebin"]
            .iter()
            .map(|k| (*k, store.notes.values().filter(|n| n.state == *k && (n.kind == "text" || n.kind == "list")).count()))
            .collect();
        self.update_tabs(&counts);

        let ypos = self.scroll.yposition();
        self.pack.clear();
        self.pack.begin();
        let w = self.scroll.w() - 10;
        if notes.is_empty() {
            let mut f = Frame::default().with_size(w, 90);
            let msg = match (self.tab, q.is_empty() && cf == 0) {
                ("normal", true) => "No notes yet.\nClick + to add one.",
                ("archived", true) => "Archive is empty.",
                ("recyclebin", true) => "Trash is empty.",
                _ => "Nothing found.",
            };
            f.set_label(msg);
            f.set_label_color(c(theme::muted()));
            f.set_label_size(13);
        }
        for n in notes {
            self.row(n, w);
        }
        self.pack.end();
        group::Group::set_current(None::<&group::Group>);
        self.pack.resize(self.scroll.x(), self.scroll.y(), w, self.pack.h());
        self.scroll.scroll_to(0, ypos.min((self.pack.h() - self.scroll.h()).max(0)));
        self.scroll.redraw();
    }

    fn row(&self, n: &Note, w: i32) {
        let mut f = Frame::default().with_size(w, ROW_H);
        let title = n.display_title();
        let preview: String = if n.locked != "none" {
            "locked with a password".into()
        } else if n.kind == "list" {
            let items = list_items(&n.content);
            let done = items.iter().filter(|(c, _)| *c).count();
            let rest: Vec<String> = items.iter().filter(|(c, _)| !*c).take(4).map(|(_, t)| t.clone()).collect();
            format!("Checklist {}/{}  ·  {}", done, items.len(), rest.join(", "))
        } else {
            let mut lines = n.content.lines().filter(|l| !l.trim().is_empty());
            if n.title.trim().is_empty() {
                lines.next();
            }
            lines.take(2).collect::<Vec<_>>().join("  ")
        };
        let date = fmt_local(n.modified, false);
        let color = n.color;
        let dirty = n.dirty != 0;
        let pinned = n.sticky.as_ref().map(|s| s.open).unwrap_or(false);
        let hover = Rc::new(Cell::new(false));
        let h2 = hover.clone();
        f.draw(move |f| {
            let bg = if h2.get() { theme::shade(theme::note_bg(color), 0.94) } else { theme::note_bg(color) };
            draw::draw_rect_fill(f.x(), f.y(), f.w(), f.h(), bg);
            draw::draw_rect_fill(f.x(), f.y(), 6, f.h(), theme::note_accent(color));
            let fg = theme::note_fg(color);
            let muted = theme::note_muted(color);
            draw::set_font(theme::FONT, 11);
            let dw = draw::width(&date) as i32;
            draw::set_draw_color(muted);
            draw::draw_text2(&date, f.x() + f.w() - dw - 10, f.y() + 6, dw, 16, Align::Right);
            // small markers: filled = shown as sticky on desktop, ring = not synced yet
            if pinned {
                draw::draw_pie(f.x() + f.w() - 18, f.y() + 32, 7, 7, 0.0, 360.0);
            }
            if dirty {
                draw::draw_arc(f.x() + f.w() - (if pinned { 30 } else { 18 }), f.y() + 32, 7, 7, 0.0, 360.0);
            }
            draw::push_clip(f.x() + 14, f.y(), f.w() - dw - 30, f.h());
            draw::set_font(theme::FONT, 15);
            draw::set_draw_color(fg);
            draw::draw_text2(&title, f.x() + 14, f.y() + 6, 2000, 20, Align::Left);
            draw::pop_clip();
            draw::push_clip(f.x() + 14, f.y(), f.w() - 36, f.h());
            draw::set_font(theme::FONT, 12);
            draw::set_draw_color(muted);
            draw::draw_text2(&preview, f.x() + 14, f.y() + 28, 2000, 18, Align::Left);
            draw::pop_clip();
        });
        let s = self.s.clone();
        let uuid = n.uuid.clone();
        f.handle(move |f, ev| match ev {
            Event::Enter => {
                hover.set(true);
                f.redraw();
                true
            }
            Event::Leave => {
                hover.set(false);
                f.redraw();
                true
            }
            Event::Push => {
                if app::event_mouse_button() == app::MouseButton::Right {
                    s.send(Msg::Context(uuid.clone()));
                } else {
                    s.send(Msg::Open(uuid.clone()));
                }
                true
            }
            _ => false,
        });
    }

    pub fn set_status(&mut self, text: &str) {
        self.status.set_label(&format!("  {}", text));
        self.status.redraw();
    }

    /// Pops `self.menu` at the mouse after the caller has filled it.
    pub fn popup_menu(&mut self) {
        let (x, y) = (app::event_x(), app::event_y());
        self.menu.resize(x, y, 0, 0);
        self.menu.popup();
    }
}

pub fn style_menu(m: &mut menu::MenuButton) {
    m.set_color(c(theme::menu_bg()));
    m.set_selection_color(c(theme::menu_sel()));
    m.set_text_color(c(theme::text()));
    m.set_text_font(theme::FONT);
    m.set_text_size(14);
    m.set_frame(FrameType::FlatBox);
    m.set_down_frame(FrameType::FlatBox);
}
