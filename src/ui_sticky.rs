//! Floating sticky-note window (the "widget"): borderless, draggable by its header,
//! resizable from the bottom-right corner, optionally always on top.

use crate::msg::Msg;
use crate::platform;
use crate::store::{list_items, Note, Sticky};
use crate::theme::{self, Icon};
use crate::ui_main::style_menu;
use crate::widgets::{flat_input, icon_button, icon_toggle};
use fltk::{app, draw, enums::*, frame::Frame, group, input::Input, menu, prelude::*, text, window::Window};
use std::cell::Cell;
use std::rc::Rc;

pub struct StickyWin {
    pub uuid: String,
    pub win: Window,
    header: group::Flex,
    trow: group::Flex,
    header_btns: Vec<Frame>,
    pub title: Input,
    pub editor: text::TextEditor,
    pub buf: text::TextBuffer,
    list_scroll: group::Scroll,
    list_pack: group::Pack,
    add_row: group::Flex,
    pub add_input: Input,
    pub items: Vec<Input>,
    grip: Frame,
    body: group::Flex,
    pub menu: menu::MenuButton,
    pub pinned: Rc<Cell<bool>>,
    pub kind: String,
    pub color: i64,
    pub shown_title: String,
    pub shown_content: String,
    pub last_geom: (i32, i32, i32, i32),
    s: app::Sender<Msg>,
}

