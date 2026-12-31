use super::*;
use sim::cfg::Cfg;
use sim::ship::Input;

const NAMES: [&str; 6] = ["Ann", "Bob", "Cid", "Dee", "Eve", "Fay"];

fn name(id: u16) -> String {
    match NAMES.get(id as usize) {
        Some(n) => (*n).to_owned(),
        None => format!("Bot{id}"),
    }
}

/// An arena with people in it, and bots who come as the mode wants them.
struct Arena {
    w: World,
    v: Versus,
    bots: Vec<(usize, u16)>,
    out: Vec<Out>,
}

const SETTINGS: &str = "[Spawn]\nTeam0-X=300\nTeam0-Y=500\nTeam0-Radius=5\nTeam1-X=700\n\
    Team1-Y=500\nTeam1-Radius=5\n[Kill]\nEnterDelay=300\n[Warbird]\nInitialRotation=300\nMaximumRotation=300\nInitialEnergy=1000\n\
    MaximumEnergy=1000\nInitialRepel=2\nRepelMax=2\nInitialRocket=3\nRocketMax=3\n[Javelin]\n\
    InitialRotation=300\nMaximumRotation=300\nInitialEnergy=1000\nMaximumEnergy=1000\nInitialRepel=2\nRepelMax=2\nInitialRocket=3\n\
    RocketMax=3\n";

impl Arena {
    fn new(people: usize, rules: VersusRules) -> Arena {
        let mut w = World::new(TileMap::empty());
        w.apply_cfg(&Cfg::parse(SETTINGS));
        for i in 0..people {
            w.add_player(ShipKind::Warbird, i as u16 % 2);
        }
        w.step(&[]);
        Arena {
            w,
            v: Versus::new(rules),
            bots: Vec::new(),
            out: Vec::new(),
        }
    }

    fn say(&mut self, id: u16, text: &str) {
        self.out = self.v.command(&mut self.w, id, text, &name).unwrap();
    }

    /// One tick; `turning` press a key.
    fn tick(&mut self, turning: &[u16]) {
        self.out.clear();
        let wants = self.v.bot_seats();
        for (seat, id) in std::mem::take(&mut self.bots) {
            if wants.iter().any(|s| s.seat == seat && s.id == Some(id)) {
                self.bots.push((seat, id));
            } else {
                self.w.remove_player(id);
            }
        }
        for s in wants.iter().filter(|s| s.id.is_none()) {
            let id = self
                .w
                .add_player(s.ship.unwrap_or(ShipKind::Warbird), s.team);
            self.bots.push((s.seat, id));
            self.out.extend(self.v.bot_came(&self.w, s.seat, id, &name));
        }
        let mut keys = vec![Input::NONE; self.w.players.len()];
        for t in turning {
            keys[*t as usize].left = true;
        }
        self.w.step(&keys);
        let out = self.v.tick(&mut self.w, &name);
        self.out.extend(out);
    }

    fn run(&mut self, ticks: u32) {
        let mut all = Vec::new();
        for _ in 0..ticks {
            self.tick(&[]);
            all.append(&mut self.out);
        }
        self.out = all;
    }

    /// Everybody of `people` queues, gets ready, and it begins.
    fn begin(people: &[u16], here: usize, rules: VersusRules) -> Arena {
        let mut a = Arena::new(here, rules);
        for p in people {
            a.say(*p, "?next");
        }
        for _ in 0..4000 {
            a.tick(people);
            if a.v.phase == Phase::Playing {
                return a;
            }
        }
        panic!("never began: {}", a.v.log_line());
    }

    fn kill(&mut self, dead: u16, by: u16) {
        assert!(alive(&self.w, dead), "{dead} is dead already");
        self.w.kill(dead as usize, by);
        let killed = std::mem::take(&mut self.w.events);
        // (As if it had happened in the step.)
        self.out = {
            self.v.now += 1;
            self.w.events = killed;
            let mut out = Vec::new();
            self.v.play(&mut self.w, &name, &mut out);
            self.w.events.clear();
            out
        };
    }

