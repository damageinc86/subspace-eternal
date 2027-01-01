//! The whole life of a server folder, over the real network.

use crate::run;
use crate::run::{last, port, run};
use net::cert::Fingerprint;
use net::control::{Order, Remote};
use net::player::Key;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use zones::away::{self, Kind, Made, System};
use zones::beacon::{self, BeaconFile};
use zones::home::{Home, Homecoming};
use zones::hosted::{self, Settings};
use zones::lan::testzone;

struct Pc {
    data: PathBuf,
    base: PathBuf,
    beacon: BeaconFile,
    bytes: Vec<u8>,
    dir: PathBuf,
    port: u16,
}

/// (Ports below 32768: above, any program may be given one at random.)
impl Pc {
    fn new(name: &str, port: u16) -> Pc {
        Pc::with(name, port, testzone::build, "warzone night")
    }

    fn with(name: &str, port: u16, build: fn(&Path), key: &str) -> Pc {
        let base = testzone::folder(name);
        build(&base);
        let bytes = beacon::export(&base, key, &[]).unwrap();
        let beacon = beacon::read(&bytes).unwrap();
        let data = base.join("pc");
        let (dir, mut s) = hosted::open(&data, &beacon);
        s.port = port;
        // It ran at home before, so it has a key and records.
        let h = hosted::start(&dir, &beacon, &bytes, &s, [1; 32]).unwrap();
        assert_eq!(h.port(), port);
        drop(h);
        Pc {
            data,
            base,
            beacon,
            bytes,
            dir,
            port,
        }
    }

    fn key(&self) -> Key {
        hosted::control_key(&self.data).unwrap()
    }

    fn who(&self) -> Fingerprint {
        away::identity(&self.dir).unwrap()
    }

    fn make(&self) -> PathBuf {
        let program = self.base.join("program");
        std::fs::write(&program, b"program").unwrap();
        let folder = self.dir.file_name().unwrap().to_string_lossy();
        let m = Made::new(Kind::Zone, &folder, "Warzone Night", Some(self.key().id())).unwrap();
        away::make(
            &self.base.join("servers"),
            System::Linux,
            &program,
            &m,
            &self.dir,
            self.port,
        )
        .unwrap()
    }

    fn connect(&self) -> Remote {
        let to = std::net::SocketAddr::from(([127, 0, 0, 1], self.port));
        Remote::connect(to, Some(self.who()), self.key()).unwrap()
    }

