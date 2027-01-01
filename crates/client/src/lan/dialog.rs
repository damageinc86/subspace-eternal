//! LAN play's small windows: typing a name or an address, notes, the
//! firewall help and the question before quitting.

use crate::ui::{self, BitmapFont, TextColour};
use macroquad::prelude::*;
use net::cert::Fingerprint;
use sim::settings::ShipKind;

/// The owner's words (2026-12-23).
pub const SHUTDOWN_BUTTON: &str = "[Shutdown LAN beacon]";
pub const SHUTDOWN_QUESTION: &str = "Do you really want to shut down this LAN beacon?";

pub const PUT_BACK_BUTTON: &str = "[Put back records]";

pub const RESET_BUTTON: &str = "[Reset scores]";
pub const RESET_QUESTION: &str = "Do you really want to reset all scores of this zone?";

/// What was wanted when the dialog came between.
#[derive(Clone, Debug, PartialEq)]
pub enum Then {
    Nothing,
    Deploy(String),
    /// Address, fingerprint, how we found it, the ship flown.
    Join(net::quic::Target, Option<Fingerprint>, Way, ShipKind),
}

/// How we came to a zone. Only one at home may learn our LAN key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Our own beacon.
    Own,
    /// It showed itself on this home's network.
    Lan,
    /// Its address was typed.
    Typed,
    /// A directory named it.
    Online(net::quic::Reach),
}

/// The window about the player's pilots, shared with whoever draws it.
#[derive(Clone, Debug)]
pub struct PilotWindow(pub std::rc::Rc<std::cell::RefCell<super::pilots::Window>>);