    fn team(&self, t: u16) -> Vec<u16> {
        let of = |s: &&Seat| s.team == t && !s.out_of_lives();
        self.v
            .seats
            .iter()
            .filter(of)
            .filter_map(Seat::id)
            .collect()
    }

    fn said(&self, what: &str) -> bool {
        self.out.iter().any(|o| match o {
            Out::Message { text, .. } | Out::Private { text, .. } => text.contains(what),
            _ => false,
        })
    }

    fn seat(&self, id: u16) -> &Seat {
        &self.v.seats[self.v.seat_of(id).expect("no seat")]
    }

    /// Kill one after the other until each of `team` has no lives.
    fn wipe(&mut self, team: u16, leave: u32) {
        loop {
            let next = self
                .team(team)
                .into_iter()
                .find(|id| self.seat(*id).lives > leave);
            let Some(id) = next else { return };
            let by = self.team(1 - team)[0];
            self.kill(id, by);
            self.run(400);
            if self.v.phase != Phase::Playing {
                return;
            }
        }
    }
}

fn rules() -> VersusRules {
    VersusRules::default()
}

fn people_only() -> VersusRules {
    VersusRules {
        size: 1,
        bots: false,
        ..rules()
    }
}

#[test]
fn alone_with_seven_bots() {
    let mut a = Arena::new(1, rules());
    a.say(0, "?next");
    assert!(
        a.said("1 of 8 pilots waiting") && a.said("in 20 s"),
        "{:?}",
        a.out
    );
    a.run(1999);
    assert_eq!(a.v.phase, Phase::Free);
    a.run(3);
    assert!(matches!(a.v.phase, Phase::Ready(_)));
    assert!(a.said("4 v 4, 3 lives each, 7 bots"), "{:?}", a.out);
    a.run(5);
    assert_eq!((a.team(0).len(), a.team(1).len()), (4, 4));
    // At his team's start.
    let (x, _) = a.v.starts[a.seat(0).team as usize];
    assert_eq!(a.w.players[0].ship.x / 16_000, x);
    a.run(300);
    assert!(matches!(a.v.phase, Phase::Ready(_)), "he hasn't turned yet");
    a.tick(&[0]);
    assert!(matches!(a.v.phase, Phase::Countdown(_)));
    a.run(500);
    let count = a
        .out
        .iter()
        .filter(|o| matches!(o, Out::Countdown(_)))
        .count();
    assert_eq!(count, 5);
    a.run(2);
    assert_eq!(a.v.phase, Phase::Playing);
    assert_eq!(a.v.board().unwrap()[1], "4 left     4 left");
}

#[test]
fn eight_people_need_no_wait() {
    let mut a = Arena::new(6, VersusRules { size: 3, ..rules() });
    for i in 0..5 {
        a.say(i, "?next");
    }
    a.run(5);
    assert_eq!(a.v.phase, Phase::Free);
    a.say(5, "?next");
    a.run(2);
    assert!(matches!(a.v.phase, Phase::Ready(_)));
    assert!(a.v.bot_seats().is_empty());
}

#[test]
fn who_has_no_seat_watches_until_it_is_over() {
    let mut a = Arena::begin(&[0], 2, rules());
    assert!(a.w.players[1].spectating);
    let (no, _) = a.v.take_ship(&mut a.w, 1, ShipKind::Warbird, &name);
    assert!(matches!(no, ShipAnswer::Refused(t) if t.contains("?next")));
    let other = 1 - a.seat(0).team;
    a.wipe(other, 0);
    assert!(matches!(a.v.phase, Phase::Over(_)));
    a.run(RESULT_TIME + 2);
    assert_eq!(a.v.phase, Phase::Free);
    assert!(!a.w.players[1].spectating && !a.w.players[0].spectating);
    a.tick(&[]);
    assert!(a.bots.is_empty(), "the bots are gone");
    assert_eq!(
        a.v.take_ship(&mut a.w, 1, ShipKind::Shark, &name).0,
        ShipAnswer::Free
    );
}