impl StickyWin {
    pub fn new(n: &Note, s: app::Sender<Msg>, at: Option<(i32, i32)>) -> StickyWin {
        let st = n.sticky.clone().filter(|s| s.w > 0).unwrap_or_else(|| {
            let (x, y) = at.unwrap_or((200, 160));
            Sticky { open: true, x, y, w: 270, h: 280, ontop: false }
        });
        group::Group::set_current(None::<&group::Group>);
        let mut win = Window::new(st.x, st.y, st.w.max(170), st.h.max(130), None);
        win.set_label(&n.display_title());
        win.set_border(false);
        win.set_xclass("grayscalenote-sticky");
        let uuid = n.uuid.clone();
        let pinned = Rc::new(Cell::new(st.ontop));

        let mut col = group::Flex::default_fill().column();
        col.set_pad(0);
        col.set_margin(0);

        // ---- header (drag handle + buttons)
        let mut header = group::Flex::default().row();
        header.set_pad(0);
        header.set_margin(0);
        header.set_frame(FrameType::FlatBox);
        let mut drag = Frame::default();
        drag.set_tooltip("Drag to move");
        {
            let mut w = win.clone();
            let off = Rc::new(Cell::new((0, 0)));
            drag.handle(move |_, ev| match ev {
                Event::Push => {
                    off.set((app::event_x_root() - w.x(), app::event_y_root() - w.y()));
                    true
                }
                Event::Drag => {
                    let (dx, dy) = off.get();
                    w.set_pos(app::event_x_root() - dx, app::event_y_root() - dy);
                    true
                }
                _ => false,
            });
        }
        let fg = theme::header_fg(n.color);
        let hb = theme::note_header(n.color);
        let b_new = icon_button(26, 26, Icon::Plus, fg, hb, "New sticky note", s.clone(), Msg::NewNote("text"));
        let b_col = icon_button(26, 26, Icon::Palette, fg, hb, "Color", s.clone(), Msg::StickyColorMenu(uuid.clone()));
        let b_pin = icon_toggle(26, 26, Icon::Pin, fg, hb, "Always on top", s.clone(), Msg::StickyPin(uuid.clone()), pinned.clone());
        let b_sync = icon_button(26, 26, Icon::Sync, fg, hb, "Sync now (send changes to ColorNote)", s.clone(), Msg::SyncNow);
        let b_menu = icon_button(26, 26, Icon::Dots, fg, hb, "More", s.clone(), Msg::StickyMenu(uuid.clone()));
        let b_close = icon_button(26, 26, Icon::Close, fg, hb, "Close sticky (the note is kept)", s.clone(), Msg::StickyClose(uuid.clone()));
        let header_btns = vec![b_new, b_col, b_pin, b_sync, b_menu, b_close];
        for b in &header_btns {
            header.fixed(b, 26);
        }
        header.end();
        col.fixed(&header, 26);

        // ---- title
        let mut trow = group::Flex::default().row();
        trow.set_margin(0);
        trow.set_pad(0);
        trow.set_frame(FrameType::FlatBox);
        let mut lpad = Frame::default();
        trow.fixed(&mut lpad, 8);
        let mut title = Input::default();
        title.set_trigger(CallbackTrigger::Changed);
        title.emit(s.clone(), Msg::StickyTitle(uuid.clone()));
        title.set_tooltip("Title");
        trow.end();
        col.fixed(&trow, 30);

        // ---- body: text editor OR checklist
        let mut body = group::Flex::default().column();
        body.set_pad(0);
        body.set_margins(6, 0, 0, 0);
        let buf = text::TextBuffer::default();
        let mut editor = text::TextEditor::default();
        editor.set_buffer(buf.clone());
        editor.wrap_mode(text::WrapMode::AtBounds, 0);
        editor.set_frame(FrameType::FlatBox);
        editor.set_scrollbar_size(8);
        editor.set_linenumber_width(0);
        editor.set_trigger(CallbackTrigger::Changed);
        editor.emit(s.clone(), Msg::StickyText(uuid.clone()));

        let mut list_scroll = group::Scroll::default();
        list_scroll.set_type(group::ScrollType::Vertical);
        list_scroll.set_frame(FrameType::FlatBox);
        list_scroll.set_scrollbar_size(8);
        let mut list_pack = group::Pack::default();
        list_pack.set_spacing(0);
        list_pack.end();
        list_scroll.end();
        {
            let mut p = list_pack.clone();
            list_scroll.resize_callback(move |sc, x, y, w, _| p.resize(x, y - sc.yposition(), w - 8, p.h()));
        }
        let mut add_row = group::Flex::default().row();
        add_row.set_margin(0);
        add_row.set_pad(0);
        let mut plus = Frame::default();
        plus.draw(|f| {
            let bg = f.parent().map(|p| p.color()).unwrap_or(f.color());
            theme::draw_icon(Icon::Plus, f.x(), f.y(), f.w(), f.h(), f.label_color(), bg, false)
        });
        add_row.fixed(&plus, 30);
        let mut add_input = Input::default();
        add_input.set_tooltip("Add item (Enter)");
        add_input.set_trigger(CallbackTrigger::EnterKeyAlways);
        add_input.emit(s.clone(), Msg::ListAdd(uuid.clone()));
        add_row.end();
        body.fixed(&add_row, 30);
        body.end();

        // ---- resize grip
        let mut grip_row = group::Flex::default().row();
        grip_row.set_margin(0);
        grip_row.set_pad(0);
        let _sp = Frame::default();
        let mut grip = Frame::default();
        grip.set_tooltip("Resize");
        grip.draw(|f| {
            draw::set_draw_color(f.label_color());
            for k in 0..3 {
                let o = 4 + k * 4;
                draw::draw_line(f.x() + f.w() - o, f.y() + f.h() - 2, f.x() + f.w() - 2, f.y() + f.h() - o);
            }
        });
        {
            let mut w = win.clone();
            let start = Rc::new(Cell::new((0, 0, 0, 0)));
            grip.handle(move |_, ev| match ev {
                Event::Push => {
                    start.set((app::event_x_root(), app::event_y_root(), w.w(), w.h()));
                    true
                }
                Event::Drag => {
                    let (sx, sy, sw, sh) = start.get();
                    let nw = (sw + app::event_x_root() - sx).max(170);
                    let nh = (sh + app::event_y_root() - sy).max(130);
                    w.resize(w.x(), w.y(), nw, nh);
                    true
                }
                Event::Enter => {
                    w.set_cursor(Cursor::SE);
                    true
                }
                Event::Leave => {
                    w.set_cursor(Cursor::Default);
                    true
                }
                _ => false,
            });
        }
        grip_row.fixed(&grip, 16);
        grip_row.end();
        col.fixed(&grip_row, 14);
        col.end();

        let mut menu = menu::MenuButton::new(0, 0, 0, 0, None);
        style_menu(&mut menu);
        win.end();
        win.resizable(&col);
        // thin outline so a black note stays visible on a dark desktop
        win.draw(|w| {
            if platform::DWM_ROUNDED.load(std::sync::atomic::Ordering::Relaxed) {
                return; // Windows 11: DWM draws the rounded border
            }
            draw::set_draw_color(if theme::is_dark() { theme::c(0x3c3c3c) } else { theme::c(0xb4b4b4) });
            draw::draw_rect(0, 0, w.w(), w.h());
        });
        {
            let s2 = s.clone();
            let u2 = uuid.clone();
            win.set_callback(move |_| {
                if app::event() == Event::Close {
                    s2.send(Msg::StickyClose(u2.clone()));
                }
            });
        }

        let mut sw = StickyWin {
            uuid,
            win,
            header,
            trow,
            header_btns,
            title,
            editor,
            buf,
            list_scroll,
            list_pack,
            add_row,
            add_input,
            items: Vec::new(),
            grip,
            body,
            menu,
            pinned,
            kind: String::new(),
            color: 0,
            shown_title: String::new(),
            shown_content: String::new(),
            last_geom: (st.x, st.y, st.w, st.h),
            s,
        };
        sw.load(n, true);
        sw.win.show();
        platform::hide_from_taskbar(&mut sw.win);
        platform::round_corners(&mut sw.win);
        if st.ontop {
            platform::set_topmost(&mut sw.win, true);
        }
        sw
    }

