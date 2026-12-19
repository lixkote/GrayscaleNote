#![cfg_attr(windows, windows_subsystem = "windows")]
//! GrayscaleNote – lightweight notes with ColorNote cloud sync and floating sticky notes.

mod app;
mod msg;
mod platform;
mod theme;
mod tray;
mod ui_about;
mod ui_login;
mod ui_main;
mod ui_sticky;
mod widgets;

use grayscalenote::{colornote, store, util};

use fltk::app as fapp;
use msg::Msg;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

const IPC_PORT: u16 = 47613;

fn main() {
    let arg: Option<String> = std::env::args().skip(1).find(|a| !a.starts_with("--"));
    // started by the system autostart entry (see platform::set_autostart)
    let autostart = std::env::args().any(|a| a == "--autostart");

    // ---- single instance: hand our argument (e.g. the OAuth redirect URL) to the running one
    let listener = match TcpListener::bind(("127.0.0.1", IPC_PORT)) {
        Ok(l) => Some(l),
        Err(_) => {
            if let Ok(mut c) = TcpStream::connect(("127.0.0.1", IPC_PORT)) {
                let line = arg.clone().unwrap_or_else(|| "show".into());
                let _ = writeln!(c, "GSN1 {}", line.replace('\n', " "));
                return;
            }
            None
        }
    };

    let _fltk_app = fapp::App::default().with_scheme(fapp::Scheme::Base);
    theme::init_fonts();
    fapp::set_visible_focus(false);
    fapp::set_menu_linespacing(12); // roomier popup menus (FLTK default is 4)
    fapp::background(0xf2, 0xf2, 0xf2);
    fapp::set_font_size(13);
    fapp::set_font(theme::FONT);
    fltk::misc::Tooltip::set_color(theme::c(0x333333));
    fltk::misc::Tooltip::set_text_color(theme::c(0xffffff));
    fltk::misc::Tooltip::set_font(theme::FONT);
    fltk::misc::Tooltip::set_font_size(12);
    fltk::misc::Tooltip::set_delay(0.6);
    fltk::dialog::message_title_default("GrayscaleNote");

    let (s, r) = fapp::channel::<Msg>();

    if let Some(l) = listener {
        let s = s.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut line = String::new();
                if BufReader::new(c).read_line(&mut line).is_ok() {
                    if let Some(rest) = line.strip_prefix("GSN1 ") {
                        s.send(Msg::Ipc(rest.trim().to_string()));
                        fapp::awake();
                    }
                }
            }
        });
    }

    let st = store::Store::open(store::data_dir());
    let mut a = app::App::new(s.clone(), st, autostart);
    if let Some(u) = arg {
        if u.starts_with(colornote::GOOGLE_SCHEME) {
            a.handle(Msg::Ipc(u));
        }
    }

    let s_tick = s.clone();
    fapp::add_timeout3(0.3, move |h| {
        s_tick.send(Msg::Tick);
        fapp::repeat_timeout3(0.3, h);
    });

    // Fl::wait() would end the loop once no window is visible (main window hidden in the tray,
    // no stickies open), so wait with a timeout instead; Quit exits the process explicitly.
    loop {
        let _ = fapp::wait_for(1.0);
        while let Some(m) = r.recv() {
            a.handle(m);
        }
    }
}
