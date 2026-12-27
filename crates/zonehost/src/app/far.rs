//! A zone on a server: making the folder for it, and controlling it from
//! here.

use super::*;
use net::quic::Target;
use zones::away::{self, Away, Kind, Made, System};
use zones::home::{Home, Homecoming};

/// Between two tries to get back to the controls.
const AGAIN: std::time::Duration = std::time::Duration::from_secs(2);

/// The zone on the server we are at, or want to be.
pub(super) struct There {
    to: Target,
    /// We were at its controls already: so it is there, and the line may
    /// break and come back.
    pub ever: bool,
    /// Why the line is broken now.
    pub lost: Option<String>,
    home: bool,
}

/// What this program needs of the computer; tests have their own.
pub struct Place {
    /// Server folders are made in here.
    pub servers: PathBuf,
    pub program: fn(System) -> Result<PathBuf, String>,
    pub show: fn(&Path),
}

impl Default for Place {
    fn default() -> Self {
        Place {
            servers: zones::bot_files::program_dir().join(away::SERVERS),
            program: System::find_program,
            show: away::show_folder,
        }
    }
}

impl App {
    /// A zone runs, here or there.
    pub(super) fn on(&self) -> bool {
        self.zone.is_some() || self.there.is_some()
    }

    /// It lives on a server; it neither runs here nor are we connected to it.
    pub(super) fn is_away(&self) -> bool {
        !self.on() && self.loaded.as_ref().is_some_and(|l| l.away.is_some())
    }

    /// Make the folder for a server. The zone at home ends for it.
    pub(super) fn make_server(&mut self, sys: System, mine: bool, settings: bool) {
        if self.zone.is_some() {
            self.put_down();
        }
        self.refresh();
        let Some(l) = &self.loaded else { return };
        let made = (self.place.program)(sys).and_then(|program| {
            let owner = hosted::control_key(&self.data)?.id();
            // (One that never ran has no key of its own yet.)
            hosted::prepare(&l.dir, &l.bytes, &l.settings)?;
            let folder = l.dir.file_name().unwrap_or_default().to_string_lossy();
            let mut m = Made::new(Kind::Zone, &folder, &l.settings.name, Some(owner))?;
            m.replace = mine;
            m.settings = settings;
            let port = l.settings.port;
            let at = away::make(&self.place.servers, sys, &program, &m, &l.dir, port)?;
            let was = l.away.clone().unwrap_or_default();
            let away = Away {
                system: sys.name().into(),
                here: false,
                arrived: false,
                address: was.address,
            };
            away.save(&l.dir)?;
            Ok((at, away))
        });
        match made {
            Ok((at, away)) => {
                if let Some(l) = &mut self.loaded {
                    l.away = Some(away);
                }
                (self.place.show)(&at);
                let address = self.listing().1;
                let twin = self.same_port();
                let mut more = if address.is_empty() {
                    String::new()
                } else {
                    format!(
                        "\n\nBut first look at \"Address players use\": it is still {address}. For a \
                         server it is usually empty, or players are sent to the wrong place. If it \
                         is wrong, change it here and make the folder again."
                    )
                };
                if let Some((name, port)) = twin {
                    more += &format!(
                        "\n\nYour zone \"{name}\" is for a server too and has the same port \
                         ({port}). If both go to the same server, change the port of this one and \
                         make its folder again."
                    );
                }
                self.ask = Some(Ask::note(
                    "The server folder is ready",
                    format!(
                        "It is here, and opens in a window now:\n\n{}\n\nCopy all of it to the \
                         server and start it there: \"START HERE.txt\" in it says how, step by \
                         step. That is all: the zone runs there by itself, and this PC can be \
                         off.\n\nIf you like, you can also look after it from here: type the \
                         server's address and press [Connect to my server].\n\nThe folder holds \
                         this zone's own key, so give it to \
                         nobody.{more}",
                        at.display()
                    ),
                ));
            }
            Err(e) => {
                event(format_args!("ERROR no server folder: {e}"));
                self.ask = Some(Ask::note("Create server version", e));
            }
        }
    }

    /// Another zone for a server that has this one's port.
    fn same_port(&self) -> Option<(String, u16)> {
        let l = self.loaded.as_ref()?;
        let port = l.settings.port;
        let all = hosted::before(&self.data).into_iter();
        let mut others = all.filter(|(p, _)| {
            let dir = p.parent().unwrap_or(p);
            let text =
                net::veil::read_text(&dir.join("zone.txt"), Default::default()).unwrap_or_default();
            let same = |l: &str| {
                l.split_once('=')
                    .is_some_and(|(k, v)| k.trim() == "port" && v.trim() == port.to_string())
            };
            dir != l.dir && Away::open(dir).is_some() && text.lines().any(same)
        });
        others.next().map(|(_, name)| (name, port))
    }