    /// Show note data. `force` = overwrite even if the user is typing.
    pub fn load(&mut self, n: &Note, force: bool) {
        let locked = n.locked != "none";
        if self.color != n.color {
            self.apply_color(n.color);
        }
        if self.kind != n.kind {
            self.kind = n.kind.clone();
            let list = self.kind == "list";
            if list {
                self.editor.hide();
                self.list_scroll.show();
                self.add_row.show();
            } else {
                self.list_scroll.hide();
                self.add_row.hide();
                self.editor.show();
            }
            self.body.layout();
            self.shown_content = "\u{0}".into(); // force refresh
        }
        if force || self.shown_title != n.title {
            if self.title.value() != n.title {
                self.title.set_value(&n.title);
            }
            self.shown_title = n.title.clone();
        }
        if force || self.shown_content != n.content {
            if self.kind == "list" {
                self.build_list(&n.content);
            } else if self.buf.text() != n.content {
                let pos = self.editor.insert_position();
                self.buf.set_text(&n.content);
                self.editor.set_insert_position(pos.min(self.buf.length()));
            }
            self.shown_content = n.content.clone();
        }
        if locked {
            self.editor.deactivate();
            self.title.deactivate();
            self.add_input.deactivate();
        }
        self.win.set_label(&n.display_title());
    }

    fn apply_color(&mut self, color: i64) {
        self.color = color;
        let bg = theme::note_bg(color);
        let bg2 = if theme::is_dark() { theme::c(0x161616) } else { theme::shade(bg, 0.96) };
        let sel = if theme::is_dark() { theme::c(0x404040) } else { theme::shade(bg, 0.8) };
        let hb = theme::note_header(color);
        let hfg = theme::header_fg(color);
        let fg = theme::note_fg(color);
        let muted = theme::note_muted(color);
        self.win.set_color(bg);
        self.header.set_color(hb);
        for b in self.header_btns.iter_mut() {
            b.set_color(hb);
            b.set_label_color(hfg);
        }
        flat_input(&mut self.title, hb, hfg, 15);
        self.trow.set_color(hb);
        self.title.set_text_font(theme::FONT_B);
        self.editor.set_color(bg);
        self.editor.set_text_color(fg);
        self.editor.set_text_font(theme::FONT);
        self.editor.set_text_size(14);
        self.editor.set_cursor_color(fg);
        self.editor.set_selection_color(sel);
        self.list_scroll.set_color(bg);
        let mut sb = self.list_scroll.scrollbar();
        sb.set_frame(FrameType::FlatBox);
        sb.set_color(bg);
        sb.set_slider_frame(FrameType::FlatBox);
        sb.set_selection_color(if theme::is_dark() { theme::c(0x444444) } else { theme::shade(bg, 0.75) });
        self.add_row.set_frame(FrameType::FlatBox);
        self.add_row.set_color(bg2);
        for i in 0..self.add_row.children() {
            if let Some(mut ch) = self.add_row.child(i) {
                ch.set_label_color(muted);
            }
        }
        flat_input(&mut self.add_input, bg2, fg, 14);
        self.grip.set_label_color(muted);
        self.shown_content = "\u{0}".into();
        self.win.redraw();
    }

