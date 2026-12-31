//! Turf flag rounds, as the Trench Wars zone ran them (facts from the
//! mervbot-trench plugin; no code copied, messages in our own words):
//! - A touch by a team that does not hold the flag room starts a claim; it
//!   completes after `claim delay` unless the holding team touches back
//!   (cancelled). A newer touch restarts the claim.
//! - The holding team's clock counts down once a second from `hold time`,
//!   paused while a claim is under way; it starts over after every claim.
//!   At 0 that team wins the round.
//! - Between rounds (and before the first): `announce delay` after the
//!   end, "next round in `round delay` seconds"; a `countdown` at the end;
//!   everyone warped to a start position and reset `warp before start`
//!   seconds before the start; then the flags belong to nobody again.
//! - Touches between rounds do nothing.
//!
//! The three flags of the Trench Wars flag room count as one objective
//! (the plugin keeps a single holding team).

use sim::world::{Event, World};

/// Turf rules; every time in seconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurfRules {
    pub claim_delay: u32,
    pub hold: u32,
    pub announce: u32,
    pub round_delay: u32,
    pub countdown: u32,
    pub warp_before_start: u32,
    /// A completed claim is announced when this few seconds were left
    /// (the plugin: 30, 10, 1 with rising excitement).
    pub warn_at: Vec<u32>,
    /// Where each frequency is warped `warp before start` seconds before
    /// the round (tile `x`, `y`), as (frequency, x, y); other frequencies go
    /// to a start position.
    pub first_warp: Vec<(u16, i64, i64)>,
    /// Where each frequency is warped as the round starts.
    pub start_warp: Vec<(u16, i64, i64)>,
}

impl Default for TurfRules {
    /// Trench Wars' values.
    fn default() -> Self {
        Self {
            claim_delay: 3,
            hold: 90,
            announce: 10,
            round_delay: 30,
            countdown: 10,
            warp_before_start: 2,
            warn_at: vec![30, 10, 1],
            first_warp: Vec::new(),
            start_warp: Vec::new(),
        }
    }
}

/// What the mode tells the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    /// A message for everyone, with a Continuum arena sound number.
    Message {
        text: String,
        sound: Option<u8>,
    },
    /// A big number in the middle of the screen (the countdown).
    Countdown(u32),
    DuelCountdown {
        slot: crate::baseduel::GraphicSlot,
        seconds: u32,
    },
    RoundWon {
        team: u16,
    },
    RoundStarted,
    /// A big line in the middle of the screen for a few seconds (Base Duel
    /// round and match results).
    Announce {
        slot: crate::baseduel::GraphicSlot,
        text: String,
    },
    /// Base Duel: `player` touched the other team's warp-in tile (a safe
    /// touch).
    Tag {
        player: u16,
    },
    /// Base Duel: team `team` won the match.
    MatchWon {
        team: u16,
    },
    /// Team versus: nobody won it.
    MatchDrawn,
    /// King of the Hill: a round started, these have crowns.
    CrownsGiven {
        pilots: Vec<u16>,
    },
    /// One crown came or went in a round.
    Crown {
        player: u16,
        on: bool,
        cause: crate::king::Cause,
    },
    /// The round is won: each of them got `points`.
    KingWon {
        winners: Vec<u16>,
        points: i64,
    },
    /// A message for one player only.
    /// Player `player` goes to the zone's arena `arena` (Team versus).
    Go {
        player: u16,
        arena: usize,
    },
    Private {
        player: u16,
        text: String,
    },
}

/// Continuum arena sound numbers the plugin used.
pub const SOUND_INCONCEIVABLE: u8 = 7;
pub const SOUND_OHHHH: u8 = 21;
pub const SOUND_VICTORY_BELL: u8 = 103;
pub const SOUND_GOAL: u8 = 104;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Claim {
    team: u16,
    player: u16,
    ticks_left: u32,
}

/// A round as the screen shows it, for computers that only watch it (LAN
/// play: the host runs the round).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub playing: bool,
    pub holder: Option<u16>,
    pub left: u32,
    /// The team claiming the flag room.
    pub claim: Option<u16>,
    pub between: u32,
    pub countdown: Option<u32>,
    pub winner: Option<u16>,
}