#[test]
fn lives_points_and_the_last_team() {
    let mut a = Arena::begin(&[0, 1], 2, people_only());
    a.kill(1, 0);
    assert!(
        a.said("Bob kb Ann") && a.said("Bob has 2 lives left"),
        "{:?}",
        a.out
    );
    assert!(a.said("-- 1v1"));
    let t = a.seat(0).team as usize;
    assert_eq!((a.v.score[t], a.v.score[1 - t]), (1, 0));
    a.run(400);
    // His own fault is the other one's point.
    a.kill(1, 1);
    assert_eq!(a.v.score[t], 2);
    a.run(400);
    a.kill(1, 0);
    assert!(a.said("Bob is OUT!"));
    a.run(100);
    assert!(!a.w.players[1].spectating, "his shots may still hit");
    assert_eq!(a.v.phase, Phase::Playing);
    a.run(110);
    assert!(a.w.players[1].spectating);
    assert!(
        a.said(&format!("Freq {t} wins the match 3-0")),
        "{:?}",
        a.out
    );
    assert!(a.out.contains(&Out::MatchWon { team: t as u16 }));
    assert_eq!(
        a.v.stats.last_match.as_ref().unwrap().winner,
        Some(t as u16)
    );
}

#[test]
fn a_teammate_killed_is_the_others_point() {
    let mut a = Arena::begin(&[0], 1, rules());
    let mine = a.seat(0).team;
    let mate = a.team(mine).into_iter().find(|i| *i != 0).unwrap();
    a.kill(mate, 0);
    assert_eq!(a.v.score[1 - mine as usize], 1);
    assert!(a.said("(a teammate)"));
}

#[test]
fn both_last_pilots_down_is_a_draw() {
    let mut a = Arena::begin(
        &[0, 1],
        2,
        VersusRules {
            lives: 1,
            ..people_only()
        },
    );
    a.kill(1, 0);
    a.run(100);
    a.kill(0, 1);
    a.run(150);
    assert_eq!(a.v.phase, Phase::Playing, "2 s after the last death");
    a.run(60);
    assert!(a.out.contains(&Out::MatchDrawn), "{:?}", a.out);
}

#[test]
fn time_overtime_and_a_draw() {
    let r = VersusRules {
        time_limit: 60,
        overtime: 60,
        ..people_only()
    };
    let mut a = Arena::begin(&[0, 1], 2, r.clone());
    a.kill(1, 0);
    a.run(6001);
    assert!(a.said("Overtime"), "one ahead isn't enough");
    a.kill(1, 0);
    a.run(210);
    assert!(
        a.out.iter().any(|o| matches!(o, Out::MatchWon { .. })),
        "two are"
    );
    let mut a = Arena::begin(&[0, 1], 2, r.clone());
    a.run(12_010);
    assert!(a.out.contains(&Out::MatchDrawn));
    // Two ahead when the time is up: no overtime.
    let mut a = Arena::begin(&[0, 1], 2, r);
    a.kill(1, 0);
    a.run(400);
    a.kill(1, 0);
    a.run(5700);
    assert!(!a.said("Overtime") && a.out.iter().any(|o| matches!(o, Out::MatchWon { .. })));
}

