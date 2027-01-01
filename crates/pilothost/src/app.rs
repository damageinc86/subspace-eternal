//! What Pilot Database shows and does, without drawing anything
//! ([`look::panel`] does).
//!
//! Nothing here tells its owner who the pilots are, and nothing lets him
//! change one (owner, 2026-12-31).

use accounts::mail::{Sender, GMAIL};
use directory::{Running, Settings, Shown, DATABASE_PORT};
use look::panel::{self, bad, bright, button, grey, head, text, Pages, Question};
use look::widgets::TextField;
use net::directory::MAX_NAME;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;
use zones::freeze_log::event;

type Line = panel::Line<Hit>;
type Piece = panel::Piece<Hit>;
type Input = panel::Input<Hit>;

/// Lines of the log kept to look at.
const LOG: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Database,
    Emails,
    Log,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Port,
    MailServer,
    MailPort,
    MailAddress,
    MailPassword,
}

/// A thing that can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Go(Page),
    Type(Field),
    Start,
    Stop,
    Router,
    Relay,
    Gmail,
    MailHelp,
    MailTest,
    NoMail,
    /// Of a question.
    Yes,
    No,
}

/// A window in front of everything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Note {
        title: String,
        text: String,
    },
    /// Yes starts it.
    Firewall,
    Stop,
    Quit,
}

pub struct App {
    data: PathBuf,
    page: Page,
    settings: Settings,
    running: Option<Running>,
    shown: Shown,
    mail: Sender,
    /// A test email on its way.
    testing: Option<std::thread::JoinHandle<Result<(), String>>>,
    tested: Option<Result<(), String>>,
    typing: Option<(Field, TextField)>,
    pub ask: Option<Ask>,
    log: VecDeque<String>,
    /// A line under the page, and since when.
    note: Option<(String, Instant)>,
    done: bool,
}

/// This computer in its home.
fn own_address() -> String {
    net::discovery::own_address().map_or("no network".into(), |a| a.to_string())
}

fn here() -> String {
    let p = std::env::current_exe().unwrap_or_default();
    p.display().to_string()
}

impl App {
    pub fn new(data: PathBuf) -> App {
        let dir = data.join("pilot-database");
        App {
            mail: directory::mail_account(&dir),
            settings: Settings::open_database(&dir),
            data,
            page: Page::Database,
            running: None,
            shown: Shown::default(),
            testing: None,
            tested: None,
            typing: None,
            ask: None,
            log: VecDeque::new(),
            note: None,
            done: false,
        }
    }

    fn dir(&self) -> PathBuf {
        self.data.join("pilot-database")
    }

    fn tell(&mut self, t: impl Into<String>) {
        self.note = Some((t.into(), Instant::now()));
    }

    fn say(&mut self, title: &str, text: impl Into<String>) {
        self.ask = Some(Ask::Note {
            title: title.into(),
            text: text.into(),
        });
    }

    /// Windows asks once for each program and folder.
    fn told_file(&self) -> PathBuf {
        self.data.join("pilot-database.txt")
    }

    fn firewall_told(&self) -> bool {
        let at = std::fs::read_to_string(self.told_file()).unwrap_or_default();
        !cfg!(windows) || at.trim() == here()
    }

    /// One frame. (The database runs on by itself however late this comes.)
    pub fn update(&mut self, i: Input) {
        self.watch();
        if i.close {
            if self.running.is_some() {
                self.ask = Some(Ask::Quit);
            } else {
                self.done = true;
            }
        }
        if let Some(a) = &self.ask {
            // (Enter must not shut it down by accident.)
            let note = matches!(a, Ask::Note { .. });
            let firewall = *a == Ask::Firewall;
            match i.press {
                Some(h @ (Hit::Yes | Hit::No)) => self.press(h),
                _ if i.esc || i.enter && note => self.press(Hit::No),
                _ if i.enter && firewall => self.press(Hit::Yes),
                _ => {}
            }
            return;
        }
        if let Some((_, f)) = &mut self.typing {
            f.typed(&i.letters, i.back);
            if i.enter {
                self.typed();
            } else if i.esc {
                self.typing = None;
            }
        } else if i.esc {
            self.page = Page::Database;
        }
        if let Some(h) = i.press {
            // Pressing something else takes what was typed.
            self.typed();
            self.press(h);
        }
    }

