use crate::msg::Msg;
use crate::theme::{self, Icon};
use fltk::{app, draw, enums::*, frame::Frame, prelude::*};
use std::cell::Cell;
use std::rc::Rc;

/// Flat icon button. `bg` = normal background, hover is slightly darker/lighter.
pub fn icon_button(w: i32, h: i32, icon: Icon, fg: Color, bg: Color, tip: &str, s: app::Sender<Msg>, msg: Msg) -> Frame {
    icon_toggle(w, h, icon, fg, bg, tip, s, msg, Rc::new(Cell::new(false)))
}

/// Like icon_button, with a shared "active" flag (filled variant of the icon, e.g. pin).
#[allow(clippy::too_many_arguments)]
pub fn icon_toggle(w: i32, h: i32, icon: Icon, fg: Color, bg: Color, tip: &str, s: app::Sender<Msg>, msg: Msg, active: Rc<Cell<bool>>) -> Frame {
    let mut f = Frame::default().with_size(w, h);
    f.set_frame(FrameType::FlatBox);
    f.set_color(bg);
    f.set_tooltip(tip);
    let hover = Rc::new(Cell::new(false));
    {
        let hover = hover.clone();
        let active = active.clone();
        f.draw(move |f| {
            let base = f.color();
            let (r, g, b) = base.to_rgb();
            let lum = r as u32 + g as u32 + b as u32;
            let bgc = if hover.get() { theme::shade(base, if lum < 300 { 1.6 } else { 0.9 }) } else { base };
            draw::draw_rect_fill(f.x(), f.y(), f.w(), f.h(), bgc);
            theme::draw_icon(icon, f.x(), f.y(), f.w(), f.h(), f.label_color(), bgc, active.get());
        });
    }
    f.set_label_color(fg);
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
        Event::Push => true,
        Event::Released => {
            if app::event_inside_widget(f) {
                s.send(msg.clone());
            }
            true
        }
        _ => false,
    });
    f
}

/// Flat text button (tabs, dialogs).
pub fn text_button(label: &str, fg: Color, bg: Color, bold: bool) -> fltk::button::Button {
    let mut b = fltk::button::Button::default().with_label(label);
    b.set_frame(FrameType::FlatBox);
    b.set_down_frame(FrameType::FlatBox);
    b.set_color(bg);
    b.set_selection_color(theme::shade(bg, 0.85));
    b.set_label_color(fg);
    b.set_label_font(if bold { theme::FONT_B } else { theme::FONT });
    b.set_label_size(13);
    b.clear_visible_focus();
    b
}

pub fn flat_input<I: InputExt + WidgetExt>(i: &mut I, bg: Color, fg: Color, size: i32) {
    i.set_frame(FrameType::FlatBox);
    i.set_color(bg);
    i.set_selection_color(theme::c(0x9ec5ff));
    i.set_text_color(fg);
    i.set_text_font(theme::FONT);
    i.set_text_size(size);
    i.set_cursor_color(fg);
}
