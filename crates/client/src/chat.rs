//! Continuum-style chat, following the nullspace-rs client: an input line at
//! the bottom left with a blinking cursor, messages above it ("Name> text"
//! with the name right-aligned in a 10-character column), colour by kind,
//! word wrapping, 8 lines normally and up to three quarters of the screen
//! while the menus are open.
//!
//! Prefixes as in Continuum: `#` squad, `'` or `//` team, `"` frequency, `;` channel,
//! `:name:` private, `/` private to the selected player, `?` and `*`
//! commands. Until the server exists (Milestone 3) messages are only shown
//! locally.

use crate::commands::Place;
use crate::ui::{BitmapFont, TextColour};
use macroquad::prelude::*;

const MAX_HISTORY: usize = 64;
const MAX_INPUT: usize = 250;
/// So many who wrote to us last are cycled through (Continuum).
const RECENT: usize = 5;
/// Width of the name column, in characters.
const NAME_LEN: usize = 10;
/// Lines shown normally.
const NORMAL_LINES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Public,
    Team,
    Frequency,
    Private,
    Channel,
    /// "(#Aces)(Dave)>hi", as ASSS's `chat.c` writes it: the name is in the
    /// text.
    Squad,
    /// Messages from the zone/arena (green, no name).
    Arena,
    /// Game notices such as "Not enough energy to warp." (yellow, no name).
    Notice,
}

impl Kind {
    /// Kind of a message being typed, from its first characters.
    pub fn of_input(input: &str) -> Kind {
        let b = input.as_bytes();
        match b.first() {
            Some(b'\'') => Kind::Team,
            Some(b'/') if b.get(1) == Some(&b'/') => Kind::Team,
            Some(b'/') => Kind::Private,
            Some(b'#') => Kind::Squad,
            Some(b':') if b.get(1) == Some(&b'#') && input[1..].contains(':') => Kind::Squad,
            Some(b':') if input[1..].contains(':') => Kind::Private,
            Some(b';') => Kind::Channel,
            Some(b'"') => Kind::Frequency,
            _ => Kind::Public,
        }
    }

    fn text_colour(self) -> TextColour {
        match self {
            Kind::Public => TextColour::Blue,
            Kind::Team | Kind::Notice => TextColour::Yellow,
            Kind::Frequency | Kind::Private | Kind::Squad | Kind::Arena => TextColour::Green,
            Kind::Channel => TextColour::Red,
        }
    }

    fn name_colour(self) -> TextColour {
        match self {
            Kind::Team => TextColour::Yellow,
            Kind::Frequency | Kind::Private => TextColour::Green,
            _ => TextColour::Blue,
        }
    }

    fn input_colour(self) -> TextColour {
        match self {
            Kind::Team => TextColour::Yellow,
            Kind::Private | Kind::Squad => TextColour::Green,
            Kind::Channel => TextColour::Red,
            _ => TextColour::White,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub kind: Kind,
    pub sender: String,
    pub text: String,
}

#[derive(Default)]
pub struct Chat {
    /// Lines for the middle of the screen ([`crate::notes`]).
    pub middle: Vec<(String, TextColour)>,
    /// Where it is told who comes and goes (`?enter`, `?leave`).
    pub enter: Place,
    pub leave: Place,
    pub input: String,
    pub messages: Vec<Message>,
    /// Commands typed since the last frame, for the game to carry out.
    pub local_commands: Vec<String>,
    /// Chat lines typed since the last frame (public, team or private),
    /// for whoever hears them (the arena's bots).
    pub sent: Vec<Sent>,
    /// `?stats` and `?usage`, to a player: a command about him, not a message to him.
    pub about: Vec<Sent>,
    /// Settings: lines shown (0 = Auto) and the name column's width
    /// (0 = the classic 10).
    pub lines: usize,
    pub name_len: usize,
    /// Who sent us private messages, the newest first (`::`).
    pub recent: Vec<String>,
    /// `?ignore`d players: their messages are not added.
    pub ignored: Vec<String>,
    /// `?nopubchat`: public messages are not added.
    pub no_pub_chat: bool,
    /// Settings > Game screen > Ignore macros.
    pub ignore_macros: bool,
    /// What `%squad` and the like stand for now ([`crate::message_words`]).
    pub words: crate::message_words::Words,
    /// `?log`: every message added is also written here.
    pub log: Option<std::fs::File>,
    /// Our name in a LAN game (else "You").
    pub me: Option<String>,
}

/// A chat line we typed: its kind, who it is for (`:name:` private
/// messages; `None` for `/` = the player selected in the roster) and its
/// text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    pub kind: Kind,
    pub to: Option<String>,
    pub text: String,
}

/// Whether `line` is one of Continuum's `?` commands or one of this
/// game's test commands (see [`crate::commands`]).
pub fn is_local_command(line: &str) -> bool {
    crate::commands::kind(line).is_some()
}

/// Split `text` into lines of at most `width` characters, breaking at
/// spaces where possible (as the reference client does).
pub fn wrap(text: &str, width: usize) -> Vec<&str> {
    let mut out = Vec::new();
    if width == 0 || text.is_empty() {
        out.push(text);
        return out;
    }
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let mut end = (i + width).min(b.len());
        if end < b.len() {
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            // (Narrower than one letter.)
            if end == i {
                end = (i + 1..)
                    .find(|e| text.is_char_boundary(*e))
                    .unwrap_or(b.len());
            }
            let mut j = end;
            while end < b.len() && j > i && b[j] != b' ' {
                j -= 1;
            }
            if end < b.len() && j > i {
                end = j;
            }
        }
        out.push(text[i..end].trim());
        i = end;
        // Start the next line after the space it broke at.
        while i < b.len() && b[i] == b' ' {
            i += 1;
        }
    }
    out
}