    fn watch(&mut self) {
        if self.testing.as_ref().is_some_and(|t| t.is_finished()) {
            let r = self.testing.take().map(|t| t.join());
            let failed = Err("It failed.".to_owned());
            let r = r.map(|r| r.unwrap_or(failed));
            if let Some(r) = &r {
                let how = if r.is_ok() { "sent" } else { "failed" };
                event(format_args!("test email: {how}"));
            }
            self.tested = r;
        }
        let Some(r) = &self.running else { return };
        self.shown = r.shown();
        let (failed, said, alive) = (r.take_failed(), r.take_log(), r.alive());
        for l in said {
            event(format_args!("database: {l}"));
            self.log.push_back(l);
        }
        let old = self.log.len().saturating_sub(LOG);
        self.log.drain(..old);
        if let Some(why) = failed {
            self.say("The pilot database", why);
        }
        if !alive {
            event("ERROR the database stopped by itself");
            self.put_down();
            self.say(
                "The pilot database stopped",
                "A part of it failed, so it was shut down. You can start it again. Please keep the \
                 newest file in the \"logs\" folder: it says what happened.",
            );
        }
    }

    fn put_down(&mut self) {
        if let Some(r) = self.running.take() {
            self.settings = r.settings();
            drop(r);
            self.shown = Shown::default();
            event("the database is shut down");
        }
    }

    fn start(&mut self) {
        // (Another window may have changed it meanwhile.)
        self.settings = Settings::open_database(&self.dir());
        self.log.clear();
        match directory::start(&self.dir(), &self.settings) {
            Ok(r) => {
                event(format_args!("the database runs on port {}", r.port()));
                if r.port() != self.settings.port {
                    let (is, was) = (r.port(), self.settings.port);
                    self.say(
                        "Another port",
                        format!(
                            "Port {was} is in use by another program, so the pilot database took \
                             {is}. Directories that point to port {was} don't find it.\n\nShut it \
                             down, close the other program (perhaps this one runs twice), and start \
                             it again."
                        ),
                    );
                }
                self.running = Some(r);
            }
            Err(e) => {
                event(format_args!("ERROR the database doesn't start: {e}"));
                self.say("The pilot database can't start", e);
            }
        }
    }

    /// Change what is kept, running or not.
    fn change(&mut self, f: impl FnOnce(&mut Settings)) {
        let done = match &self.running {
            Some(r) => r.change(f),
            None => {
                let mut s = Settings::open_database(&self.dir());
                f(&mut s);
                s.save(&self.dir())
            }
        };
        self.settings = match &self.running {
            Some(r) => r.settings(),
            None => Settings::open_database(&self.dir()),
        };
        if let Err(e) = done {
            event(format_args!("ERROR {e}"));
            self.tell(format!("Not changed: {e}"));
        }
    }

    /// What was typed counts.
    fn typed(&mut self) {
        let Some((field, f)) = self.typing.take() else {
            return;
        };
        let t = net::directory::plain(&f.text, MAX_NAME);
        match field {
            Field::Name if t.is_empty() => self.tell("It needs a name."),
            Field::Name => self.change(|s| s.name = t),
            Field::Port => match t.parse::<u16>().ok().filter(|p| *p >= 1024) {
                Some(p) => self.change(|s| s.port = p),
                None => self.tell(format!(
                    "A port is a number from 1024 to 65535. Usually {DATABASE_PORT}."
                )),
            },
            Field::MailServer => self.change_mail(|m| f.text.trim().clone_into(&mut m.server)),
            Field::MailPort => match t.parse() {
                Ok(p) => self.change_mail(|m| m.port = p),
                Err(_) => self.tell("That is a number, usually 465 or 587."),
            },
            Field::MailAddress => match accounts::mail::clean_address(&f.text) {
                Some(a) => self.change_mail(|m| m.address = a),
                None => self.tell("That isn't an email address."),
            },
            Field::MailPassword => {
                self.change_mail(|m| f.text.trim().clone_into(&mut m.password));
            }
        }
    }

