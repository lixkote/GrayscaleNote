//! Flat look: ColorNote light/dark palettes, fonts, Material Symbols icons.

use fltk::{draw, enums::*};

// ---------------------------------------------------------------- palettes
// Values taken from ColorNote 4.9.3's own theme tables (sm.nb.b = light, sm.nb.a = dark),
// indexed by the ColorNote color id 1..9.
const NAMES: [&str; 9] = ["Red", "Orange", "Yellow", "Green", "Blue", "Purple", "Black", "Gray", "White"];
/// light: list row / note body
const L_BODY: [u32; 9] = [0xffe7e9, 0xffebd7, 0xfff8bb, 0xe6f8db, 0xe8e8ff, 0xf0e0ff, 0xcccccc, 0xeeeeee, 0xffffff];
/// light: color strip at the left of list rows
const L_STRIP: [u32; 9] = [0xe54345, 0xffa200, 0xf3d449, 0x6fc230, 0x0070cf, 0x7b35bd, 0x000000, 0x888888, 0xe8e8e8];
/// light: note window header
const L_HEAD: [u32; 9] = [0xf67580, 0xffa854, 0xf5da66, 0x96d468, 0x84a5ff, 0xb487de, 0x333333, 0xcccccc, 0xf0f0f0];
/// dark: note window header
const D_HEAD: [u32; 9] = [0x661e1f, 0x944304, 0x807800, 0x006600, 0x113366, 0x4e0978, 0x282828, 0x777777, 0xd0d0d0];
/// dark: strip color = ARGB drawn over black
const D_STRIP_ARGB: [u32; 9] = [0xb0f32837, 0xbbffa200, 0xb0ffd400, 0xb02eb135, 0xb00070cf, 0xb0bc34ba, 0xbb333333, 0xbb777777, 0xbbcccccc];

static DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_dark(on: bool) {
    DARK.store(on, std::sync::atomic::Ordering::Relaxed);
}
pub fn is_dark() -> bool {
    DARK.load(std::sync::atomic::Ordering::Relaxed)
}
fn pick(light: u32, dark: u32) -> u32 {
    if is_dark() { dark } else { light }
}

// ---------------------------------------------------------------- app chrome (ColorNote UI colors)
pub fn bg() -> u32 { pick(0xe7e7e7, 0x212021) }
pub fn bar() -> u32 { pick(0xefefef, 0x2c2c2c) }
pub fn bar_fg() -> u32 { pick(0x444444, 0xbbbbbb) }
pub fn bar_title() -> u32 { pick(0x606060, 0xbbbbbb) }
pub fn panel() -> u32 { pick(0xf5f5f5, 0x383838) }
pub fn field() -> u32 { pick(0xffffff, 0x262626) }
pub fn text() -> u32 { pick(0x202020, 0xdddddd) }
pub fn muted() -> u32 { pick(0x777777, 0x999999) }
pub fn line() -> u32 { pick(0xd0d0d0, 0x444444) }
pub fn status() -> u32 { pick(0xe4e4e4, 0x262626) }
pub fn accent() -> u32 { pick(0x009688, 0x80cbc4) }
pub fn menu_bg() -> u32 { pick(0xffffff, 0x323232) }
pub fn menu_sel() -> u32 { pick(0xdddddd, 0x505050) }

/// Global FLTK defaults (dialogs, menus, inputs) for the current mode.
pub fn apply_globals() {
    let (b, b2, f) = (bar(), field(), text());
    fltk::app::background((b >> 16) as u8, (b >> 8) as u8, b as u8);
    fltk::app::background2((b2 >> 16) as u8, (b2 >> 8) as u8, b2 as u8);
    fltk::app::foreground((f >> 16) as u8, (f >> 8) as u8, f as u8);
    fltk::app::set_selection_color(0x80, 0xcb, 0xc4);
}

/// Note: in fltk-rs pure black (0x000000) would become color index 0 (= "foreground"),
/// which follows the theme, so black is mapped to the palette entry Color::Black.
pub fn c(hex: u32) -> Color {
    if hex & 0xffffff == 0 { Color::Black } else { Color::from_hex(hex) }
}

pub fn rgb(r: u8, g: u8, b: u8) -> Color {
    c(((r as u32) << 16) | ((g as u32) << 8) | b as u32)
}

fn idx(color: i64) -> usize {
    (color.clamp(1, 9) - 1) as usize
}
/// Note body / list row background
pub fn note_bg(color: i64) -> Color {
    c(pick(L_BODY[idx(color)], 0x000000))
}
/// Strip at the left of list rows, checkbox accents
pub fn note_accent(color: i64) -> Color {
    if is_dark() {
        let v = D_STRIP_ARGB[idx(color)];
        let a = (v >> 24) as f32 / 255.0;
        rgb((((v >> 16) & 255) as f32 * a) as u8, (((v >> 8) & 255) as f32 * a) as u8, ((v & 255) as f32 * a) as u8)
    } else {
        c(L_STRIP[idx(color)])
    }
}
/// Colored header of a note window
pub fn note_header(color: i64) -> Color {
    c(pick(L_HEAD[idx(color)], D_HEAD[idx(color)]))
}
/// Text/icons on the header
pub fn header_fg(color: i64) -> Color {
    if is_dark() {
        if color == 9 { c(0x000000) } else { c(0xffffff) }
    } else if color == 7 {
        c(0xffffff)
    } else {
        c(0x000000)
    }
}
/// Note text
pub fn note_fg(_color: i64) -> Color {
    c(pick(0x000000, 0xcccccc))
}
pub fn note_muted(_color: i64) -> Color {
    c(pick(0x555555, 0x8a8a8a))
}
/// Color swatch for pickers / filters (same in both modes)
pub fn swatch(color: i64) -> Color {
    c(L_HEAD[idx(color)])
}
pub fn color_name(color: i64) -> &'static str {
    NAMES[idx(color)]
}