impl PartialEq for PilotWindow {
    fn eq(&self, o: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &o.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    Pilot(PilotWindow),
    /// The zone knows pilots, and we have none for it: play without?
    /// `guests`: it lets such in.
    NoPilot {
        zone: String,
        guests: bool,
        name: String,
        book: net::player::Id,
        then: Then,
    },
    /// Somebody asked for a new password for our pilot.
    Asked {
        text: String,
        view: super::pilots::View,
    },
    /// He has a pilot, but isn't logged in. `guests`: the zone lets him in all the same,
    /// with ^ before his name.
    LoggedOut {
        /// Something went wrong with his login.
        why: String,
        name: String,
        guests: bool,
        book: net::player::Id,
        then: Then,
    },
    /// The first name, for everything.
    Name {
        text: String,
        then: Then,
    },
    /// Another one for LAN games.
    LanName {
        text: String,
    },
    Address {
        text: String,
    },
    /// One more directory of online zones.
    Directory {
        text: String,
    },
    /// Take that directory off the list, or accept who answers there now?
    AboutDirectory {
        address: String,
        trust: bool,
    },
    Note {
        title: String,
        text: String,
    },
    Firewall {
        then: Then,
    },
    Quit {
        inside: usize,
    },
    /// A beacon file of this name is there already.
    OverwriteBeacon,
    /// Where the beacon file went.
    Exported {
        path: std::path::PathBuf,
    },
    /// May a public zone's files come?
    Download {
        zone: String,
        files: usize,
        bytes: u64,
    },
    /// Take a player's copy of the records of a running beacon (its port)?
    PutBack {
        port: u16,
        place: usize,
        from: String,
        text: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
}

/// "8 MB", "120 KB".
fn size(bytes: u64) -> String {
    if bytes >= 1 << 20 {
        format!("{} MB", bytes.div_ceil(1 << 20))
    } else {
        format!("{} KB", bytes.div_ceil(1 << 10))
    }
}

const COLUMNS: usize = 62;
const LINE: f32 = BitmapFont::H + 4.0;

impl Dialog {
    pub fn name(text: &str, then: Then) -> Dialog {
        Dialog::Name {
            text: text.to_owned(),
            then,
        }
    }

    pub fn address() -> Dialog {
        Dialog::Address {
            text: String::new(),
        }
    }

    pub fn directory() -> Dialog {
        Dialog::Directory {
            text: String::new(),
        }
    }

    pub fn note(title: &str, text: &str) -> Dialog {
        Dialog::Note {
            title: title.to_owned(),
            text: text.to_owned(),
        }
    }

    pub fn firewall(then: Then) -> Dialog {
        Dialog::Firewall { then }
    }

    fn title(&self) -> &str {
        match self {
            Dialog::Pilot(_) => "",
            Dialog::NoPilot { .. } => "Your pilot",
            Dialog::Asked { .. } => "Was that you?",
            Dialog::LoggedOut { .. } => "You aren't logged in",
            Dialog::Name { .. } => "What is your name?",
            Dialog::LanName { .. } => "Your LAN name",
            Dialog::Address { .. } => "Enter a zone's address",
            Dialog::Directory { .. } => "Add a directory",
            Dialog::AboutDirectory { trust: false, .. } => "Remove this directory?",
            Dialog::AboutDirectory { trust: true, .. } => "Use the new directory?",
            Dialog::Note { title, .. } => title,
            Dialog::Firewall { .. } => "Windows may ask you something now",
            Dialog::Quit { .. } => "Quit game?",
            Dialog::Download { .. } => "Download this zone?",
            Dialog::OverwriteBeacon | Dialog::Exported { .. } => "Export beacon",
            Dialog::PutBack { .. } => "Put back records",
        }
    }

    fn lines(&self) -> Vec<String> {
        let text = match self {
            Dialog::Pilot(_) => String::new(),
            Dialog::Asked { text, .. } => text.clone(),
            Dialog::NoPilot {
                zone,
                guests: true,
                name,
                ..
            } => format!(
                "In {zone} names belong to pilots. With a pilot of your own, your name and your \
                 record are yours. Without one you play as ^{name}."
            ),
            Dialog::NoPilot { zone, .. } => {
                format!("{zone} is only for pilots with an account. Making one takes a minute.")
            }
            Dialog::LoggedOut {
                why,
                name,
                guests: true,
                ..
            } => format!(
                "{why}{}Log in with your password to play as {name}. Without it you play as ^{name}, and \
                 what you do doesn't count for your pilot.",
                if why.is_empty() { "" } else { "\n\n" }
            ),
            Dialog::LoggedOut { why, name, .. } => format!(
                "{why}{}Log in with your password to play as {name}. This zone is only for pilots with an \
                 account.",
                if why.is_empty() { "" } else { "\n\n" }
            ),
            Dialog::Name { .. } => "This is the name other players see. You need no password and \
                                    no internet for it. Online it has ^ in front of it until you \
                                    make it a real pilot: click \"Pilot:\" at the top left."
                .to_owned(),
            Dialog::LanName { .. } => "For LAN games only. Your name online stays as it is, and \
                                       your scores here have nothing to do with those online."
                .to_owned(),
            Dialog::Address { .. } => "For a zone that isn't in the list. Its owner sees the \
                                       address in Zone Host; who runs a LAN beacon, under \
                                       Deployment, \"Currently deployed LAN beacons\"."
                .to_owned(),
            Dialog::AboutDirectory {
                address,
                trust: false,
            } => format!("{address} goes off your list, and the zones it lists with it."),
            Dialog::AboutDirectory { address, .. } => format!(
                "Another directory answers at {address} than the one you know. That is normal if \
                 its owner set it up anew. If you don't know why, ask him first. Use the new one?"
            ),
            Dialog::Directory { .. } => {
                "A directory lists zones on the internet. Type its address \
                                         or name, as the one who runs it gave it to you."
                    .to_owned()
            }
            Dialog::Note { text, .. } | Dialog::PutBack { text, .. } => text.clone(),
            Dialog::Firewall { .. } => "Windows asks once whether this game may use your \
                                        network. Press \"Allow access\" (or \"Allow\"), or \
                                        nobody can join you. If it shows boxes for Private and \
                                        Public networks, tick both. If the game disappears \
                                        behind that window, that is normal."
                .to_owned(),
            Dialog::OverwriteBeacon => {
                "There is a beacon file of this zone already. Overwrite it?".to_owned()
            }
            Dialog::Exported { path } => format!(
                "The public beacon is ready: {}\n\nOpen the Zone Host program and load it there to \
                 host this zone on the internet. The file is safe to share.",
                path.display()
            ),
            Dialog::Download { zone, files, bytes } => format!(
                "{zone} wants to send you {files} file{} ({}). They are its maps, settings and \
                 pictures, and never replace files of your own.",
                if *files == 1 { "" } else { "s" },
                size(*bytes)
            ),
            Dialog::Quit { inside } => format!(
                "This also shuts down your LAN beacons ({inside} player{} inside). Quit?",
                if *inside == 1 { "" } else { "s" }
            ),
        };
        ui::wrap_text(&text, COLUMNS)
    }

    /// What is being typed, and its longest length.
    fn typing(&mut self) -> Option<(&mut String, usize)> {
        match self {
            Dialog::Name { text, .. } | Dialog::LanName { text } => {
                Some((text, server::name::LONGEST))
            }
            Dialog::Address { text } | Dialog::Directory { text } => Some((text, 120)),
            _ => None,
        }
    }

    fn buttons(&self) -> &'static [(Answer, &'static str)] {
        match self {
            Dialog::Pilot(_) => &[],
            Dialog::Asked { .. } => &[
                (Answer::Yes, "[No, stop it...]"),
                (Answer::No, "[Yes, that was me]"),
            ],
            Dialog::LoggedOut { guests: true, .. } => {
                &[(Answer::Yes, "[Log in...]"), (Answer::No, "[Play without]")]
            }
            Dialog::LoggedOut { .. } => &[(Answer::Yes, "[Log in...]"), (Answer::No, "[Cancel]")],
            Dialog::NoPilot { guests: true, .. } => &[
                (Answer::Yes, "[Your pilot...]"),
                (Answer::No, "[Play without]"),
            ],
            Dialog::NoPilot { .. } => &[(Answer::Yes, "[Your pilot...]"), (Answer::No, "[Cancel]")],
            Dialog::Note { .. } => &[(Answer::Yes, "[OK]")],
            Dialog::Download { .. } => &[(Answer::Yes, "[Download]"), (Answer::No, "[Cancel]")],
            Dialog::Exported { .. } => &[(Answer::No, "[OK]"), (Answer::Yes, "[Open folder]")],
            Dialog::OverwriteBeacon
            | Dialog::Quit { .. }
            | Dialog::PutBack { .. }
            | Dialog::AboutDirectory { .. } => &[(Answer::Yes, "[Yes]"), (Answer::No, "[No]")],
            _ => &[(Answer::Yes, "[OK]"), (Answer::No, "[Cancel]")],
        }
    }