#[test]
fn ready_or_not() {
    // With bots: his seat goes to one, the other plays on.
    let mut a = Arena::new(2, rules());
    a.say(0, "?next");
    a.say(1, "?next");
    a.run(2010);
    a.tick(&[0]);
    a.run(1600);
    assert!(a.said("didn't turn or fire in time"));
    assert!(a.w.players[1].spectating);
    a.run(510);
    assert_eq!(a.v.phase, Phase::Playing, "{}", a.v.log_line());
    assert!(a.v.seat_of(1).is_none() && a.team(0).len() + a.team(1).len() == 8);
    // Nobody ready at all: called off.
    let mut a = Arena::new(1, rules());
    a.say(0, "?next");
    a.run(3700);
    assert!(a.said("called off"));
    assert_eq!(a.v.phase, Phase::Free);
    a.run(3000);
    assert_eq!(a.v.phase, Phase::Free, "he isn't in the queue any more");
    // Without bots the others wait again, first in the line.
    let mut a = Arena::new(2, people_only());
    a.say(0, "?next");
    a.say(1, "?next");
    a.run(3);
    a.w.spectate(1, true);
    a.run(2);
    assert!(a.said("called off") && a.v.queue.place(&0) == Some(1) && !a.v.queue.has(&1));
}

#[test]
fn leaving_and_coming_back() {
    let mut a = Arena::begin(&[0, 1], 2, people_only());
    a.w.players[1].ship.repels = 1;
    a.w.players[1].ship.rockets = 0;
    a.run(1);
    a.w.spectate(1, true);
    a.run(2);
    assert!(
        a.said("30 s to ?return") && a.said("A team has nobody left"),
        "{:?}",
        a.out
    );
    a.run(1000);
    // Taking a ship does it, too.
    let (done, _) = a.v.take_ship(&mut a.w, 1, ShipKind::Shark, &name);
    assert_eq!(done, ShipAnswer::Done);
    a.run(3);
    let p = &a.w.players[1];
    assert!(
        alive(&a.w, 1) && p.kind == ShipKind::Warbird,
        "the seat's ship"
    );
    assert_eq!((p.ship.repels, p.ship.rockets), (1, 0), "and what is left");
    assert_eq!(p.frequency, a.seat(1).team);
    // A green may give more again.
    a.w.players[1].ship.repels = 2;
    a.run(5);
    assert_eq!(a.w.players[1].ship.repels, 2);
    // Too long away, and nobody else on the team.
    a.w.spectate(1, true);
    a.run(3010);
    assert!(
        a.out.contains(&Out::MatchWon {
            team: a.v.seats[0].team
        }) || !a.v.on()
            || matches!(a.v.phase, Phase::Over(_))
    );
}

#[test]
fn a_bot_takes_an_open_seat_and_gives_it_back() {
    let mut a = Arena::begin(&[0], 1, rules());
    let i = a.v.seat_of(0).unwrap();
    a.w.players[0].ship.repels = 0;
    a.run(1);
    a.kill_nobody();
    a.w.spectate(0, true);
    a.run(2990);
    assert_eq!(a.v.seats[i].id(), None);
    a.run(20);
    let bot = a.v.seats[i].id().expect("a bot by now");
    assert!(a.said("in for Ann"), "{:?}", a.out);
    a.run(3);
    assert_eq!(a.w.players[bot as usize].ship.repels, 0, "what was left");
    // Back: when the bot has full energy.
    a.w.players[bot as usize].ship.energy = 5;
    a.say(0, "?return");
    assert!(a.said("full energy"));
    assert!(a.w.players[0].spectating);
    let e = a.w.players[bot as usize].ship.max_energy;
    a.w.players[bot as usize].ship.energy = e;
    a.run(3);
    assert_eq!(a.v.seats[i].person(), Some(0));
    assert!(alive(&a.w, 0) && a.w.players[bot as usize].left);
    // The third time out is the last.
    for _ in 0..2 {
        a.w.spectate(0, true);
        a.run(2);
        a.say(0, "?return");
        a.run(3);
    }
    assert!(a.w.players[0].spectating);
    a.say(0, "?return");
    assert!(a.said("3 times") || a.said("no seat"), "{:?}", a.out);
}

impl Arena {
    /// (Makes sure that nobody has died so far.)
    fn kill_nobody(&self) {
        assert_eq!(self.v.score, [0, 0]);
    }
}

