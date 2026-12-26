//! What Directory Host shows and does, without drawing anything
//! ([`look::panel`] does).

use directory::{Running, Settings, Shown};
use look::panel::{self, bad, bright, button, grey, head, text, Pages, Question};
use look::widgets::TextField;
use net::cert::Fingerprint;
use net::directory::{State, MAX_NAME, PORT};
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
    Directory,
    Zones,
    Log,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Port,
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
    typing: Option<(Field, TextField)>,
    pub ask: Option<Ask>,
    log: VecDeque<String>,
    /// A line under the page, and since when.
    note: Option<(String, Instant)>,
    done: bool,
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
            self.page = Page::Directory;
        }
        if let Some(h) = i.press {
            // Pressing something else takes what was typed.
            self.typed();
            self.press(h);
        }
    }

    fn watch(&mut self) {
        let Some(r) = &self.running else { return };
        self.shown = r.shown();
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
        match directory::start(&self.dir(), &self.settings) {
            Ok(r) => {
                event(format_args!("directory runs on port {}", r.port()));
                if r.port() != self.settings.port {
                    let (is, was) = (r.port(), self.settings.port);
                    self.tell(format!("Port {was} is in use: the directory took {is}."));
                }
                self.running = Some(r);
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
                };
                self.typing = Some((f, field));
            }
            Hit::Start if self.running.is_some() => {}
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
            Hit::Yes => match self.ask.take() {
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
                ..grey(field.text.clone())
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
        if !on {
            out.push(Line::from(button("[Start the directory]", Hit::Start)));
            return out;
        }
        out.push(Line::from(button("[Shut down the directory]", Hit::Stop)));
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
            all.extend([("Zones", Page::Zones), ("Log", Page::Log)]);
        }
        let all = all.into_iter();
        all.map(|(t, p)| (t, Hit::Go(p), p == self.page)).collect()
    }
    fn lines(&self) -> Vec<Line> {
        match self.page {
            Page::Zones if self.running.is_some() => self.zones_page(),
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
            for p in [Page::Directory, Page::Zones] {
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
