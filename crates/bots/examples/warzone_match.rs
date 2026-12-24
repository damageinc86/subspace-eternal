//! The match tester: plays Warzone Flagging bots against each other without
//! the game, faster than real time, and measures what they do. How to use
//! it, and what the numbers mean: `docs/WARZONE-MATCH-TESTER.md`.

use bots::runner::Runner;
use bots::set::{builtin_sets, WARZONE_SET};
use bots::warzone_live::Live;
use bots::warzone_team::Role;
use bots::warzone_tree::{alive, every_flag, flags_of, position};
use sim::cfg::Cfg;
use sim::flaggame::FlagState;
use sim::map::TileMap;
use sim::player::Player;
use sim::ship::Input;
use sim::world::{Event, World};
use sim::UNITS_PER_TILE;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const HELP: &str = "\
Plays Warzone Flagging bots against each other and measures what they do.

  cargo run --release -p bots --example warzone_match -- MAP.lvl SETTINGS.conf [options]

  --minutes N      length of each match (30)
  --matches N      how many, each with other starts (2)
  --jobs N         how many at the same time; at most one per processor core (2)
  --seed N         the first match's start; the next ones count on from it (1)
  --flags N        flags in play, instead of the settings' MaxFlags
  --drop-delay N   FlagDropDelay (1/100 s), instead of the settings'
  --trial          the idea behind `bots::trial::on` for one team only, the
                   other team in every second match, and a comparison
  --pace N         at least so many microseconds per tick (2000): routes are
                   searched beside the match and need real time
  --chat           print what the bots say
  --plans          print what the teams decide
  --lulls          print who is where when nobody has died for 25 s";

const TILE: f32 = UNITS_PER_TILE as f32;
/// Longer than this without a kill (ticks) is a lull.
const LULL: u32 = 2000;
/// A job given up within this time (ticks) was hardly worth taking.
const HASTY: u32 = 100;
/// As near as this (tiles) to a corridor's middle is in it.
const IN_CORRIDOR: f32 = 14.0;

#[derive(Clone, Debug, PartialEq)]
struct Options {
    map: String,
    settings: String,
    minutes: u32,
    matches: u32,
    jobs: u32,
    seed: i32,
    flags: Option<i16>,
    drop_delay: Option<i16>,
    trial: bool,
    pace: u64,
    chat: bool,
    plans: bool,
    lulls: bool,
}

impl Options {
    fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut o = Self {
            map: String::new(),
            settings: String::new(),
            minutes: 30,
            matches: 2,
            jobs: 2,
            seed: 1,
            flags: None,
            drop_delay: None,
            trial: false,
            pace: 2000,
            chat: false,
            plans: false,
            lulls: false,
        };
        // A settings file's numbers go up to 32767.
        let small = |n: u32| i16::try_from(n).map_err(|_| format!("{n} is too much"));
        let mut files = Vec::new();
        let mut args = args.into_iter();
        while let Some(a) = args.next() {
            let mut number = || -> Result<u32, String> {
                let n = args.next().ok_or(format!("{a} needs a number"))?;
                n.parse()
                    .map_err(|_| format!("{a} needs a number, not {n:?}"))
            };
            match a.as_str() {
                "--minutes" => o.minutes = number()?.max(1),
                "--matches" => o.matches = number()?.max(1),
                "--jobs" => o.jobs = number()?.max(1),
                "--seed" => o.seed = number()? as i32,
                "--flags" => o.flags = Some(small(number()?)?),
                "--drop-delay" => o.drop_delay = Some(small(number()?)?),
                "--pace" => o.pace = u64::from(number()?),
                "--trial" => o.trial = true,
                "--chat" => o.chat = true,
                "--plans" => o.plans = true,
                "--lulls" => o.lulls = true,
                _ if a.starts_with("--") => return Err(format!("no such option: {a}")),
                _ => files.push(a),
            }
        }
        match <[String; 2]>::try_from(files) {
            Ok([map, settings]) => {
                o.map = map;
                o.settings = settings;
                Ok(o)
            }
            Err(_) => Err("give a map and a settings file".into()),
        }
    }
}