/// A bot who is out leaves, and the next one to come gets his number: it
/// belongs to the new seat only.
#[test]
fn a_number_used_again_belongs_to_the_new_seat() {
    let mut a = Arena::begin(&[0], 1, rules());
    let bots: Vec<usize> = (0..8)
        .filter(|i| a.v.seats[*i].person().is_none())
        .collect();
    let (old, new) = (bots[0], bots[6]);
    let id = a.v.seats[old].id().unwrap();
    a.v.seats[old].lives = 0;
    a.v.seats[new].holder = Holder::Bot(None);
    let out = a.v.bot_came(&a.w, new, id, &name);
    assert!(!out.is_empty());
    assert_eq!(a.v.seat_of(id), Some(new));
}

#[test]
fn a_latecomer_takes_a_bots_seat() {
    let mut a = Arena::begin(&[0], 2, rules());
    a.say(1, "?next");
    assert!(a.said("type ?sub"), "{:?}", a.out);
    a.say(1, "?sub");
    a.run(3);
    let s = a.seat(1);
    assert!(s.person() == Some(1) && s.lives == 3);
    assert!(!a.v.queue.has(&1), "he waits no longer");
    assert_eq!(a.team(0).len() + a.team(1).len(), 8);
    a.say(1, "?sub");
    assert!(a.said("in this match already"));
    // Out of lives is out of the match.
    a.kill(1, 0);
    for _ in 0..2 {
        a.run(400);
        a.kill(1, 0);
    }
    a.run(200);
    a.say(1, "?sub");
    assert!(a.said("You are out of this match"));
}

#[test]
fn asking_to_be_replaced() {
    let mut a = Arena::begin(&[0, 1], 3, people_only());
    a.say(2, "?sub");
    assert!(a.said("no free seat"));
    a.say(0, "?requestsub");
    assert!(a.said("Ann asks to be replaced"));
    a.w.players[0].ship.energy = 1;
    a.w.players[0].ship.recharge = 0;
    a.say(2, "?sub Ann");
    assert!(a.said("take the seat of Ann"), "{:?}", a.out);
    a.run(10);
    assert_eq!(a.v.seat_of(2), None);
    a.w.players[0].ship.energy = a.w.players[0].ship.max_energy;
    a.run(3);
    assert!(a.v.seat_of(2).is_some() && a.w.players[0].spectating);
    // On the last life, dying while somebody waits: he is told.
    let mut a = Arena::begin(
        &[0, 1],
        3,
        VersusRules {
            lives: 1,
            ..people_only()
        },
    );
    a.say(0, "?rsub");
    a.w.players[0].ship.energy = 1;
    a.w.players[0].ship.recharge = 0;
    a.say(2, "?sub");
    a.kill(0, 1);
    assert!(a.said("no lives left"), "{:?}", a.out);
    a.run(150);
    assert_eq!(a.v.seat_of(2), None);
    // Asking twice takes it back.
    let mut a = Arena::begin(&[0, 1], 3, people_only());
    a.say(0, "?rsub");
    a.say(0, "?rsub");
    assert!(a.said("keep your seat"));
    a.say(2, "?sub");
    assert!(a.said("no free seat"));
}

