//! Flat look: ColorNote palette, fonts and small vector icons drawn with FLTK primitives
//! (no icon fonts / emoji, so it renders the same on Windows 7 and Linux).

use fltk::{draw, enums::*};

/// ColorNote palette index 1..9: (name, background, accent)
pub const COLORS: [(&str, u32, u32); 9] = [
    ("Red", 0xffa0a0, 0xf32837),
    ("Orange", 0xffb060, 0xffa200),
    ("Yellow", 0xf8f880, 0xe8d000),
    ("Green", 0xbbffbb, 0x2eb135),
    ("Blue", 0x84a5ff, 0x0070cf),
    ("Purple", 0xce82e8, 0xbc34ba),
    ("Black", 0x333333, 0x000000),
    ("Gray", 0xcccccc, 0x888888),
    ("White", 0xf8f8f8, 0xb0b0b0),
];

pub const BG: u32 = 0xf2f2f2;
pub const BAR: u32 = 0x2b2b2b;
pub const BAR_FG: u32 = 0xffffff;
pub const TEXT: u32 = 0x202020;
pub const MUTED: u32 = 0x777777;
pub const LINE: u32 = 0xdddddd;

pub fn c(hex: u32) -> Color {
    Color::from_hex(hex)
}

fn idx(color: i64) -> usize {
    (color.clamp(1, 9) - 1) as usize
}
pub fn note_bg(color: i64) -> Color {
    c(COLORS[idx(color)].1)
}
pub fn note_accent(color: i64) -> Color {
    c(COLORS[idx(color)].2)
}
pub fn note_header(color: i64) -> Color {
    darken(COLORS[idx(color)].1, 0.88)
}
pub fn note_fg(color: i64) -> Color {
    if color == 7 { c(0xf0f0f0) } else { c(TEXT) }
}
pub fn note_muted(color: i64) -> Color {
    if color == 7 { c(0xaaaaaa) } else { c(0x555555) }
}
pub fn color_name(color: i64) -> &'static str {
    COLORS[idx(color)].0
}

pub fn darken(hex: u32, f: f32) -> Color {
    let r = ((hex >> 16) & 255) as f32 * f;
    let g = ((hex >> 8) & 255) as f32 * f;
    let b = (hex & 255) as f32 * f;
    Color::from_rgb(r as u8, g as u8, b as u8)
}
pub fn shade(col: Color, f: f32) -> Color {
    let (r, g, b) = col.to_rgb();
    Color::from_rgb((r as f32 * f).min(255.0) as u8, (g as f32 * f).min(255.0) as u8, (b as f32 * f).min(255.0) as u8)
}

pub const FONT: Font = Font::Helvetica;
pub const FONT_B: Font = Font::HelveticaBold;

