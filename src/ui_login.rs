use crate::msg::Msg;
use crate::theme::{self, c};
use crate::widgets::{flat_input, text_button};
use fltk::{app, enums::*, frame::Frame, group, input::{Input, SecretInput}, prelude::*, window::Window};

pub struct LoginWin {
    pub win: Window,
    pub paste: Input,
    pub email: Input,
    pub password: SecretInput,
    pub status: Frame,
}

impl LoginWin {
    pub fn new(s: app::Sender<Msg>) -> LoginWin {
        group::Group::set_current(None::<&group::Group>);
        let mut win = Window::default().with_size(420, 470).with_label("Connect to ColorNote");
        if let Some(ic) = theme::app_icon() {
            win.set_icon(Some(ic));
        }
        win.set_color(c(theme::bar()));
        let mut col = group::Flex::default_fill().column();
        col.set_margin(18);
        col.set_pad(8);

        let mut h = Frame::default().with_label("Sync with your ColorNote account");
        h.set_label_color(c(theme::text()));        h.set_label_font(theme::FONT_B);
        h.set_label_size(16);
        h.set_align(Align::Left | Align::Inside);
        col.fixed(&h, 26);

        let mut info = Frame::default().with_label(
            "Notes come from the same cloud as ColorNote on your\nphone. Sign in with the same Google account.",
        );
        info.set_label_size(12);
        info.set_label_color(c(theme::muted()));
        info.set_align(Align::Left | Align::Inside | Align::Wrap);
        col.fixed(&info, 36);

        let mut g = text_button("Sign in with Google", c(0xffffff), c(0x3c3c3c), true);
        g.emit(s.clone(), Msg::LoginGoogle);
        col.fixed(&g, 38);

        let mut hint = Frame::default().with_label(
            "Your browser will open. After signing in, allow it to open\nGrayscaleNote. If nothing happens, copy the address\n(com.googleusercontent.apps...?code=...) and paste it below:",
        );
        hint.set_label_size(11);
        hint.set_label_color(c(theme::muted()));
        hint.set_align(Align::Left | Align::Inside | Align::Wrap);
        col.fixed(&hint, 48);

        let mut prow = group::Flex::default().row();
        prow.set_pad(6);
        let mut paste = Input::default();
        flat_input(&mut paste, c(theme::field()), c(theme::text()), 12);
        paste.set_trigger(CallbackTrigger::EnterKeyAlways);
        paste.emit(s.clone(), Msg::LoginPaste);
        let mut ok = text_button("OK", c(theme::text()), c(theme::panel()), true);
        ok.emit(s.clone(), Msg::LoginPaste);
        prow.fixed(&ok, 60);
        prow.end();
        col.fixed(&prow, 30);

        let mut sep = Frame::default().with_label("— or a ColorNote e-mail account —");
        sep.set_label_size(12);
        sep.set_label_color(c(theme::muted()));
        col.fixed(&sep, 30);

        let mut l1 = Frame::default().with_label("E-mail");
        l1.set_label_color(c(theme::text()));
        l1.set_label_size(12);
        l1.set_align(Align::Left | Align::Inside);
        col.fixed(&l1, 16);
        let mut email = Input::default();
        flat_input(&mut email, c(theme::field()), c(theme::text()), 13);
        col.fixed(&email, 28);
        let mut l2 = Frame::default().with_label("Password");
        l2.set_label_color(c(theme::text()));
        l2.set_label_size(12);
        l2.set_align(Align::Left | Align::Inside);
        col.fixed(&l2, 16);
        let mut password = SecretInput::default();
        flat_input(&mut password, c(theme::field()), c(theme::text()), 13);
        password.set_trigger(CallbackTrigger::EnterKeyAlways);
        password.emit(s.clone(), Msg::LoginEmail);
        col.fixed(&password, 28);
        let mut e = text_button("Sign in with e-mail", c(theme::text()), c(theme::panel()), true);
        e.emit(s.clone(), Msg::LoginEmail);
        col.fixed(&e, 32);

        let mut status = Frame::default();
        status.set_label_size(12);
        status.set_align(Align::Left | Align::Inside | Align::Wrap);
        col.end();
        win.end();
        win.make_modal(false);
        LoginWin { win, paste, email, password, status }
    }

    pub fn set_status(&mut self, txt: &str, err: bool) {
        self.status.set_label(txt);
        self.status.set_label_color(if err { c(0xc62828) } else { c(0x2e7d32) });
        self.status.redraw();
    }
}