    fn build_list(&mut self, content: &str) {
        let items = list_items(content);
        let ypos = self.list_scroll.yposition();
        self.list_pack.clear();
        self.items.clear();
        self.list_pack.begin();
        let w = self.list_scroll.w() - 8;
        let bg = theme::note_bg(self.color);
        let fg = theme::note_fg(self.color);
        let muted = theme::note_muted(self.color);
        for (i, (checked, txt)) in items.iter().enumerate() {
            let mut row = group::Flex::default().with_size(w, 28).row();
            row.set_margin(0);
            row.set_pad(0);
            let mut cb = Frame::default();
            let ck = *checked;
            let acc = if self.color == 7 { theme::c(0xdddddd) } else { theme::shade(theme::note_accent(self.color), 0.8) };
            cb.draw(move |f| theme::draw_checkbox(f.x() + 9, f.y() + (f.h() - 14) / 2, 14, ck, if ck { acc } else { muted }));
            let (s, u) = (self.s.clone(), self.uuid.clone());
            cb.handle(move |_, ev| {
                if ev == Event::Push {
                    s.send(Msg::ListToggle(u.clone(), i));
                    return true;
                }
                false
            });
            row.fixed(&cb, 30);
            let mut inp = Input::default();
            flat_input(&mut inp, bg, if ck { muted } else { fg }, 14);
            inp.set_value(txt);
            if ck {
                inp.draw(|i| {
                    draw::set_font(i.text_font(), i.text_size());
                    let tw = (draw::width(&i.value()) as i32).min(i.w() - 4);
                    draw::set_draw_color(i.text_color());
                    draw::draw_line(i.x() + 2, i.y() + i.h() / 2 + 1, i.x() + 3 + tw, i.y() + i.h() / 2 + 1);
                });
            }
            inp.set_trigger(CallbackTrigger::Changed);
            inp.emit(self.s.clone(), Msg::ListEdit(self.uuid.clone(), i));
            let mut del = icon_button(22, 28, Icon::Close, theme::shade(muted, 1.25), bg, "Remove item", self.s.clone(), Msg::ListDelete(self.uuid.clone(), i));
            del.set_label_color(if theme::is_dark() { theme::c(0x555555) } else { theme::shade(bg, 0.7) });
            row.fixed(&del, 22);
            row.end();
            self.items.push(inp);
        }
        self.list_pack.end();
        group::Group::set_current(None::<&group::Group>);
        let (x, y) = (self.list_scroll.x(), self.list_scroll.y());
        self.list_pack.resize(x, y, w, self.list_pack.h());
        self.list_scroll.scroll_to(0, ypos.min((self.list_pack.h() - self.list_scroll.h()).max(0)));
        self.list_scroll.redraw();
    }

    /// Current list content from the inputs (keeps check states from the note).
    pub fn list_from_ui(&self, stored: &str) -> Vec<(bool, String)> {
        let mut items = list_items(stored);
        for (i, inp) in self.items.iter().enumerate() {
            if let Some(it) = items.get_mut(i) {
                it.1 = inp.value();
            }
        }
        items
    }

    pub fn set_pinned(&mut self, on: bool) {
        self.pinned.set(on);
        for b in self.header_btns.iter_mut() {
            b.redraw();
        }
        platform::set_topmost(&mut self.win, on);
    }

    pub fn geom(&self) -> (i32, i32, i32, i32) {
        (self.win.x(), self.win.y(), self.win.w(), self.win.h())
    }

    pub fn popup_menu(&mut self) {
        let (x, y) = (app::event_x(), app::event_y());
        self.menu.resize(x, y, 0, 0);
        self.menu.popup();
    }
}