    /// Keys: typed letters, backspaces, Enter, Esc.
    pub fn keys(&mut self, typed: &[char], back: u32, enter: bool, esc: bool) -> Option<Answer> {
        if let Some((text, most)) = self.typing() {
            for _ in 0..back {
                text.pop();
            }
            for c in typed {
                if (' '..='~').contains(c) && text.len() < most {
                    text.push(*c);
                }
            }
        }
        match self {
            _ if esc => Some(Answer::No),
            // Enter must not quit a game others are in by accident.
            Dialog::Quit { .. }
            | Dialog::PutBack { .. }
            | Dialog::OverwriteBeacon
            | Dialog::AboutDirectory { .. } => None,
            Dialog::Asked { .. } => None,
            Dialog::Exported { .. } if enter => Some(Answer::No),
            _ if enter => Some(Answer::Yes),
            _ => None,
        }
    }

    fn area(&self, (w, h): (f32, f32)) -> Rect {
        let rows = self.lines().len() + 4 + usize::from(self.clone().typing().is_some()) * 2;
        let (ww, wh) = (
            (COLUMNS as f32 * BitmapFont::W + 40.0).min(w - 8.0),
            rows as f32 * LINE + 20.0,
        );
        Rect::new(((w - ww) / 2.0).floor(), ((h - wh) / 2.0).floor(), ww, wh)
    }