#[test]
fn changing_ship() {
    let mut a = Arena::begin(&[0, 1], 2, people_only());
    let take = |a: &mut Arena, k| a.v.take_ship(&mut a.w, 1, k, &name).0;
    assert!(matches!(
        take(&mut a, ShipKind::Javelin),
        ShipAnswer::Refused(_)
    ));
    // Remembered for the next life.
    a.kill(1, 0);
    a.run(400);
    assert_eq!(a.w.players[1].kind, ShipKind::Javelin);
    a.w.players[1].ship.repels = 0;
    // The same ship again: nothing happens.
    assert_eq!(take(&mut a, ShipKind::Javelin), ShipAnswer::Done);
    a.run(3);
    assert_eq!(a.w.players[1].ship.repels, 0);
    // It saves no ship that was hit.
    let full = a.w.players[1].ship.energy;
    a.w.players[1].ship.energy = full / 2;
    assert!(
        matches!(take(&mut a, ShipKind::Warbird), ShipAnswer::Refused(t) if t.contains("full energy"))
    );
    a.w.players[1].ship.energy = full;
    assert_eq!(take(&mut a, ShipKind::Warbird), ShipAnswer::Done);
    a.run(3);
    assert_eq!(a.w.players[1].ship.repels, 2, "after a death: a full set");
    assert_eq!(take(&mut a, ShipKind::Javelin), ShipAnswer::Done);
    a.run(3);
    assert!(
        matches!(take(&mut a, ShipKind::Warbird), ShipAnswer::Refused(_)),
        "twice at most"
    );
    // Too late after 60 s.
    a.say(1, "?sc 1");
    a.kill(1, 0);
    a.run(6400);
    assert_eq!(a.w.players[1].kind, ShipKind::Warbird);
    assert!(matches!(
        take(&mut a, ShipKind::Javelin),
        ShipAnswer::Refused(_)
    ));
    // Just sat down: only what was left.
    let mut a = Arena::begin(&[0, 1], 3, people_only());
    a.w.players[0].ship.repels = 1;
    a.run(1);
    a.say(0, "?rsub");
    a.say(2, "?sub");
    a.run(3);
    assert_eq!(
        a.v.take_ship(&mut a.w, 2, ShipKind::Javelin, &name).0,
        ShipAnswer::Done
    );
    a.run(3);
    let p = &a.w.players[2];
    assert_eq!(
        (p.kind, p.ship.repels, p.ship.rockets),
        (ShipKind::Javelin, 1, 3)
    );
}

#[test]
fn start_spots_of_map_or_settings() {
    let empty = TileMap::empty();
    let none = ArenaSettings::from_cfg(&Cfg::parse("[Misc]\n"));
    assert!(start_spots(&empty, &none).unwrap_err().contains("tv0_1"));
    let some = ArenaSettings::from_cfg(&Cfg::parse(SETTINGS));
    assert_eq!(
        start_spots(&empty, &some).unwrap(),
        [vec![(300, 500)], vec![(700, 500)]]
    );
    let mut wall = TileMap::empty();
    wall.set(301, 500, 1);
    assert!(start_spots(&wall, &some)
        .unwrap_err()
        .contains("inside walls"));
    // Said to who types ?next, and nobody waits for ever.
    let mut a = Arena::new(1, rules());
    a.w.arena = none;
    a.say(0, "?next");
    assert!(a.said("No match can be played here") && a.v.queue.is_empty());
}

#[test]
fn again_and_other_commands() {
    let mut a = Arena::begin(
        &[0, 1],
        2,
        VersusRules {
            lives: 1,
            ..people_only()
        },
    );
    a.say(0, "?next -a");
    a.say(0, "?matchinfo");
    assert!(a.said("Ann: Warbird, 1 life"), "{:?}", a.out);
    a.say(0, "?items");
    assert!(a.said("Ann: 2 repels, 3 rockets"));
    a.kill(1, 0);
    a.run(RESULT_TIME + 210);
    assert!(a.v.queue.has(&0) && !a.v.queue.has(&1));
    a.say(0, "?cancelnext");
    assert!(a.v.queue.is_empty() && a.v.again.is_empty());
    assert!(a.v.command(&mut a.w, 0, "?team", &name).is_none());
}

#[test]
fn the_file_and_its_limits() {
    let text = "name = Mine\nkind = team versus\npilots per team = 2\nlives = 5\nbots = no\n";
    let m = crate::parse(text).unwrap();
    let crate::ModeKind::TeamVersus(r) = &m.kind else {
        panic!("{m:?}")
    };
    assert_eq!((r.size, r.lives, r.bots, r.time_limit), (2, 5, false, 1800));
    assert!(m.no_flags() && !m.no_warp());
    let bad = crate::parse(&format!("{text}lives = 0\n")).unwrap_err();
    assert_eq!(bad, "line 6: lives must be a whole number from 1 to 99");
    // Other kinds don't know these lines.
    assert!(crate::parse("name = A\nkind = none\nlives = 3\n").is_err());
}

