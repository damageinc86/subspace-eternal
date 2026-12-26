//! Bringing a zone home from its server: once it has ended, its program
//! hands all it has to the owner, and only when he has it safely does the
//! server let go. So whatever breaks on the way, the zone is somewhere.

use crate::arena_builder::zip;
use crate::away;
use crate::freeze_log::event;
use net::cert::{Fingerprint, Identity};
use net::control::{Order, Part, Pieces, Told, What};
use net::link::{Acceptor, Link, LinkEvent};
use net::msg::{ToServer, PROTOCOL};
use net::player::{proven_owner, Id, Key};
use net::quic::{Server, Target};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Whatever goes wrong: after so long without its owner the zone runs again
/// on the server.
pub const PATIENCE: Duration = Duration::from_secs(600);
const MOVING: &str = "This zone is moving to another computer. Come back in a while.";
const HANDED_OVER: &str = "handed over";
/// The largest archive.
const MOST: u32 = 1 << 30;

/// A file's path in a zone's folder: down from there, and with letters every
/// computer takes.
pub(crate) fn good_path(p: &str) -> bool {
    let part = |s: &str| {
        let ok = |c: char| c.is_ascii_alphanumeric() || "-_ .".contains(c);
        !s.is_empty()
            && s.len() <= 100
            && s.chars().all(ok)
            && !s.starts_with('.')
            && !s.ends_with(['.', ' '])
    };
    p.len() <= 300 && p.split('/').count() <= 6 && p.split('/').all(part)
}

/// All a zone has, in one file.
pub fn pack(dir: &Path) -> Result<Vec<u8>, String> {
    let mut all = Vec::new();
    for f in away::files_of(dir)? {
        let data = std::fs::read(dir.join(&f)).map_err(|e| format!("{f} can't be read ({e})"))?;
        all.push((f, data));
    }
    let bytes: usize = all.iter().map(|f| f.1.len()).sum();
    if bytes > zip::MOST_BYTES || all.len() > zip::MOST_FILES {
        return Err("This zone has grown too large for that.".into());
    }
    Ok(zip::write(&all))
}

/// `Err`: nothing of it is in `to`.
fn unpack(bytes: &[u8], to: &Path, who: &Fingerprint) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(to);
    let all = zip::read(bytes)?;
    if let Some(bad) = all.iter().find(|f| !good_path(&f.0)) {
        return Err(format!("The server sent a file with an odd name ({}).", {
            crate::hosted::plain(&bad.0, 60)
        }));
    }
    let done = (all.iter()).try_for_each(|(f, data)| away::write_by_kind(&to.join(f), data));
    let whole = to.join("zone.beacon").is_file()
        && to.join("server.key").is_file()
        && away::identity(to) == Some(*who);
    let done = done.and(if whole {
        Ok(())
    } else {
        Err("The server didn't send the whole zone.".into())
    });
    done.inspect_err(|_| {
        let _ = std::fs::remove_dir_all(to);
    })
}