    fn change_mail(&mut self, f: impl FnOnce(&mut Sender)) {
        f(&mut self.mail);
        self.tested = None;
        let done = match &self.running {
            Some(r) => r.set_mail(self.mail.clone()),
            None => directory::save_mail(&self.dir(), &self.mail),
        };
        if let Err(e) = done {
            self.tell(format!("Not kept: {e}"));
        }
    }

    fn port(&self) -> u16 {
        let r = self.running.as_ref();
        r.map_or(self.settings.port, Running::port)
    }

    pub fn press(&mut self, h: Hit) {
        match h {
            Hit::Go(p) => self.page = p,
            Hit::Type(f) => {
                let (s, m) = (&self.settings, &self.mail);
                let field = match f {
                    Field::Name => TextField::new(&s.name, MAX_NAME),
                    Field::Port => TextField::new(&s.port.to_string(), 5),
                    Field::MailServer => TextField::new(&m.server, 80),
                    Field::MailPort => TextField::new(&m.port.to_string(), 5),
                    Field::MailAddress => TextField::new(&m.address, 120),
                    // (What is there isn't shown.)
                    Field::MailPassword => TextField::new("", 80),
                };
                self.typing = Some((f, field));
            }
            Hit::Start if self.running.is_some() => {}
            Hit::Start if self.firewall_told() => self.start(),
            Hit::Start => self.ask = Some(Ask::Firewall),
            Hit::Stop => self.ask = Some(Ask::Stop),
            Hit::Router => {
                let port = self.port();
                self.say(
                    "Letting others in from outside your home",
                    format!(
                        "Your router keeps strangers out, so it must be told to let port {port} \
                         through to this computer:\n\n1. Open your router's page. Its address is \
                         usually on a sticker on the router, often 192.168.1.1 or 192.168.0.1.\n2. \
                         Look for \"Port forwarding\" (also \"Virtual server\" or \"NAT\").\n3. Add \
                         a rule: port {port}, kind UDP, to this computer's address {}.\n4. Give \
                         directory owners your internet address (search the web for \"what is my \
                         IP\") with :{port} behind it.\n\nA directory or a zone on this computer \
                         needs its own port opened too. Whoever has your internet address can tell \
                         roughly where you live.",
                        own_address()
                    ),
                );
            }
            Hit::Relay => self.change(|s| s.relay = !s.relay),
            Hit::Gmail => self.change_mail(|m| {
                m.server = GMAIL.0.into();
                m.port = GMAIL.1;
            }),
            Hit::NoMail => self.change_mail(|m| *m = Sender::default()),
            Hit::MailHelp => {
                self.ask = Some(Ask::Note {
                    title: "The password for sending emails".into(),
                    text: "Make a new Google account only for this (accounts.google.com). Its usual \
                           password doesn't work here; Google gives you another one:\n\n1. Sign in \
                           to the new account and open myaccount.google.com/security\n2. Turn on \
                           \"2-Step Verification\".\n3. Open \
                           myaccount.google.com/apppasswords\n4. Type a name, such as \"Pilots\", \
                           and press Create.\n5. Google shows 16 letters. Type them here as the \
                           password.\n\nGmail sends up to 500 emails a day. Outlook.com and Hotmail \
                           don't work: Microsoft doesn't allow it any more."
                        .into(),
                });
            }
            Hit::MailTest if self.testing.is_some() => {}
            Hit::MailTest => {
                let m = self.mail.clone();
                self.tested = None;
                self.testing = Some(std::thread::spawn(move || {
                    m.send(
                        &m.address,
                        "Subspace Eternal: it works",
                        "Your Pilot Database can send recovery codes.\n",
                    )
                }));
            }
            Hit::Yes => match self.ask.take() {
                Some(Ask::Firewall) => {
                    let _ = zones::hosted::write_whole(&self.told_file(), here().as_bytes());
                    self.start();
                }
                Some(Ask::Stop) => {
                    self.put_down();
                    self.page = Page::Database;
                }
                Some(Ask::Quit) => {
                    self.put_down();
                    self.done = true;
                }
                Some(Ask::Note { .. }) | None => {}
            },
            Hit::No => self.ask = None,
        }
    }

