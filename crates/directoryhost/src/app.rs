//! What Directory Database Host shows and does, without drawing anything
//! ([`look::panel`] does).

use accounts::desk::cluster::{self, Bad, InLine};
use accounts::desk::{Linked, Order};
use accounts::mail::{Sender, GMAIL};
use directory::{lost, Pilots, Running, Settings, Shown, DATABASE_PORT, MOST_LINKS};
use look::panel::{self, bad, bright, button, grey, head, text, Pages, Question};
use look::widgets::TextField;
use net::directory::{State, MAX_ADDRESS, MAX_NAME, PORT};
use net::player::Id;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;
use zones::away::{self, Away, Kind, Made, System};
use zones::freeze_log::event;

type Line = panel::Line<Hit>;
/// Groups of pilots at a directory, and its address.
type Asked = Result<(Vec<Id>, String), String>;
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
    /// A pilot database, whose pilots are ours.
    Database,
    /// Another directory, to have the same pilots.
    Link,
    /// Where others reach this one.
    Address,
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
    /// The one question is answered.
    Connect,
    Advanced(bool),
    Start,
    Stop,
    Router,
    Relay,
    /// A pilot database of its own, or none.
    Database(bool),
    /// Go on with a copy.
    Lost,
    /// Not with that directory any more.
    Unlink(usize),
    /// This folder was copied from the other's.
    IsCopy,
    Anew,
    /// Of the buttons for tests.
    Lead,
    Next,
    Times(bool),
    PowerCut,
    GoneForGood,
    Catastrophe,
    /// Dated copies; and take that one.
    Copies,
    Back(usize),
    AboutLinks,
    /// Our pilots and those there: all together, or ours aside.
    Join(bool),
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
    /// New pilots, apart from all others?
    NewPilots,
    Anew,
    Catastrophe,
    /// Of these days.
    Copies(Vec<String>),
    Back(String),
    /// The directory there has other pilots than ours.
    Link(String),
    /// The directory there is in another network: go over to it?
    Over(String),
    Unlink(String),
    IsCopy,
    /// Go on with this copy.
    Lost(lost::Copy),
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
    /// All pages and buttons, not only what every owner needs.
    advanced: bool,
    /// The address typed last, at the one question.
    address: String,
    /// He was asked already whether to go over to that one's network.
    refused: Option<String>,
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
    /// Asking a directory which pilots it has.
    asking: Option<std::thread::JoinHandle<Asked>>,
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