/// A running mode.
#[derive(Clone, Debug)]
pub struct Runner {
    rules: Option<TurfRules>,
    playing: bool,
    holder: Option<u16>,
    /// Seconds left on the holding team's clock.
    left: u32,
    claim: Option<Claim>,
    /// Ticks into the current second.
    sub: u32,
    /// Seconds since the round ended (or the zone opened).
    between: u32,
    countdown: u32,
    /// The countdown number on the screen now.
    shown_countdown: Option<u32>,
    /// The team that won the last round, until the next one starts.
    winner: Option<u16>,
}

impl Runner {
    pub fn new(mode: &crate::Mode) -> Runner {
        let rules = match &mode.kind {
            crate::ModeKind::Turf(r) => Some(r.clone()),
            _ => None,
        };
        Runner {
            left: rules.as_ref().map_or(0, |r| r.hold),
            rules,
            playing: false,
            holder: None,
            claim: None,
            sub: 0,
            between: 0,
            countdown: 0,
            shown_countdown: None,
            winner: None,
        }
    }

    /// The round now; `None` without turf rules.
    pub fn view(&self) -> Option<View> {
        self.rules.as_ref()?;
        Some(View {
            playing: self.playing,
            holder: self.holder,
            left: self.left,
            claim: self.claim.as_ref().map(|c| c.team),
            between: self.between,
            countdown: self.shown_countdown,
            winner: self.winner,
        })
    }

    /// Show the host's round from now on.
    pub fn show(&mut self, v: &View) {
        if v.left != self.left {
            self.sub = 0;
        }
        self.playing = v.playing;
        self.holder = v.holder;
        self.left = v.left;
        self.claim = v.claim.map(|team| Claim {
            team,
            player: 0,
            ticks_left: 0,
        });
        self.between = v.between;
        self.shown_countdown = v.countdown;
        self.winner = v.winner;
    }

    /// One tick of a round shown by [`Runner::show`]: only what blinks.
    pub fn watch(&mut self) {
        self.sub = (self.sub + 1) % 100;
    }

    /// Whether this mode has turf rounds at all.
    pub fn has_rules(&self) -> bool {
        self.rules.is_some()
    }

    /// Whether a round is being played.
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// The team holding the flag room.
    pub fn holder(&self) -> Option<u16> {
        self.holder
    }

    /// One line for `?time` and the screen: who holds, how long is left.
    pub fn status(&self) -> String {
        let Some(r) = &self.rules else {
            return "No timed game in this arena.".into();
        };
        if !self.playing {
            let total = r.announce + r.round_delay;
            return format!("Next round in {} s.", total.saturating_sub(self.between));
        }
        match (self.holder, &self.claim) {
            (_, Some(c)) => format!("Team {} is claiming the flag.", c.team),
            (Some(t), None) => format!("Team {t} holds the flag: {} s left.", self.left),
            (None, None) => "Nobody holds the flag yet.".into(),
        }
    }

    pub fn hold_seconds(&self) -> Option<u32> {
        (self.rules.is_some() && self.playing && self.left > 0).then_some(self.left)
    }

    /// The screen pictures (picture pack numbers, sorted) a player on team
    /// `viewer_team` sees now, as the Trench Wars bot switched its `.lvz`
    /// objects (mervbot-trench `graphics.cpp`):
    /// - the holding clock as MM:SS (10000+, 10010+, 10020+, 10030+ the
    ///   digit, colon 10060) all round, frozen before the first claim and
    ///   while a claim runs;
    /// - the countdown before a round (10040+, 10050+ the digit);
    /// - chevrons in a round: red on both sides (10100, 10103) while a claim
    ///   runs, else yellow (10300) for the holding team and blue (10200) for
    ///   everyone else; in the last 30 seconds they blink, on for the first
    ///   half of each second;
    /// - after a win, VICTORY (10500) for the winners and DEFEAT (10501) for
    ///   everyone else (the pack's show time takes them away).
    pub fn screen_objects(&self, viewer_team: u16) -> Vec<u16> {
        let mut o = Vec::new();
        if self.rules.is_none() {
            return o;
        }
        let digits = |base: u16, n: u32| base + (n % 10) as u16;
        if self.playing && self.left > 0 {
            let (m, s) = (self.left / 60, self.left % 60);
            o.extend([
                digits(10000, m / 10),
                digits(10010, m % 10),
                digits(10020, s / 10),
                digits(10030, s % 10),
                10060,
            ]);
            let blink_off = self.left <= 30 && self.sub >= 50;
            match (&self.claim, self.holder) {
                (Some(_), _) => o.extend([10100, 10103]),
                (None, Some(h)) if !blink_off => {
                    o.push(if h == viewer_team { 10300 } else { 10200 })
                }
                _ => {}
            }
        }
        if !self.playing {
            if let Some(n) = self.shown_countdown {
                o.extend([digits(10040, n % 60 / 10), digits(10050, n % 60 % 10)]);
            }
            if let Some(w) = self.winner {
                o.push(if w == viewer_team { 10500 } else { 10501 });
            }
        }
        o.sort_unstable();
        o
    }

