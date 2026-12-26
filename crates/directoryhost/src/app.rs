//! What Directory Host shows and does, without drawing anything
//! ([`look::panel`] does).

use accounts::mail::{Sender, GMAIL};
use directory::{Pilots, Running, Settings, Shown};
use look::panel::{self, bad, bright, button, grey, head, text, Pages, Question};
use look::widgets::TextField;
use net::cert::Fingerprint;
use net::directory::{State, MAX_ADDRESS, MAX_NAME, PORT};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;
use zones::away::{self, Away, Kind, Made, System};
use zones::freeze_log::event;

type Line = panel::Line<Hit>;
type Piece = panel::Piece<Hit>;
type Input = panel::Input<Hit>;

/// Lines of the log kept to look at.
const LOG: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Directory,
    Zones,
    Pilots,
    Emails,
    Log,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Port,
    /// Another directory, whose pilots are ours.
    Database,
    /// Names that begin so.
    Look,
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
    /// Not on the list, or on it again.
    Hide(Fingerprint, bool),
    /// A pilot database of its own, or none.
    Database(bool),
    Gmail,
    MailHelp,
    MailTest,
    NoMail,
    /// A folder for a server; which kind of server.
    ServerVersion,
    For(System),
    /// Whose pilots count: those here (true) or the server's.
    Records(bool),
    /// It doesn't run on a server any more.
    Forget,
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
    NoPilots,
    /// Which kind of server?
    System,
    /// It ran here and there: whose pilots count?
    Records(System),
    Forget,
    /// It runs on a server: start it here?
    TwoPlaces,
}

pub struct App {
    data: PathBuf,
    page: Page,
    settings: Settings,
    running: Option<Running>,
    shown: Shown,
    mail: Sender,
    /// The words looked up now.
    look: String,
    /// A test email on its way.
    testing: Option<std::thread::JoinHandle<Result<(), String>>>,
    tested: Option<Result<(), String>>,
    typing: Option<(Field, TextField)>,
    pub ask: Option<Ask>,
    log: VecDeque<String>,
    /// A line under the page, and since when.
    note: Option<(String, Instant)>,
    done: bool,
    /// It runs on a server.
    away: Option<Away>,
    /// Server folders are made in here.
    servers: PathBuf,
    program: fn(System) -> Result<PathBuf, String>,
    show: fn(&std::path::Path),
}