    /// It runs here although it lives on a server: from now on there are two
    /// sets of records.
    pub(super) fn also_here(&mut self) {
        let Some(l) = &mut self.loaded else { return };
        if let Some(a) = &mut l.away {
            a.here = true;
            if let Err(e) = a.save(&l.dir) {
                event(format_args!("ERROR {e}"));
            }
        }
    }

    pub(super) fn forget_server(&mut self) {
        let Some(l) = &mut self.loaded else { return };
        match Away::clear(&l.dir) {
            Ok(()) => l.away = None,
            Err(e) => self.tell(e),
        }
    }

    /// Where the server is, as typed.
    pub(super) fn server_address(&mut self, t: &str) {
        let Some(l) = &mut self.loaded else { return };
        if t.is_empty() {
            return;
        }
        let done = Target::read(t, l.settings.port).and_then(|to| {
            let mut a = l.away.clone().unwrap_or_default();
            // (Without a port it is the zone's, also when that changes.)
            let bare = Target::read(t, 1).is_ok_and(|a| a.port() == 1) && to.port() != 1;
            a.address = if bare { t.to_owned() } else { to.text() };
            a.save(&l.dir)?;
            l.away = Some(a);
            Ok(())
        });
        if let Err(e) = done {
            self.tell(e);
        }
    }

    pub(super) fn connect(&mut self) {
        let Some(l) = &self.loaded else { return };
        let address = l.away.as_ref().map_or("", |a| &a.address[..]);
        if address.is_empty() {
            self.press(Hit::Type(Field::Server));
            return;
        }
        match Target::read(address, l.settings.port) {
            Ok(to) => {
                self.there = Some(There {
                    to,
                    ever: false,
                    lost: None,
                    home: false,
                });
                self.log.clear();
                self.told.clear();
                self.sent = None;
                self.call();
            }
            Err(e) => self.tell(e),
        }
    }

    /// Go to its controls.
    fn call(&mut self) {
        self.again = None;
        let (Some(t), Some(l)) = (&self.there, &self.loaded) else {
            return;
        };
        let made = away::identity(&l.dir)
            .ok_or("This computer doesn't have the zone's certificate any more.".to_owned())
            .and_then(|who| {
                Remote::connect(t.to.clone(), Some(who), hosted::control_key(&self.data)?)
            });
        match made {
            Ok(mut r) => {
                r.have_beacon(l.bytes.clone());
                self.remote = Some(r);
            }
            Err(e) => self.gone(e),
        }
    }

    pub(super) fn disconnect(&mut self) {
        if let Some(mut r) = self.remote.take() {
            r.leave();
        }
        self.there = None;
        self.again = None;
        self.keeping = None;
        self.page = Page::Zone;
        // (What was shown were the server's.)
        self.refresh();
    }

    /// The line to the server is broken, or never was there.
    fn gone(&mut self, why: String) {
        event(format_args!("no controls of the server's zone: {why}"));
        self.remote = None;
        self.keeping = None;
        let Some(t) = &mut self.there else { return };
        if t.home {
            self.fetch_home();
        } else if why == server::ZONE_SHUT_DOWN {
            self.disconnect();
            self.ask = Some(Ask::note(
                "The zone was shut down",
                "It is off now, and its records are safe on the server. It starts again when the \
                 server computer restarts, or when you run its start file there.",
            ));
        } else if t.ever {
            t.lost = Some(why);
            self.again = Some(Instant::now() + AGAIN);
        } else {
            let port = t.to.port();
            // (That one speaks of a friend's game.)
            let why = if why.starts_with("No answer") {
                "The server doesn't answer.".to_owned()
            } else {
                why
            };
            self.disconnect();
            self.ask = Some(Ask::note(
                "Not connected",
                format!(
                    "{why}\n\nLook at these, one after the other:\n1. Is the address right?\n2. Does \
                     the zone run there? On the server its folder has a file \"status.txt\" that \
                     says so. If not, run its start file again.\n3. Does the server's provider have \
                     a firewall of its own? On his website let port {port}, kind UDP, through. At \
                     home, that is the router."
                ),
            ));
        }
    }