/// "5 min", "3 h", "2 days"
fn ago(t: u64) -> String {
    match t {
        0..=7199 => format!("{} min", t / 60),
        7200..=172_799 => format!("{} h", t / 3600),
        _ => format!("{} days", t / 86_400),
    }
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
            advanced: false,
            address: settings.links.first().cloned().unwrap_or_default(),
            settings,
            refused: None,
            running: None,
            shown: Shown::default(),
            typing: None,
            asking: None,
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
                Some(
                    h @ (Hit::Yes
                    | Hit::No
                    | Hit::For(_)
                    | Hit::Records(_)
                    | Hit::Join(_)
                    | Hit::Back(_)),
                ) => self.press(h),
                _ if i.esc || i.enter && note => self.press(Hit::No),
                _ if i.enter && firewall => self.press(Hit::Yes),
                _ => {}
            }
            return;
        }
        if self.asks_address() && self.typing.is_none() && self.asking.is_none() {
            self.typing = Some((Field::Link, TextField::new(&self.address, MAX_ADDRESS)));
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
            // Pressing something else takes what was typed. (The one question has a
            // button of its own.)
            if self.asks_address() && h != Hit::Connect {
                self.typing = None;
            } else {
                self.typed();
            }
            self.press(h);
        }
    }

    /// It doesn't run: only one question is asked, the first time and every other time.
    fn asks_address(&self) -> bool {
        let at = matches!(self.settings.pilots, Pilots::At(_));
        !self.advanced && !at && self.away.is_none() && self.running.is_none()
    }

    /// The directory our owner pointed to is in another network than this one: it was begun
    /// anew, say. We don't go over by ourselves.
    fn ask_over(&mut self) {
        let Some(p) = self.shown.pilots.as_ref().filter(|_| self.ask.is_none()) else {
            return;
        };
        if p.links.iter().any(|l| l.linked != Linked::No) {
            return;
        }
        let other = |l: &&accounts::desk::LinkShown| l.typed && l.why == cluster::OTHER;
        let at = p.links.iter().find(other).map(|l| l.address.clone());
        if at.is_some() && at != self.refused {
            self.refused.clone_from(&at);
            self.ask = at.map(Ask::Over);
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
        if self.asking.as_ref().is_some_and(|t| t.is_finished()) {
            let r = self.asking.take().map(|t| t.join());
            match r {
                Some(Ok(Ok((marks, at)))) => {
                    let own = directory::own_mark(&self.dir());
                    let apart = own.is_some_and(|o| o.is_none_or(|m| !marks.contains(&m)));
                    let any = self.shown.pilots.as_ref().is_none_or(|p| p.pilots > 0);
                    if apart && any {
                        self.ask = Some(Ask::Link(at));
                    } else {
                        self.link(at, false);
                    }
                }
                Some(Ok(Err(e))) => {
                    self.ask = Some(Ask::Note {
                        title: "Not added".into(),
                        text: e,
                    });
                }
                _ => self.tell("It failed."),
            }
        }
        let Some(r) = &self.running else { return };
        self.shown = r.shown();
        let failed = r.take_failed();
        let said = r.take_log();
        let alive = r.alive();
        if let Some(why) = failed {
            self.settings = r.settings();
            self.ask = Some(Ask::Note {
                title: "The pilot database".into(),
                text: why,
            });
        }
        for l in said {
            event(format_args!("directory: {l}"));
            self.log.push_back(l);
        }
        let old = self.log.len().saturating_sub(LOG);
        self.log.drain(..old);
        self.ask_over();
        if !alive {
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
            Field::Database if f.text.trim().is_empty() => {}
            Field::Database => match net::quic::Target::read(f.text.trim(), DATABASE_PORT) {
                Ok(a) => self.change(|s| s.pilots = Pilots::At(a.text())),
                Err(e) => self.tell(e),
            },
            Field::Link => {
                let at = f.text.trim().to_owned();
                self.address.clone_from(&at);
                if at.is_empty() {
                    self.tell("Type the address of a directory first.");
                } else if let Err(e) = net::quic::Target::read(&at, PORT) {
                    self.tell(e);
                } else if self.asks_address() && self.is_known(&at) {
                    // (As before: nothing to be asked.)
                    self.press(Hit::Start);
                } else if self.advanced && self.settings.links.len() >= MOST_LINKS {
                    self.tell(format!("{MOST_LINKS} addresses at most."));
                } else if self.asking.is_none() {
                    self.tell("Asking that directory...");
                    self.asking = Some(std::thread::spawn(move || directory::marks_at(&at)));
                }
            }
            Field::Address => match f.text.trim() {
                "" => self.change(|s| s.address.clear()),
                t => match net::quic::Target::read(t, self.port()) {
                    Ok(a) => self.change(|s| s.address = a.text()),
                    Err(e) => self.tell(e),
                },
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

    /// The other directory, as it was the last time.
    fn is_known(&self, at: &str) -> bool {
        let at = net::quic::Target::read(at, PORT).map(|a| a.text());
        self.settings.pilots.is_here() && at.is_ok_and(|a| self.settings.links.contains(&a))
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
            Hit::Go(p) => {
                self.page = p;
                self.advanced |= p != Page::Directory;
            }
            Hit::Connect => {}
            Hit::Advanced(on) => (self.advanced, self.page) = (on, Page::Directory),
            Hit::Type(f) => {
                let s = &self.settings;
                let field = match f {
                    Field::Name => TextField::new(&s.name, MAX_NAME),
                    Field::Port => TextField::new(&s.port.to_string(), 5),
                    Field::Database => match &s.pilots {
                        Pilots::At(a) => TextField::new(a, MAX_ADDRESS),
                        _ => TextField::new("", MAX_ADDRESS),
                    },
                    Field::Link => TextField::new("", MAX_ADDRESS),
                    Field::Address => TextField::new(&s.address, MAX_ADDRESS),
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
            Hit::Lost => {
                self.ask = Some(match lost::copies(&self.data).into_iter().next() {
                    Some(c) => Ask::Lost(c),
                    None => Ask::Note {
                        title: "No copy here".into(),
                        text: "This computer has no copy of the pilots. Zone Host keeps one for every zone: start \
                               Directory Database Host on a computer where a zone ran."
                            .into(),
                    },
                });
            }
            Hit::Unlink(i) => {
                let at = self.settings.links.get(i).cloned();
                self.ask = at.map(Ask::Unlink);
            }
            Hit::Join(together) => {
                if let Some(Ask::Link(at)) = self.ask.take() {
                    self.link(at, !together);
                }
            }
            Hit::IsCopy => self.ask = Some(Ask::IsCopy),
            Hit::AboutLinks => {
                self.ask = Some(Ask::Note {
                    title: "Other directories".into(),
                    text: format!(
                        "Directories that know each other have the same pilots, always. Whoever is \
                         new at one is known at the others within seconds, and if one is gone, \
                         players and zones go on with the others.\n\nOnly one side has to type the \
                         other's address, once. Nobody has to allow it. It also works if this \
                         computer can't be reached from outside, as long as the other one \
                         can.\n\nThis directory's address in your home is {}. From outside it is \
                         your internet address.\n\nNot copied: email addresses, and private \
                         messages that wait.",
                        own_address()
                    ),
                });
            }
            Hit::Database(true) if directory::own_mark(&self.dir()).is_none() => {
                self.ask = Some(Ask::NewPilots);
            }
            Hit::Database(true) => {
                self.change(|s| s.pilots = Pilots::Here);
            }
            Hit::Anew => self.ask = Some(Ask::Anew),
            Hit::Copies => {
                let all = directory::copies::all(&self.dir());
                self.ask = Some(match all.is_empty() {
                    false => Ask::Copies(all),
                    true => Ask::Note {
                        title: "Copies of the pilots".into(),
                        text: "There is none yet: the first one is made when this directory ran for a few \
                               minutes, then one a day."
                            .into(),
                    },
                });
            }
            Hit::Back(i) => {
                if let Some(Ask::Copies(all)) = self.ask.take() {
                    self.ask = all.get(i).cloned().map(Ask::Back);
                }
            }
            Hit::Lead => self.order(Order::Lead),
            Hit::Next => self.order(Order::Next),
            Hit::Times(short) => {
                for o in match short {
                    true => directory::SHORT_TIMES,
                    false => directory::REAL_TIMES,
                } {
                    self.order(o);
                }
            }
            Hit::PowerCut => {
                self.order(directory::POWER_CUT);
                self.tell("The first directory plays dead for 2 minutes.");
            }
            Hit::GoneForGood => {
                self.order(directory::GONE_FOR_GOOD);
                self.tell("The first directory plays dead for 6 minutes.");
            }
            Hit::Catastrophe => self.ask = Some(Ask::Catastrophe),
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
                        "Your Directory Database Host can send recovery codes.\n",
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
                Some(Ask::NewPilots) => {
                    self.change(|s| (s.pilots, s.begin) = (Pilots::Here, true));
                    self.ask = Some(Ask::Note {
                        title: "Your test network".into(),
                        text: format!(
                            "Players can now make pilots here, and their names belong to them in \
                             every zone of this network.\n\nPoint a second directory to this one, \
                             on another computer: then nothing is lost if one of them is. Never \
                             give this folder to anybody: {}",
                            self.dir().join("pilots").display()
                        ),
                    });
                }
                Some(Ask::Link(at)) => self.link(at, false),
                Some(Ask::Over(at)) => {
                    // (The others we knew are of the old network.)
                    self.change(|s| s.links.clear());
                    self.link(at, true);
                }
                Some(Ask::Anew) => {
                    if let Some(r) = &self.running {
                        r.begin_anew();
                        event("directory: a new test network, as the owner wants");
                    }
                }
                Some(Ask::Catastrophe) => {
                    self.order(Order::Lose);
                    self.tell("The first directory loses all it has.");
                }
                Some(Ask::Back(day)) => {
                    if let Some(r) = &self.running {
                        event(format_args!("directory: back to the pilots of {day}"));
                        r.go_back(&day);
                    }
                }
                Some(Ask::Copies(_)) => {}
                Some(Ask::IsCopy) => {
                    if let Some(r) = &self.running {
                        r.is_the_copy();
                        self.tell("It is a directory of its own now, with the same pilots.");
                    }
                }
                Some(Ask::Unlink(at)) => self.change(|s| s.links.retain(|l| *l != at)),
                Some(Ask::Lost(c)) => self.carry_on(&c),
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

    /// The same pilots as there from now on. `aside`: ours don't count any
    /// more.
    fn link(&mut self, at: String, aside: bool) {
        let run = self.running.is_some();
        let (new, simple) = (self.asks_address(), !self.advanced);
        (self.address, self.refused) = (at.clone(), None);
        if aside {
            self.put_down();
            if let Err(e) = directory::put_aside(&self.dir()) {
                return self.tell(e);
            }
        }
        event("directory: it is linked with another one");
        self.change(|s| {
            s.pilots = Pilots::Here;
            if simple {
                s.links.clear();
            }
            if !s.links.contains(&at) {
                s.links.push(at);
            }
        });
        if aside && run {
            self.start();
        }
        self.page = match self.advanced {
            true => Page::Pilots,
            false => Page::Directory,
        };
        // (There is nothing else to do.)
        if new && !run {
            self.press(Hit::Start);
        }
    }

    fn carry_on(&mut self, c: &lost::Copy) {
        let run = self.running.is_some();
        self.put_down();
        let dir = self.dir();
        let done = match directory::own_mark(&dir) {
            Some(_) => directory::put_aside(&dir),
            None => Ok(()),
        };
        match done.and_then(|()| lost::carry_on(&dir, c)) {
            Ok(()) => {
                event("directory: it goes on with lost pilots");
                self.change(|s| s.pilots = Pilots::Here);
            }
            Err(e) => {
                event(format_args!("ERROR it can't go on with lost pilots: {e}"));
                self.tell(e);
            }
        }
        if run {
            self.start();
        }
        self.page = Page::Pilots;
    }

    /// (Test networks only.)
    fn order(&mut self, o: Order) {
        if let Some(r) = &self.running {
            event(format_args!("directory: its owner wants {o:?}"));
            r.order(o);
        }
    }

    /// The network it belongs to, and the line of its directories.
    fn network(&self, p: &accounts::desk::Shown) -> Vec<Line> {
        let label = |t: &str| Line::from(grey(format!("{t:<18}")));
        let Some(n) = &p.network else {
            let t = "none yet: it waits for the other directory";
            return vec![label("Network:").and(bad(t))];
        };
        let kind = if n.test {
            "test network"
        } else {
            "the network"
        };
        let mut out = vec![label("Network:").and(text(format!("{kind} {}", n.short)))];
        let health = n.health.text();
        out.push(label("Safety:").and(match n.health.is_good() {
            true => bright(health),
            false => bad(health),
        }));
        let (who, more) = n.who_leads();
        let who = label("Leads:").and(match more {
            None => bright(who),
            _ => bad(who),
        });
        let (here, first) = (n.line.iter().any(|m| m.here), n.line.first());
        let first = first.is_some_and(|m| m.here);
        out.push(who);
        out.extend(more.map(|t| Line::from(bad(format!("  {t}")))));
        if self.advanced {
            let of = |s: u32| cluster::how_long(s.into());
            let t = format!(
                "the next stands in after {}, and leads for good after {}",
                of(n.wait),
                of(n.stay + cluster::SLACK as u32)
            );
            out.push(label("If it is gone:").and(text(t)));
        }
        if let Some(t) = n.dead {
            out.push(
                label("A test:").and(bad(format!("this one plays dead for {t} seconds more"))),
            );
        }
        for (i, m) in n.line.iter().enumerate() {
            let name = format!("  {:>2}. {:<32} ", i + 1, m.name);
            out.push(Line::from(text(name)).and(match (m.bad, m.here, m.there) {
                (Some(b), ..) => bad(b.text()),
                (_, true, _) => grey("this one"),
                (_, _, true) => bright("there"),
                _ => bad("not there"),
            }));
        }
        let dropped = |m: &InLine| m.here && m.bad == Some(Bad::TwoFaced);
        if n.line.iter().any(dropped) {
            out.push(Line::from(bad(
                "  The others don't take this directory any more: two different papers have its signature.",
            )));
            out.push(
                Line::from(grey("  Was its folder copied to a second computer?  "))
                    .and(button("[Begin again as a new directory]", Hit::IsCopy)),
            );
        }
        if !here {
            out.push(Line::from(grey(
                "  This one gets its place in the line as soon as the first one is reached.",
            )));
        }
        if self.advanced && n.test {
            out.push(Line::default());
            out.push(head("Only for testing (a real network has none of these)"));
            if here && !first {
                out.push(Line::from(button("[Let this one lead]", Hit::Lead)));
            }
            if first && n.line.len() > 1 {
                out.push(Line::from(button("[Let the next one lead]", Hit::Next)));
            }
            if here {
                let short = n.stay == accounts::network::SHORTEST_STAY;
                let line = |b: &str, h, t: &str| {
                    Line::from(button(format!("[{b}]"), h)).and(grey(format!("  {t}")))
                };
                out.push(match short {
                    false => line(
                        "Short times",
                        Hit::Times(true),
                        "1 minute and 3 minutes, to watch it",
                    ),
                    true => line(
                        "Real times",
                        Hit::Times(false),
                        "15 minutes and 7 days again",
                    ),
                });
                out.push(line(
                    "Power cut",
                    Hit::PowerCut,
                    "the first one plays dead for 2 minutes and keeps its place",
                ));
                out.push(match short {
                    true => line(
                        "Gone for good",
                        Hit::GoneForGood,
                        "it plays dead for 6 minutes; the next one leads then",
                    ),
                    false => Line::from(grey("Gone for good: press [Short times] first")),
                });
                out.push(line(
                    "Catastrophe...",
                    Hit::Catastrophe,
                    "the first one loses all its data",
                ));
            }
            out.push(Line::from(button(
                "[Throw this test network away...]",
                Hit::Anew,
            )));
        }
        out
    }

    /// Other directories with the same pilots.
    fn links(&self, p: &accounts::desk::Shown) -> Vec<Line> {
        let label = |t: &str| Line::from(grey(format!("{t:<18}")));
        let mut out = vec![
            Line::default(),
            Line::from(head("Other directories with the same pilots"))
                .end(button("[What is that?]", Hit::AboutLinks)),
        ];
        for l in &p.links {
            let state = match (l.linked, l.same) {
                (Linked::Same, _) => bright("the same pilots"),
                (Linked::Busy, _) => text("catching up..."),
                (Linked::But(n), _) => bright(accounts::desk::but(n)),
                (Linked::No, Some(t)) => bad(format!("away; the same {} ago", ago(t))),
                (Linked::No, None) => bad("not reached yet"),
            };
            let at = match &l.address[..] {
                "" => "(it calls this one)",
                a => a,
            };
            let line = Line::from(text(format!("  {at}  "))).and(state);
            let i = self.settings.links.iter().position(|x| *x == l.address);
            out.push(match i.filter(|_| l.typed) {
                Some(i) => line.end(button("[Remove]", Hit::Unlink(i))),
                None => line,
            });
            if let Some(part) = l.part.filter(|_| l.linked == Linked::Busy) {
                out.push(Line::from(text("    ")).and(panel::bar(f32::from(part) / 100.0)));
            }
            let more = match (l.linked, &l.name[..], &l.why[..]) {
                (Linked::No, _, why) if !why.is_empty() => bad(format!("    {why}")),
                (_, "", _) => continue,
                (_, name, _) => grey(format!("    \"{name}\"")),
            };
            out.push(Line::from(more));
        }
        if let Some((n, all)) = p.ready {
            let now = accounts::lock::work_so_far().unwrap_or(0.0);
            out.push(Line::from(grey(format!(
                "  Pilots of the older version made ready for other directories: {n} of {all}"
            ))));
            out.push(Line::from(text("  ")).and(panel::bar((n as f32 + now) / all as f32)));
        }
        if p.copied {
            out.push(Line::from(bad(
                "  Another directory runs with a copy of this folder. One of the two has to change:",
            )));
            out.push(Line::from(text("  ")).and(button("[This is the copy]", Hit::IsCopy)));
        }
        if p.links.is_empty() {
            let known = p.network.as_ref().is_some_and(|n| n.line.len() > 1);
            out.push(Line::from(grey(match known {
                true => "  None is reached now.",
                false => "  None yet. With a second one, nothing stops when one of them is gone.",
            })));
        }
        match &self.typing {
            Some((Field::Link, _)) => {
                out.push(label("  Its address:").and(self.value(Field::Link, String::new())));
            }
            _ => out.push(Line::from(button(
                "[Add another directory...]",
                Hit::Type(Field::Link),
            ))),
        }
        out.push(Line::default());
        let address = match (&self.typing, &self.settings.address[..]) {
            (Some((Field::Address, _)), _) => self.value(Field::Address, String::new()),
            (_, "") => grey("as others see it"),
            (_, a) => text(a),
        };
        out.push(
            label("Its address:")
                .and(address)
                .end(button("[Change]", Hit::Type(Field::Address))),
        );
        out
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

    /// The one question.
    fn first_page(&self) -> Vec<Line> {
        let set_up = self.settings.pilots.is_here();
        let mut out = Vec::new();
        if set_up {
            let label = |t: &str| Line::from(grey(format!("{t:<18}")));
            out.extend([
                label("Status:").and(bad("NOT RUNNING")),
                label("Its name:")
                    .and(self.value(Field::Name, self.settings.name.clone()))
                    .end(button("[Change]", Hit::Type(Field::Name))),
                Line::default(),
            ]);
        }
        out.extend([
            head("Is there a pilot database? Then this directory only lists zones:"),
            Line::default(),
            match &self.typing {
                Some((Field::Database, _)) => {
                    Line::from(grey("  Address:  ")).and(self.value(Field::Database, String::new()))
                }
                _ => Line::from(button(
                    "[Use a pilot database, at this address...]",
                    Hit::Type(Field::Database),
                )),
            },
            Line::from(grey(
                "  It looks like 203.0.113.7:7701. The window of Pilot Database says it.",
            )),
            Line::default(),
            head("Or, as until now, without one:"),
            Line::default(),
            Line::from(grey(
                "This program keeps a safe copy of all pilots, together with the other directories of the \
                 network. If one of them is gone, the others go on.",
            )),
            Line::default(),
            head("What is the address of any directory in the network?"),
            Line::default(),
        ]);
        out.push(match self.asking {
            Some(_) => Line::from(text(format!("  Asking {}...", self.address))),
            None if set_up && !matches!(self.typing, Some((Field::Link, _)) | None) => {
                Line::from(grey(format!("  Address:  {}", self.address)))
            }
            None => Line::from(grey("  Address:  "))
                .and(self.value(Field::Link, self.address.clone()))
                .end(button("[Connect]", Hit::Connect)),
        });
        out.extend([
            Line::default(),
            Line::from(grey(
                "It looks like 203.0.113.7:7700. Whoever runs a directory can tell you his. Everything \
                 else goes by itself.",
            )),
            Line::default(),
        ]);
        if set_up && self.settings.links.is_empty() {
            out.push(Line::from(button("[Start without an address]", Hit::Start)));
            out.push(Line::from(grey(
                "  If this is the first one, and the others call it.",
            )));
        }
        out.extend([
            Line::default(),
            Line::from(button("[Advanced...]", Hit::Advanced(true))),
            Line::from(grey(
                "  For testing, for servers without a screen, and for emergencies.",
            )),
        ]);
        out
    }

    /// What every owner needs.
    fn simple_page(&self) -> Vec<Line> {
        let label = |t: &str| Line::from(grey(format!("{t:<18}")));
        let on = self.running.is_some();
        let mut out = vec![
            label("Status:").and(match on {
                true => bright("RUNNING"),
                false => bad("NOT RUNNING"),
            }),
            label("Its name:")
                .and(self.value(Field::Name, self.settings.name.clone()))
                .end(button("[Change]", Hit::Type(Field::Name))),
        ];
        if let Some(p) = &self.shown.pilots {
            out.push(label("Pilots:").and(text(p.pilots.to_string())));
            let to = match (&self.asking, self.settings.links.first()) {
                (Some(_), _) => text(format!("asking {}...", self.address)),
                (_, Some(a)) => text(a.clone()),
                _ => grey("no address typed; others may call it"),
            };
            out.push(
                label("Backs up with:")
                    .and(match self.typing {
                        Some((Field::Link, _)) => self.value(Field::Link, String::new()),
                        _ => to,
                    })
                    .end(button("[Change]", Hit::Type(Field::Link))),
            );
            if let Some(t) = &p.trouble {
                out.push(Line::from(bad(t.clone())));
            }
            out.extend(self.network(p));
            // (What is wrong with a line, and only that.)
            for l in &p.links {
                if l.linked == Linked::No && l.typed {
                    let why = match &l.why[..] {
                        "" => "not reached yet",
                        w => w,
                    };
                    out.push(Line::from(bad(format!("  {}: {why}", l.address))));
                }
                if let Some(part) = l.part.filter(|_| l.linked == Linked::Busy) {
                    let part = panel::bar(f32::from(part) / 100.0);
                    out.push(Line::from(grey("  Copying pilots  ")).and(part));
                }
            }
            if p.copied {
                out.push(Line::from(bad(
                    "  Another directory runs with a copy of this folder. One of the two has to change:",
                )));
                out.push(Line::from(text("  ")).and(button("[This is the copy]", Hit::IsCopy)));
            }
        } else if let Pilots::At(a) = &self.settings.pilots {
            out.push(label("Pilots:").and(text(format!("those of the pilot database at {a}"))));
        }
        out.push(Line::default());
        out.push(Line::from(match on {
            true => button("[Shut down the directory]", Hit::Stop),
            false => button("[Start the directory]", Hit::Start),
        }));
        if on {
            let end = match self.port() {
                PORT => String::new(),
                p => format!(":{p}"),
            };
            out.extend([
                Line::default(),
                Line::from(grey(
                    "Players, zones and other directories can use this one, too, if your router lets them in. \
                     It is a safe copy even if not.",
                )),
                Line::from(grey(format!("{:<26}", "Its address from outside:")))
                    .and(text(format!("your internet address{end}")))
                    .end(button("[How?]", Hit::Router)),
                Line::from(grey(format!("{:<26}", "In your home:")))
                    .and(text(format!("{}{end}", own_address()))),
            ]);
        }
        out.push(Line::default());
        out.push(Line::from(button("[Advanced...]", Hit::Advanced(true))));
        out
    }

    fn directory_page(&self) -> Vec<Line> {
        let s = &self.settings;
        let mut out = vec![
            Line::from(grey(
                "A directory is a list of zones. Zone owners type its address in Zone Host, players \
                 in the game, and everybody finds each other. Anybody can run one.",
            ))
            .end(button("[Simple view]", Hit::Advanced(false))),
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
        match &self.settings.pilots {
            Pilots::Off => {
                out.extend([
                    label("Pilot database:").and(text("none yet")),
                    Line::from(button(
                        "[Use a pilot database, at this address...]",
                        Hit::Type(Field::Database),
                    )),
                    Line::default(),
                    Line::from(grey(
                        "Point it to a directory that runs already, any one of the network: this one \
                         copies all pilots and keeps them safe, by itself, from then on.",
                    )),
                ]);
            }
            Pilots::Here => out.push(
                label("Pilots:")
                    .and(bright("this computer keeps a full copy"))
                    .end(button("[Turn off]", Hit::Database(false))),
            ),
            Pilots::At(a) => out.push(
                label("Pilot database:")
                    .and(text(format!("at {a}")))
                    .end(button("[Change]", Hit::Type(Field::Database)))
                    .end(button("[Turn off]", Hit::Database(false))),
            ),
        }
        if !self.settings.pilots.is_here() {
            out.push(Line::from(button(
                "[Point it to an existing directory...]",
                Hit::Type(Field::Link),
            )));
            out.push(Line::from(if directory::own_mark(&self.dir()).is_some() {
                button(
                    "[Use the pilots on this computer again]",
                    Hit::Database(true),
                )
            } else {
                button("[Begin a test network of its own...]", Hit::Database(true))
            }));
            out.push(Line::from(button(
                "[All directories are gone: go on from a copy...]",
                Hit::Lost,
            )));
        }
        for f in [Field::Database, Field::Link] {
            let here = self.settings.pilots.is_here();
            if !here && self.typing.as_ref().is_some_and(|t| t.0 == f) {
                out.push(Line::default());
                out.push(label("Its address:").and(self.value(f, String::new())));
            }
        }
        if !self.settings.pilots.is_here() {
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
        out.push(
            label("How many:")
                .and(text(p.pilots.to_string()))
                .end(button("[Copies...]", Hit::Copies)),
        );
        if let Some(t) = &p.trouble {
            out.push(Line::from(bad(t.clone())));
        }
        out.extend(self.network(p));
        out.extend(self.links(p));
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
                State::Listed | State::AtHome => bright("listed"),
                State::No(_) => bad("not listed"),
                _ => grey("being checked"),
            };
            out.push(line.and(state));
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
        "Directory Database Host"
    }
    fn tabs(&self) -> Vec<(&'static str, Hit, bool)> {
        let mut all = vec![("Directory", Page::Directory)];
        if !self.advanced {
            return Vec::new();
        }
        if self.running.is_some() {
            all.push(("Zones", Page::Zones));
        }
        all.push(("Pilots", Page::Pilots));
        if self.settings.pilots.is_here() {
            all.push(("Emails", Page::Emails));
        }
        if self.running.is_some() {
            all.push(("Log", Page::Log));
        }
        let all = all.into_iter();
        all.map(|(t, p)| (t, Hit::Go(p), p == self.page)).collect()
    }
    fn lines(&self) -> Vec<Line> {
        if self.asks_address() {
            return self.first_page();
        }
        if !self.advanced && self.away.is_none() {
            return self.simple_page();
        }
        match self.page {
            Page::Zones if self.running.is_some() => self.zones_page(),
            Page::Pilots => self.pilots_page(),
            Page::Emails if self.settings.pilots.is_here() => self.emails_page(),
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
        let line = self.shown.pilots.iter().filter_map(|p| p.network.as_ref());
        let who = match line.filter_map(|n| n.line.first()).next() {
            Some(m) if !m.here => format!("The directory \"{}\"", m.name),
            _ => "THIS directory (it leads now)".into(),
        };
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
                "This directory lives on your server. Run here as well, it is a second one with the \
                 same pilots only if you add the server's address on the page Pilots.\n\nTo move \
                 it back, stop it on the server first and copy the server's folder \"data/directory\" \
                 over this computer's.\n\nRun it here anyway, with the pilots as they were when it \
                 went to the server?"
                    .into(),
                yes_no(),
            ),
            Ask::NewPilots => (
                "Begin a test network?",
                "This is for trying things out. It is a network apart from all others: its pilots and \
                 squads are known nowhere else, and it is marked as a test everywhere.\n\nTo help a \
                 network that exists, choose [No] and point this directory to it.\n\nBegin a test \
                 network?"
                    .into(),
                yes_no(),
            ),
            Ask::Anew => (
                "Throw this test network away?",
                "This directory puts its pilots aside (in a folder \"pilots-old\") and begins a new, \
                 empty test network. Other directories stay in the old one: throw it away there \
                 too, then point them here.\n\nPlayers keep their own pilots: their games bring them \
                 along by themselves.\n\nBegin anew?"
                    .into(),
                yes_no(),
            ),
            Ask::Catastrophe => (
                "Let the first one lose everything?",
                format!("{who} does as if its disk had died: its pilots, squads, \
                 chats and its own key are gone. It then joins again as a new directory at the end \
                 of the line, and gets everything back from the others.\n\nThis is only a test: what \
                 it had is put aside there (in a folder \"pilots-old\"), not deleted. Wait until \
                 \"Safety\" says that all are the same, or what only the first one knows is \
                 missing.\n\nLet it lose everything?"),
                yes_no(),
            ),
            Ask::Copies(all) => (
                "Copies of the pilots",
                "This directory keeps a copy of each of the last seven days, and one of each of the four \
                 weeks before. They are only for the case that the pilots here are damaged by a fault \
                 in the program.\n\nWhich day do you want to go back to?"
                    .into(),
                (all.iter().enumerate())
                    .map(|(i, day)| (format!("[{day}]"), Hit::Back(i)))
                    .chain([("[Cancel]".to_owned(), Hit::No)])
                    .collect(),
            ),
            Ask::Back(day) => (
                "Go back to that day?",
                format!(
                    "The pilots here are as on {day} then. Those of now are put aside, in a folder \
                     \"pilots-old\", not deleted. Whatever other directories know that is newer comes \
                     back by itself, and players' games bring their own pilots.\n\nGo back to {day}?"
                ),
                yes_no(),
            ),
            Ask::Link(at) => (
                "This computer has pilots already",
                format!(
                    "The directory at {at} has other pilots than this one.\n\nPut together, everybody \
                     keeps his pilot. If two have the same name, each directory knows the one it \
                     had first by it, and the other should take a new name.\n\nIf those here are \
                     only from a test, put them aside: they are kept in a folder \"pilots-old\", \
                     and don't count any more."
                ),
                vec![
                    ("[Put them together]".to_owned(), Hit::Join(true)),
                    ("[Put those here aside]".to_owned(), Hit::Join(false)),
                    ("[Cancel]".to_owned(), Hit::No),
                ],
            ),
            Ask::Over(at) => (
                "Join that network?",
                format!(
                    "The directory at {at} is in another network than this computer was until now. \
                     Perhaps it was begun anew.\n\nPress [Yes], and this computer joins it: it copies \
                     all pilots from there and gets its place in the line. The pilots it has now are put \
                     aside, in a folder \"pilots-old\", not deleted. Players' games bring their own \
                     pilots along by themselves.\n\nJoin that network?"
                ),
                yes_no(),
            ),
            Ask::IsCopy => (
                "A new directory?",
                "If the folder was copied, press [Yes] on the computer it was copied TO, not on the one \
                 that had it first. This one becomes a new directory then, with the same pilots, at the \
                 end of the line.\n\nIs that so?"
                    .into(),
                yes_no(),
            ),
            Ask::Unlink(at) => (
                "Remove this address?",
                format!(
                    "This directory doesn't call {at} any more. The pilots stay at both. If that one \
                     knows this one's address, or others know both, they go on having the same \
                     pilots.\n\nRemove it?"
                ),
                yes_no(),
            ),
            Ask::Lost(c) => (
                "Go on from a copy?",
                format!(
                    "This computer has a copy with {}, up to {}, as every zone has one. If \
                     another directory with these pilots still runs, have the same pilots as that \
                     one instead.\n\nPilots that are on this computer's directory now are put \
                     aside. Players and zone owners need this directory's address, if they don't \
                     have it yet. Email recovery must be turned on again, and private messages that \
                     waited are sent again by those who wrote them. A pilot's password works again once his own game was started.\n\nGo on with it?",
                    many(c.pilots, "pilot"),
                    accounts::board::date(c.last)
                ),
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
                "Quit Directory Database Host?",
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
        App {
            advanced: true,
            ..App::new(d)
        }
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
    fn it_runs_and_shows_its_zones() {
        let mut a = app("runs");
        write(&mut a, Field::Name, "Dave's zones");
        write(&mut a, Field::Port, "80");
        assert!(a.note().unwrap().contains("1024"));
        write(&mut a, Field::Port, "29150");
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
        b.advanced = true;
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
        let mut z = Listing::new((29155, [1; 32]), card, Box::new(|| 2), wanted);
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
        assert_eq!(b.settings.port, 29150);
    }

    fn talk(port: u16) -> Result<accounts::pilot::Found, String> {
        let to = net::quic::Target::read("127.0.0.1", port).unwrap();
        let l = net::quic::connect(to, None).unwrap();
        accounts::pilot::Talk::begin(Box::new(l))
    }

    #[test]
    fn it_keeps_pilots() {
        accounts::lock::light_work();
        use accounts::pilot::{enter, make, Found};
        let mut a = app("pilots");
        write(&mut a, Field::Port, "29170");
        press(&mut a, Hit::Start);
        if a.ask == Some(Ask::Firewall) {
            press(&mut a, Hit::Yes);
        }
        let port = a.port();
        let e = talk(port).err().unwrap();
        assert_eq!(e, directory::list::NO_PILOTS);
        press(&mut a, Hit::Go(Page::Pilots));
        press(&mut a, Hit::Database(true));
        assert!(a.question().unwrap().text.contains("apart from all others"));
        press(&mut a, Hit::Yes);
        assert!(a.question().unwrap().text.contains("second directory"));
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
        let d = make(&home, &mut t, (who.0, who.1, ""), "PC", None).unwrap();
        let who = (who.0, who.1, d.code());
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
                    assert_eq!(at, "dir.example.com:7701");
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
        assert_eq!(s.pilots, Pilots::At("dir.example.com:7701".into()));
    }

    fn until(apps: &mut [&mut App], i: usize, t: &str) {
        let began = Instant::now();
        while !all_text(apps[i]).contains(t) {
            assert!(
                began.elapsed() < Duration::from_secs(30),
                "{t}: {}",
                all_text(apps[i])
            );
            for a in apps.iter_mut() {
                a.update(Input::default());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn started(name: &str, port: u16) -> App {
        let mut a = app(name);
        write(&mut a, Field::Port, &port.to_string());
        a.change(|s| s.address = format!("127.0.0.1:{port}"));
        press(&mut a, Hit::Start);
        if a.ask == Some(Ask::Firewall) {
            press(&mut a, Hit::Yes);
        }
        press(&mut a, Hit::Go(Page::Pilots));
        a
    }

    /// What the owner of a second one does, and what comes of it.
    #[test]
    fn a_second_one_has_the_same_pilots() {
        use accounts::pilot::{enter, keep_copy, make, Account, Found};
        accounts::lock::light_work();
        let mut a = started("first", 29471);
        let mut b = started("second", 29472);
        let here = |port| loop {
            match talk(port) {
                Ok(Found::Here(t)) => break t,
                _ => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        for x in [&mut a, &mut b] {
            press(x, Hit::Database(true));
            press(x, Hit::Yes);
            press(x, Hit::No);
        }
        let password = "seven red tigers";
        let home = a.data.join("online");
        let d = make(&home, &mut here(29471), ("Dave", password, ""), "PC", None).unwrap();
        // The other has pilots too, from a test: he may put them aside.
        let who = ("Old", password, "");
        make(&b.data.join("x"), &mut here(29472), who, "PC", None).unwrap();
        until(&mut [&mut a, &mut b], 1, "How many:          1");
        write(&mut b, Field::Link, "127.0.0.1:29471");
        let began = Instant::now();
        while b.ask.is_none() {
            assert!(began.elapsed() < Duration::from_secs(20));
            b.update(Input::default());
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(b.question().unwrap().text.contains("pilots-old"));
        press(&mut b, Hit::Join(false));
        assert!(b.data.join("directory/pilots-old-1/people.bin").exists());
        // Nobody did anything at the first; both show it.
        until(&mut [&mut a, &mut b], 1, "   the same pilots");
        until(&mut [&mut a, &mut b], 0, "   the same pilots");
        assert!(all_text(&b).contains("[Remove]") && !all_text(&a).contains("[Remove]"));
        let who = ("Dave", password, d.code());
        enter(&a.data.join("other"), &mut here(29472), who, "Laptop").unwrap();
        // The first is gone, its folder too; then all are.
        let copy = home.join("zone/pilots/people.bin");
        assert_eq!(keep_copy(&copy, &mut here(29472)), Ok(1));
        press(&mut a, Hit::Go(Page::Directory));
        press(&mut a, Hit::Stop);
        press(&mut a, Hit::Yes);
        until(&mut [&mut b], 0, "away; the same");
        press(&mut b, Hit::Go(Page::Directory));
        press(&mut b, Hit::Stop);
        press(&mut b, Hit::Yes);
        let mut c = started("third", 29473);
        std::fs::create_dir_all(&c.data).unwrap();
        std::fs::rename(&home, c.data.join("online")).unwrap();
        press(&mut c, Hit::Lost);
        assert!(c.question().unwrap().text.contains("1 pilot"));
        press(&mut c, Hit::Yes);
        until(&mut [&mut c], 0, "How many:          1");
        // His password works as before, from a zone's copy, once his game brought what it is proven with.
        let mut dave = Account::all(&c.data.join("online")).remove(0);
        dave.refresh(&mut here(29473)).unwrap();
        let who = ("Dave", password, d.code());
        enter(&c.data.join("again"), &mut here(29473), who, "").unwrap();
    }

    /// He pointed to a directory that was begun anew since (or to one of another network):
    /// one question, and it is the second one there.
    #[test]
    fn it_goes_over_to_another_network() {
        accounts::lock::light_work();
        let own = |name: &str, port| {
            let mut a = started(name, port);
            press(&mut a, Hit::Database(true));
            press(&mut a, Hit::Yes);
            press(&mut a, Hit::No);
            until(&mut [&mut a], 0, "only 1 directory!");
            a
        };
        let mut a = own("over-a", 29491);
        let mut b = app("over-b");
        b.change(|s| s.port = 29492);
        b.advanced = false;
        b.link("127.0.0.1:29491".into(), false);
        if b.ask == Some(Ask::Firewall) {
            press(&mut b, Hit::Yes);
        }
        until(&mut [&mut a, &mut b], 1, "2 directories, all the same");
        press(&mut b, Hit::Stop);
        press(&mut b, Hit::Yes);
        // The first one is made again, at the same address.
        a.put_down();
        drop(a);
        let mut a = own("over-c", 29491);
        // The opening screen has the address of the last time.
        let mut b = App::new(b.data.clone());
        b.update(Input::default());
        assert!(all_text(&b).contains("127.0.0.1:29491"));
        press(&mut b, Hit::Connect);
        assert!(b.running.is_some(), "nothing is asked: {:?}", b.ask);
        let began = Instant::now();
        while b.ask.is_none() {
            assert!(
                began.elapsed() < Duration::from_secs(30),
                "{}",
                all_text(&b)
            );
            a.update(Input::default());
            b.update(Input::default());
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(b.ask, Some(Ask::Over("127.0.0.1:29491".into())));
        press(&mut b, Hit::Yes);
        until(&mut [&mut a, &mut b], 1, "2 directories, all the same");
        until(&mut [&mut a, &mut b], 1, "2. ");
        assert!(b.data.join("directory/pilots-old-1").is_dir());
        assert!(all_text(&b).contains("Backs up with:"));
    }

    /// A new owner: one address, and it runs and has all pilots.
    /// The first choice of a new one: then it only lists zones.
    #[test]
    fn a_new_one_points_to_a_pilot_database() {
        let mut a = app("points");
        a.advanced = false;
        write(&mut a, Field::Database, "203.0.113.7");
        assert_eq!(a.settings.pilots, Pilots::At("203.0.113.7:7701".into()));
        let t = all_text(&a);
        assert!(t.contains("the pilot database at 203.0.113.7:7701"), "{t}");
        assert!(t.contains("[Start the directory]"), "{t}");
    }

    #[test]
    fn a_new_one_asks_one_thing() {
        use accounts::pilot::{make, Found};
        accounts::lock::light_work();
        let mut a = started("known", 29481);
        press(&mut a, Hit::Database(true));
        press(&mut a, Hit::Yes);
        press(&mut a, Hit::No);
        let mut t = loop {
            match talk(29481) {
                Ok(Found::Here(t)) => break t,
                _ => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        let who = ("Dave", "seven red tigers", "");
        make(&a.data.join("x"), &mut t, who, "PC", None).unwrap();
        let mut b = app("new");
        b.change(|s| s.port = 29482);
        b.advanced = false;
        let buttons = |a: &App| {
            let all = a.lines();
            let all = all.iter().flat_map(|l| l.left.iter().chain(&l.right));
            all.filter_map(|p| p.hit).collect::<Vec<_>>()
        };
        assert_eq!(
            buttons(&b),
            [
                Hit::Type(Field::Database),
                Hit::Connect,
                Hit::Advanced(true)
            ]
        );
        assert!(b.tabs().is_empty());
        // Nothing typed, or nobody there: it asks on.
        press(&mut b, Hit::Connect);
        assert!(b.note().unwrap().contains("first") && b.running.is_none());
        let typed = |b: &mut App, t: &str| {
            b.update(Input {
                back: 99,
                letters: t.chars().collect(),
                ..Default::default()
            });
            assert!(all_text(b).contains(t));
            press(b, Hit::Connect);
            assert!(all_text(b).contains("Asking"));
            let began = Instant::now();
            while b.asking.is_some() {
                assert!(began.elapsed() < Duration::from_secs(40));
                b.update(Input::default());
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        typed(&mut b, "127.0.0.1:29483");
        assert_eq!(b.question().unwrap().title, "Not added");
        press(&mut b, Hit::No);
        b.update(Input::default());
        assert!(all_text(&b).contains("127.0.0.1:29483"), "to be put right");
        typed(&mut b, "127.0.0.1:29481");
        if b.ask == Some(Ask::Firewall) {
            press(&mut b, Hit::Yes);
        }
        until(&mut [&mut a, &mut b], 1, "2 directories, all the same");
        let t = all_text(&b);
        assert!(
            t.contains("RUNNING") && t.contains("Pilots:            1"),
            "{t}"
        );
        assert!(!buttons(&b)
            .iter()
            .any(|h| matches!(h, Hit::Lead | Hit::Anew | Hit::Copies)));
        // The next time it only has to be started.
        press(&mut b, Hit::Stop);
        press(&mut b, Hit::Yes);
        let mut b = App::new(b.data.clone());
        assert!(all_text(&b).contains("NOT RUNNING"));
        press(&mut b, Hit::Connect);
        until(&mut [&mut a, &mut b], 1, "2 directories, all the same");
        press(&mut b, Hit::Advanced(true));
        press(&mut b, Hit::Go(Page::Pilots));
        assert!(all_text(&b).contains("[Let this one lead]"));
    }

    #[test]
    fn everything_fits_and_can_be_pressed() {
        use look::panel::{count, frame, page, rows, under};
        use look::widgets::List;
        let mut a = app("fits");
        a.settings.port = 29160;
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
            })
            .collect();
        for size in [(800.0, 600.0), (1920.0, 1080.0)] {
            a.settings.pilots = Pilots::Here;
            a.mail.server = "s".repeat(80);
            a.shown.names = vec!["W".repeat(23); 50];
            let one = |i: usize| accounts::desk::LinkShown {
                address: "x".repeat(120),
                name: "W".repeat(32),
                typed: true,
                linked: [Linked::No, Linked::Busy, Linked::Same][i % 3],
                why: "why ".repeat(60),
                same: i.is_multiple_of(2).then_some(500),
                part: Some(50),
            };
            a.settings.links = vec!["x".repeat(120)];
            a.shown.pilots = Some(accounts::desk::Shown {
                links: (0..8).map(one).collect(),
                ready: Some((3, 12)),
                copied: true,
                network: Some(accounts::desk::cluster::Shown {
                    short: "3FA9-12C4".into(),
                    test: true,
                    line: (0..50)
                        .map(|i| InLine {
                            name: "W".repeat(32),
                            here: i == 1,
                            there: true,
                            bad: (i > 3).then_some([Bad::TwoFaced, Bad::Ignores][i % 2]),
                        })
                        .collect(),
                    health: net::directory::Health {
                        network: [1; 32],
                        test: true,
                        all: 50,
                        there: 49,
                        same: true,
                        leads: false,
                    },
                    wait: 900,
                    stay: 7 * 24 * 3600,
                    gone: Some(accounts::desk::cluster::Gone {
                        by: Ok(("W".repeat(32), false)),
                        keeps: 500_000,
                    }),
                    dead: Some(300),
                    released: Vec::new(),
                }),
                ..Default::default()
            });
            a.page = Page::Pilots;
            for ask in [Ask::Copies(vec!["2026-12-29".into(); 12]), Ask::Catastrophe] {
                a.ask = Some(ask);
                let (f, all) = look::panel::question(&a, size).unwrap();
                let mut n = 0;
                for d in all {
                    let r = d.rect;
                    n += usize::from(matches!(d.hit, Some(Hit::Back(_))));
                    assert!(r.x >= f.x && r.x + r.w <= f.x + f.w, "{d:?}");
                    assert!(r.y >= f.y && r.y + r.h <= f.y + f.h, "{d:?}");
                }
                assert!(n == 12 || a.ask == Some(Ask::Catastrophe), "{n}");
            }
            a.ask = None;
            let all = [Page::Directory, Page::Zones, Page::Pilots, Page::Emails];
            let simple = [(Page::Directory, false)];
            for (p, advanced) in all.map(|p| (p, true)).into_iter().chain(simple) {
                (a.page, a.advanced) = (p, advanced);
                let mut list = List::default();
                for _ in 0..200 {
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
        }
    }
}