fn many(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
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
        let settings = Settings::open(&data.join("directory"));
        App {
            mail: directory::mail_account(&data.join("directory")),
            look: String::new(),
            testing: None,
            tested: None,
            data,
            page: Page::Directory,
            settings,
            running: None,
            shown: Shown::default(),
            typing: None,
            ask: None,
            log: VecDeque::new(),
            note: None,
            done: false,
            away: None,
            servers: zones::bot_files::program_dir().join(away::SERVERS),
            program: System::find_program,
            show: away::show_folder,
        }
        .looked_up()
    }

    fn looked_up(self) -> App {
        App {
            away: Away::open(&self.dir()),
            ..self
        }
    }

    fn dir(&self) -> PathBuf {
        self.data.join("directory")
    }

    fn tell(&mut self, t: impl Into<String>) {
        self.note = Some((t.into(), Instant::now()));
    }

    /// Windows asks once for each program and folder.
    fn told_file(&self) -> PathBuf {
        self.data.join("directory-host.txt")
    }

    fn firewall_told(&self) -> bool {
        let at = std::fs::read_to_string(self.told_file()).unwrap_or_default();
        !cfg!(windows) || at.trim() == here()
    }

    /// One frame. (The directory runs on by itself however late this comes.)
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
                Some(h @ (Hit::Yes | Hit::No | Hit::For(_) | Hit::Records(_))) => self.press(h),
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
            self.page = Page::Directory;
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
                event(format_args!(
                    "test email: {}",
                    if r.is_ok() { "sent" } else { "failed" }
                ));
            }
            self.tested = r;
        }
        let Some(r) = &self.running else { return };
        self.shown = r.shown();
        if let Some(why) = r.take_failed() {
            self.settings = r.settings();
            self.ask = Some(Ask::Note {
                title: "The pilot database can't start".into(),
                text: why,
            });
        }
        for l in r.take_log() {
            event(format_args!("directory: {l}"));
            self.log.push_back(l);
        }
        let old = self.log.len().saturating_sub(LOG);
        self.log.drain(..old);
        if !r.alive() {
            event("ERROR the directory stopped by itself");
            self.put_down();
            self.ask = Some(Ask::Note {
                title: "The directory stopped".into(),
                text: "A part of it failed, so it was shut down. You can start it again. Please \
                       keep the newest file in the \"logs\" folder: it says what happened."
                    .into(),
            });
        }
    }

    /// Make the folder for a server. The directory here ends for it.
    fn make_server(&mut self, sys: System, mine: bool) {
        self.put_down();
        self.settings = Settings::open(&self.dir());
        let (dir, s) = (self.dir(), &self.settings);
        let made = (self.program)(sys).and_then(|program| {
            directory::prepare(&dir, s)?;
            let mut m = Made::new(Kind::Directory, "directory", &s.name, None)?;
            m.replace = mine;
            let at = away::make(&self.servers, sys, &program, &m, &dir, s.port)?;
            let away = Away {
                system: sys.name().into(),
                ..Away::default()
            };
            away.save(&dir)?;
            Ok((at, away))
        });
        let text = match made {
            Ok((at, away)) => {
                self.away = Some(away);
                (self.show)(&at);
                format!(
                    "It is here, and opens in a window now:\n\n{}\n\nCopy all of it to the server \
                     and start it there: \"START HERE.txt\" in it says how, step by step. The \
                     directory's address is the server's address then: tell the zone owners and \
                     players.\n\nIt holds this directory's own key{}, so give it to nobody.",
                    at.display(),
                    if self.mail.is_set() {
                        " and the password for sending emails"
                    } else {
                        ""
                    }
                )
            }
            Err(e) => {
                event(format_args!("ERROR no server folder: {e}"));
                e
            }
        };
        self.ask = Some(Ask::Note {
            title: "Create headless server version".into(),
            text,
        });
    }

    fn put_down(&mut self) {
        if let Some(r) = self.running.take() {
            self.settings = r.settings();
            drop(r);
            self.shown = Shown::default();
            event("the directory is shut down");
        }
    }

    fn start(&mut self) {
        // (Another window may have changed it meanwhile.)
        self.settings = Settings::open(&self.dir());
        self.log.clear();
        self.look.clear();
        match directory::start(&self.dir(), &self.settings) {
            Ok(r) => {
                event(format_args!("directory runs on port {}", r.port()));
                if r.port() != self.settings.port {
                    let (is, was) = (r.port(), self.settings.port);
                    self.tell(format!("Port {was} is in use: the directory took {is}."));
                }
                self.running = Some(r);
                // (From now on there are two sets of pilots.)
                let dir = self.dir();
                if let Some(a) = &mut self.away {
                    a.here = true;
                    if let Err(e) = a.save(&dir) {
                        event(format_args!("ERROR {e}"));
                    }
                }
            }
            Err(e) => {
                event(format_args!("ERROR the directory doesn't start: {e}"));
                self.ask = Some(Ask::Note {
                    title: "The directory can't start".into(),
                    text: e,
                });
            }
        }
    }

    /// Change what is kept, running or not.
    fn change(&mut self, f: impl FnOnce(&mut Settings)) {
        let done = match &self.running {
            Some(r) => r.change(f),
            None => {
                let mut s = Settings::open(&self.dir());
                f(&mut s);
                s.save(&self.dir())
            }
        };
        self.settings = match &self.running {
            Some(r) => r.settings(),
            None => Settings::open(&self.dir()),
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
            Field::Database => match net::quic::Target::read(f.text.trim(), PORT) {
                Ok(a) => self.change(|s| s.pilots = Pilots::At(a.text())),
                Err(e) => self.tell(e),
            },
            Field::Look => {
                self.look = f.text.trim().to_owned();
                if let Some(r) = &self.running {
                    r.look(&self.look);
                }
            }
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
            Field::Name if t.is_empty() => self.tell("A directory needs a name."),
            Field::Name => self.change(|s| s.name = t),
            Field::Port => match t.parse::<u16>().ok().filter(|p| *p >= 1024) {
                Some(p) => self.change(|s| s.port = p),
                None => self.tell(format!(
                    "A port is a number from 1024 to 65535. Usually {PORT}."
                )),
            },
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
        r.map_or(self.settings.port, |r| r.port())
    }

    pub fn press(&mut self, h: Hit) {
        match h {
            Hit::Go(p) => self.page = p,
            Hit::Type(f) => {
                let s = &self.settings;
                let field = match f {
                    Field::Name => TextField::new(&s.name, MAX_NAME),
                    Field::Port => TextField::new(&s.port.to_string(), 5),
                    Field::Database => match &s.pilots {
                        Pilots::At(a) => TextField::new(a, MAX_ADDRESS),
                        _ => TextField::new("", MAX_ADDRESS),
                    },
                    Field::Look => TextField::new("", 23),
                    Field::MailServer => TextField::new(&self.mail.server, 80),
                    Field::MailPort => TextField::new(&self.mail.port.to_string(), 5),
                    Field::MailAddress => TextField::new(&self.mail.address, 120),
                    // (What is there isn't shown.)
                    Field::MailPassword => TextField::new("", 80),
                };
                self.typing = Some((f, field));
            }
            Hit::Start if self.running.is_some() => {}
            Hit::Start if self.away.is_some() => self.ask = Some(Ask::TwoPlaces),
            Hit::Start if self.firewall_told() => self.start(),
            Hit::Start => self.ask = Some(Ask::Firewall),
            Hit::Stop => self.ask = Some(Ask::Stop),
            Hit::Router => {
                let port = self.port();
                self.ask = Some(Ask::Note {
                    title: "Letting others in from outside your home".into(),
                    text: format!(
                        "Your router keeps strangers out, so it must be told to let port {port} \
                         through to this computer:\n\n1. Open your router's page. Its address is \
                         usually on a sticker on the router, often 192.168.1.1 or 192.168.0.1.\n2. \
                         Look for \"Port forwarding\" (also \"Virtual server\" or \"NAT\").\n3. Add \
                         a rule: port {port}, kind UDP, to this computer's address {}.\n4. Give \
                         zone owners and players your internet address (search the web for \"what \
                         is my IP\"){}.\n\nZones on this computer or in your home need their own \
                         port opened too. Whoever has your internet address can tell roughly \
                         where you live, so give it only to people you trust.",
                        own_address(),
                        if port == PORT {
                            String::new()
                        } else {
                            format!(" with :{port} behind it")
                        }
                    ),
                });
            }
            Hit::Relay => {
                self.change(|s| s.relay = !s.relay);
                if self.settings.relay {
                    self.ask = Some(Ask::Note {
                        title: "Behind a relay".into(),
                        text: "A relay (such as playit.gg) hides your address, but it also hides \
                               from your directory where everybody comes from. So every zone here \
                               must have an \"Address players use\" (in Zone Host), also your own. \
                               Zones without one aren't listed."
                            .into(),
                    });
                }
            }
            Hit::Hide(z, hide) => self.change(|s| {
                s.hidden.retain(|h| *h != z);
                if hide {
                    s.hidden.push(z);
                }
            }),
            Hit::Database(true) => {
                self.change(|s| s.pilots = Pilots::Here);
                self.ask = Some(Ask::Note {
                    title: "Your pilot database".into(),
                    text: format!(
                        "Players can now make pilots here, and their names belong to them in every \
                         zone of your directory. Copy this folder to another disk now and then, \
                         and never give it to anybody: {}",
                        self.dir().join("pilots").display()
                    ),
                });
            }
            Hit::Database(false) => self.ask = Some(Ask::NoPilots),
            Hit::Gmail => self.change_mail(|m| {
                m.server = GMAIL.0.into();
                m.port = GMAIL.1;
            }),
            Hit::NoMail => {
                self.change_mail(|m| *m = Sender::default());
            }
            Hit::MailHelp => {
                self.ask = Some(Ask::Note {
                    title: "The password for sending emails".into(),
                    text: "Make a new Google account only for this (accounts.google.com). Its usual \
                           password doesn't work here; Google gives you another one:\n\n1. Sign in \
                           to the new account and open myaccount.google.com/security\n2. Turn on \
                           \"2-Step Verification\".\n3. Open \
                           myaccount.google.com/apppasswords\n4. Type a name, such as \"Directory\", \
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
                        "Your Directory Host can send recovery codes.\n",
                    )
                }));
            }
            Hit::ServerVersion => self.ask = Some(Ask::System),
            Hit::For(sys) => {
                if self.away.as_ref().is_some_and(|a| a.here) {
                    self.ask = Some(Ask::Records(sys));
                } else {
                    self.ask = None;
                    self.make_server(sys, false);
                }
            }
            Hit::Records(here) => {
                if let Some(Ask::Records(sys)) = self.ask.take() {
                    self.make_server(sys, here);
                }
            }
            Hit::Forget => self.ask = Some(Ask::Forget),
            Hit::Yes => match self.ask.take() {
                Some(Ask::System) => {}
                Some(Ask::TwoPlaces) if self.firewall_told() => self.start(),
                Some(Ask::TwoPlaces) => self.ask = Some(Ask::Firewall),
                Some(Ask::Records(_)) => {}
                Some(Ask::Forget) => match Away::clear(&self.dir()) {
                    Ok(()) => self.away = None,
                    Err(e) => self.tell(e),
                },
                Some(Ask::NoPilots) => self.change(|s| s.pilots = Pilots::Off),
                Some(Ask::Firewall) => {
                    let _ = zones::hosted::write_whole(&self.told_file(), here().as_bytes());
                    self.start();
                }
                Some(Ask::Stop) => {
                    self.put_down();
                    self.page = Page::Directory;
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

    /// Being typed, or as it is.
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

    fn directory_page(&self) -> Vec<Line> {
        let s = &self.settings;
        let mut out = vec![
            Line::from(grey(
                "A directory is a list of zones. Zone owners type its address in Zone Host, players \
                 in the game, and everybody finds each other. Anybody can run one.",
            )),
            Line::default(),
            Line::from(grey(format!("{:<18}", "Directory's name:")))
                .and(self.value(Field::Name, s.name.clone()))
                .end(button("[Change]", Hit::Type(Field::Name))),
        ];
        let on = self.running.is_some();
        let port = Line::from(grey(format!("{:<18}", "Port:")));
        let port = port.and(self.value(
            Field::Port,
            if on { self.port() } else { s.port }.to_string(),
        ));
        let port = port.and(grey(format!("  (usually {PORT})")));
        out.push(if on {
            port
        } else {
            port.end(button("[Change]", Hit::Type(Field::Port)))
        });
        let relay = if s.relay { "yes" } else { "no" };
        out.push(
            Line::from(grey(format!("{:<18}", "Behind a relay:")))
                .and(text(relay))
                .and(grey(
                    "  (yes, if others reach it through playit.gg or the like)",
                ))
                .end(button("[Change]", Hit::Relay)),
        );
        out.push(Line::default());
        let server = |label| Line::from(button(label, Hit::ServerVersion));
        if let Some(a) = self.away.as_ref().filter(|_| !on) {
            out.extend([
                head(format!("This directory runs on a server ({})", a.system)),
                Line::from(grey(
                    "What you change here counts there once you make the folder again and copy it \
                     over the old one. The pilots on the server stay.",
                )),
                server("[Create server version again...]"),
                Line::default(),
                Line::from(button("[Run it on this computer after all...]", Hit::Start)),
                Line::from(button("[It doesn't run there any more...]", Hit::Forget)),
            ]);
            return out;
        }
        if !on {
            out.push(Line::from(button("[Start the directory]", Hit::Start)));
            out.push(server("[Create headless server version...]"));
            return out;
        }
        out.push(Line::from(button("[Shut down the directory]", Hit::Stop)));
        out.push(server("[Create headless server version...]"));
        out.push(Line::default());
        let listed = self.shown.zones.iter().filter(|z| z.state.is_listed());
        let players: usize = listed.clone().map(|z| usize::from(z.card.players)).sum();
        out.push(
            Line::from(grey(format!("{:<18}", "Status:"))).and(bright(format!(
                "ONLINE   {}, {}   {} looking at the list",
                many(listed.count(), "zone"),
                many(players, "player"),
                many(self.shown.games, "game")
            ))),
        );
        let end = match self.port() {
            PORT => String::new(),
            p => format!(":{p}"),
        };
        out.extend([
            Line::default(),
            head("Its address, for zone owners (Zone Host) and players (Zones, Online Zones)"),
            Line::from(grey(format!("{:<26}", "On this computer:")))
                .and(text(format!("127.0.0.1{end}"))),
            Line::from(grey(format!("{:<26}", "In your home:")))
                .and(text(format!("{}{end}", own_address()))),
            Line::from(grey(format!("{:<26}", "From anywhere else:")))
                .and(text(format!("your internet address{end}")))
                .end(button("[How?]", Hit::Router)),
        ]);
        out
    }

    fn pilots_page(&self) -> Vec<Line> {
        let label = |t: &str| Line::from(grey(format!("{t:<18}")));
        let mut out = vec![
            Line::from(grey(
                "A pilot database gives names to their owners: with a pilot, a player has the same \
                 name and record in every zone of this directory, and nobody else can take it.",
            )),
            Line::default(),
        ];
        let other = "[Use another directory's...]";
        match &self.settings.pilots {
            Pilots::Off => out.extend([
                label("Pilot database:").and(text("off")),
                Line::default(),
                Line::from(button("[Keep pilots here]", Hit::Database(true))),
                Line::from(button(other, Hit::Type(Field::Database))),
            ]),
            Pilots::Here => out.push(
                label("Pilot database:")
                    .and(bright("here"))
                    .end(button("[Turn off]", Hit::Database(false))),
            ),
            Pilots::At(a) => out.push(
                label("Pilot database:")
                    .and(text(format!("of the directory at {a}")))
                    .end(button("[Change]", Hit::Type(Field::Database)))
                    .end(button("[Turn off]", Hit::Database(false))),
            ),
        }
        if self.typing.as_ref().is_some_and(|t| t.0 == Field::Database) {
            out.push(label("Its address:").and(self.value(Field::Database, String::new())));
        }
        if self.settings.pilots != Pilots::Here {
            return out;
        }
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
        let Some(p) = &self.shown.pilots else {
            out.push(Line::default());
            out.push(Line::from(grey("Start the directory to use it.")));
            return out;
        };
        out.push(label("Pilots:").and(text(p.pilots.to_string())));
        if let Some(t) = &p.trouble {
            out.push(Line::from(bad(format!(
                "{t} Nothing more is taken in until you make room and start the directory again."
            ))));
        }
        out.push(Line::default());
        out.push(
            label("Look up a name:")
                .and(self.value(Field::Look, self.look.clone()))
                .end(button("[Type...]", Hit::Type(Field::Look))),
        );
        if self.shown.names.is_empty() {
            out.push(Line::from(grey(if p.pilots == 0 {
                "  Nobody has made a pilot yet."
            } else {
                "  Nobody's name begins so."
            })));
        }
        let names = self.shown.names.iter();
        out.extend(names.map(|n| Line::from(text(format!("  {n}")))));
        if self.shown.names.len() >= 50 {
            out.push(Line::from(grey(
                "  ... and more. Type how the name begins.",
            )));
        }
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

    fn zones_page(&self) -> Vec<Line> {
        if self.shown.zones.is_empty() {
            return vec![Line::from(grey(
                "No zone yet. In Zone Host, press [Add a directory...] and type this directory's \
                 address.",
            ))];
        }
        let mut out = Vec::new();
        for z in &self.shown.zones {
            let c = &z.card;
            let line = Line::from(text(format!("{:<34}", c.name)));
            let state = match &z.state {
                _ if z.hidden => bad("hidden by you"),
                State::Listed | State::AtHome => bright("listed"),
                State::No(_) => bad("not listed"),
                _ => grey("being checked"),
            };
            let (label, hide) = if z.hidden {
                ("[Show]", false)
            } else {
                ("[Hide]", true)
            };
            out.push(
                line.and(state)
                    .end(button(label, Hit::Hide(z.fingerprint, hide))),
            );
            out.push(Line::from(grey(format!(
                "    {} of {}   {}   version {}   {}",
                c.players,
                many(c.most.into(), "player"),
                many(c.arenas.into(), "arena"),
                c.version,
                z.address
            ))));
            if !c.description.is_empty() {
                out.push(Line::from(grey(format!("    {}", c.description))));
            }
            if let State::No(why) = &z.state {
                out.push(Line::from(bad(format!("    {why}"))));
            }
            out.push(Line::default());
        }
        out
    }
}

impl Pages for App {
    type Hit = Hit;
    fn title(&self) -> &'static str {
        "Directory Host"
    }
    fn tabs(&self) -> Vec<(&'static str, Hit, bool)> {
        let mut all = vec![("Directory", Page::Directory)];
        if self.running.is_some() {
            all.push(("Zones", Page::Zones));
        }
        all.push(("Pilots", Page::Pilots));
        if self.settings.pilots == Pilots::Here {
            all.push(("Emails", Page::Emails));
        }
        if self.running.is_some() {
            all.push(("Log", Page::Log));
        }
        let all = all.into_iter();
        all.map(|(t, p)| (t, Hit::Go(p), p == self.page)).collect()
    }
    fn lines(&self) -> Vec<Line> {
        match self.page {
            Page::Zones if self.running.is_some() => self.zones_page(),
            Page::Pilots => self.pilots_page(),
            Page::Emails if self.settings.pilots == Pilots::Here => self.emails_page(),
            Page::Log if self.running.is_some() => (self.log.iter())
                .map(|l| Line::from(grey(l.clone())))
                .collect(),
            _ => self.directory_page(),
        }
    }
    fn typing(&self) -> Option<Hit> {
        self.typing.as_ref().map(|t| Hit::Type(t.0))
    }
    fn question(&self) -> Option<Question<Hit>> {
        let yes_no = || vec![("[Yes]".to_owned(), Hit::Yes), ("[No]".to_owned(), Hit::No)];
        let zones = many(self.shown.zones.len(), "zone");
        let (title, text, answers) = match self.ask.as_ref()? {
            Ask::Note { title, text } => {
                (&title[..], text.clone(), vec![("[OK]".to_owned(), Hit::No)])
            }
            Ask::Firewall => (
                "Windows may ask you something now",
                "Windows asks once whether this program may use your network. Press \"Allow \
                 access\" (or \"Allow\"), or no zone and no player can reach your directory. If it \
                 shows boxes for Private and Public networks, tick both."
                    .into(),
                vec![
                    ("[OK]".to_owned(), Hit::Yes),
                    ("[Cancel]".to_owned(), Hit::No),
                ],
            ),
            Ask::Stop => (
                "Shut down the directory?",
                format!(
                    "Nobody finds its zones in the list any more ({zones} now). The zones \
                     themselves run on. Shut it down?"
                ),
                yes_no(),
            ),
            Ask::System => (
                "Create headless server version",
                format!(
                    "This makes a folder with everything a server needs to run this directory \
                     without a window: your settings, its pilots, the account for emails, and a \
                     page with plain steps.{}\n\nWhich system does the server have? Rented ones \
                     mostly have Linux. For another PC of yours, take Windows.",
                    if self.running.is_some() {
                        " The directory on this computer is shut down for that: it runs in one place."
                    } else {
                        ""
                    }
                ),
                vec![
                    ("[Linux]".to_owned(), Hit::For(System::Linux)),
                    ("[Windows]".to_owned(), Hit::For(System::Windows)),
                    ("[Cancel]".to_owned(), Hit::No),
                ],
            ),
            Ask::Records(_) => (
                "Whose pilots count?",
                "This directory ran on this computer after it went to the server, so both have pilots \
                 of their own.\n\nWhich ones is it to go on with? If the server still has the \
                 others, they are put aside there (in \"data/old\"), not deleted."
                    .into(),
                vec![
                    ("[Those on this computer]".to_owned(), Hit::Records(true)),
                    ("[Those on the server]".to_owned(), Hit::Records(false)),
                    ("[Cancel]".to_owned(), Hit::No),
                ],
            ),
            Ask::Forget => (
                "Not on a server any more?",
                "Say yes only if the directory doesn't run on the server any more: its folder there \
                 is stopped or deleted. Then this computer is its only home again, with the pilots \
                 that are here.\n\nIs that so?"
                    .into(),
                yes_no(),
            ),
            Ask::TwoPlaces => (
                "Run it on this computer?",
                "This directory lives on your server. Pilots made there aren't known here, and two \
                 directories with the same pilots drift apart. To move it back, stop it on the \
                 server first and copy the server's folder \"data/directory\" over this \
                 computer's.\n\nRun it here anyway, with the pilots as they were when it went to \
                 the server?"
                    .into(),
                yes_no(),
            ),
            Ask::NoPilots => (
                "Turn off the pilot database?",
                "New pilots can't be made, and nobody can enter from another computer. Zones that \
                 know your pilots still let them in. Everything is kept, and you can turn it on \
                 again. Turn it off?"
                    .into(),
                yes_no(),
            ),
            Ask::Quit => (
                "Quit Directory Host?",
                format!("This also shuts down your directory ({zones} in it). Quit?"),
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
    use net::directory::Card;
    use server::listing::{Listed, Listing};
    use std::time::Duration;

    fn app(name: &str) -> App {
        let d = std::env::temp_dir().join(format!("sse-dirhost-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        App::new(d)
    }

    fn all_text(a: &App) -> String {
        let line = |l: &Line| -> String {
            let p = l.left.iter().chain(&l.right);
            p.map(|p| p.text.clone()).collect::<Vec<_>>().join(" ")
        };
        a.lines().iter().map(line).collect::<Vec<_>>().join("\n")
    }

    fn press(a: &mut App, h: Hit) {
        let q = a.question();
        let there = match &q {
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

    #[test]
    fn a_folder_for_a_server_is_made() {
        let mut a = app("server");
        a.servers = a.data.join("servers");
        a.show = |_| {};
        a.program = |_| Err("missing".into());
        press(&mut a, Hit::ServerVersion);
        press(&mut a, Hit::For(System::Linux));
        assert_eq!(a.question().unwrap().text, "missing");
        assert!(a.away.is_none());
        press(&mut a, Hit::No);
        a.program = |_| {
            let p = std::env::temp_dir().join("sse-directory-program");
            std::fs::write(&p, b"program").map_err(|e| e.to_string())?;
            Ok(p)
        };
        press(&mut a, Hit::ServerVersion);
        press(&mut a, Hit::For(System::Windows));
        assert!(a.servers.join("my-directory-windows/start.cmd").is_file());
        press(&mut a, Hit::No);
        // It is remembered; here it only starts if he insists.
        let mut a = App::new(a.data.clone());
        assert!(all_text(&a).contains("runs on a server (Windows)"));
        press(&mut a, Hit::Start);
        assert!(a.question().unwrap().text.contains("lives on your server"));
        press(&mut a, Hit::No);
        assert!(a.running.is_none());
    }

    #[test]
    fn it_runs_shows_its_zones_and_hides_one() {
        let mut a = app("runs");
        write(&mut a, Field::Name, "Dave's zones");
        write(&mut a, Field::Port, "80");
        assert!(a.note().unwrap().contains("1024"));
        write(&mut a, Field::Port, "49150");
        press(&mut a, Hit::Relay);
        assert!(a.question().unwrap().text.contains("must have"));
        press(&mut a, Hit::No);
        assert!(App::new(a.data.clone()).settings.relay);
        press(&mut a, Hit::Relay);
        assert!(a.ask.is_none() && !a.settings.relay);
        press(&mut a, Hit::Start);
        if a.ask == Some(Ask::Firewall) {
            press(&mut a, Hit::Yes);
        }
        assert!(a.running.is_some(), "{:?}", a.ask);
        press(&mut a, Hit::Go(Page::Zones));
        assert!(all_text(&a).contains("No zone yet"));
        // Another window can't take it, nor change it.
        let mut b = App::new(a.data.clone());
        assert_eq!(b.settings.name, "Dave's zones");
        b.start();
        assert!(b.question().unwrap().text.contains("already running"));
        b.ask = None;
        write(&mut b, Field::Name, "Mine");
        assert!(b.note().unwrap().contains("already running"));
        assert_eq!(b.settings.name, "Dave's zones");
        // A zone that can't be reached is shown, and why.
        let wanted = Listed {
            directories: vec![format!("127.0.0.1:{}", a.port())],
            address: "localhost:1025".into(),
            ..Default::default()
        };
        let card = Card {
            name: "Night".into(),
            ..Default::default()
        };
        let mut z = Listing::new((49155, [1; 32]), card, Box::new(|| 2), wanted);
        let began = Instant::now();
        while !all_text(&a).contains("doesn't answer") {
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "{}",
                all_text(&a)
            );
            z.tick((began.elapsed().as_millis() / 10) as u32);
            a.update(Input::default());
            std::thread::sleep(Duration::from_millis(5));
        }
        press(&mut a, Hit::Hide([1; 32], true));
        let until = |a: &mut App, t: &str| {
            let began = Instant::now();
            while !all_text(a).contains(t) {
                assert!(began.elapsed() < Duration::from_secs(5), "{}", all_text(a));
                a.update(Input::default());
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        until(&mut a, "hidden by you");
        press(&mut a, Hit::Go(Page::Log));
        assert!(all_text(&a).contains("Night"));
        // Closing asks; Enter alone does nothing.
        a.update(Input {
            close: true,
            ..Default::default()
        });
        a.update(Input {
            enter: true,
            ..Default::default()
        });
        assert!(a.question().unwrap().text.contains("1 zone in it") && !a.done);
        press(&mut a, Hit::Yes);
        assert!(a.done && a.running.is_none());
        let b = App::new(a.data.clone());
        assert_eq!((b.settings.hidden.len(), b.settings.port), (1, 49150));
    }

    fn talk(port: u16) -> Result<accounts::pilot::Found, String> {
        let to = net::quic::Target::read("127.0.0.1", port).unwrap();
        let l = net::quic::connect(to, None).unwrap();
        accounts::pilot::Talk::begin(Box::new(l), None)
    }

    #[test]
    fn it_keeps_pilots() {
        use accounts::pilot::{enter, make, Found};
        let mut a = app("pilots");
        write(&mut a, Field::Port, "49170");
        press(&mut a, Hit::Start);
        if a.ask == Some(Ask::Firewall) {
            press(&mut a, Hit::Yes);
        }
        let port = a.port();
        let e = talk(port).err().unwrap();
        assert_eq!(e, directory::list::NO_PILOTS);
        press(&mut a, Hit::Go(Page::Pilots));
        press(&mut a, Hit::Database(true));
        assert!(a.question().unwrap().text.contains("Copy this folder"));
        press(&mut a, Hit::No);
        let mut t = loop {
            match talk(port) {
                Ok(Found::Here(t)) => break t,
                Ok(_) => panic!(),
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        assert!(!t.mail);
        let who = ("Dave", "seven red tigers");
        let (home, other) = (a.data.join("home"), a.data.join("other"));
        make(&home, &mut t, (who.0, who.1, ""), "PC", None).unwrap();
        enter(&other, &mut t, who, "Laptop").unwrap();
        std::thread::sleep(Duration::from_millis(60));
        a.update(Input::default());
        write(&mut a, Field::Look, "da");
        let began = Instant::now();
        while !all_text(&a).contains("  Dave") {
            assert!(began.elapsed() < Duration::from_secs(5), "{}", all_text(&a));
            a.update(Input::default());
            std::thread::sleep(Duration::from_millis(5));
        }
        // An account for emails: never shown, never in the log.
        press(&mut a, Hit::Go(Page::Emails));
        press(&mut a, Hit::Gmail);
        write(&mut a, Field::MailAddress, "me@gmail.com");
        write(&mut a, Field::MailPassword, "abcd efgh");
        assert!(all_text(&a).contains("*********") && !all_text(&a).contains("abcd"));
        assert!(App::new(a.data.clone()).mail.is_set());
        press(&mut a, Hit::MailHelp);
        assert!(a.question().unwrap().text.contains("apppasswords"));
        press(&mut a, Hit::No);
        press(&mut a, Hit::NoMail);
        assert!(!App::new(a.data.clone()).mail.is_set());
        // Off asks first; then another directory's.
        press(&mut a, Hit::Go(Page::Pilots));
        press(&mut a, Hit::Database(false));
        press(&mut a, Hit::Yes);
        assert_eq!(a.settings.pilots, Pilots::Off);
        write(&mut a, Field::Database, "dir.example.com");
        let began = Instant::now();
        loop {
            match talk(port) {
                Ok(Found::Elsewhere(at)) => {
                    assert_eq!(at, "dir.example.com:7700");
                    break;
                }
                _ => assert!(began.elapsed() < Duration::from_secs(5)),
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        a.update(Input::default());
        let log = a.log.iter().cloned().collect::<Vec<_>>().join("\n");
        assert!(log.contains("new pilot \"Dave\""), "{log}");
        assert!(!log.contains("abcd") && !log.contains("gmail"));
        let s = Settings::open(&a.dir());
        assert_eq!(s.pilots, Pilots::At("dir.example.com:7700".into()));
    }

    #[test]
    fn everything_fits_and_can_be_pressed() {
        use look::panel::{count, frame, page, rows, under};
        use look::widgets::List;
        let mut a = app("fits");
        a.settings.port = 49160;
        a.settings.save(&a.dir()).unwrap();
        a.start();
        a.shown.zones = (0..40u8)
            .map(|i| directory::list::Info {
                card: Card {
                    name: "W".repeat(32),
                    description: "word ".repeat(40),
                    ..Default::default()
                },
                fingerprint: [i; 32],
                state: State::No("why ".repeat(60)),
                address: "x".repeat(120),
                hidden: i % 2 == 0,
            })
            .collect();
        for size in [(800.0, 600.0), (1920.0, 1080.0)] {
            a.settings.pilots = Pilots::Here;
            a.mail.server = "s".repeat(80);
            a.shown.names = vec!["W".repeat(23); 50];
            a.shown.pilots = Some(accounts::desk::Shown::default());
            for p in [Page::Directory, Page::Zones, Page::Pilots, Page::Emails] {
                a.page = p;
                let mut list = List::default();
                let mut hides = std::collections::BTreeSet::new();
                for _ in 0..200 {
                    let f = frame(size);
                    for d in page(&a, &mut list, size) {
                        let r = d.rect;
                        assert!(r.x >= f.x && r.x + r.w <= f.x + f.w, "{d:?}");
                        let Some(h) = d.hit else { continue };
                        let c = r.center();
                        assert_eq!(under(&a, &mut list, size, (c.x, c.y)), Some(h));
                        if let Hit::Hide(z, _) = h {
                            hides.insert(z);
                        }
                    }
                    list.wheel(3, count(&a, size), rows(size));
                }
                assert_eq!(hides.len(), if p == Page::Zones { 40 } else { 0 });
            }
        }
    }
}