    /// How the zone on the server is.
    pub(super) fn watch_there(&mut self) {
        if let Some(h) = &mut self.homecoming {
            if let Some(end) = h.poll() {
                self.homecoming = None;
                self.at_home(end);
            }
            return;
        }
        if self.there.is_none() {
            return;
        }
        if self.again.is_some_and(|t| Instant::now() >= t) {
            self.call();
        }
        if let Some(why) = self.hear() {
            return self.gone(why);
        }
        let (Some(r), Some(l)) = (&self.remote, &mut self.loaded) else {
            return;
        };
        // What it runs and how it is set, as the server has it.
        if let Some(b) = r.beacon().filter(|b| *b != l.bytes) {
            if let Ok(new) = beacon::read(b) {
                l.beacon = new;
                l.bytes = b.to_vec();
                l.path = l.dir.join("zone").with_extension(ENDING);
                let _ = hosted::write_whole(&l.path, b);
                self.arena = 0;
            }
        }
        if let Some(s) = r.settings().filter(|s| *s != self.told) {
            self.told = s.to_vec();
            l.settings = Settings::parse(&String::from_utf8_lossy(s), &l.beacon);
        }
        let all = r.ready() && r.settings().is_some() && r.beacon().is_some();
        let back = all && self.there.as_ref().is_some_and(|t| t.lost.is_some());
        let runs = r.beacon().map(<[u8]>::to_vec);
        if let Some(t) = self.there.as_mut().filter(|_| all) {
            (t.ever, t.lost) = (true, None);
        }
        // What became of the new beacon.
        if let Some(sent) = self.sent.take_if(|_| back) {
            if runs.as_ref() == Some(&sent) {
                self.tell("The zone runs the new beacon now.");
            } else {
                self.ask = Some(Ask::note(
                    "Load a newer beacon",
                    "The zone still runs the beacon it had: the new one didn't arrive whole, or \
                     didn't start there. Try again. If it happens again, the newest file in \
                     \"logs\" on the server says why.",
                ));
            }
        }
    }

    /// A newer beacon for the zone on the server was chosen.
    pub(super) fn choose_beacon(&mut self, path: &Path) {
        self.choosing = false;
        self.page = Page::Zone;
        let number = self.loaded.as_ref().map(|l| l.beacon.number.clone());
        let read = std::fs::read(path)
            .map_err(|e| format!("The file can't be read ({e})."))
            .and_then(|b| Ok((beacon::read(&b)?, b)));
        self.ask = Some(match read {
            Ok((b, _)) if Some(&b.number) != number.as_ref() => {
                Ask::note("Load a newer beacon", hosted::OTHER_ZONE)
            }
            Ok((_, bytes)) if self.loaded.as_ref().is_some_and(|l| l.bytes == bytes) => {
                Ask::note("Load a newer beacon", "The zone runs that one already.")
            }
            Ok(_) => Ask::SendBeacon(path.to_owned()),
            Err(e) => Ask::note("Load a newer beacon", e),
        });
    }

    pub(super) fn send_beacon(&mut self, path: &Path) {
        match std::fs::read(path) {
            Ok(b) => {
                if let Some(r) = self.controls() {
                    r.send_beacon(b.clone());
                    self.sent = Some(b);
                }
            }
            Err(e) => self.tell(format!("The file can't be read ({e}).")),
        }
    }

    /// End it there and fetch it.
    pub(super) fn go_home(&mut self) {
        if let Some(r) = self.controls() {
            r.order(&Order::GoHome);
            if let Some(t) = &mut self.there {
                t.home = true;
            }
        }
    }

    fn fetch_home(&mut self) {
        let (Some(t), Some(l)) = (self.there.take(), &self.loaded) else {
            return;
        };
        self.page = Page::Zone;
        let key = hosted::control_key(&self.data);
        match (away::identity(&l.dir), key) {
            (Some(who), Ok(key)) => {
                let old = self.data.join("old zones");
                self.homecoming = Some(Homecoming::new(t.to, who, key, &l.dir, &old));
            }
            _ => self.tell("This computer can't read the zone's keys."),
        }
    }

    pub(super) fn stop_coming(&mut self) {
        if self.homecoming.as_ref().is_some_and(|h| h.may_stop()) {
            self.homecoming = None;
            self.tell("Given up. The zone starts again on the server within ten minutes.");
        }
    }

    fn at_home(&mut self, end: Result<Home, String>) {
        event(format_args!("bringing the zone home: {end:?}"));
        let text = match end {
            Ok(sure) => {
                let path = self.loaded.as_ref().map(|l| l.dir.join("zone"));
                if let Some(p) = path {
                    self.load(&p.with_extension(ENDING));
                }
                match sure {
                    Home::Sure => {
                        "The zone is at home again, with all its records. The server doesn't run it \
                         any more, and you can delete its folder there.\n\nPlayers find it here once \
                         you start it. If it used the server's address, look at \"Address players \
                         use\"."
                    }
                    Home::Unsure => {
                        "Everything of the zone arrived here, but the server didn't confirm that it \
                         let go. Press [Connect to my server]: if it answers, the zone still runs \
                         there; bring it home once more. If it doesn't answer, press [It doesn't run \
                         there any more...], and go on here."
                    }
                }
                .to_owned()
            }
            Err(e) => e,
        };
        self.ask = Some(Ask::note("Bring this zone home", text));
    }

    // ---- what is shown ----