pub fn shade(col: Color, f: f32) -> Color {
    let (r, g, b) = col.to_rgb();
    rgb((r as f32 * f).min(255.0) as u8, (g as f32 * f).min(255.0) as u8, (b as f32 * f).min(255.0) as u8)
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

// Material Symbols Rounded (Google, Apache License 2.0), assets/icons/*.svg
fn icon_svg(icon: Icon, active: bool) -> &'static str {
    match icon {
        Icon::Plus => include_str!("../assets/icons/add.svg"),
        Icon::Checklist => include_str!("../assets/icons/checklist.svg"),
        Icon::Sync => include_str!("../assets/icons/sync.svg"),
        Icon::Menu => include_str!("../assets/icons/menu.svg"),
        Icon::Close => include_str!("../assets/icons/close.svg"),
        Icon::Pin if active => include_str!("../assets/icons/push_pin_fill1.svg"),
        Icon::Pin => include_str!("../assets/icons/push_pin.svg"),
        Icon::Dots => include_str!("../assets/icons/more_horiz.svg"),
        Icon::Palette => include_str!("../assets/icons/palette.svg"),
        Icon::Search => include_str!("../assets/icons/search.svg"),
        Icon::Edit | Icon::Note => include_str!("../assets/icons/add.svg"),
    }
}

thread_local! {
    static ICON_CACHE: std::cell::RefCell<std::collections::HashMap<(u8, bool, u32, u32, i32, i32), fltk::image::RgbImage>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn hex_of(col: Color) -> u32 {
    let (r, g, b) = col.to_rgb();
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

/// Blends RGBA pixels onto a solid background and returns an opaque RGB image.
/// Drawing opaque images never depends on the driver's alpha blending: FLTK on Windows decides
/// once per session whether AlphaBlend works, and right after login (autostart) that check can
/// fail, after which every translucent image is drawn as a jagged 1-bit mask.
pub fn flatten_rgba(rgba: &[u8], w: i32, h: i32, bg: u32) -> Option<fltk::image::RgbImage> {
    let (br, bgg, bb) = (((bg >> 16) & 255) as u32, ((bg >> 8) & 255) as u32, (bg & 255) as u32);
    let depth = (rgba.len() / (w * h).max(1) as usize).max(1);
    let mut out = Vec::with_capacity((w * h * 3) as usize);
    for px in rgba.chunks(depth) {
        let (r, g, b, a) = match depth {
            4 => (px[0] as u32, px[1] as u32, px[2] as u32, px[3] as u32),
            3 => (px[0] as u32, px[1] as u32, px[2] as u32, 255),
            2 => (px[0] as u32, px[0] as u32, px[0] as u32, px[1] as u32),
            _ => (px[0] as u32, px[0] as u32, px[0] as u32, 255),
        };
        out.push(((r * a + br * (255 - a)) / 255) as u8);
        out.push(((g * a + bgg * (255 - a)) / 255) as u8);
        out.push(((b * a + bb * (255 - a)) / 255) as u8);
    }
    fltk::image::RgbImage::new(&out, w, h, ColorDepth::Rgb8).ok()
}

/// Draws `icon` centered in the box, tinted with `col`, on background `bg`.
pub fn draw_icon(icon: Icon, x: i32, y: i32, w: i32, h: i32, col: Color, bg: Color, active: bool) {
    use fltk::prelude::ImageExt;
    let size = ((w.min(h) as f32) * 0.70).round().clamp(14.0, 24.0) as i32;
    // rasterize at the real pixel size of the screen (FLTK scale = DPI scaling)
    let scale = fltk::app::screen_scale(0).max(1.0);
    let px = ((size as f32) * scale).round() as i32;
    let (fg_hex, bg_hex) = (hex_of(col), hex_of(bg));
    let key = (icon as u8, active, fg_hex, bg_hex, size, px);
    ICON_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if !c.contains_key(&key) {
            let src = icon_svg(icon, active).replace("<path ", &format!("<path fill=\"#{:06x}\" ", fg_hex));
            if let Ok(mut svg) = fltk::image::SvgImage::from_data(&src) {
                svg.scale(px, px, false, true);
                svg.normalize();
                let data = svg.to_rgb_data();
                if let Some(mut img) = flatten_rgba(&data, svg.data_w(), svg.data_h(), bg_hex) {
                    img.scale(size, size, true, true);
                    c.insert(key, img);
                }
            }
        }
        if let Some(img) = c.get_mut(&key) {
            img.draw(x + (w - size) / 2, y + (h - size) / 2, size, size);
        }
    });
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