/// How often something was so, of how often it was looked at.
#[derive(Clone, Copy, Debug, Default)]
struct Share {
    hits: u32,
    of: u32,
}

impl Share {
    fn count(&mut self, hit: bool) {
        self.hits += u32::from(hit);
        self.of += 1;
    }

    fn percent(self) -> f32 {
        100.0 * self.hits as f32 / self.of.max(1) as f32
    }
}

/// Time without a kill.
#[derive(Clone, Copy, Debug, Default)]
struct Lulls {
    since: u32,
    number: u32,
    ticks: u32,
    longest: u32,
}

impl Lulls {
    /// Something died at `tick`, or the match ended.
    fn end(&mut self, tick: u32) {
        let gap = tick - self.since;
        self.since = tick;
        if gap > LULL {
            self.number += 1;
            self.ticks += gap;
        }
        self.longest = self.longest.max(gap);
    }
}

/// How often pilots change their minds.
#[derive(Debug, Default)]
struct Jobs {
    now: BTreeMap<u16, (Role, u32)>,
    changes: u32,
    hasty: u32,
}

impl Jobs {
    fn see(&mut self, id: u16, role: Option<Role>, tick: u32) {
        let role = match role {
            // Dead, or not planned yet.
            None => {
                self.now.remove(&id);
                return;
            }
            // Attaching is a way to get to a job, not a job.
            Some(Role::Rejoin(..) | Role::Ride(_) | Role::Detach(_) | Role::Reinforce(..)) => {
                return;
            }
            Some(role) => role,
        };
        match self.now.get(&id) {
            Some((before, _)) if same_job(*before, role) => return,
            Some((_, since)) => {
                self.changes += 1;
                self.hasty += u32::from(tick - since < HASTY);
            }
            None => (),
        }
        self.now.insert(id, (role, tick));
    }
}

/// The same job, if perhaps at another spot. Another enemy is another job.
fn same_job(a: Role, b: Role) -> bool {
    match (a, b) {
        (Role::Intercept(x), Role::Intercept(y)) => x == y,
        _ => std::mem::discriminant(&a) == std::mem::discriminant(&b),
    }
}

/// Where pilots without flags are while their team has flags at home.
#[derive(Clone, Copy, Debug, Default)]
struct Places {
    /// By the flag room, last third, middle, entrance, elsewhere.
    pilots: [u32; 5],
    looks: u32,
}

/// What one match came to.
#[derive(Debug, Default)]
struct Tally {
    kills: [u32; 2],
    wins: [u32; 2],
    /// Flags held, summed up every second.
    flags: [u32; 2],
    greens: [u32; 2],
    taken: u32,
    dropped: u32,
    from_killed: u32,
    attached: u32,
    refused: BTreeMap<String, u32>,
    lulls: Lulls,
    jobs: Jobs,
    /// Seconds with four or more on the same enemy.
    herding: u32,
    /// Share of the corridor still ahead of the deepest attacker, summed.
    deepest: f32,
    besieged: u32,
    /// Defenders with an enemy near: holding, going out, giving ground,
    /// riding further in.
    ground: [u32; 4],
    stood: BTreeMap<u16, f32>,
    /// Somebody in the enemy's base while half of them or more are in ours.
    strike_back: Share,
    places: Places,
    /// Pilot-seconds on each job.
    doing: BTreeMap<String, u32>,
    thinking: Duration,
    ticks: u32,
}

/// A base's corridor, from its mouth to its flag room.
struct Corridor<'a>(&'a [bots::zero::math::Vector2f]);

impl Corridor<'_> {
    /// Tiles still to go for a pilot in it.
    fn to_go(&self, p: &Player) -> Option<f32> {
        let at = position(p);
        let near = |i: &usize| self.0[*i].distance(at);
        let i = (0..self.0.len()).min_by(|a, b| near(a).total_cmp(&near(b)))?;
        (near(&i) < IN_CORRIDOR).then(|| (self.0.len() - i) as f32)
    }
}