pub fn init_fonts() {
    #[cfg(windows)]
    {
        Font::set_font(Font::Helvetica, " Segoe UI");
        Font::set_font(Font::HelveticaBold, "BSegoe UI");
    }
    #[cfg(not(windows))]
    {
        Font::set_font(Font::Helvetica, "sans");
        Font::set_font(Font::HelveticaBold, "sans bold");
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
#[allow(dead_code)]
pub enum Icon {
    Plus,
    Checklist,
    Sync,
    Menu,
    Close,
    Pin,
    Dots,
    Palette,
    Search,
    Edit,
    Note,
}

/// Draws `icon` centered in the box with stroke color `col`.
pub fn draw_icon(icon: Icon, x: i32, y: i32, w: i32, h: i32, col: Color, active: bool) {
    let s = (w.min(h) as f64 * 0.5).max(8.0);
    let cx = x as f64 + w as f64 / 2.0;
    let cy = y as f64 + h as f64 / 2.0;
    let l = |x1: f64, y1: f64, x2: f64, y2: f64| {
        draw::draw_line((cx + x1 * s) as i32, (cy + y1 * s) as i32, (cx + x2 * s) as i32, (cy + y2 * s) as i32)
    };
    draw::set_draw_color(col);
    draw::set_line_style(draw::LineStyle::Solid | draw::LineStyle::CapRound | draw::LineStyle::JoinRound, 2);
    match icon {
        Icon::Plus => {
            l(-0.45, 0.0, 0.45, 0.0);
            l(0.0, -0.45, 0.0, 0.45);
        }
        Icon::Close => {
            l(-0.35, -0.35, 0.35, 0.35);
            l(-0.35, 0.35, 0.35, -0.35);
        }
        Icon::Menu => {
            l(-0.45, -0.32, 0.45, -0.32);
            l(-0.45, 0.0, 0.45, 0.0);
            l(-0.45, 0.32, 0.45, 0.32);
        }
        Icon::Checklist => {
            for (i, yy) in [-0.32f64, 0.05, 0.42].iter().enumerate() {
                if i < 2 {
                    l(-0.5, yy - 0.02, -0.38, yy + 0.1);
                    l(-0.38, yy + 0.1, -0.2, yy - 0.12);
                } else {
                    l(-0.45, *yy, -0.3, *yy);
                }
                l(0.0, *yy, 0.5, *yy);
            }
        }
        Icon::Sync => {
            let r = (s * 0.8) as i32;
            draw::draw_arc((cx as i32) - r / 2, (cy as i32) - r / 2, r, r, 30.0, 300.0);
            l(0.25, -0.38, 0.38, -0.15);
            l(0.38, -0.15, 0.12, -0.12);
        }
        Icon::Pin => {
            if active {
                draw::draw_pie((cx - s * 0.28) as i32, (cy - s * 0.5) as i32, (s * 0.56) as i32, (s * 0.56) as i32, 0.0, 360.0);
            } else {
                draw::draw_arc((cx - s * 0.28) as i32, (cy - s * 0.5) as i32, (s * 0.56) as i32, (s * 0.56) as i32, 0.0, 360.0);
            }
            l(0.0, 0.06, 0.0, 0.5);
        }
        Icon::Dots => {
            for dx in [-0.35f64, 0.0, 0.35] {
                draw::draw_pie((cx + dx * s - 2.0) as i32, (cy - 2.0) as i32, 4, 4, 0.0, 360.0);
            }
        }
        Icon::Palette => {
            let d = (s * 0.36) as i32;
            for (k, (dx, dy)) in [(-0.3f64, 0.2f64), (0.3, 0.2), (0.0, -0.3)].iter().enumerate() {
                let _ = k;
                draw::draw_pie((cx + dx * s) as i32 - d / 2, (cy + dy * s) as i32 - d / 2, d, d, 0.0, 360.0);
            }
        }
        Icon::Search => {
            let r = (s * 0.62) as i32;
            draw::draw_arc((cx - s * 0.42) as i32, (cy - s * 0.42) as i32, r, r, 0.0, 360.0);
            l(0.15, 0.15, 0.45, 0.45);
        }
        Icon::Edit => {
            l(-0.4, 0.4, 0.3, -0.3);
            l(0.3, -0.3, 0.42, -0.18);
            l(-0.4, 0.4, -0.45, 0.45);
        }
        Icon::Note => {
            draw::draw_rect((cx - s * 0.4) as i32, (cy - s * 0.45) as i32, (s * 0.8) as i32, (s * 0.9) as i32);
            l(-0.22, -0.15, 0.22, -0.15);
            l(-0.22, 0.1, 0.22, 0.1);
        }
    }
    draw::set_line_style(draw::LineStyle::Solid, 0);
}

/// Checkbox square used in checklists
pub fn draw_checkbox(x: i32, y: i32, sz: i32, checked: bool, col: Color) {
    draw::set_draw_color(col);
    draw::set_line_style(draw::LineStyle::Solid, 2);
    draw::draw_rect(x, y, sz, sz);
    if checked {
        draw::set_line_style(draw::LineStyle::Solid | draw::LineStyle::CapRound, 2);
        draw::draw_line(x + 3, y + sz / 2, x + sz * 2 / 5, y + sz - 4);
        draw::draw_line(x + sz * 2 / 5, y + sz - 4, x + sz - 3, y + 3);
    }
    draw::set_line_style(draw::LineStyle::Solid, 0);
}

/// App icon: grayscale sticky note with a yin-yang (assets/icon-64.png).
pub fn app_icon() -> Option<fltk::image::PngImage> {
    fltk::image::PngImage::from_data(include_bytes!("../assets/icon-64.png")).ok()
}