    /// At the controls of the zone on the server, with all it tells.
    fn controls(&self) -> Remote {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            let mut r = self.connect();
            loop {
                assert!(Instant::now() < end, "no controls");
                if r.poll().is_err() {
                    break;
                }
                if r.ready() && r.settings().is_some() && r.beacon().is_some() {
                    return r;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn told(&self, r: &Remote) -> Settings {
        let t = String::from_utf8(r.settings().unwrap().to_vec()).unwrap();
        Settings::parse(&t, &self.beacon)
    }
}

/// As copying a folder over another does it.
fn upload(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_dir() {
            upload(&e.path(), &to.join(e.file_name()));
        } else {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

struct Machine {
    quit: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<Result<String, String>>>,
}

impl Machine {
    fn start(root: &Path) -> Machine {
        let quit = Arc::<AtomicBool>::default();
        let (root, q) = (root.to_owned(), quit.clone());
        let thread = std::thread::spawn(move || run(&root, &q));
        Machine {
            quit,
            thread: Some(thread),
        }
    }

    /// Until it ends by itself.
    fn ended(mut self) -> Result<String, String> {
        let t = self.thread.take().unwrap();
        let end = Instant::now() + Duration::from_secs(30);
        while !t.is_finished() {
            assert!(Instant::now() < end, "it runs on");
            std::thread::sleep(Duration::from_millis(10));
        }
        t.join().unwrap()
    }

    fn pull_the_plug(self) -> Result<String, String> {
        self.quit.store(true, Relaxed);
        self.ended()
    }
}

fn until(r: &mut Remote, f: impl Fn(&Remote) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !f(r) {
        r.poll().unwrap();
        assert!(Instant::now() < end, "never happens");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn until_lost(r: &mut Remote) -> String {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Err(e) = r.poll() {
            return e;
        }
        assert!(Instant::now() < end, "never lost");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn come_home(pc: &Pc) -> Homecoming {
    let to = net::quic::Target::read("127.0.0.1", pc.port).unwrap();
    Homecoming::new(to, pc.who(), pc.key(), &pc.dir, &pc.data.join("old zones"))
}

fn arrive(mut h: Homecoming) -> Result<Home, String> {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(r) = h.poll() {
            return r;
        }
        assert!(Instant::now() < end, "never home");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Zones with the newer modes, made in the Game mode builder (the owner's
/// server said "kind must be none, carry, ...": its program was older than
/// Team versus).
#[test]
fn the_newer_modes_run_on_a_server() {
    for (name, port, build, key, arenas) in [
        (
            "headless-duels",
            29313,
            testzone::build_duels as fn(&Path),
            "duels",
            2,
        ),
        ("headless-wasps", 29314, testzone::build_wasp, "wasps", 1),
        ("headless-king", 29315, testzone::build_king, "crown", 1),
    ] {
        let pc = Pc::with(name, port, build, key);
        let vps = pc.base.join("vps");
        upload(&pc.make(), &vps);
        let m = Machine::start(&vps);
        let r = pc.controls();
        assert_eq!(r.arenas.len(), arenas, "{name}");
        assert!(last(&vps).contains("runs on port"), "{}", last(&vps));
        drop(r);
        m.pull_the_plug().unwrap();
        let _ = std::fs::remove_dir_all(&pc.base);
    }
}

#[test]
fn a_zone_lives_on_a_server_and_comes_home() {
    let pc = Pc::new("headless-life", 29310);
    let made = pc.make();
    let text = std::fs::read_to_string(made.join("START HERE.txt")).unwrap();
    assert!(text.contains("port 29310") && text.contains("sh start.sh"));
    // The owner's own key isn't in it.
    let secret = std::fs::read(pc.data.join(hosted::CONTROL_KEY)).unwrap();
    for f in files(&made) {
        assert_ne!(std::fs::read(&f).unwrap(), secret, "{f:?}");
    }
    let vps = pc.base.join("vps");
    upload(&made, &vps);
    let m = Machine::start(&vps);
    let mut r = pc.controls();
    assert_eq!(r.name, "Warzone Night");
    assert_eq!(r.beacon().unwrap(), &pc.bytes[..]);
    assert!(!vps.join("from home").exists(), "used up");
    assert_eq!(port(&vps), 29310);
    // Bots that stay, and other settings, which wait for the next start.
    let mut l = bots::lineup::Lineup::default();
    l.add_set(&bots::set::builtin_sets()[0]);
    r.order_bots(0, zones::lan::orders::message(&l, Some));
    r.order(&Order::KeepBots { arena: 0 });
    r.order(&Order::Settings("name = Night Two\nplayers = 40".into()));
    until(&mut r, |r| {
        r.settings().is_some_and(|_| {
            let s = pc.told(r);
            s.name == "Night Two" && s.most == 40 && !s.kept.is_empty()
        })
    });
    r.order(&Order::Settings("players = 4000".into()));
    until(&mut r, |r| !r.refused.is_empty());
    assert!(r.refused.remove(0).contains("From 1 to 128"));
    r.order(&Order::Restart);
    until_lost(&mut r);
    let mut r = pc.controls();
    assert_eq!(r.name, "Night Two");
    assert_eq!(r.arenas[0].1.bots.bots.len(), l.bots.len());

    // A newer beacon from afar; another zone's isn't taken, nor junk.
    r.send_beacon(b"junk".to_vec());
    until(&mut r, |r| !r.refused.is_empty());
    let mut other = pc.beacon.clone();
    other.number = "another".into();
    r.refused.clear();
    r.send_beacon(beacon::write(&other));
    until(&mut r, |r| !r.refused.is_empty());
    assert!(r.refused[0].contains("another zone's"));
    let mut newer = pc.beacon.clone();
    newer.arenas[1].rule.most = 44;
    let newer = beacon::write(&newer);
    r.send_beacon(newer.clone());
    until_lost(&mut r);
    let r = pc.controls();
    assert_eq!(r.beacon().unwrap(), &newer[..]);
    drop(r);

    // The computer restarts; then the folder is made again and copied over.
    assert_eq!(m.pull_the_plug().unwrap(), "Stopped.");
    let m = Machine::start(&vps);
    assert_eq!(pc.controls().name, "Night Two");
    m.pull_the_plug().unwrap();
    upload(&pc.make(), &vps);
    let m = Machine::start(&vps);
    let mut r = pc.controls();
    assert_eq!(r.beacon().unwrap(), &pc.bytes[..], "the folder's");
    assert_eq!(pc.told(&r).name, "Night Two", "the server's");
    assert_eq!(r.arenas[0].1.bots.bots.len(), l.bots.len());

    // Home again: whoever isn't the owner gets nothing.
    let mark = |d: &Path| std::fs::write(d.join("scores/mark.txt"), b"made there").unwrap();
    let there = vps.join("data/hosted").join(pc.dir.file_name().unwrap());
    mark(&there);
    r.order(&Order::GoHome);
    until_lost(&mut r);
    let thief = net::player::Key::at(&pc.base.join("thief.key")).unwrap();
    let to = net::quic::Target::read("127.0.0.1", pc.port).unwrap();
    let mut t = Homecoming::new(
        to,
        pc.who(),
        thief,
        &pc.base.join("t"),
        &pc.base.join("told"),
    );
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(3) {
        assert_eq!(t.poll(), None);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(t.so_far(), (0, 0));
    drop(t);
    assert_eq!(arrive(come_home(&pc)), Ok(Home::Sure));
    assert_eq!(m.ended().unwrap(), "The zone is at its owner's home again.");
    assert_eq!(
        std::fs::read(pc.dir.join("scores/mark.txt")).unwrap(),
        b"made there"
    );
    let (_, s) = hosted::open(&pc.data, &pc.beacon);
    assert_eq!((&s.name[..], s.most), ("Night Two", 40));
    assert_eq!(
        std::fs::read_dir(pc.data.join("old zones"))
            .unwrap()
            .count(),
        1
    );

    // There it doesn't start any more, until a new folder comes.
    let e = Machine::start(&vps).ended().unwrap();
    assert!(e.contains("brought home"), "{e}");
    std::fs::write(pc.dir.join("scores/mark.txt"), b"made at home").unwrap();
    upload(&pc.make(), &vps);
    let m = Machine::start(&vps);
    let mut r = pc.controls();
    assert_eq!(
        std::fs::read(there.join("scores/mark.txt")).unwrap(),
        b"made at home"
    );
    r.order(&Order::ShutDown);
    let end = m.ended().unwrap();
    assert!(end.contains("shut it down"), "{end}");
}

/// A folder is copied over one that runs, half of it or all, and only then
/// started again from afar.
#[test]
fn an_upload_over_a_running_zone() {
    let mut pc = Pc::new("headless-over", 29430);
    let vps = pc.base.join("vps");
    upload(&pc.make(), &vps);
    let m = Machine::start(&vps);
    drop(pc.controls());
    // A newer beacon, and half of its upload is missing.
    let mut newer = pc.beacon.clone();
    newer.arenas[1].rule.most = 44;
    pc.bytes = beacon::write(&newer);
    std::fs::write(pc.dir.join("zone.beacon"), &pc.bytes).unwrap();
    let made = pc.make();
    upload(&made, &vps);
    let m2 = Made::open(&made).unwrap();
    let list = format!("from home/{}/list.txt", m2.upload);
    std::fs::remove_file(vps.join(&list)).unwrap();
    let mut r = pc.controls();
    r.order(&Order::Restart);
    until_lost(&mut r);
    let mut r = pc.controls();
    assert_ne!(r.beacon().unwrap(), &pc.bytes[..]);
    // (The zone answers a moment before its status is written.)
    let says = |whole: bool| {
        let end = Instant::now() + Duration::from_secs(20);
        while last(&vps).contains("isn't whole") == whole {
            assert!(Instant::now() < end, "{}", last(&vps));
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    says(false);
    // The rest arrives.
    std::fs::copy(made.join(&list), vps.join(&list)).unwrap();
    r.order(&Order::Restart);
    until_lost(&mut r);
    assert_eq!(pc.controls().beacon().unwrap(), &pc.bytes[..]);
    says(true);
    m.pull_the_plug().unwrap();
}

/// It was played at home and there; the owner says which records count. And
/// the port is what it is at home.
#[test]
fn the_owner_says_whose_records_count() {
    let mut pc = Pc::new("headless-which", 29450);
    let vps = pc.base.join("vps");
    upload(&pc.make(), &vps);
    let once = |pc: &Pc| {
        let m = Machine::start(&vps);
        drop(pc.controls());
        m.pull_the_plug().unwrap();
    };
    once(&pc);
    let dir = vps.join("data/hosted").join(pc.dir.file_name().unwrap());
    std::fs::write(dir.join("scores/mark.txt"), b"there").unwrap();
    std::fs::write(pc.dir.join("scores/mark.txt"), b"home").unwrap();
    let mark = || std::fs::read(dir.join("scores/mark.txt")).unwrap();
    pc.port = 29452;
    let (_, mut s) = hosted::open(&pc.data, &pc.beacon);
    s.port = pc.port;
    hosted::save(&pc.dir, &s).unwrap();
    upload(&pc.make(), &vps);
    once(&pc);
    assert_eq!((mark(), port(&vps)), (b"there".to_vec(), 29452));
    let made = pc.make();
    let mut m = Made::open(&made).unwrap();
    m.replace = true;
    let program = pc.base.join("program");
    let at = pc.base.join("servers");
    let made = away::make(&at, System::Linux, &program, &m, &pc.dir, pc.port).unwrap();
    upload(&made, &vps);
    once(&pc);
    assert_eq!(mark(), b"home");
    let old = std::fs::read_dir(vps.join("data/old")).unwrap();
    assert_eq!(old.count(), 1, "put aside");
    // Settings changed at home count if he says so; who was made an owner on
    // the server stays one, and so do the records.
    let zone_txt =
        |d: &Path| net::veil::read_text(&d.join("zone.txt"), Default::default()).unwrap();
    let (_, mut s) = hosted::open(&pc.data, &pc.beacon);
    s.owners = vec![[7; 32]];
    hosted::save(&dir, &s).unwrap();
    s.owners = vec![[8; 32]];
    s.name = "Changed at home".into();
    s.most = 33;
    hosted::save(&pc.dir, &s).unwrap();
    std::fs::write(dir.join("scores/mark.txt"), b"there").unwrap();
    for settings in [false, true] {
        let made = pc.make();
        let mut m = Made::open(&made).unwrap();
        m.settings = settings;
        let made = away::make(&at, System::Linux, &program, &m, &pc.dir, pc.port).unwrap();
        upload(&made, &vps);
        once(&pc);
        let now = Settings::parse(&zone_txt(&dir), &pc.beacon);
        assert_eq!(now.name == "Changed at home" && now.most == 33, settings);
        assert!(now.owners.contains(&[7; 32]));
        assert_eq!(now.owners.contains(&[8; 32]), settings);
        assert_eq!(mark(), b"there");
    }
    // Somebody has the port: it takes no other one.
    let _taken = std::net::UdpSocket::bind(("0.0.0.0", pc.port)).unwrap();
    let e = Machine::start(&vps).ended().unwrap_err();
    assert!(e.contains("Port 29452 is used"), "{e}");
}

/// The owner's PC fails after everything arrived: nothing old is taken for
/// the newest, neither here nor there.
#[test]
fn the_pc_fails_at_the_last_moment() {
    let pc = Pc::new("headless-last", 29470);
    away::Away {
        address: "127.0.0.1".into(),
        ..Default::default()
    }
    .save(&pc.dir)
    .unwrap();
    let vps = pc.base.join("vps");
    upload(&pc.make(), &vps);
    let m = Machine::start(&vps);
    let mut r = pc.controls();
    let dir = vps.join("data/hosted").join(pc.dir.file_name().unwrap());
    std::fs::write(dir.join("scores/mark.txt"), b"there").unwrap();
    r.order(&Order::GoHome);
    until_lost(&mut r);
    let mut h = come_home(&pc);
    let end = Instant::now() + Duration::from_secs(30);
    while h.may_stop() {
        assert_eq!(h.poll(), None);
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1));
    }
    // (Now the power goes.)
    assert!(m.ended().unwrap().contains("home again"));
    std::mem::forget(h);
    let a = away::Away::open(&pc.dir).unwrap();
    assert!(a.arrived && a.address == "127.0.0.1");
    let mark = |d: &Path| std::fs::read(d.join("scores/mark.txt")).unwrap();
    assert_eq!(mark(&pc.dir), b"there");
    upload(&pc.make(), &vps);
    let m = Machine::start(&vps);
    drop(pc.controls());
    assert_eq!(mark(&dir), b"there");
    m.pull_the_plug().unwrap();
}

/// Nobody comes for it, or he goes away halfway: it runs on where it is.
#[test]
fn a_zone_nobody_fetches_stays() {
    let pc = Pc::new("headless-stays", 29330);
    let vps = pc.base.join("vps");
    upload(&pc.make(), &vps);
    let m = Machine::start(&vps);
    drop(pc.controls());
    m.pull_the_plug().unwrap();
    let dir = vps.join("data/hosted").join(pc.dir.file_name().unwrap());
    let over = |t| zones::home::hand_over(&dir, pc.port, &pc.key().id(), t, || false);
    assert_eq!(over(Duration::from_millis(300)), Ok(false));
    assert!(pc.dir.join("zone.beacon").is_file());
    let m = Machine::start(&vps);
    drop(pc.controls());
    m.pull_the_plug().unwrap();
}

#[test]
fn half_an_upload_is_not_run() {
    let pc = Pc::new("headless-half", 29350);
    let vps = pc.base.join("vps");
    let made = pc.make();
    upload(&made, &vps);
    let from = std::fs::read_dir(vps.join("from home"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::write(from.join("zone.beacon"), b"half").unwrap();
    let e = Machine::start(&vps).ended().unwrap_err();
    assert!(e.contains("isn't whole (zone.beacon)"), "{e}");
    assert!(!vps.join("data").exists());
    std::fs::remove_file(vps.join("made.txt")).unwrap();
    assert!(Machine::start(&vps).ended().is_err());
    assert_eq!(last(&vps), "It hasn't run yet.");
    // Used where it was made: the next one gets a place of its own.
    std::fs::create_dir(made.join("data")).unwrap();
    let second = pc.make();
    assert_ne!(second, made);
    assert_eq!(pc.make(), second, "replaced");
}

#[test]
fn a_directory_on_a_server_keeps_its_pilots() {
    let base = testzone::folder("headless-directory");
    let home = base.join("directory");
    let mut s = directory::Settings {
        name: "First".into(),
        port: 29370,
        pilots: directory::Pilots::Here,
        ..Default::default()
    };
    drop(directory::start(&home, &s).unwrap());
    let program = base.join("program");
    std::fs::write(&program, b"program").unwrap();
    let make = |s: &directory::Settings| {
        s.save(&home).unwrap();
        let m = Made::new(Kind::Directory, "directory", &s.name, None).unwrap();
        away::make(
            &base.join("servers"),
            System::Windows,
            &program,
            &m,
            &home,
            s.port,
        )
        .unwrap()
    };
    let made = make(&s);
    let cmd = std::fs::read(made.join("start.cmd")).unwrap();
    assert!(cmd.windows(2).any(|w| w == b"\r\n"));
    let vps = base.join("vps");
    upload(&made, &vps);
    let up = |name: &str| {
        let m = Machine::start(&vps);
        let end = Instant::now() + Duration::from_secs(20);
        while !last(&vps).contains(name) {
            assert!(Instant::now() < end, "{}", last(&vps));
            std::thread::sleep(Duration::from_millis(20));
        }
        m.pull_the_plug().unwrap();
    };
    up("\"First\" runs on port 29370");
    let mark = vps.join("data/directory/pilots/mark");
    std::fs::write(&mark, b"x").unwrap();
    s.name = "Second".into();
    upload(&make(&s), &vps);
    up("\"Second\" runs");
    assert!(mark.is_file());
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_dir() {
            out.extend(files(&e.path()));
        } else {
            out.push(e.path());
        }
    }
    out
}

/// For the automatic checks, which start the folder with its own scripts
/// (`.github/workflows/ci.yml`): make one in SSR_TRY with SSR_PROGRAM.
#[test]
#[ignore = "only with its scripts"]
fn real_1_make() {
    let at = PathBuf::from(std::env::var_os("SSR_TRY").unwrap());
    let program = PathBuf::from(std::env::var_os("SSR_PROGRAM").unwrap());
    let pc = Pc::new("headless-real", 29390);
    let folder = pc.dir.file_name().unwrap().to_string_lossy();
    let owner = Some(pc.key().id());
    let m = Made::new(Kind::Zone, &folder, "Real Night", owner).unwrap();
    let sys = if cfg!(windows) {
        System::Windows
    } else {
        System::Linux
    };
    let made = away::make(&at, sys, &program, &m, &pc.dir, pc.port).unwrap();
    // What the owner keeps at home, for the next test.
    let keep = at.join("pc");
    std::fs::create_dir_all(&keep).unwrap();
    std::fs::copy(pc.data.join(hosted::CONTROL_KEY), keep.join("key")).unwrap();
    std::fs::copy(pc.dir.join("server.cert"), keep.join("server.cert")).unwrap();
    let made = made.to_string_lossy().replace('\\', "/");
    std::fs::write(at.join("where.txt"), made).unwrap();
}

#[test]
#[ignore = "only with its scripts"]
fn real_2_reach() {
    let keep = PathBuf::from(std::env::var_os("SSR_TRY").unwrap()).join("pc");
    let who = away::identity(&keep).unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let to = std::net::SocketAddr::from(([127, 0, 0, 1], 29390));
        let mut r = Remote::connect(to, Some(who), Key::at(&keep.join("key")).unwrap()).unwrap();
        while r.poll().is_ok() && Instant::now() < end {
            if r.ready() {
                assert_eq!(r.name, "Warzone Night");
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(Instant::now() < end, "can't be reached");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// A pilot database on a server, and a directory there that points to it.
#[test]
fn a_database_is_made_and_runs() {
    use accounts::pilot::{enter, make, Found, Talk};
    accounts::lock::light_work();
    let base = testzone::folder("headless-database");
    let (one, two) = (base.join("one"), base.join("two"));
    std::fs::create_dir_all(&one).unwrap();
    std::fs::create_dir_all(&two).unwrap();
    run::new_database(&one, " Our pilots ").unwrap();
    assert!(run::new_database(&one, "Again").is_err(), "it stays");
    assert_eq!(run::port(&one), directory::DATABASE_PORT);
    let port = |root: &Path, p: u16| {
        let dir = root.join("data/directory");
        let mut s = directory::Settings::open(&dir);
        s.port = p;
        s.save(&dir).unwrap();
    };
    port(&one, 29451);
    assert!(run::new_directory(&two, "Two", "db no address at all").is_err());
    run::new_directory(&two, "Two", "db 127.0.0.1:29451").unwrap();
    port(&two, 29452);
    let says = |at: &Path, what: &str| {
        let end = Instant::now() + Duration::from_secs(30);
        while !run::last(at).contains(what) {
            assert!(Instant::now() < end, "{what}: {}", run::last(at));
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let (m, d) = (Machine::start(&one), Machine::start(&two));
    says(&one, "The PFRS \"Our pilots\" runs on port 29451.");
    says(&one, "Recovery emails: off");
    says(&two, "Its pilots are those of the PFRS at 127.0.0.1:29451.");
    let talk = |port: u16| {
        let to = net::quic::Target::read("127.0.0.1", port).unwrap();
        Talk::begin(Box::new(net::quic::connect(to, None).unwrap())).unwrap()
    };
    let there = |port: u16| match talk(port) {
        Found::Here(t) => t,
        Found::Elsewhere(_) => panic!(),
    };
    assert!(matches!(talk(29452), Found::Elsewhere(a) if a == "127.0.0.1:29451"));
    let who = ("Davefirst", "seven red tigers", "");
    let dave = make(&base.join("pc"), &mut there(29451), who, "", None).unwrap();
    // An account for emails is typed into a file, and taken from there.
    let mail = one.join("mail.txt");
    std::fs::write(&mail, "address = me@gmail.com\npassword = abcd efgh\n").unwrap();
    says(&one, "Recovery emails: on");
    assert!(!mail.exists());
    says(&one, "Pilots: 1, 0 of them online.");
    let t = run::last(&one);
    assert!(!t.contains("Davefirst") && !t.contains("gmail"), "{t}");
    // Nobody may say there whose name it is.
    let orders = one.join("data/directory/directories.txt");
    std::fs::write(&orders, "release Davefirst\n127.0.0.1:29452\n").unwrap();
    while orders.exists() {
        std::thread::sleep(Duration::from_millis(50));
    }
    m.pull_the_plug().unwrap();
    let m = Machine::start(&one);
    says(&one, "Pilots: 1");
    says(&one, "Recovery emails: on");
    let who = ("Davefirst", "seven red tigers");
    let lap = enter(&base.join("laptop"), &mut there(29451), who, "").unwrap();
    assert_eq!((lap.id, &lap.name[..]), (dave.id, "Davefirst"));
    m.pull_the_plug().unwrap();
    d.pull_the_plug().unwrap();
}

/// The folder of a directory, made at home, copied into the folder of a PFRS by
/// mistake (owner, 2027-01-01): the PFRS stays what it is, and it is said.
#[test]
fn a_directory_copied_over_a_pfrs_changes_nothing() {
    let base = testzone::folder("headless-wrong-folder");
    let (vps, home) = (base.join("vps"), base.join("home"));
    std::fs::create_dir_all(&vps).unwrap();
    run::new_database(&vps, "Our pilots").unwrap();
    let dir = vps.join("data/directory");
    let mut s = directory::Settings::open(&dir);
    s.port = 29461;
    s.save(&dir).unwrap();
    let says = |what: &str| {
        let end = Instant::now() + Duration::from_secs(20);
        while !last(&vps).contains(what) {
            assert!(Instant::now() < end, "{what}: {}", last(&vps));
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let pfrs = Machine::start(&vps);
    says("The PFRS \"Our pilots\" runs on port 29461.");

    let list = directory::Settings {
        name: "My list".into(),
        port: 29462,
        ..Default::default()
    };
    drop(directory::start(&home, &list).unwrap());
    list.save(&home).unwrap();
    let program = base.join("program");
    std::fs::write(&program, b"program").unwrap();
    for mine in [false, true] {
        let mut m = Made::new(Kind::Directory, "directory", "My list", None).unwrap();
        m.replace = mine;
        let servers = base.join("servers");
        let made = away::make(&servers, System::Linux, &program, &m, &home, 29462).unwrap();
        assert!(made.ends_with("subspace-eternal-directory"));
        upload(&made, &vps);
        // While the PFRS runs: the reason is said, not only that it can't.
        let e = run::run(&vps, &AtomicBool::new(false)).unwrap_err();
        assert!(e.contains("a folder of its own"), "{e}");
        assert!(!e.contains("zone"), "{e}");
    }
    pfrs.pull_the_plug().unwrap();
    let pfrs = Machine::start(&vps);
    says("The PFRS \"Our pilots\" runs on port 29461.");
    says("a folder of its own");
    pfrs.pull_the_plug().unwrap();
    // Said once: after that the folder is in order again.
    let pfrs = Machine::start(&vps);
    says("Recovery emails: off");
    assert!(!last(&vps).contains("its own"), "{}", last(&vps));
    pfrs.pull_the_plug().unwrap();
}

/// The download for a new directory: made where it runs, with nothing from home.
#[test]
fn a_directory_begins_on_the_server() {
    let base = testzone::folder("headless-new-directory");
    let (one, two) = (base.join("one"), base.join("two"));
    std::fs::create_dir_all(&one).unwrap();
    std::fs::create_dir_all(&two).unwrap();
    assert!(run::new_directory(&two, "Two", "no address at all").is_err());
    assert!(!two.join("made.txt").exists());
    run::new_directory(&one, " Dave's list ", "").unwrap();
    // (Its own port, for the test.)
    let dir = one.join("data/directory");
    let mut s = directory::Settings::open(&dir);
    assert_eq!((&s.name[..], s.links.len()), ("Dave's list", 0));
    s.port = 29411;
    s.save(&dir).unwrap();
    assert!(run::new_directory(&one, "Again", "").is_err(), "it stays");
    run::new_directory(&two, "Two", "127.0.0.1:29411").unwrap();
    let dir = two.join("data/directory");
    let mut s = directory::Settings::open(&dir);
    s.port = 29412;
    s.save(&dir).unwrap();
    let quit = Arc::<AtomicBool>::default();
    let run_it = |at: &Path| {
        let (at, quit) = (at.to_owned(), quit.clone());
        std::thread::spawn(move || run::run(&at, &quit))
    };
    let all = [run_it(&one), run_it(&two)];
    let end = Instant::now() + Duration::from_secs(60);
    let same = |at: &Path| run::last(at).contains("the same pilots");
    while !(same(&one) && same(&two)) {
        assert!(
            Instant::now() < end,
            "{}\n{}",
            run::last(&one),
            run::last(&two)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    // Both are in the test network the first one began, in its order.
    let says = |at: &Path, what: &str| {
        while !run::last(at).contains(what) {
            assert!(Instant::now() < end, "{what}: {}", run::last(at));
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    says(&one, "number 1 of 2 in line");
    says(&two, "number 2 of 2 in line");
    says(&two, "2 directories, all the same");
    says(&one, "Leads: this one.");
    // In a test the owner may say who leads.
    let write = |at: &Path, t: &str| {
        std::fs::write(at.join("data/directory/directories.txt"), t).unwrap();
    };
    write(&two, "lead\n");
    says(&one, "number 2 of 2 in line");
    says(&two, "number 1 of 2 in line");
    // It loses all, as if its disk had died, and gets it back from the other.
    accounts::lock::light_work();
    let l = net::quic::connect_to(
        net::quic::Target::read("127.0.0.1:29412", 7700).unwrap(),
        None,
        net::quic::Reach::Anywhere,
    );
    let accounts::pilot::Found::Here(mut t) =
        accounts::pilot::Talk::begin(Box::new(l.unwrap())).unwrap()
    else {
        panic!("no pilots there");
    };
    let who = ("Dave", "seven red tigers", "");
    accounts::pilot::make(&base.join("pc"), &mut t, who, "PC", None).unwrap();
    says(&one, "Pilots: 1");
    write(&one, "Short Times\n");
    let gone = one.join("data/directory/pilots-old-1");
    write(&two, "catastrophe\n");
    let gone2 = two.join("data/directory/pilots-old-1");
    while !gone2.is_dir() {
        assert!(Instant::now() < end, "{}", run::last(&two));
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!gone.exists());
    says(&two, "not in its line yet");
    says(&two, "Pilots: 1");
    says(&two, "the same pilots");
    // The owner throws it away on the second: that one begins a new one.
    let dir = two.join("data/directory");
    std::fs::write(dir.join("directories.txt"), "new test network\n").unwrap();
    says(&two, "only 1 directory!");
    says(&two, "number 1 of 1 in line");
    assert!(dir.join("pilots-old-2").is_dir());
    assert!(directory::Settings::open(&dir).links.is_empty());
    quit.store(true, Relaxed);
    for a in all {
        assert_eq!(a.join().unwrap().unwrap(), "Stopped.");
    }
}