    fn button_rects(&self, hud: (f32, f32)) -> Vec<(Answer, &'static str, Rect)> {
        let a = self.area(hud);
        let mut x = a.x + 20.0;
        self.buttons()
            .iter()
            .map(|&(b, label)| {
                let r = ui::text_rect(x, a.y + a.h - LINE - 8.0, label);
                x += r.w + 24.0;
                (b, label, r)
            })
            .collect()
    }

    pub fn click(&self, mouse: (f32, f32), hud: (f32, f32)) -> Option<Answer> {
        self.button_rects(hud)
            .into_iter()
            .find(|(_, _, r)| ui::hovered(*r, mouse))
            .map(|(a, _, _)| a)
    }

    /// One frame of keyboard and mouse.
    pub fn update(&mut self, kb: &crate::controls::Keyboard) -> Option<Answer> {
        use crate::options::{Key, KeyState};
        if let Dialog::Pilot(w) = self {
            return w.0.borrow_mut().frame(kb).then_some(Answer::No);
        }
        let key = |k| kb.pressed(Key::Code(k));
        let typed: Vec<char> = std::iter::from_fn(get_char_pressed).collect();
        let answer = self.keys(
            &typed,
            kb.backspaces(),
            key(KeyCode::Enter) || key(KeyCode::KpEnter),
            key(KeyCode::Escape),
        );
        if answer.is_some() || !is_mouse_button_pressed(MouseButton::Left) {
            return answer;
        }
        self.click(
            crate::view::ui_mouse(),
            (crate::view::ui_w(), crate::view::ui_h()),
        )
    }

    pub fn draw(&self, font: &BitmapFont) {
        if let Dialog::Pilot(w) = self {
            return w.0.borrow_mut().draw(font);
        }
        let hud = (crate::view::ui_w(), crate::view::ui_h());
        let a = self.area(hud);
        ui::tube_frame(a, Color::new(0.03, 0.06, 0.04, 0.97));
        let x = a.x + 20.0;
        let mut y = a.y + 14.0;
        font.draw(self.title(), x, y, TextColour::Crimson);
        y += 2.0 * LINE;
        for l in self.lines() {
            font.draw(&l, x, y, TextColour::Green);
            y += LINE;
        }
        if let Some((text, _)) = self.clone().typing() {
            y += LINE;
            let room = BitmapFont::columns(a.w - 40.0);
            let line = ui::input_tail(text, room, true, ui::cursor_on());
            font.draw(&line, x, y, TextColour::White);
        }
        for (_, label, r) in self.button_rects(hud) {
            ui::hover_fill(r);
            font.draw(label, r.x + 2.0, r.y + 1.0, TextColour::Yellow);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_a_name() {
        let mut d = Dialog::name("Da", Then::Nothing);
        assert_eq!(d.keys(&['v', 'é', '\u{8}', 'e'], 0, false, false), None);
        assert_eq!(d, Dialog::name("Dave", Then::Nothing));
        assert_eq!(d.keys(&['y'], 2, true, false), Some(Answer::Yes));
        assert_eq!(d, Dialog::name("Day", Then::Nothing));
        d.keys(&['x'; 90], 0, false, false);
        let Dialog::Name { text, .. } = &d else {
            panic!()
        };
        assert_eq!(text.len(), server::name::LONGEST);
        assert_eq!(d.keys(&[], 0, false, true), Some(Answer::No));
    }

    #[test]
    fn quitting_with_players_inside_needs_a_clear_yes() {
        let mut d = Dialog::Quit { inside: 3 };
        assert!(d.lines().concat().contains("(3 players inside)"));
        assert_eq!(d.keys(&[], 0, true, false), None, "Enter isn't enough");
        for hud in [(1280.0, 720.0), (640.0, 480.0)] {
            for (a, _, r) in d.button_rects(hud) {
                assert!(d.area(hud).contains(r.center()));
                let c = (r.center().x, r.center().y);
                assert_eq!(d.click(c, hud), Some(a));
            }
            assert_eq!(d.click((1.0, 1.0), hud), None);
        }
    }
}