    /// Run with this tick's world events (call once per world tick, after
    /// `World::step`). `name` gives a player's name for messages.
    pub fn tick(&mut self, world: &mut World, name: &dyn Fn(u16) -> String) -> Vec<Out> {
        let Some(r) = self.rules.clone() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        // Touches.
        if self.playing {
            for e in &world.events {
                if let Event::FlagClaimed { player, team, .. } = *e {
                    if Some(team) == self.holder {
                        self.claim = None;
                    } else {
                        self.claim = Some(Claim {
                            team,
                            player,
                            ticks_left: r.claim_delay * 100,
                        });
                    }
                }
            }
        }
        // A claim completing.
        if let Some(c) = &mut self.claim {
            c.ticks_left = c.ticks_left.saturating_sub(1);
            if c.ticks_left == 0 {
                let c = self.claim.take().unwrap();
                if let Some(text) = claim_message(&r, self.left, &name(c.player)) {
                    out.push(text);
                }
                self.holder = Some(c.team);
                self.left = r.hold;
            }
        }
        // Once a second.
        self.sub += 1;
        if self.sub < 100 {
            return out;
        }
        self.sub = 0;
        if self.playing {
            if let (None, Some(team)) = (&self.claim, self.holder) {
                if self.left > 0 {
                    self.left -= 1;
                }
                if self.left == 0 {
                    self.playing = false;
                    self.between = 0;
                    out.push(Out::Message {
                        text: format!("Team {team} wins the round!"),
                        sound: Some(SOUND_VICTORY_BELL),
                    });
                    out.push(Out::RoundWon { team });
                    self.winner = Some(team);
                }
            }
            return out;
        }
        // Between rounds (only while someone plays).
        if !world.players.iter().any(playing) {
            return out;
        }
        self.between += 1;
        let total = r.announce + r.round_delay;
        if self.between == r.announce {
            out.push(Out::Message {
                text: format!("Next round starts in {} seconds!", r.round_delay),
                sound: None,
            });
        }
        if self.between == total.saturating_sub(r.countdown) {
            self.countdown = r.countdown;
        }
        if self.countdown > 0 && self.between > total.saturating_sub(r.countdown) {
            out.push(Out::Countdown(self.countdown));
            self.shown_countdown = Some(self.countdown);
            self.countdown -= 1;
        }
        if self.between == total.saturating_sub(r.warp_before_start) {
            warp_all(world, &r.first_warp, true);
        }
        if self.between >= total {
            for f in &mut world.flag_game.flags {
                if let sim::flaggame::FlagState::OnMap { owner, .. } = f {
                    *owner = None;
                }
            }
            warp_all(world, &r.start_warp, false);
            self.playing = true;
            self.holder = None;
            self.claim = None;
            self.left = r.hold;
            self.countdown = 0;
            self.shown_countdown = None;
            self.winner = None;
            out.push(Out::Message {
                text: "Round started!".into(),
                sound: Some(SOUND_GOAL),
            });
            out.push(Out::RoundStarted);
        }
        out
    }
}

/// Warp everyone playing: to their frequency's spot in `spots` if it has
/// one, else to a start position; `reset` starts their ships over.
fn warp_all(world: &mut World, spots: &[(u16, i64, i64)], reset: bool) {
    for id in 0..world.players.len() as u16 {
        let p = &world.players[id as usize];
        if !playing(p) {
            continue;
        }
        match spots.iter().find(|s| s.0 == p.frequency) {
            Some(&(_, x, y)) => world.warp_to_tile(id, x, y, reset),
            None => world.send_to_start(id, reset),
        }
    }
}