    fn value(&self, f: Field, now: String) -> Piece {
        match &self.typing {
            Some((t, field)) if *t == f => Piece {
                hit: Some(Hit::Type(f)),
                ..grey(match f {
                    Field::MailPassword => "*".repeat(field.text.len()),
                    _ => field.text.clone(),
                })
            },
            _ => text(now),
        }
    }

    fn database_page(&self) -> Vec<Line> {
        let label = |t: &str| Line::from(grey(format!("{t:<18}")));
        let (s, on) = (&self.settings, self.running.is_some());
        let mut out = vec![
            Line::from(grey(
                "It knows the pilots of all zones: their names, passwords (locked, nobody can read \
                 them) and squads. Directories point to it, and zones let a pilot in when it says so.",
            )),
            Line::default(),
            label("Status:").and(match on {
                true => bright("RUNNING"),
                false => bad("NOT RUNNING"),
            }),
            label("Its name:")
                .and(self.value(Field::Name, s.name.clone()))
                .end(button("[Change]", Hit::Type(Field::Name))),
        ];
        let port = if on { self.port() } else { s.port };
        let line = label("Port:").and(self.value(Field::Port, port.to_string()));
        let line = line.and(grey(format!("  (usually {DATABASE_PORT})")));
        out.push(match on {
            true => line,
            false => line.end(button("[Change]", Hit::Type(Field::Port))),
        });
        out.push(
            label("Behind a relay:")
                .and(text(if s.relay { "yes" } else { "no" }))
                .and(grey(
                    "  (yes, if others reach it through playit.gg or the like)",
                ))
                .end(button("[Change]", Hit::Relay)),
        );
        let mail = if self.mail.is_set() {
            text("on")
        } else {
            grey("off: who loses password and computers loses his pilot")
        };
        out.push(
            label("Recovery emails:")
                .and(mail)
                .end(button("[Change]", Hit::Go(Page::Emails))),
        );
        out.push(Line::default());
        if !on {
            out.push(Line::from(button("[Start the pilot database]", Hit::Start)));
            return out;
        }
        out.push(Line::from(button(
            "[Shut down the pilot database]",
            Hit::Stop,
        )));
        out.push(Line::default());
        if let Some(p) = &self.shown.pilots {
            out.push(label("Pilots:").and(text(p.pilots.to_string())));
            out.push(label("Online now:").and(text(p.online.to_string())));
            if let Some(t) = &p.trouble {
                out.push(Line::from(bad(t.clone())));
            }
        }
        out.extend([
            Line::default(),
            head("Its address, to be typed in Directory Database Host (page Pilots)"),
            Line::from(grey(format!("{:<26}", "On this computer:")))
                .and(text(format!("127.0.0.1:{port}"))),
            Line::from(grey(format!("{:<26}", "In your home:")))
                .and(text(format!("{}:{port}", own_address()))),
            Line::from(grey(format!("{:<26}", "From anywhere else:")))
                .and(text(format!("your internet address:{port}")))
                .end(button("[How?]", Hit::Router)),
            Line::default(),
            Line::from(grey(
                "Players' games connect to it, too. So if others are to play, give directories the \
                 address from anywhere else, and let the port through.",
            )),
        ]);
        out
    }