    /// In place of the pages while there is no line, or the zone is on its
    /// way.
    pub(super) fn far_lines(&self) -> Option<Vec<Line>> {
        let mb = |b: u32| format!("{:.1}", f64::from(b) / 1_048_576.0);
        if let Some(h) = &self.homecoming {
            let (got, size) = h.so_far();
            let how = match (size, h.may_stop()) {
                (0, _) => "Waiting for the server to hand it over...".to_owned(),
                (_, true) => format!("{} of {} MB are here.", mb(got), mb(size)),
                (_, false) => "Everything is here. The server is told...".to_owned(),
            };
            let mut out = vec![
                head("Bringing this zone home"),
                Line::from(text(how)),
                Line::from(panel::bar(got as f32 / size.max(1) as f32)),
                Line::default(),
            ];
            if h.may_stop() {
                out.push(Line::from(button("[Give up]", Hit::StopComing)));
            }
            return Some(out);
        }
        let t = self.there.as_ref()?;
        if self.connected() && t.ever && t.lost.is_none() || self.choosing {
            return None;
        }
        let mut out = Vec::new();
        let fetching = self.remote.as_ref().and_then(|r| r.fetching());
        match (&t.lost, fetching) {
            (Some(why), _) => out.extend([
                Line::from(bad("The line to the server is broken:")),
                Line::from(text(why.clone())),
                Line::from(text("Trying again... (The zone itself may run on.)")),
            ]),
            (None, Some((got, size))) if size > 0 => out.extend([
                Line::from(text(format!(
                    "Fetching its beacon: {} of {} MB",
                    mb(got),
                    mb(size)
                ))),
                Line::from(panel::bar(got as f32 / size as f32)),
            ]),
            _ => out.push(Line::from(text(format!(
                "Connecting to {}...",
                t.to.text()
            )))),
        }
        out.extend([
            Line::default(),
            Line::from(button("[Disconnect]", Hit::Disconnect)),
        ]);
        Some(out)
    }

    /// Of a zone on a server we aren't connected to.
    pub(super) fn away_lines(&self, a: &Away, out: &mut Vec<Line>) {
        let system = if a.system.is_empty() {
            String::new()
        } else {
            format!(" ({})", a.system)
        };
        let address = if a.address.is_empty() {
            "(not typed yet)".to_owned()
        } else {
            a.address.clone()
        };
        let two = if a.arrived && !a.here {
            "  All of it arrived here on the way home, but the server didn't say that it let go."
        } else if a.here {
            "  It ran on this computer too since then: both have records of their own."
        } else {
            ""
        };
        out.extend([
            head(format!("This zone lives on a server{system}")),
            Line::from(grey("  The server's address: "))
                .and(self.value(Field::Server, address))
                .end(button("[Change]", Hit::Type(Field::Server))),
            Line::from(bad(two)),
            Line::from(button("[Connect to my server]", Hit::Connect))
                .and(grey("  (if you like: it runs without this program, too)")),
            Line::from(button(
                "[Create server version again...]",
                Hit::ServerVersion,
            ))
            .and(grey("  (after changes here, or for a new version)")),
            Line::from(button("[Run it on this computer after all...]", Hit::Start)),
            Line::from(button("[It doesn't run there any more...]", Hit::Forget)),
            Line::default(),
            head(
                "The zone on this computer (counts there once its folder is made and copied again)",
            ),
        ]);
    }

    /// Of the zone on the server we are connected to.
    pub(super) fn there_lines(&self, t: &There, out: &mut Vec<Line>) {
        let n = self.inside();
        out.push(Line::from(grey(format!("{:<14}", "Status:"))).and(Piece {
            colour: TextColour::Yellow,
            ..text(format!("ONLINE at {}   {}", t.to.text(), people(n)))
        }));
        if let Some((at, size)) = self.remote.as_ref().and_then(|r| r.sending()) {
            let part = u64::from(at) * 100 / u64::from(size.max(1));
            out.push(Line::from(panel::bright(format!(
                "              Sending the new beacon: {part} %"
            ))));
            let done = panel::bar(at as f32 / size.max(1) as f32);
            out.push(Line::from(text(" ".repeat(14))).and(done));
        }
        let version = self.remote.as_ref().map_or("", |r| &r.version[..]);
        out.push(
            Line::from(grey(format!("{:<14}", "Server:"))).and(text(format!("version {version}"))),
        );
        out.extend([
            Line::default(),
            Line::from(button("[Load a newer beacon...]", Hit::NewerBeacon)),
            Line::from(button("[Start it again]", Hit::Restart))
                .and(grey("  (for a new name or number of players)")),
            Line::from(button("[Bring this zone home...]", Hit::GoHome)),
            Line::from(button("[Shut down this zone]", Hit::Stop)),
            Line::default(),
            Line::from(button("[Disconnect]", Hit::Disconnect)).and(grey("  (the zone runs on)")),
        ]);
    }
}