impl Tally {
    /// After every tick.
    fn events(&mut self, world: &World) {
        let team = |id: u16| {
            let p = world.players.get(id as usize)?;
            (p.frequency < 2).then_some(p.frequency as usize)
        };
        for e in &world.events {
            match e {
                Event::Killed { killer, .. } => {
                    self.lulls.end(self.ticks);
                    if let Some(f) = team(*killer) {
                        self.kills[f] += 1;
                    }
                }
                Event::FlagGameWon { frequency, .. } if *frequency < 2 => {
                    self.wins[*frequency as usize] += 1;
                }
                Event::FlagTaken { .. } => self.taken += 1,
                Event::FlagsDropped { count, .. } => self.dropped += u32::from(*count),
                Event::FlagsTransferred { count, .. } => self.from_killed += u32::from(*count),
                Event::Attached { .. } => self.attached += 1,
                Event::AttachRefused { reason, .. } => {
                    *self.refused.entry(format!("{reason:?}")).or_default() += 1;
                }
                Event::PrizeTaken { player, .. } => {
                    if let Some(f) = team(*player) {
                        self.greens[f] += 1;
                    }
                }
                _ => (),
            }
        }
    }

    fn jobs(&mut self, world: &World, live: &Live) {
        for p in &world.players {
            let role = alive(p).then(|| live.role(p.id)).flatten();
            self.jobs.see(p.id, role, self.ticks);
        }
    }

    /// Once a second: everything that is about where people are.
    fn look(&mut self, world: &World, live: &Live) {
        let mut on: BTreeMap<u16, u32> = BTreeMap::new();
        for p in world.players.iter().filter(|p| alive(p)) {
            if let Some(role) = live.role(p.id) {
                *self.doing.entry(job_name(role)).or_default() += 1;
                if let Role::Intercept(enemy) = role {
                    *on.entry(enemy).or_default() += 1;
                }
            }
        }
        self.herding += u32::from(on.values().any(|&n| n >= 4));
        let lines = live.corridors();
        let base = |freq: u16| {
            let (x, y) = live.home_of(freq)?;
            let room = bots::zero::math::v2(x as f32 + 0.5, y as f32 + 0.5);
            let end = |l: &&std::sync::Arc<Vec<_>>| {
                l.last()
                    .is_some_and(|e: &bots::zero::math::Vector2f| e.distance(room) < 30.0)
            };
            lines.iter().find(end).map(|l| Corridor(l))
        };
        for freq in 0..2u16 {
            self.flags[freq as usize] += flags_of(world, freq) as u32;
            if let Some(home) = base(freq) {
                self.defence(world, live, freq, &home, base(1 - freq).as_ref());
            }
        }
    }

    fn defence(
        &mut self,
        world: &World,
        live: &Live,
        freq: u16,
        home: &Corridor,
        theirs: Option<&Corridor>,
    ) {
        let Some(room) = live.home_of(freq) else {
            return;
        };
        let at_home = world.flag_game.flags.iter().any(|f| match *f {
            FlagState::OnMap { x, y, owner } => {
                owner == Some(freq) && (x - room.0).abs() + (y - room.1).abs() < 80
            }
            FlagState::Carried { player } => {
                let p = &world.players[player as usize];
                p.frequency == freq && home.to_go(p).is_some()
            }
        });
        if !at_home {
            self.stood
                .retain(|id, _| world.players[*id as usize].frequency != freq);
            return;
        }
        let length = home.0.len() as f32;
        let team = |own: bool| {
            world
                .players
                .iter()
                .filter(move |p| alive(p) && (p.frequency == freq) == own)
        };
        let foes: Vec<f32> = team(false).filter_map(|p| home.to_go(p)).collect();
        if let Some(deepest) = foes.iter().copied().min_by(f32::total_cmp) {
            self.besieged += 1;
            self.deepest += deepest / length;
        }
        if foes.len() >= 2 && foes.len() * 2 >= team(false).count() && !every_flag(world, freq) {
            let out = team(true).any(|p| theirs.is_some_and(|c| c.to_go(p).is_some()));
            self.strike_back.count(out);
        }
        self.places.looks += 1;
        for p in team(true).filter(|p| p.ship.flags == 0) {
            let left = home.to_go(p);
            let place = match left {
                None => 4,
                Some(d) if d <= 45.0 => 0,
                Some(d) if d < length * 0.38 => 1,
                Some(d) if d < length * 0.75 => 2,
                Some(_) => 3,
            };
            self.places.pilots[place] += 1;
            // Does he hold his ground?
            let fighting = left.filter(|&d| d >= 45.0 && foes.iter().any(|f| (f - d).abs() < 60.0));
            let before = match fighting {
                Some(d) => self.stood.insert(p.id, d),
                None => self.stood.remove(&p.id).and(None),
            };
            if let (Some(now), Some(before)) = (fighting, before) {
                let moved = now - before;
                let kind = match p.attached_to {
                    Some(_) if moved < -4.0 => 3,
                    _ if moved < -4.0 => 2,
                    _ if moved > 4.0 => 1,
                    _ => 0,
                };
                self.ground[kind] += 1;
            }
        }
    }