    fn emails_page(&self) -> Vec<Line> {
        let m = &self.mail;
        let label = |t: &str| Line::from(grey(format!("{t:<18}")));
        let change = |f| button("[Change]", Hit::Type(f));
        let port = if m.port == 0 {
            String::new()
        } else {
            m.port.to_string()
        };
        let stars = "*".repeat(m.password.len().min(16));
        let mut out = vec![
            Line::from(grey(
                "Who forgets his password and has lost his computers can get a code by email. This \
                 is the account it is sent from. Take one made only for this.",
            )),
            Line::default(),
            label("Send with:")
                .and(self.value(Field::MailServer, m.server.clone()))
                .end(button("[Gmail]", Hit::Gmail))
                .end(button("[Other...]", Hit::Type(Field::MailServer))),
            label("Port:")
                .and(self.value(Field::MailPort, port))
                .end(change(Field::MailPort)),
            label("Address:")
                .and(self.value(Field::MailAddress, m.address.clone()))
                .end(change(Field::MailAddress)),
            label("Password:")
                .and(self.value(Field::MailPassword, stars))
                .end(change(Field::MailPassword))
                .end(button("[How do I get this?]", Hit::MailHelp)),
            Line::default(),
        ];
        if !m.is_set() {
            out.push(label("Status:").and(grey("off: fill in all of it")));
            return out;
        }
        let trouble = self.shown.pilots.as_ref();
        let trouble = trouble.and_then(|p| p.mail_trouble.clone());
        let state = match (&self.tested, trouble) {
            _ if self.testing.is_some() => grey("sending a test..."),
            (Some(Err(e)), _) => bad(e.clone()),
            (Some(Ok(())), _) => bright("working: look into that mailbox"),
            (None, Some(e)) => bad(e),
            (None, None) => text("on (not tested)"),
        };
        out.push(label("Status:").and(state));
        out.push(Line::default());
        out.push(Line::from(button("[Send me a test email]", Hit::MailTest)));
        out.push(Line::from(button("[Turn off]", Hit::NoMail)));
        out
    }
}