fn playing(p: &sim::player::Player) -> bool {
    p.in_game && !p.left && !p.spectating
}

/// The message for a completed claim, by how close the holders were to
/// winning (the plugin's three steps).
fn claim_message(r: &TurfRules, left: u32, who: &str) -> Option<Out> {
    let mut steps = r.warn_at.clone();
    steps.sort_unstable();
    let first = *steps.iter().find(|&&s| left <= s)?;
    let (text, sound) = match steps.iter().position(|&s| s == first) {
        Some(0) => (
            format!("Unbelievable! {who} claimed the flag with {left} second left!"),
            Some(SOUND_INCONCEIVABLE),
        ),
        Some(1) => (
            format!("Wow! {who} claimed the flag with {left} seconds left!"),
            Some(SOUND_OHHHH),
        ),
        _ => (
            format!("{who} claimed the flag with {left} seconds left!"),
            None,
        ),
    };
    Some(Out::Message { text, sound })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;
    use sim::settings::ShipKind;

    fn mode() -> crate::Mode {
        crate::parse(include_str!("../../../assets/modes/trench-turf.mode")).unwrap()
    }

    /// Two teams of one, in play, three static flags, and a runner whose
    /// first round has just started.
    fn setup() -> (World, Runner) {
        let mut w = World::new(TileMap::empty());
        w.add_player(ShipKind::Spider, 0);
        w.add_player(ShipKind::Spider, 1);
        w.step(&[]);
        w.flag_game.flags = (0..3)
            .map(|k| sim::flaggame::FlagState::OnMap {
                x: 510 + 2 * k,
                y: 269,
                owner: None,
            })
            .collect();
        let mut r = Runner::new(&mode());
        let mut started = false;
        for _ in 0..41 * 100 {
            w.events.clear();
            started |= r.tick(&mut w, &name).contains(&Out::RoundStarted);
        }
        assert!(started, "the first round starts after 40 s");
        (w, r)
    }

    #[test]
    fn a_watched_round_looks_the_same() {
        let (mut w, mut r) = setup();
        let mut seen = Runner::new(&mode());
        let mut last = None;
        for t in 0..14_000 {
            if t == 10 {
                touch(&mut w, 0);
            }
            if t == 2_000 {
                touch(&mut w, 1);
            }
            r.tick(&mut w, &name);
            w.events.clear();
            seen.watch();
            let v = r.view().unwrap();
            if last != Some(v) {
                seen.show(&v);
                last = Some(v);
            }
            for team in [0, 1] {
                assert_eq!(seen.screen_objects(team), r.screen_objects(team), "{t}");
            }
            assert_eq!(seen.status(), r.status());
            assert_eq!(seen.hold_seconds(), r.hold_seconds());
        }
    }

    fn name(id: u16) -> String {
        format!("P{id}")
    }

    fn touch(w: &mut World, player: u16) {
        let team = w.players[player as usize].frequency;
        w.events.push(Event::FlagClaimed {
            flag: 0,
            player,
            team,
        });
    }

    /// Run `secs` seconds of ticks with no touches; returns the outputs.
    fn run(w: &mut World, r: &mut Runner, ticks: u32) -> Vec<Out> {
        let mut out = Vec::new();
        for _ in 0..ticks {
            w.events.clear();
            out.extend(r.tick(w, &name));
        }
        out
    }

    const TIMER_1_30: [u16; 5] = [10000, 10011, 10023, 10030, 10060];

    #[test]
    fn timer_shows_hold_time() {
        let (_, r) = setup();
        assert_eq!(
            r.screen_objects(0),
            TIMER_1_30,
            "1:30 at the start, no chevrons"
        );
    }

    #[test]
    fn chevrons_by_team_and_claim() {
        let (mut w, mut r) = setup();
        touch(&mut w, 0);
        r.tick(&mut w, &name);
        run(&mut w, &mut r, 300);
        let (mine, theirs) = (r.screen_objects(0), r.screen_objects(1));
        assert!(mine.contains(&10300) && !mine.contains(&10200), "{mine:?}");
        assert!(
            theirs.contains(&10200) && !theirs.contains(&10300),
            "{theirs:?}"
        );
        touch(&mut w, 1);
        r.tick(&mut w, &name);
        for v in [0, 1, 7] {
            let o = r.screen_objects(v);
            assert!(
                o.contains(&10100) && o.contains(&10103),
                "red both sides: {o:?}"
            );
            assert!(!o.contains(&10200) && !o.contains(&10300), "{o:?}");
        }
    }

    #[test]
    fn chevrons_blink_in_last_30_s() {
        let (mut w, mut r) = setup();
        touch(&mut w, 0);
        r.tick(&mut w, &name);
        run(&mut w, &mut r, 300);
        r.left = 30;
        r.sub = 0;
        assert!(r.screen_objects(0).contains(&10300), "on at 30");
        r.sub = 50;
        assert!(
            !r.screen_objects(0).contains(&10300),
            "off for the second half"
        );
        assert!(r.screen_objects(0).contains(&10060), "the timer stays");
        r.left = 31;
        assert!(
            r.screen_objects(0).contains(&10300),
            "no blinking before 30"
        );
    }

    #[test]
    fn countdown_digits_and_victory_defeat() {
        let (mut w, mut r) = setup();
        touch(&mut w, 1);
        r.tick(&mut w, &name);
        run(&mut w, &mut r, 300 + 90 * 100 + 100);
        assert!(!r.playing());
        assert_eq!(r.screen_objects(1), [10500], "winners: VICTORY, no timer");
        assert_eq!(r.screen_objects(0), [10501], "others: DEFEAT");
        let mut seen = false;
        for _ in 0..60 * 100 {
            w.events.clear();
            let out = r.tick(&mut w, &name);
            if out.contains(&Out::Countdown(9)) {
                let o = r.screen_objects(0);
                assert!(o.contains(&10040) && o.contains(&10059), "{o:?}");
                seen = true;
            }
            if out.contains(&Out::RoundStarted) {
                break;
            }
        }
        assert!(seen);
        assert_eq!(
            r.screen_objects(0),
            TIMER_1_30,
            "new round: countdown and DEFEAT gone"
        );
    }

    #[test]
    fn claim_completes_after_3s() {
        let (mut w, mut r) = setup();
        touch(&mut w, 1);
        r.tick(&mut w, &name);
        run(&mut w, &mut r, 298);
        assert_eq!(r.holder(), None, "not yet");
        run(&mut w, &mut r, 1);
        assert_eq!(r.holder(), Some(1));
    }

    #[test]
    fn holding_team_touch_cancels_claim() {
        let (mut w, mut r) = setup();
        touch(&mut w, 0);
        r.tick(&mut w, &name);
        run(&mut w, &mut r, 300);
        assert_eq!(r.holder(), Some(0));
        touch(&mut w, 1);
        r.tick(&mut w, &name);
        run(&mut w, &mut r, 100);
        touch(&mut w, 0); // holders touch back
        r.tick(&mut w, &name);
        run(&mut w, &mut r, 500);
        assert_eq!(r.holder(), Some(0), "claim cancelled");
    }

    #[test]
    fn hold_90s_wins_round() {
        let (mut w, mut r) = setup();
        touch(&mut w, 1);
        r.tick(&mut w, &name);
        let out = run(&mut w, &mut r, 300 + 90 * 100 + 100);
        assert!(out.contains(&Out::RoundWon { team: 1 }), "{out:?}");
        assert!(!r.playing());
    }

    #[test]
    fn hold_timer_pauses_while_claim_pending() {
        let (mut w, mut r) = setup();
        touch(&mut w, 0);
        r.tick(&mut w, &name);
        run(&mut w, &mut r, 300 + 10 * 100);
        let left = r.left;
        touch(&mut w, 1);
        r.tick(&mut w, &name);
        run(&mut w, &mut r, 250); // claim pending 2.5 s
        assert_eq!(r.left, left, "paused while the claim runs");
    }

    #[test]
    fn warnings_at_30_10_1() {
        let (mut w, mut r) = setup();
        touch(&mut w, 0);
        r.tick(&mut w, &name);
        // Team 0 holds; let 85 s pass (5 left), then team 1 claims.
        run(&mut w, &mut r, 300 + 85 * 100);
        touch(&mut w, 1);
        r.tick(&mut w, &name);
        let out = run(&mut w, &mut r, 300);
        let msg = out.iter().find_map(|o| match o {
            Out::Message { text, sound } => Some((text.clone(), *sound)),
            _ => None,
        });
        let (text, sound) = msg.expect("a 'with 5 seconds left' message");
        assert!(text.starts_with("Wow! P1 claimed the flag with"), "{text}");
        assert_eq!(sound, Some(SOUND_OHHHH));
        // A claim with plenty of time left says nothing.
        let r2 = TurfRules::default();
        assert_eq!(claim_message(&r2, 60, "x"), None);
        assert!(matches!(
            claim_message(&r2, 1, "x"),
            Some(Out::Message {
                sound: Some(SOUND_INCONCEIVABLE),
                ..
            })
        ));
        assert!(matches!(
            claim_message(&r2, 25, "x"),
            Some(Out::Message { sound: None, .. })
        ));
    }

    #[test]
    fn round_cycle_end_announce_delay_countdown_warp() {
        let (mut w, mut r) = setup();
        touch(&mut w, 1);
        r.tick(&mut w, &name);
        // Run until the win.
        let mut ticks = 0;
        while !run(&mut w, &mut r, 1).contains(&Out::RoundWon { team: 1 }) {
            ticks += 1;
            assert!(ticks < 20_000);
        }
        w.flag_game.flags[0] = sim::flaggame::FlagState::OnMap {
            x: 510,
            y: 269,
            owner: Some(1),
        };
        // From the win: announce at 10 s, countdown 10..1 in the last 10 s,
        // warp 2 s before the start, start at 40 s.
        let (mut announce, mut warp, mut start) = (None, None, None);
        let mut counts = Vec::new();
        let tile = |w: &World, id: usize| {
            let s = &w.players[id].ship;
            (s.x / sim::UNITS_PER_TILE, s.y / sim::UNITS_PER_TILE)
        };
        for t in 1..=4000u32 {
            w.players[0].ship.x = 123_456;
            for o in run(&mut w, &mut r, 1) {
                match o {
                    Out::Message { text, .. } if text.contains("30 seconds") => announce = Some(t),
                    Out::Countdown(n) => counts.push((t, n)),
                    Out::RoundStarted => start = Some(t),
                    _ => {}
                }
            }
            if w.players[0].ship.x != 123_456 && warp.is_none() {
                warp = Some(t);
                // First warp: each team to its safe zone.
                assert_eq!(tile(&w, 0), (285, 482), "freq 0: left safe zone");
                assert_eq!(tile(&w, 1), (738, 482), "freq 1: right safe zone");
            }
        }
        // Second warp, at the start: the flag room's top domes.
        assert_eq!(tile(&w, 0), (486, 256), "freq 0: top-left dome");
        assert_eq!(tile(&w, 1), (538, 256), "freq 1: top-right dome");
        assert_eq!(announce, Some(1000));
        assert_eq!(counts.first(), Some(&(3100, 10)));
        assert_eq!(counts.last(), Some(&(4000, 1)));
        assert_eq!(warp, Some(3800), "2 s before the start");
        assert_eq!(start, Some(4000));
        assert!(r.playing(), "the next round started");
        assert!(matches!(
            w.flag_game.flags[0],
            sim::flaggame::FlagState::OnMap { owner: None, .. }
        ));
    }

    #[test]
    fn touch_between_rounds_ignored() {
        let mut w = World::new(TileMap::empty());
        w.add_player(ShipKind::Spider, 0);
        w.step(&[]);
        let mut r = Runner::new(&mode());
        touch(&mut w, 0);
        r.tick(&mut w, &name);
        run(&mut w, &mut r, 500);
        assert_eq!(r.holder(), None);
    }

    #[test]
    fn claimer_leaving_does_not_cancel_claim() {
        let (mut w, mut r) = setup();
        touch(&mut w, 1);
        r.tick(&mut w, &name);
        w.remove_player(1);
        run(&mut w, &mut r, 300);
        assert_eq!(r.holder(), Some(1), "only touches decide a claim");
    }

    #[test]
    fn none_mode_does_nothing() {
        let mut w = World::new(TileMap::empty());
        w.add_player(ShipKind::Spider, 0);
        let mut r = Runner::new(&crate::Mode::none());
        for _ in 0..10_000 {
            assert!(r.tick(&mut w, &name).is_empty());
        }
        assert_eq!(r.status(), "No timed game in this arena.");
    }
}