    fn report(&self) -> String {
        let seconds = |ticks: u32| ticks / 100;
        let share = |n: u32, of: u32| 100.0 * n as f32 / of.max(1) as f32;
        let ground: u32 = self.ground.iter().sum();
        let doing: u32 = self.doing.values().sum();
        let place = |i: usize| self.places.pilots[i] as f32 / self.places.looks.max(1) as f32;
        let lines = [
            format!(
                "wins {:?}   kills {:?}   share of the flags {:.0} % / {:.0} %   greens {:?}",
                self.wins,
                self.kills,
                share(self.flags[0], self.flags.iter().sum()),
                share(self.flags[1], self.flags.iter().sum()),
                self.greens
            ),
            format!(
                "flags picked up {}, dropped {}, won from carriers {}",
                self.taken, self.dropped, self.from_killed
            ),
            format!(
                "lulls (over {} s without a kill): {}, together {} s, the longest without a kill {} s",
                seconds(LULL),
                self.lulls.number,
                seconds(self.lulls.ticks),
                seconds(self.lulls.longest)
            ),
            format!(
                "jobs changed {} times, {} within a second; four or more on one enemy for {} s",
                self.jobs.changes, self.jobs.hasty, self.herding
            ),
            format!(
                "deepest attacker: {:.0} % of the corridor still ahead of him, on average",
                100.0 * self.deepest / self.besieged.max(1) as f32
            ),
            format!(
                "defenders near an enemy: hold {:.0} %, go out {:.0} %, give ground {:.0} %, ride further in {:.0} %",
                share(self.ground[0], ground),
                share(self.ground[1], ground),
                share(self.ground[2], ground),
                share(self.ground[3], ground)
            ),
            format!(
                "somebody in the enemy's base while half of them are in ours: {:.0} % of {} s",
                self.strike_back.percent(),
                self.strike_back.of
            ),
            format!(
                "pilots without flags, flags at home: flag room {:.1}, last third {:.1}, middle {:.1}, entrance {:.1}, elsewhere {:.1}",
                place(0),
                place(1),
                place(2),
                place(3),
                place(4)
            ),
            format!(
                "jobs: {}",
                most_first(&self.doing)
                    .iter()
                    .map(|(k, n)| format!("{k} {:.0} %", share(**n, doing)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            format!(
                "attached {} times; refused {:?}",
                self.attached,
                most_first(&self.refused)
            ),
            format!(
                "the bots took {:.2} ms a tick",
                self.thinking.as_secs_f64() * 1000.0 / f64::from(self.ticks.max(1))
            ),
        ];
        lines.map(|l| format!("  {l}\n")).concat()
    }
}

fn most_first(m: &BTreeMap<String, u32>) -> Vec<(&String, &u32)> {
    let mut v: Vec<_> = m.iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(*x.1));
    v
}

/// `Assault((1, 2), (3, 4))` as `Assault`.
fn job_name(role: Role) -> String {
    let full = format!("{role:?}");
    full.split('(').next().unwrap_or_default().to_owned()
}

fn who_is_where(world: &World, runner: &Runner, live: &Live) {
    for f in &world.flag_game.flags {
        if let FlagState::OnMap { x, y, owner } = f {
            let whose = owner.map_or("nobody's".into(), |o| format!("team {o}'s"));
            println!("    flag at ({x}, {y}), {whose}");
        }
    }
    for p in world.players.iter().filter(|p| alive(p)) {
        let at = position(p);
        println!(
            "    team {} {:10} {:10} at ({:.0}, {:.0}), {:.0} tiles/s, energy {} %, flags {}, {:?}",
            p.frequency,
            runner.name_of(p.id).unwrap_or("?"),
            format!("{:?}", p.kind),
            at.x,
            at.y,
            (p.ship.vx as f32).hypot(p.ship.vy as f32) * 100.0 / TILE,
            p.ship.energy * 100 / p.ship.max_energy.max(1),
            p.ship.flags,
            live.role(p.id)
        );
    }
}

fn play(o: &Options, map: TileMap, cfg: &Cfg, seed: i32, trial: Option<u16>) -> Tally {
    bots::trial::give(trial);
    let mut world = World::new(map);
    world.apply_cfg(cfg);
    let flags = &mut world.arena.flags;
    // As a zone's Warzone mode: dropped flags stay the team's.
    flags.flag_mode = 1;
    if let Some(n) = o.flags {
        flags.max_flags = n;
    }
    if let Some(n) = o.drop_delay {
        flags.flag_drop_delay = n;
    }
    // Without a seed there are no greens.
    world.greens.set_seed(seed);
    let mut runner = Runner::new(seed);
    let set = builtin_sets().into_iter().find(|s| s.name == WARZONE_SET);
    runner.lineup.load(&set.expect("the built-in Warzone set"));
    runner.lineup.deploy_all = true;
    runner.set_warzone(true);
    let mut tally = Tally::default();
    let pace = Duration::from_micros(o.pace);
    for tick in 0..o.minutes * 6000 {
        let start = Instant::now();
        tally.ticks = tick;
        runner.manage(&mut world, &[]);
        let mut keys = vec![Input::NONE; world.players.len()];
        for (id, input) in runner.inputs(&world) {
            keys[id as usize] = input;
        }
        tally.thinking += start.elapsed();
        world.step(&keys);
        runner.warzone_events(&world);
        tally.events(&world);
        let time = format!("{:4}:{:02}", tick / 6000, tick / 100 % 60);
        for (freq, id, text) in std::mem::take(&mut runner.warzone_chat) {
            if o.chat {
                let name = runner.name_of(id).unwrap_or("?");
                println!("{time} [{seed}] team {freq} {name}> {text}");
            }
        }
        for line in std::mem::take(&mut runner.events) {
            // (Where each pilot flies next is too much of it.)
            if o.plans && line.starts_with("Warzone ") && !line.contains("new destination") {
                println!("{time} [{seed}] {line}");
            }
        }
        let live = runner.warzone().expect("Warzone is on");
        tally.jobs(&world, live);
        if tick % 100 == 0 {
            tally.look(&world, live);
        }
        let quiet = tick - tally.lulls.since;
        if o.lulls && quiet >= 2500 && quiet % 1000 == 500 {
            println!("{time} [{seed}] {} s without a kill", quiet / 100);
            who_is_where(&world, &runner, live);
        }
        std::thread::sleep(pace.saturating_sub(start.elapsed()));
    }
    tally.ticks = o.minutes * 6000;
    tally.lulls.end(tally.ticks);
    tally
}

/// The team with the idea against the one without, over all matches.
fn compare(done: &[(i32, Option<u16>, Tally)]) -> String {
    let sum = |of: fn(&Tally) -> [u32; 2]| {
        let mut out = [0; 2];
        for (_, trial, t) in done {
            let with = trial.unwrap_or(0) as usize;
            out[0] += of(t)[with];
            out[1] += of(t)[1 - with];
        }
        out
    };
    let flags = sum(|t| t.flags);
    let share = 100.0 * flags[0] as f32 / flags.iter().sum::<u32>().max(1) as f32;
    let (wins, kills) = (sum(|t| t.wins), sum(|t| t.kills));
    format!(
        "With the idea against without, {} matches: kills {} / {}, wins {} / {}, {share:.0} % of the flags\n",
        done.len(),
        kills[0],
        kills[1],
        wins[0],
        wins[1]
    )
}

fn run(o: &Options) -> Result<(), String> {
    let read = |path: &str| std::fs::read(path).map_err(|e| format!("can't read {path}: {e}"));
    let map = TileMap::from_lvl(&read(&o.map)?).map_err(|e| format!("{}: {e:?}", o.map))?;
    let cfg = Cfg::parse(&String::from_utf8_lossy(&read(&o.settings)?));
    let bases = bots::warzone_map::scan(&map);
    println!("{} bases found:", bases.len());
    for b in &bases {
        println!("  flag room {:?}, mouth {:?}", b.room, b.entrance);
    }
    if bases.is_empty() {
        return Err("the bots need a base: mark regions BM_01 and FR_01 on the map".into());
    }
    let numbers: Vec<u32> = (0..o.matches).collect();
    let mut done: Vec<(i32, Option<u16>, Tally)> = Vec::new();
    for group in numbers.chunks(o.jobs as usize) {
        let played: Vec<_> = std::thread::scope(|s| {
            let running: Vec<_> = group
                .iter()
                .map(|&n| {
                    let (map, cfg) = (map.clone(), &cfg);
                    s.spawn(move || {
                        let seed = o.seed + n as i32;
                        let trial = o.trial.then_some((n % 2) as u16);
                        (seed, trial, play(o, map, cfg, seed, trial))
                    })
                })
                .collect();
            running.into_iter().map(|r| r.join()).collect()
        });
        for result in played {
            let (seed, trial, tally) = result.map_err(|_| "a match crashed".to_owned())?;
            let idea = trial.map_or(String::new(), |t| format!(", team {t} has the idea"));
            println!("\nMatch with start {seed}, {} minutes{idea}", o.minutes);
            print!("{}", tally.report());
            done.push((seed, trial, tally));
        }
    }
    if o.trial {
        print!("\n{}", compare(&done));
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        return;
    }
    if let Err(e) = Options::parse(args).and_then(|o| run(&o)) {
        eprintln!("{e}\n\n{HELP}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Options, String> {
        Options::parse(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn options_are_read_and_mistakes_named() {
        let o = parse("a.lvl --minutes 5 b.conf --flags 10 --trial").unwrap();
        assert_eq!((o.map.as_str(), o.settings.as_str()), ("a.lvl", "b.conf"));
        assert_eq!(
            (o.minutes, o.flags, o.trial, o.chat),
            (5, Some(10), true, false)
        );
        assert!(parse("a.lvl").unwrap_err().contains("settings"));
        assert!(parse("a b --minutes x").unwrap_err().contains("--minutes"));
        assert!(parse("a b --minuts 3").unwrap_err().contains("--minuts"));
    }

    #[test]
    fn lulls_count_from_kill_to_kill() {
        let mut l = Lulls::default();
        for t in [500, 2500, 5000, 5100] {
            l.end(t);
        }
        assert_eq!((l.number, l.ticks, l.longest), (1, 2500, 2500));
    }

    #[test]
    fn a_job_changes_with_its_kind_or_its_enemy() {
        let mut j = Jobs::default();
        j.see(1, Some(Role::Line((1, 1))), 0);
        j.see(1, Some(Role::Line((9, 9))), 10);
        assert_eq!(j.changes, 0, "another spot is the same job");
        j.see(1, Some(Role::Intercept(4)), 500);
        assert_eq!((j.changes, j.hasty), (1, 0));
        j.see(1, Some(Role::Ride(2)), 510);
        j.see(1, Some(Role::Intercept(5)), 520);
        assert_eq!((j.changes, j.hasty), (2, 1));
        // A new life starts afresh.
        j.see(1, None, 530);
        j.see(1, Some(Role::Reserve), 540);
        assert_eq!(j.changes, 2);
    }

    #[test]
    fn a_trial_is_added_up_by_who_had_the_idea() {
        let tally = |kills, flags| Tally {
            kills,
            flags,
            ..Tally::default()
        };
        let done = [
            (1, Some(0), tally([10, 4], [30, 10])),
            (2, Some(1), tally([5, 8], [15, 45])),
        ];
        let text = compare(&done);
        assert!(text.contains("kills 18 / 9"), "{text}");
        assert!(text.contains("75 % of the flags"), "{text}");
    }
}