/// One message as written to a `?log` file.
pub fn log_line(sender: &str, text: &str) -> String {
    if sender.is_empty() {
        text.to_owned()
    } else {
        format!("{sender}> {text}")
    }
}

impl Chat {
    fn is_me(&self, sender: &str) -> bool {
        sender == self.me.as_deref().unwrap_or("You")
    }

    /// A message another player sent with a macro: hidden while
    /// "Ignore macros" is on (Continuum's I key; our own still show). No
    /// caller until other people's messages arrive (online play); bots
    /// send no macros.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn add_macro(&mut self, kind: Kind, sender: &str, text: &str) {
        if self.ignore_macros && !self.is_me(sender) {
            return;
        }
        self.add(kind, sender, text);
    }

    /// Forget every message and the line being typed (leaving a builder's
    /// test arena; owner, 2026-12-15).
    pub fn wipe(&mut self) {
        self.messages.clear();
        self.input.clear();
    }

    pub fn add(&mut self, kind: Kind, sender: &str, text: &str) {
        // (What people write to each other alone is nobody's business.)
        let secret = kind == Kind::Squad
            || self.me.is_some() && matches!(kind, Kind::Private | Kind::Channel);
        self.put(kind, sender, text, secret);
    }

    /// A line of the game where the player wants such lines.
    pub fn place(&mut self, place: Place, text: String, colour: TextColour) {
        match place {
            Place::Chat => self.add(Kind::Arena, "", &text),
            Place::Middle => {
                crate::freeze_log::event(format_args!("note {text}"));
                self.middle.push((text, colour));
            }
            Place::Nowhere => {}
        }
    }

    /// The same, and the session log isn't told what it says.
    pub fn add_quiet(&mut self, kind: Kind, sender: &str, text: &str) {
        self.put(kind, sender, text, true);
    }

    /// He sent us a private message.
    pub fn wrote(&mut self, name: &str) {
        self.recent.retain(|n| !n.eq_ignore_ascii_case(name));
        self.recent.insert(0, name.to_owned());
        self.recent.truncate(RECENT);
    }

    /// `:` typed: as in Continuum `::` becomes `:name:` of whoever wrote to
    /// us last, and each further `:` the one before him, of the last five
    /// (nullspace `ChatController::OnCharacterPress`). Whether it was that.
    fn cycle(&mut self) -> bool {
        let next = if self.input == ":" {
            0
        } else {
            let name = (self.input.strip_prefix(':')).and_then(|t| t.strip_suffix(':'));
            // (A name typed by hand, or a message begun: just a letter.)
            let at = name.and_then(|n| self.recent.iter().position(|r| r == n));
            match at {
                Some(i) => (i + 1) % self.recent.len(),
                None => return false,
            }
        };
        let Some(name) = self.recent.get(next) else {
            return false;
        };
        self.input = format!(":{name}:");
        true
    }

    fn put(&mut self, kind: Kind, sender: &str, text: &str, secret: bool) {
        if !sender.is_empty() && self.ignored.iter().any(|n| n.eq_ignore_ascii_case(sender)) {
            return;
        }
        if self.no_pub_chat && kind == Kind::Public && !sender.is_empty() && !self.is_me(sender) {
            return;
        }
        if kind == Kind::Private && !sender.is_empty() && !self.is_me(sender) {
            self.wrote(sender);
        }
        if secret {
            crate::freeze_log::event(format_args!("chat {kind:?}"));
        } else {
            crate::freeze_log::event(format_args!("chat {kind:?} {sender}: {text}"));
        }
        if let Some(f) = &mut self.log {
            use std::io::Write;
            let _ = writeln!(f, "{}", log_line(sender, text));
        }
        self.messages.push(Message {
            kind,
            sender: sender.to_owned(),
            text: text.to_owned(),
        });
        if self.messages.len() > MAX_HISTORY {
            self.messages.remove(0);
        }
    }

    /// Typing (call every frame). `typing` is false while the menus take the
    /// keyboard; typed characters are then thrown away.
    pub fn update(&mut self, typing: bool, me: &str, keyboard: &crate::controls::Keyboard) {
        let mut chars = Vec::new();
        while let Some(c) = get_char_pressed() {
            chars.push(c);
        }
        if !typing {
            return;
        }
        for c in chars {
            if c == ':' && self.cycle() {
                continue;
            }
            if (' '..='~').contains(&c) && self.input.len() < MAX_INPUT {
                self.input.push(c);
            }
        }
        use crate::options::{Key, KeyState};
        if keyboard.backspaces() > 0 && keyboard.down(Key::Ctrl) {
            self.input.clear();
        } else {
            for _ in 0..keyboard.backspaces() {
                self.input.pop();
            }
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            self.send(me);
        }
    }

    /// As if this line had been typed here (a command from the window Chats).
    pub fn say(&mut self, line: &str, me: &str) {
        let typing = std::mem::replace(&mut self.input, line.to_owned());
        self.send(me);
        self.input = typing;
    }

    /// Send the typed line (shown locally until the server exists).
    pub fn send(&mut self, me: &str) {
        let line = std::mem::take(&mut self.input);
        let mut line = crate::message_words::fill(&line, &self.words);
        // (Words are longer than their signs.)
        while line.len() > MAX_INPUT {
            line.pop();
        }
        if line.trim().is_empty() {
            return;
        }
        if is_local_command(&line) {
            self.local_commands.push(line.trim().to_owned());
            return;
        }
        if line.starts_with('?') || line.starts_with('*') {
            self.add(
                Kind::Arena,
                "",
                &format!(
                    "Unknown command {}. Type ?help for the list.",
                    line.split(' ').next().unwrap_or("")
                ),
            );
            return;
        }
        if line.starts_with(":#") && Kind::of_input(&line) != Kind::Squad {
            // (Never to everybody by mistake.)
            self.add(Kind::Notice, "", "To another squad: :#ITS NAME:text");
            return;
        }
        let kind = Kind::of_input(&line);
        if kind == Kind::Squad {
            // (Shown once it is on its way: `Chats::speak_to_squad`.)
            let other = line.strip_prefix(":#").and_then(|t| t.split_once(':'));
            let (to, text) = match other {
                Some((to, t)) => (Some(to.trim().to_owned()), t),
                None => (None, &line[1..]),
            };
            let text = text.trim().to_owned();
            if !text.is_empty() {
                self.sent.push(Sent { kind, to, text });
            }
            return;
        }
        let text = match kind {
            Kind::Team if line.starts_with("//") => &line[2..],
            Kind::Private if line.starts_with(':') => {
                line[1..].split_once(':').map_or("", |(_, t)| t)
            }
            Kind::Team | Kind::Private | Kind::Channel | Kind::Frequency => &line[1..],
            _ => &line[..],
        };
        let to = match kind {
            Kind::Private if line.starts_with(':') => {
                line[1..].split_once(':').map(|(n, _)| n.to_string())
            }
            _ => None,
        };
        if kind == Kind::Private && text.trim().is_empty() {
            return;
        }
        let word = crate::commands::word(text);
        if kind == Kind::Private && matches!(&word[..], "?stats" | "?usage" | "?kick") {
            self.about.push(Sent {
                kind,
                to,
                text: text.trim().to_string(),
            });
            return;
        }
        // (A channel's lines are shown once they are on their way, with its
        // number: `Chats::speak_in`.)
        if kind != Kind::Channel {
            self.add(kind, me, text.trim_start());
        }
        if matches!(
            kind,
            Kind::Public | Kind::Team | Kind::Private | Kind::Channel
        ) {
            self.sent.push(Sent {
                kind,
                to,
                text: text.trim_start().to_string(),
            });
        }
    }

    #[cfg(test)]
    pub fn send_line(&mut self, t: &str) {
        self.input = t.to_owned();
        self.send("You");
    }

    /// Draw the input line at `bottom` (top of the line below it) and the
    /// messages above it, within `width` pixels from the left edge.
    pub fn draw(&self, font: &BitmapFont, bottom: f32, width: f32, full: bool) {
        let (fw, fh) = (BitmapFont::W, BitmapFont::H);
        let left = 2.0;
        let mut y = bottom - fh;
        if !self.input.is_empty() {
            let colour = Kind::of_input(&self.input).input_colour();
            let lines = wrap(&self.input, (width / fw) as usize);
            for (i, line) in lines.iter().enumerate().rev() {
                font.draw(line, left, y, colour);
                if i == lines.len() - 1 && crate::ui::cursor_on() {
                    draw_rectangle(left + line.len() as f32 * fw, y, 1.0, fh, WHITE);
                }
                y -= fh;
            }
        }
        let max_lines = if self.lines > 0 {
            self.lines
        } else if full {
            (((crate::view::ui_h() - fh) * 3.0 / 4.0) / fh) as usize
        } else {
            NORMAL_LINES
        };
        let name_len = if self.name_len > 0 {
            self.name_len
        } else {
            NAME_LEN
        };
        let mut shown = 0;
        for m in self.messages.iter().rev() {
            if shown >= max_lines {
                break;
            }
            if matches!(m.kind, Kind::Arena | Kind::Notice | Kind::Squad) {
                for line in wrap(&m.text, (width / fw) as usize).iter().rev() {
                    font.draw(line, left, y, m.kind.text_colour());
                    y -= fh;
                    shown += 1;
                }
                continue;
            }
            let name: String = m.sender.chars().take(name_len).collect();
            let name_x = left + (name_len - name.chars().count()) as f32 * fw;
            let text_x = name_x + (name.len() + 2) as f32 * fw;
            let lines = wrap(&m.text, ((left + width - text_x) / fw) as usize);
            for line in lines.iter().rev() {
                font.draw(&name, name_x, y, m.kind.name_colour());
                font.draw(
                    "> ",
                    name_x + name.len() as f32 * fw,
                    y,
                    m.kind.name_colour(),
                );
                font.draw(line, text_x, y, m.kind.text_colour());
                y -= fh;
                shown += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn letters_of_several_bytes_are_never_cut() {
        for width in 1..9 {
            for t in [
                "a\u{e9}\u{e9}\u{e9}\u{1f600} \u{1f600}\u{1f600}x",
                "\u{1f600}",
            ] {
                let all: String = wrap(t, width).concat();
                assert_eq!(all, t.replace(' ', ""));
            }
        }
    }

    #[test]
    fn two_colons_answer_the_last_five() {
        let mut c = Chat {
            me: Some("Me".into()),
            ..Default::default()
        };
        c.input = ":".into();
        assert!(!c.cycle(), "nobody wrote yet");
        for n in ["A", "B", "C", "D", "E", "F", "C"] {
            c.add(Kind::Private, n, "hi");
        }
        c.add(Kind::Private, "Me", "my own");
        c.add(Kind::Public, "G", "to all");
        let mut seen = Vec::new();
        for _ in 0..6 {
            assert!(c.cycle());
            seen.push(c.input.clone());
        }
        assert_eq!(seen, [":C:", ":F:", ":E:", ":D:", ":B:", ":C:"]);
        // Smileys and names typed by hand stay as they are.
        for t in [":C:see you :", ":Zed:", ":Ze", "hello:"] {
            c.input = t.into();
            assert!(!c.cycle(), "{t}");
        }
    }

    #[test]
    fn ignore_macros_hides_other_players_macros() {
        let mut c = Chat::default();
        c.add_macro(Kind::Public, "Pal", "spam");
        c.ignore_macros = true;
        c.add_macro(Kind::Public, "Pal", "more spam");
        c.add_macro(Kind::Public, "You", "my own");
        c.add(Kind::Public, "Pal", "typed");
        let texts: Vec<&str> = c.messages.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, ["spam", "my own", "typed"]);
    }

    #[test]
    fn bot_commands_are_local() {
        assert!(super::is_local_command("?bot list"));
        assert!(super::is_local_command("?BOT add 2 warbird"));
        assert!(!super::is_local_command("?botany"));
    }

    use super::*;

    #[test]
    fn wipe_clears_the_messages_and_the_half_typed_line() {
        let mut c = Chat::default();
        c.add(Kind::Arena, "", "Entering arena");
        c.input = ".startb".into();
        c.wipe();
        assert!(c.messages.is_empty() && c.input.is_empty());
    }

    #[test]
    fn prefixes_pick_the_kind() {
        assert_eq!(Kind::of_input("hello"), Kind::Public);
        assert_eq!(Kind::of_input("'go team"), Kind::Team);
        assert_eq!(Kind::of_input("//go team"), Kind::Team);
        assert_eq!(Kind::of_input("/hi you"), Kind::Private);
        assert_eq!(Kind::of_input(":bob:hi"), Kind::Private);
        assert_eq!(Kind::of_input(":not private"), Kind::Public);
        assert_eq!(Kind::of_input(";1;hi"), Kind::Channel);
        assert_eq!(Kind::of_input("#hi"), Kind::Squad);
        assert_eq!(Kind::of_input(":#aces:hi"), Kind::Squad);
        assert_eq!(Kind::of_input("\"freq"), Kind::Frequency);
    }

    #[test]
    fn wrapping_breaks_at_spaces() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("one two three", 5), ["one", "two", "three"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("", 10), [""]);
    }

    #[test]
    fn typed_lines_are_kept_for_listeners() {
        let mut chat = Chat {
            input: ":Bot1:!behavior solo".into(),
            ..Default::default()
        };
        chat.send("You");
        chat.input = "/!setfreq 1".into();
        chat.send("You");
        chat.input = "!help".into();
        chat.send("You");
        chat.input = "?kill".into();
        chat.send("You");
        assert_eq!(
            chat.sent,
            vec![
                Sent {
                    kind: Kind::Private,
                    to: Some("Bot1".into()),
                    text: "!behavior solo".into()
                },
                Sent {
                    kind: Kind::Private,
                    to: None,
                    text: "!setfreq 1".into()
                },
                Sent {
                    kind: Kind::Public,
                    to: None,
                    text: "!help".into()
                },
            ]
        );
    }

    #[test]
    fn sending_strips_prefixes_and_keeps_history_bounded() {
        let mut chat = Chat {
            input: "//attack!".into(),
            ..Chat::default()
        };
        chat.send("me");
        assert_eq!(
            chat.messages[0],
            Message {
                kind: Kind::Team,
                sender: "me".into(),
                text: "attack!".into()
            }
        );
        chat.input = ":bob:psst".into();
        chat.send("me");
        assert_eq!(
            (chat.messages[1].kind, chat.messages[1].text.as_str()),
            (Kind::Private, "psst")
        );
        chat.input = "?kill".into();
        chat.send("me");
        assert_eq!(chat.local_commands, vec!["?kill".to_string()]);
        chat.input = "?SOUND gun1".into();
        chat.send("me");
        assert_eq!(chat.local_commands[1], "?SOUND gun1");
        chat.local_commands.clear();
        assert_eq!(chat.messages.len(), 2);
        // About somebody: no message to him.
        let sent = chat.sent.len();
        for (typed, to) in [
            ("/?stats", None),
            (":Bob:?stats game", Some("Bob".to_string())),
        ] {
            chat.input = typed.into();
            chat.send("me");
            assert_eq!(chat.about.pop().unwrap().to, to);
        }
        assert!(chat.messages.len() == 2 && chat.sent.len() == sent);
        chat.input = "?nonsense".into();
        chat.send("me");
        assert_eq!(chat.messages[2].kind, Kind::Arena);
        assert!(chat.messages[2]
            .text
            .starts_with("Unknown command ?nonsense"));
        for i in 0..100 {
            chat.add(Kind::Public, "x", &i.to_string());
        }
        assert_eq!(chat.messages.len(), MAX_HISTORY);
        assert!(chat.input.is_empty());
    }
}
