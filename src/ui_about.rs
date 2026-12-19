//! "About" window: app icon + text, in the current light/dark theme.

use crate::theme::{self, c};
use crate::widgets::text_button;
use fltk::{enums::*, frame::Frame, group, prelude::*, window::Window};

pub fn about_window(data_dir: &str) -> Window {
    group::Group::set_current(None::<&group::Group>);
    let mut win = Window::default().with_size(470, 250).with_label("About GrayscaleNote");
    win.set_color(c(theme::bar()));
    if let Some(ic) = theme::app_icon() {
        win.set_icon(Some(ic));
    }
    let mut col = group::Flex::default_fill().column();
    col.set_margin(18);
    col.set_pad(10);

    let mut top = group::Flex::default().row();
    top.set_pad(16);
    // big app icon instead of the stock "i"
    let mut ico = Frame::default();
    // flattened onto the window color: no reliance on the driver's alpha blending
    if let Ok(png) = fltk::image::PngImage::from_data(include_bytes!("../assets/icon-128.png")) {
        if let Some(mut img) = theme::flatten_rgba(&png.to_rgb_data(), png.data_w(), png.data_h(), theme::bar()) {
            img.scale(96, 96, true, true);
            ico.set_image(Some(img));
        }
    }
    top.fixed(&ico, 100);

    let mut text = group::Flex::default().column();
    text.set_pad(2);
    let mut name = Frame::default().with_label(&format!("GrayscaleNote {}.{}", env!("CARGO_PKG_VERSION_MAJOR"), env!("CARGO_PKG_VERSION_MINOR")));
    name.set_label_font(theme::FONT_B);
    name.set_label_size(18);
    name.set_label_color(c(theme::text()));
    name.set_align(Align::Left | Align::Inside);
    text.fixed(&name, 26);
    let mut desc = Frame::default().with_label("Lightweight notes with ColorNote sync\nand floating sticky notes.\n\nby lixkote");
    desc.set_label_size(13);
    desc.set_label_color(c(theme::text()));
    desc.set_align(Align::Left | Align::Top | Align::Inside);
    text.end();
    top.end();

    let mut note = Frame::default().with_label(&format!(
        "Unofficial client, not affiliated with ColorNote.\nIcons: Material Symbols (Apache 2.0)\nData folder: {}",
        data_dir.replace('@', "@@")
    ));
    note.set_label_size(11);
    note.set_label_color(c(theme::muted()));
    note.set_align(Align::Left | Align::Inside | Align::Wrap);
    col.fixed(&note, 50);

    let mut brow = group::Flex::default().row();
    let _sp = Frame::default();
    let mut close = text_button("Close", c(theme::text()), c(theme::panel()), true);
    brow.fixed(&close, 90);
    brow.end();
    col.fixed(&brow, 30);
    col.end();
    win.end();
    win.make_modal(true);
    let w2 = win.clone();
    close.set_callback(move |_| {
        let mut w = w2.clone();
        w.hide();
    });
    win
}