impl Pages for App {
    type Hit = Hit;
    fn title(&self) -> &'static str {
        "Pilot Database"
    }
    fn tabs(&self) -> Vec<(&'static str, Hit, bool)> {
        let mut all = vec![("Database", Page::Database), ("Emails", Page::Emails)];
        if self.running.is_some() {
            all.push(("Log", Page::Log));
        }
        let all = all.into_iter();
        all.map(|(t, p)| (t, Hit::Go(p), p == self.page)).collect()
    }
    fn lines(&self) -> Vec<Line> {
        match self.page {
            Page::Emails => self.emails_page(),
            Page::Log if self.running.is_some() => (self.log.iter())
                .map(|l| Line::from(grey(l.clone())))
                .collect(),
            _ => self.database_page(),
        }
    }
    fn typing(&self) -> Option<Hit> {
        self.typing.as_ref().map(|t| Hit::Type(t.0))
    }
    fn question(&self) -> Option<Question<Hit>> {
        let yes_no = || vec![("[Yes]".to_owned(), Hit::Yes), ("[No]".to_owned(), Hit::No)];
        let away = "While it is off, pilots get only into zones they were in during the last 30 \
                    days, on the same computer. New pilots, squads and chat between zones wait.";
        let (title, text, answers) = match self.ask.as_ref()? {
            Ask::Note { title, text } => {
                (&title[..], text.clone(), vec![("[OK]".to_owned(), Hit::No)])
            }
            Ask::Firewall => (
                "Windows may ask you something now",
                "Windows asks once whether this program may use your network. Press \"Allow \
                 access\" (or \"Allow\"), or nobody can reach your pilot database. If it shows \
                 boxes for Private and Public networks, tick both."
                    .into(),
                vec![
                    ("[OK]".to_owned(), Hit::Yes),
                    ("[Cancel]".to_owned(), Hit::No),
                ],
            ),
            Ask::Stop => (
                "Shut down the pilot database?",
                format!("{away}\n\nShut it down?"),
                yes_no(),
            ),
            Ask::Quit => (
                "Close Pilot Database?",
                format!("The pilot database runs in this window and ends with it.\n\n{away}\n\nClose it?"),
                yes_no(),
            ),
        };
        Some(Question {
            title: title.to_owned(),
            text,
            answers,
        })
    }
    fn note(&self) -> Option<&str> {
        let n = self.note.as_ref()?;
        (n.1.elapsed().as_secs() < 8).then_some(&n.0)
    }
    fn follows(&self) -> bool {
        self.page == Page::Log
    }
    fn update(&mut self, i: Input) {
        self.update(i);
    }
    fn done(&self) -> bool {
        self.done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accounts::pilot::{make, Found, Talk};
    use std::time::Duration;

    fn app(name: &str) -> App {
        accounts::lock::light_work();
        let d = std::env::temp_dir().join(format!("sse-pilothost-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        App::new(d)
    }

    fn all_text(a: &App) -> String {
        let line = |l: &Line| -> String {
            let p = l.left.iter().chain(&l.right);
            p.map(|p| p.text.clone()).collect::<Vec<_>>().join(" ")
        };
        let q = a.question().map_or(String::new(), |q| q.text);
        a.lines().iter().map(line).collect::<Vec<_>>().join("\n") + &q
    }

    fn press(a: &mut App, h: Hit) {
        let there = match a.question() {
            Some(q) => q.answers.iter().any(|x| x.1 == h),
            None => {
                let on = |l: &Line| l.left.iter().chain(&l.right).any(|p| p.hit == Some(h));
                a.lines().iter().any(on) || a.tabs().iter().any(|t| t.1 == h)
            }
        };
        assert!(there, "{h:?} isn't there:\n{}", all_text(a));
        a.update(Input {
            press: Some(h),
            ..Default::default()
        });
    }

    fn write(a: &mut App, f: Field, t: &str) {
        press(a, Hit::Type(f));
        a.update(Input {
            back: 99,
            letters: t.chars().collect(),
            ..Default::default()
        });
        a.update(Input {
            enter: true,
            ..Default::default()
        });
    }

    fn start(a: &mut App) {
        press(a, Hit::Start);
        if a.ask == Some(Ask::Firewall) {
            press(a, Hit::Yes);
        }
        assert!(a.running.is_some(), "{}", all_text(a));
    }

    fn until(a: &mut App, t: &str) {
        let began = Instant::now();
        while !all_text(a).contains(t) {
            assert!(
                began.elapsed() < Duration::from_secs(15),
                "{t}: {}",
                all_text(a)
            );
            a.update(Input::default());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn talk(port: u16) -> Talk {
        let to = net::quic::Target::read("127.0.0.1", port).unwrap();
        match Talk::begin(Box::new(net::quic::connect(to, None).unwrap())) {
            Ok(Found::Here(t)) => t,
            _ => panic!("no database"),
        }
    }

    #[test]
    fn it_runs_and_says_its_address() {
        let mut a = app("runs");
        assert!(all_text(&a).contains("NOT RUNNING"));
        write(&mut a, Field::Port, "29410");
        start(&mut a);
        until(&mut a, "Pilots:");
        let t = all_text(&a);
        assert!(t.contains(&format!(":{}", a.port())), "{t}");
        assert!(talk(a.port()).tickets.is_some());
        press(&mut a, Hit::Router);
        assert!(all_text(&a).contains(&a.port().to_string()));
        press(&mut a, Hit::No);
        // Shutting it down and closing the window ask first.
        press(&mut a, Hit::Stop);
        press(&mut a, Hit::No);
        assert!(a.running.is_some());
        a.update(Input {
            close: true,
            ..Default::default()
        });
        assert!(!a.done());
        press(&mut a, Hit::Yes);
        assert!(a.done() && a.running.is_none());
    }

    #[test]
    fn settings_stay() {
        let mut a = app("stay");
        write(&mut a, Field::Port, "29420");
        write(&mut a, Field::Name, "The pilots");
        write(&mut a, Field::Port, "80");
        assert!(a.note().unwrap().contains("1024"));
        start(&mut a);
        let key = talk(a.port()).key;
        drop(a.running.take());
        let mut b = App::new(a.data.clone());
        assert_eq!(
            (b.settings.port, &b.settings.name[..]),
            (29420, "The pilots")
        );
        assert!(!b.settings.zones && b.settings.pilots.is_here());
        start(&mut b);
        assert!(talk(b.port()).key == key);
    }

    /// Whoever runs it has no business with who is in it (owner, 2026-12-31).
    #[test]
    fn it_shows_no_names() {
        let mut a = app("names");
        write(&mut a, Field::Port, "29430");
        start(&mut a);
        let mut t = talk(a.port());
        let pc = a.data.join("pc");
        let mut dave = make(
            &pc,
            &mut t,
            ("Davefirst", "seven red tigers", ""),
            "PC",
            None,
        )
        .unwrap();
        dave.ticket(&mut t, &[3; 32]).unwrap();
        press(&mut a, Hit::Go(Page::Log));
        until(&mut a, "new pilot");
        press(&mut a, Hit::Go(Page::Database));
        until(&mut a, "1");
        for p in [Page::Database, Page::Emails, Page::Log] {
            press(&mut a, Hit::Go(p));
            let t = all_text(&a);
            assert!(!t.contains("Davefirst"), "{t}");
            // (Nor where anybody is. Its own address is on the first page.)
            assert!(p == Page::Database || !t.contains("127.0.0.1"), "{t}");
        }
    }

    #[test]
    fn the_account_for_emails() {
        let mut a = app("emails");
        press(&mut a, Hit::Go(Page::Emails));
        press(&mut a, Hit::Gmail);
        write(&mut a, Field::MailAddress, "me@gmail.com");
        write(&mut a, Field::MailPassword, "abcd efgh");
        let t = all_text(&a);
        assert!(t.contains("*********") && !t.contains("abcd"));
        assert!(App::new(a.data.clone()).mail.is_set());
        press(&mut a, Hit::MailHelp);
        assert!(all_text(&a).contains("apppasswords"));
        press(&mut a, Hit::No);
        press(&mut a, Hit::NoMail);
        assert!(!App::new(a.data.clone()).mail.is_set());
    }

    #[test]
    fn everything_fits_and_can_be_pressed() {
        use look::panel::{count, frame, page, question, rows, under};
        use look::widgets::List;
        let mut a = app("fits");
        write(&mut a, Field::Port, "29440");
        start(&mut a);
        a.shown.pilots = Some(accounts::desk::Shown {
            pilots: 1_000_000,
            online: 10_000,
            trouble: Some("why ".repeat(60)),
            mail_trouble: Some("why ".repeat(60)),
            ..Default::default()
        });
        a.settings.name = "W".repeat(32);
        a.mail = Sender {
            server: "s".repeat(80),
            port: 465,
            address: "a".repeat(120),
            password: "p".repeat(80),
        };
        for size in [(800.0, 600.0), (1920.0, 1080.0)] {
            for p in [Page::Database, Page::Emails] {
                a.page = p;
                let mut list = List::default();
                for _ in 0..50 {
                    let f = frame(size);
                    for d in page(&a, &mut list, size) {
                        let r = d.rect;
                        assert!(r.x >= f.x && r.x + r.w <= f.x + f.w, "{d:?}");
                        let Some(h) = d.hit else { continue };
                        let c = r.center();
                        assert_eq!(under(&a, &mut list, size, (c.x, c.y)), Some(h));
                    }
                    list.wheel(3, count(&a, size), rows(size));
                }
            }
            for h in [Hit::Router, Hit::MailHelp, Hit::Stop, Hit::Relay] {
                a.press(h);
                if a.ask.is_none() {
                    continue;
                }
                let (f, all) = question(&a, size).unwrap();
                for d in all {
                    let r = d.rect;
                    assert!(r.y >= f.y && r.y + r.h <= f.y + f.h, "{d:?}");
                }
                a.ask = None;
            }
        }
    }
}