#[test]
fn commands_from_other_computers() {
    let mut a = Arena::new(1, rules());
    assert_eq!(Versus::for_host("?next -a"), ".tv next -a");
    a.say(0, &Versus::for_host("?next"));
    assert_eq!(a.v.queue.len(), 1);
    assert_eq!(Versus::ship_wish(ShipKind::Lancaster), ".tv ship 7");
    // Nothing is on: the ship is his own affair.
    let out = a.v.command(&mut a.w, 0, ".tv ship 7", &|_| String::new());
    assert_eq!(out, Some(Vec::new()));
    let out = a.v.command(&mut a.w, 0, ".tv ship 12", &|_| String::new());
    assert_eq!(out, None);
}

/// Everybody but nobody at this computer, as in a zone.
fn zone(people: usize, rules: VersusRules) -> Arena {
    let mut a = Arena::new(0, rules);
    a.w.role = sim::remote::Role::Host;
    for i in 0..people {
        a.w.add_remote(ShipKind::Warbird, i as u16 % 2);
    }
    a
}

fn told(a: &Arena, id: u16, what: &str) -> bool {
    let is = |o: &Out| matches!(o, Out::Private { player, text } if *player == id && text.contains(what));
    a.out.iter().any(is)
}

#[test]
fn a_group_plays_as_one_team() {
    let r = VersusRules { size: 2, ..rules() };
    let mut a = zone(4, r);
    a.say(1, "?group");
    assert!(told(&a, 1, "no group"));
    a.say(1, "?group invite cid");
    assert!(told(&a, 2, "?group accept Bob"));
    a.say(2, "?group accept Bob");
    assert!(told(&a, 1, "Cid is in your group"));
    a.say(3, "?group accept Bob");
    assert!(told(&a, 3, "Nobody of that name"));
    a.say(2, "?next");
    assert!(told(&a, 2, "Bob leads your group"));
    a.say(3, "?next");
    a.say(1, "?next");
    assert!(told(&a, 1, "3 of 4") && told(&a, 2, "with your group"));
    a.run(2100);
    assert!(a.v.on());
    let team = |id| a.seat(id).team;
    assert_eq!(team(1), team(2));
    assert_ne!(team(1), team(3));
    // Too few, or one who left: no group to queue with.
    let mut a = zone(4, rules());
    a.say(1, "?group invite cid");
    a.say(2, "?group accept b");
    a.say(1, "?next");
    assert!(told(&a, 1, "2 of the 4"));
    a.say(2, "?group kick Bob");
    assert!(told(&a, 2, "Only your group's leader"));
    a.v.went(2, "Cid");
    a.say(1, "?next");
    assert!(told(&a, 1, "You wait for a match"));
}

#[test]
fn who_spoils_a_match_waits() {
    let mut a = zone(3, people_only());
    a.say(1, "?next");
    a.say(2, "?next");
    a.run(3);
    assert!(a.v.on());
    a.v.went(2, "Cid");
    a.w.remove_player(2);
    a.run(2);
    assert!(a.said("Cid left before") && a.said("called off"));
    assert!(a.v.queue.has(&1));
    // Back again, by whatever number.
    a.w.add_remote(ShipKind::Warbird, 0);
    a.say(2, "?next");
    assert!(told(&a, 2, "in 4:59"), "{:?}", a.out);
    a.run(30_100);
    a.say(2, "?next");
    assert!(told(&a, 2, "You wait"));
    // Too late with his keys: three minutes.
    a.run(3);
    assert!(a.v.on());
    a.run(1600);
    a.say(2, "?next");
    assert!(told(&a, 2, "in 2:5"), "{:?}", a.out);
}