/// On the server, of a zone that has ended: wait for its owner and give him
/// everything. `Ok(true)`: he has it. `Ok(false)`: he didn't come, or `stop`
/// says so.
pub fn hand_over(
    dir: &Path,
    port: u16,
    owner: &Id,
    patience: Duration,
    stop: impl Fn() -> bool,
) -> Result<bool, String> {
    let _lock = crate::hosted::lock(dir)?;
    let all = pack(dir)?;
    let mut door = Server::start(&Identity::load_or_make(dir)?, port)?;
    if door.port() != port {
        return Err(format!("Port {port} is in use."));
    }
    event(format_args!(
        "waiting for the owner to fetch it: {} bytes",
        all.len()
    ));
    let mut heard = Instant::now();
    let mut links: Vec<(Box<dyn Link>, bool, Instant)> = Vec::new();
    while heard.elapsed() < patience && !stop() {
        while let Some(l) = door.accept() {
            links.push((l, false, Instant::now()));
        }
        let mut gave = false;
        links.retain_mut(|(l, known, since)| {
            while let Some(e) = l.poll() {
                let LinkEvent::Message(m) = e else {
                    return false;
                };
                if !*known {
                    if let Some(ToServer::Control {
                        protocol,
                        key,
                        proof,
                    }) = ToServer::decode(&m)
                    {
                        let c = l.connection().unwrap_or_default();
                        *known =
                            protocol == PROTOCOL && key == *owner && proven_owner(&key, &c, &proof);
                    }
                    if !*known {
                        l.close(MOVING);
                        return false;
                    }
                    heard = Instant::now();
                    continue;
                }
                match Order::decode(&m) {
                    Some(Order::Fetch {
                        what: What::Everything,
                        at,
                    }) => {
                        heard = Instant::now();
                        l.send(
                            true,
                            Told::Part(Part::of(What::Everything, &all, at)).encode(),
                        );
                    }
                    Some(Order::Got) => {
                        gave = true;
                        return true;
                    }
                    _ => {}
                }
            }
            *known || since.elapsed() < Duration::from_secs(10)
        });
        if gave {
            // (First that, then the word: he may start it at once.)
            let marked = away::went_home(dir);
            let word = if marked.is_ok() { HANDED_OVER } else { MOVING };
            for (l, known, _) in &mut links {
                l.close(if *known { word } else { MOVING });
            }
            marked?;
            event("its owner has the zone at home again");
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    for (l, ..) in &mut links {
        l.close(MOVING);
    }
    Ok(false)
}

/// How a homecoming ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Home {
    /// The server has let go.
    Sure,
    /// Everything is here, but whether the server knows that wasn't heard.
    Unsure,
}

enum Step {
    /// Next try to connect.
    Call(Instant),
    Fetch {
        link: Box<dyn Link>,
        greeted: bool,
        pieces: Pieces,
    },
    /// All of it is in its place; waiting for the last word.
    Told(Box<dyn Link>, Instant),
    Over,
}

/// At home: fetches a zone that was told to go home.
pub struct Homecoming {
    to: Target,
    who: Fingerprint,
    key: Key,
    /// The zone's folder here, and where the archive is unpacked first.
    dir: PathBuf,
    part: PathBuf,
    old: PathBuf,
    step: Step,
    heard: Instant,
    so_far: (u32, u32),
    patience: Duration,
}

impl Homecoming {
    /// `dir`: the zone's folder at home; `old`: where what is in it goes.
    pub fn new(to: Target, who: Fingerprint, key: Key, dir: &Path, old: &Path) -> Homecoming {
        Homecoming {
            to,
            who,
            key,
            dir: dir.to_owned(),
            part: old.join(format!(
                "coming home {}",
                dir.file_name().unwrap_or_default().to_string_lossy()
            )),
            old: old.to_owned(),
            step: Step::Call(Instant::now()),
            heard: Instant::now(),
            so_far: (0, 0),
            patience: Duration::from_secs(120),
        }
    }

    /// Bytes here, of how many.
    pub fn so_far(&self) -> (u32, u32) {
        self.so_far
    }

    /// Whether giving up now leaves everything at the server.
    pub fn may_stop(&self) -> bool {
        !matches!(self.step, Step::Told(..))
    }

    /// `Some`: it is over.
    pub fn poll(&mut self) -> Option<Result<Home, String>> {
        let again = || Step::Call(Instant::now() + Duration::from_secs(1));
        if self.heard.elapsed() > self.patience && self.may_stop() {
            self.step = Step::Over;
            return Some(Err(
                "The server didn't answer. The zone is still there and starts again there within \
                 ten minutes. Try again then."
                    .into(),
            ));
        }
        match std::mem::replace(&mut self.step, Step::Over) {
            Step::Over => None,
            Step::Call(at) => {
                self.step = if Instant::now() < at {
                    Step::Call(at)
                } else {
                    match net::quic::connect(self.to.clone(), Some(self.who)) {
                        Ok(link) => Step::Fetch {
                            link: Box::new(link),
                            greeted: false,
                            pieces: Pieces::default(),
                        },
                        Err(_) => again(),
                    }
                };
                None
            }
            Step::Fetch {
                mut link,
                mut greeted,
                mut pieces,
            } => {
                if !greeted {
                    if let Some(c) = link.connection() {
                        greeted = true;
                        let hello = ToServer::Control {
                            protocol: PROTOCOL,
                            key: self.key.id(),
                            proof: self.key.prove_owner(&c),
                        };
                        link.send(true, hello.encode());
                    }
                }
                while let Some(e) = link.poll() {
                    let LinkEvent::Message(m) = e else {
                        self.step = again();
                        return None;
                    };
                    let p = match Told::decode(&m) {
                        Some(Told::Part(p)) if p.what == What::Everything => p,
                        // The zone hasn't ended yet.
                        Some(Told::No(_)) => {
                            link.close("");
                            self.step = again();
                            return None;
                        }
                        _ => continue,
                    };
                    self.heard = Instant::now();
                    match pieces.take(p, MOST) {
                        Ok(None) => self.so_far = pieces.so_far(),
                        Ok(Some(all)) => {
                            self.so_far = (all.len() as u32, all.len() as u32);
                            // In its place first; until the server has let go it
                            // still counts as living there.
                            let in_place =
                                unpack(&all, &self.part, &self.who).and_then(|()| self.move_in());
                            if let Err(e) = in_place {
                                link.close("");
                                return Some(Err(format!(
                                    "{e} The zone is still on the server and starts again there."
                                )));
                            }
                            link.send(true, Order::Got.encode());
                            self.step = Step::Told(link, Instant::now());
                            return None;
                        }
                        Err(e) => return Some(Err(e)),
                    }
                }
                if greeted {
                    for o in pieces.asks(What::Everything) {
                        link.send(true, o.encode());
                    }
                }
                self.step = Step::Fetch {
                    link,
                    greeted,
                    pieces,
                };
                None
            }
            Step::Told(mut link, since) => {
                let mut sure = None;
                while let Some(e) = link.poll() {
                    if let LinkEvent::Closed(why) = e {
                        sure = Some(if why == HANDED_OVER {
                            Home::Sure
                        } else {
                            Home::Unsure
                        });
                    }
                }
                if since.elapsed() > Duration::from_secs(30) {
                    sure.get_or_insert(Home::Unsure);
                }
                let Some(sure) = sure else {
                    self.step = Step::Told(link, since);
                    return None;
                };
                if sure == Home::Sure {
                    if let Err(e) = away::Away::clear(&self.dir) {
                        event(format_args!("ERROR {e}"));
                    }
                }
                Some(Ok(sure))
            }
        }
    }

    /// The zone's folder is what came; what was in it is put aside.
    fn move_in(&self) -> Result<(), String> {
        // (Not while another window runs it here.)
        drop(crate::hosted::lock(&self.dir)?);
        let mark = away::Away::open(&self.dir).unwrap_or_default();
        away::Away {
            arrived: true,
            here: false,
            ..mark
        }
        .save(&self.part)?;
        let aside = away::put_aside(&self.dir, &self.old)?;
        away::rename_patiently(&self.part, &self.dir).map_err(|e| {
            let _ = away::rename_patiently(&aside, &self.dir);
            format!("The zone's folder here can't be replaced ({e}).")
        })
    }
}
