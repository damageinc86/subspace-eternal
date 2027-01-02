//! The local game: one ship on one map, stepped at exactly 100 Hz.

use sim::map::TileMap;
use sim::player::Player;
use sim::settings::{ShipKind, ShipSettings};
use sim::ship::{Input, Ship};
use sim::world::{Event, World};
use sim::{UNITS_PER_PIXEL, UNITS_PER_TILE};

/// Seconds per simulation tick.
pub const TICK_SECONDS: f64 = 0.01;
/// Never run more than this many ticks in one frame (after a long pause the
/// game catches up this far, then carries on, instead of freezing).
const MAX_TICKS_PER_FRAME: u32 = 25;
/// Safety net: stop catching up once a frame has spent this long running
/// ticks, and drop the rest of the backlog. Ticks themselves are unchanged
/// (100 a second, same physics); this only matters when ticks run slowly.
/// Without it, ticks of 250 ms (slow bot route searches, owner's log of
/// 2026-12-08) made each frame run 25 of them: 6-7 seconds per frame, which
/// looked like a freeze. Normal ticks take well under 1 ms.
const MAX_SIMULATION_PER_FRAME: std::time::Duration = std::time::Duration::from_millis(50);

/// Slowest speed after a wall bounce that still makes the bounce sound:
/// 3 tiles per second (nullspace C client, `kBounceSoundThreshold`), which
/// is 480 in the original speed unit (pixels per 10 s).
pub const BOUNCE_SOUND_SPEED: i64 = 3 * 16 * 10;

/// `n` as `count` LED digits with leading zeros (1 -> 0001); a number too
/// big for the digits shows as all nines.
pub fn led_digits(n: u32, count: u32) -> Vec<u32> {
    let n = n.min(10u32.pow(count) - 1);
    (0..count).rev().map(|i| n / 10u32.pow(i) % 10).collect()
}

/// The zone of several arenas a game is in, and the arena.
#[derive(Clone, Debug)]
pub struct ZoneArenas {
    /// The zone's crate file name (its key in the library).
    pub file: String,
    pub zone: crate::zonecrate::ZoneCrate,
    /// The arena we're in (index in `zone.arenas`; 0 is the main arena).
    pub current: usize,
    /// Its Crowns switch as the file has it.
    pub crowns: bool,
}

/// The local game: one arena ([`World`]) with our player in it, stepped at
/// exactly 100 ticks per second.
pub struct Game {
    pub world: World,
    /// Our player's id.
    pub me: u16,
    /// Ticks run so far (for animations).
    pub tick: u64,
    /// Set when our ship hit a wall hard enough for the bounce sound; the
    /// caller plays it and clears this.
    pub bounce_sound: bool,
    /// Events of the ticks run since the caller last took them.
    pub events: Vec<Event>,
    /// The arena's bots (they fly with the same keys a player has).
    pub bots: bots::runner::Runner,
    /// Who may control the bots (the person who launched the zone always
    /// may).
    pub permissions: bots::admin::Permissions,
    /// Messages about the bot files for the chat (problems found on load).
    pub bot_notices: Vec<String>,
    /// The arena's settings file (`?get`/`?set` read and change it).
    pub cfg: sim::cfg::Cfg,
    /// The zone's game mode (its rules and the "Game mode details" text),
    /// running, and what it said since the screen last looked.
    pub mode_info: modes::Mode,
    /// The arena's extended graphics (owner, 2026-12-15): from its mode's
    /// `graphic` lines and its pictures.
    pub extended: crate::extended::ExtendedPlan,
    pub mode: modes::Runner,
    pub mode_out: Vec<modes::Out>,
    /// Team versus: its bots in their seats.
    versus_bots: crate::versus_bots::VersusBots,
    /// What the session log last said about its match.
    versus_logged: String,
    /// For the computer that runs the mode, when it isn't this one: lines as
    /// if typed.
    pub asks: Vec<String>,
    /// Killer Wasp: we want to come into the match that is on.
    pub wants_role: bool,
    /// The zone crate this game came from and its file name, if any (in
    /// a built-in arena of a zone of several arenas: that built-in crate).
    pub zone: Option<(String, crate::zonecrate::ZoneCrate)>,
    /// A zone of several arenas: the zone and which arena we're in.
    pub zone_arenas: Option<ZoneArenas>,
    /// In a pack arena of such a zone: the pack (map, pictures).
    pub carried: Option<Box<crate::arena_builder::Start>>,
    /// While spectating: the player we watch (chosen with Tab from the
    /// roster's tick), whose view the screen, radar and sounds use.
    pub watched: Option<u16>,
    /// Where the screen is while our ship (or the watched one) is away: a
    /// Killer Wasp queen's pod.
    waits: Option<Ship>,
    /// The arena's own team spawns (Zone Admin > Arena settings), when
    /// they differ from the ship settings file's `[Spawn]`.
    pub spawn_override: Option<[sim::settings::SpawnArea; 4]>,
    /// Inputs for players no bot drives (the ship settings editor's
    /// targets), applied every tick until replaced.
    pub scripted: Vec<(u16, Input)>,
    /// Names of players no bot drives (the editor's targets: their ships).
    pub names: Vec<(u16, String)>,
    /// Their squads, of who has one (online zones).
    pub squads: Vec<(u16, String)>,
    /// While spectating: the free-roaming view (moved with the arrow keys;
    /// while watching someone it keeps to them, so roaming starts there).
    roam: Option<Ship>,
    /// Key presses waiting for the next tick (each acts once).
    pressed: Input,
    accumulator: f64,
    trace_ticks: bool,
    /// A region's auto-warp sent us to another arena of the zone: (arena
    /// name, tile x, tile y; negative keeps that coordinate). The screen
    /// takes it and goes there, as `?go`.
    pub pending_arena_warp: Option<(String, i16, i16)>,
    /// In somebody's LAN beacon: other players' ships are moved by
    /// `lan::session`, and commands that change the arena are off.
    pub lan: bool,
    /// How many are in each arena there; empty when playing alone.
    pub arena_counts: Vec<u16>,
    /// Our name there (else we are "You").
    pub my_name: Option<String>,
    /// Crowns switched on beside the arena's mode (owner, 2026-12-30).
    pub crowns: bool,
    /// In somebody's beacon: `?resetkoth` was typed, to be told to him.
    pub king_reset: bool,
}

/// A player's name as the mode says it.
fn name_for_mode(bots: &bots::runner::Runner, names: &[(u16, String)], me: u16, id: u16) -> String {
    if id == me {
        return "You".to_owned();
    }
    (bots.name_of(id))
        .or_else(|| names.iter().find(|n| n.0 == id).map(|n| n.1.as_str()))
        .unwrap_or("Someone")
        .to_owned()
}

/// [`Game::me`] of a game nobody plays on this screen (a LAN beacon's).
const NOBODY: u16 = u16::MAX;

impl Game {
    /// Enter in a Warbird at a start position (SVS settings).
    #[cfg(any(test, feature = "testing"))]
    pub fn new(map: TileMap) -> Self {
        Self::with(map, ShipKind::Warbird, None)
    }

    /// Enter in ship `kind`; with `near`, at the open spot nearest to that
    /// tile instead of a start position (developer option for screenshots).
    pub fn with(map: TileMap, kind: ShipKind, near: Option<(i64, i64)>) -> Self {
        Self::build(World::new(map), kind, near)
    }

    /// Enter the zone of crate `c` (file name `file`) with the library's
    /// pieces: its map, ship settings, game mode and bots.
    pub fn from_crate(
        file: &str,
        c: &crate::zonecrate::ZoneCrate,
        lib: &crate::library::Library,
        kind: ShipKind,
        near: Option<(i64, i64)>,
    ) -> Result<Self, String> {
        if !c.arenas.is_empty() {
            return Self::from_zone_arena(file, c, 0, lib, kind);
        }
        crate::zonecrate::check(c, lib)?;
        let map = TileMap::from_lvl(&lib.maps[&c.map])
            .map_err(|_| format!("map \"{}\" can't be read", c.map))?;
        log_map(&map, &c.map);
        let cfg = sim::cfg::Cfg::parse(&lib.ships[&c.ships]);
        let mode = lib.mode(&c.mode)?;
        let mut world = World::new(map);
        world.apply_cfg(&cfg);
        let mut g = Self::build(world, kind, near);
        g.cfg = cfg;
        g.mode = modes::Runner::on_map(&mode, &g.world.map);
        g.mode_info = mode;
        g.crowns = c.crowns();
        g.apply_mode_rules();
        let (mut lineup, perms, problems) = match &c.lineup {
            Some(text) => crate::bot_files::parse_zone(text),
            None => (
                bots::lineup::Lineup::default(),
                bots::admin::Permissions::launcher("You"),
                Vec::new(),
            ),
        };
        if lineup.bots.is_empty() && !c.bots.is_empty() {
            let (sets, _) = crate::bot_files::library();
            if let Some(set) = sets.iter().find(|s| s.name.eq_ignore_ascii_case(&c.bots)) {
                lineup.add_set(set);
                if c.lineup.is_none() {
                    lineup.deploy_all = true;
                    lineup.dispersal.bring_in = bots::lineup::BringIn::AllAtOnce;
                    lineup.dispersal.teams = bots::lineup::Teams::AsSet;
                }
            }
        }
        g.bots.lineup = lineup;
        g.permissions = perms;
        // The arena's own team spawns, saved with its lineup.
        if let Some(s) = c.lineup.as_deref().and_then(crate::bot_files::parse_spawns) {
            g.set_spawns(s);
        }
        g.bot_notices = problems
            .into_iter()
            .map(|p| format!("Zone crate: {p}"))
            .collect();
        // While loading, not at "GO!" (0.6 s in the owner's log, 2026-12-30).
        if g.mode.versus().is_some() {
            g.bots.prepare_ways(&g.world);
        }
        g.zone = Some((file.to_owned(), c.clone()));
        Ok(g)
    }

    /// From here on a LAN beacon's arena on a player's computer, on team
    /// `freq`: our ship is ours, everything shared comes from the beacon.
    pub fn join_beacon(&mut self, freq: u16, name: &str) {
        self.bot_notices.clear();
        self.world.role = sim::remote::Role::Member;
        self.world.seed_source = None;
        // Appear on the team the server chose.
        if freq != self.player().frequency {
            self.world.change_frequency(self.me, freq);
            self.run_tick(Input::NONE);
        }
        // The flags are the beacon's to tell.
        self.world.set_flags(Vec::new());
        self.world.sent.clear();
        // As the server put us in.
        self.player_mut().entries = 0;
        self.lan = true;
        self.my_name = Some(name.to_owned());
    }

    /// From here on as a beacon runs it, with no player of our own
    /// ([`Game::host_tick`]).
    pub fn run_beacon(&mut self, arena: &str) {
        self.world.remove_player(self.me);
        self.me = NOBODY;
        self.world.role = sim::remote::Role::Host;
        self.lan = true;
        self.bots.arena_name = arena.to_owned();
        self.start_greens(None);
    }

    /// Enter arena `i` of zone `c` (a zone of several arenas, file name
    /// `file`): a built-in arena as its built-in zone plays (bots too), a
    /// pack as the arena builder plays it.
    pub fn from_zone_arena(
        file: &str,
        c: &crate::zonecrate::ZoneCrate,
        i: usize,
        lib: &crate::library::Library,
        kind: ShipKind,
    ) -> Result<Self, String> {
        use crate::zonecrate::ArenaSource;
        let a = c
            .arenas
            .get(i)
            .ok_or_else(|| format!("{} has no arena {i}", c.name))?;
        let fail = |e: String| format!("arena \"{}\": {e}", a.name);
        let mut g = match &a.source {
            ArenaSource::Builtin(key) => {
                let text = lib
                    .crates
                    .get(key)
                    .ok_or_else(|| fail("it isn't built into this game".into()))?;
                let b = crate::zonecrate::parse(text).map_err(fail)?;
                Self::from_crate(key, &b, lib, kind, None).map_err(fail)?
            }
            ArenaSource::Pack(bytes) => {
                let start = crate::arena_builder::start_from_bytes(bytes, None).map_err(fail)?;
                let (mut g, warnings) = Self::arena(&start, kind).map_err(fail)?;
                g.bot_notices.extend(warnings);
                g.carried = Some(Box::new(start));
                g
            }
        };
        // (A copy is as its original.)
        let original = a.copy_of.and_then(|o| c.arenas.get(o)).unwrap_or(a);
        if let Some(on) = crate::zonecrate::arena_crowns(c, &original.name) {
            g.crowns = on;
            g.apply_mode_rules();
        }
        g.zone_arenas = Some(ZoneArenas {
            crowns: g.crowns,
            file: file.to_owned(),
            zone: c.clone(),
            current: i,
        });
        Ok(g)
    }

    /// The arenas of the zone of several arenas we're in (main first);
    /// empty in other zones.
    pub fn arena_names(&self) -> Vec<String> {
        self.zone_arenas
            .iter()
            .flat_map(|z| z.zone.arenas.iter().map(|a| a.name.clone()))
            .collect()
    }

    /// The arena of this zone called `name` (ignoring case), for `?go`.
    pub fn find_arena(&self, name: &str) -> Option<usize> {
        let name = name.trim().to_lowercase();
        self.arena_names()
            .iter()
            .position(|a| a.to_lowercase() == name)
    }

    /// The zone's name (its crate's), or the test zone's.
    pub fn zone_name(&self) -> &str {
        if let Some(z) = &self.zone_arenas {
            return &z.zone.name;
        }
        self.zone
            .as_ref()
            .map_or("Local test zone (SVS)", |(_, c)| c.name.as_str())
    }

    /// Save the bot lineup and admins into the zone's crate file.
    pub fn save_lineup(&mut self) -> Result<(), String> {
        if self.lan {
            return Err("A LAN beacon can't keep its bots yet. Use Save as set.".into());
        }
        if let Some(z) = &mut self.zone_arenas {
            if z.crowns != self.crowns {
                let arena = &z.zone.arenas[z.current].name;
                crate::bot_files::save_arena_crowns(&z.file, arena, self.crowns)?;
                z.crowns = self.crowns;
                return Err(
                    "The Crowns switch is saved. Bots can't be saved in zones of several arenas yet."
                        .into(),
                );
            }
            return Err("Saving bots isn't available for zones of several arenas yet.".into());
        }
        let mut text = crate::bot_files::zone_text(&self.bots.lineup, &self.permissions);
        if let Some(s) = &self.spawn_override {
            text += &crate::bot_files::spawn_text(s);
        }
        match &mut self.zone {
            Some((file, c)) => {
                c.set_crowns(self.crowns);
                c.lineup = Some(text);
                crate::bot_files::save_crate(file, c)
            }
            None => crate::bot_files::save_zone_text(&text),
        }
    }

    /// The team spawns of the zone's ship settings file (`[Spawn]`).
    pub fn file_spawns(&self) -> [sim::settings::SpawnArea; 4] {
        sim::settings::ArenaSettings::from_cfg(&self.cfg).spawns
    }

    /// Use these team spawns from the next spawn on (Zone Admin > Arena
    /// settings; owner, 2026-12-03).
    pub fn set_spawns(&mut self, spawns: [sim::settings::SpawnArea; 4]) {
        self.world.arena.spawns = spawns;
        self.spawn_override = (spawns != self.file_spawns()).then_some(spawns);
    }

    fn build(mut world: World, kind: ShipKind, near: Option<(i64, i64)>) -> Self {
        crate::freeze_log::event(&match world.map.walls() {
            Some(w) => format!(
                "walls: {} tiles follow their picture, {} kept square to seal a place, \
                 worked out for ships of {} px",
                w.cut,
                w.kept,
                w.radius()
            ),
            None => "walls: whole squares".to_owned(),
        });
        let me = world.add_player(kind, 0);
        let mut game = Self {
            world,
            me,
            tick: 0,
            bounce_sound: false,
            events: Vec::new(),
            bots: bots::runner::Runner::new(0),
            permissions: bots::admin::Permissions::launcher("You"),
            bot_notices: Vec::new(),
            cfg: sim::cfg::Cfg::parse(sim::settings::SVS_CFG),
            mode_info: modes::Mode::none(),
            extended: crate::extended::ExtendedPlan::none(),
            mode: modes::Runner::new(&modes::Mode::none()),
            mode_out: Vec::new(),
            versus_bots: Default::default(),
            versus_logged: String::new(),
            asks: Vec::new(),
            wants_role: false,
            zone: None,
            zone_arenas: None,
            carried: None,
            watched: None,
            waits: None,
            spawn_override: None,
            scripted: Vec::new(),
            names: Vec::new(),
            squads: Vec::new(),
            roam: None,
            pressed: Input::NONE,
            accumulator: 0.0,
            trace_ticks: std::env::var_os("SSR_PERF_TICKS").is_some(),
            pending_arena_warp: None,
            lan: false,
            arena_counts: Vec::new(),
            my_name: None,
            crowns: false,
            king_reset: false,
        };
        // The ship appears on the first tick.
        game.run_tick(Input::NONE);
        if let Some(near) = near {
            let settings = *game.settings();
            let at = spawn(&game.world.map, &settings, near);
            let ship = &mut game.player_mut().ship;
            ship.x = at.x;
            ship.y = at.y;
        }
        game
    }

    /// Whether `who` may use `?bot <sub>` (the zone's launcher always may).
    pub fn allowed(&self, who: &str, is_launcher: bool, sub: &str) -> bool {
        self.permissions.may(who, is_launcher, sub)
    }

    pub fn map(&self) -> &TileMap {
        &self.world.map
    }

    pub fn player(&self) -> &Player {
        &self.world.players[self.me as usize]
    }

    pub fn player_mut(&mut self) -> &mut Player {
        &mut self.world.players[self.me as usize]
    }

    /// The current ship's kind.
    pub fn kind(&self) -> ShipKind {
        self.player().kind
    }

    /// The current ship's settings.
    pub fn settings(&self) -> &ShipSettings {
        &self.world.ships[self.kind().index()]
    }

    /// The ship (also while dead: then it shows where it died).
    pub fn ship(&self) -> &Ship {
        &self.player().ship
    }

    /// The ship the screen is centred on: ours, or while spectating the
    /// watched player's (Continuum's spectator view follows them: the
    /// map, the ships, the radar and the sounds).
    pub fn view_ship(&self) -> &Ship {
        if let Some(s) = &self.waits {
            return s;
        }
        if !self.spectating() {
            return self.ship();
        }
        match self
            .watched
            .and_then(|id| self.world.players.get(id as usize))
        {
            Some(p) if !p.left => &p.ship,
            _ => self.roam.as_ref().unwrap_or_else(|| self.ship()),
        }
    }

    /// Whether the screen shows weapon `w`: a harmless shot (fired from a
    /// no-weapons region) only to the player who fired it, as only his own
    /// Continuum ever drew it.
    pub fn sees_weapon(&self, w: &sim::weapon::Weapon) -> bool {
        let viewer = match self.watched {
            Some(id) if self.spectating() => id,
            _ => self.me,
        };
        !w.harmless || w.owner == viewer
    }

    /// Spectator speed (nullspace `SpectateView::Update`): 30 tiles a
    /// second, in our units (thousandths of a pixel).
    pub const ROAM_SPEED: f32 = 30.0 * 16.0 * 1000.0;

    /// One frame of `dt` seconds while spectating, with the arrow keys
    /// held as (`dx`, `dy`) (-1, 0 or 1 each) and afterburner (`fast`,
    /// 2.5 times as fast). Any arrow key leaves the watched player and
    /// roams on from where they are (as Continuum; owner, 2026-12-03).
    pub fn roam(&mut self, dx: i32, dy: i32, fast: bool, dt: f32) {
        if !self.spectating() {
            return;
        }
        // Keep to the watched player, so roaming starts there.
        let watched = self
            .watched
            .and_then(|id| self.world.players.get(id as usize))
            .filter(|p| !p.left)
            .map(|p| (p.ship.x, p.ship.y));
        let mut view = self.roam.unwrap_or(*self.ship());
        if let Some((x, y)) = watched {
            view.x = x;
            view.y = y;
        }
        if dx != 0 || dy != 0 {
            self.watched = None;
            let step = (Self::ROAM_SPEED * dt * if fast { 2.5 } else { 1.0 }) as i64;
            let edge = (sim::map::MAP_TILES * 16 - 1) * 1000;
            view.x = (view.x + i64::from(dx) * step).clamp(0, edge);
            view.y = (view.y + i64::from(dy) * step).clamp(0, edge);
        }
        self.roam = Some(view);
    }

    /// Run exactly one tick with `input` (plus any waiting key presses).
    pub fn run_tick(&mut self, input: Input) {
        let input = merge_pressed(input, std::mem::replace(&mut self.pressed, Input::NONE));
        self.play(&[self.me], input);
        let p = self.player();
        let ship = &p.ship;
        if p.in_game && ship.bounced {
            let speed_sq = ship.vx * ship.vx + ship.vy * ship.vy;
            if speed_sq >= BOUNCE_SOUND_SPEED * BOUNCE_SOUND_SPEED {
                self.bounce_sound = true;
            }
        }
    }

    /// One tick of an arena a beacon runs, with these people in it.
    pub fn host_tick(&mut self, people: &[u16]) {
        self.play(people, Input::NONE);
    }

    /// One tick: bots, world, game mode. `people`: whom bots play with;
    /// `input`: our own keys.
    fn play(&mut self, people: &[u16], input: Input) {
        // The freeze watchdog looks at the game on the screen only.
        let watched = self.me != NOBODY;
        let tick_stage = |stage, tick| {
            if watched {
                crate::freeze_log::tick_stage(stage, tick);
            }
        };
        // Bots come and go as the lineup says, then choose their keys.
        let trace = self.trace_ticks;
        let tick = self.tick;
        if trace {
            eprintln!("perf tick={tick} bot_manage_begin");
        }
        tick_stage(1, tick);
        // In a beacon we only watch its bots.
        let member = self.world.role == sim::remote::Role::Member;
        if !member {
            if let Some(id) = self.mode.wasp().and_then(|w| w.too_many(&self.world)) {
                self.bots.make_room(&mut self.world, id);
            }
            if let Some(v) = self.mode.versus_mut() {
                v.alone = self.world.role == sim::remote::Role::Alone;
                self.versus_bots.before(&mut self.bots, v);
            }
            self.bots.manage(&mut self.world, people);
            self.versus_bots_came();
        }
        if trace {
            eprintln!("perf tick={tick} bot_inputs_begin");
        }
        tick_stage(2, tick);
        let mut inputs = vec![Input::NONE; self.world.players.len()];
        if let Some(mine) = inputs.get_mut(self.me as usize) {
            *mine = input;
        }
        // Base Duel bots learn the base being played (read-only).
        self.bots
            .set_duel(self.mode.duel_view().map(|(base, tiles, playing)| {
                bots::duelview::DuelView {
                    base,
                    tiles,
                    playing,
                }
            }));
        let view = self.mode.versus().map(|v| v.bot_view());
        (self.bots).set_versus(view.map(|v| bots::versus::VersusView {
            playing: v.playing,
            lives: v.lives,
        }));
        self.bots
            .set_warzone(!member && matches!(self.mode_info.kind, modes::ModeKind::Warzone));
        let wasp = self
            .mode
            .wasp()
            .filter(|_| !member && !self.bots.ids().is_empty());
        let view = wasp.and_then(|w| {
            let before = self.bots.wasp().map(|l| &l.view);
            crate::wasp_bots::view(w, &self.world.map, before)
        });
        self.bots.set_wasp(view);
        let king = self.mode.king().filter(|k| k.playing()).map(|k| {
            let rules = &self.world.arena.king;
            bots::king::KingView {
                pilots: (0..self.world.players.len() as u16)
                    .map(|id| bots::king::KingPilot {
                        time: k.time_left(id),
                        deaths_left: k.deaths_left(rules, id).unwrap_or(0),
                        kills_left: k.kills_left(rules, id),
                    })
                    .collect(),
                full: rules.expire_time,
                min_bounty: rules.min_bounty,
            }
        });
        self.bots.set_king(king);
        for (id, i) in self.bots.inputs(&self.world) {
            inputs[id as usize] = i;
        }
        for line in std::mem::take(&mut self.bots.events) {
            crate::freeze_log::event(format_args!("{}bots: {line}", self.log_name()));
        }
        for &(id, i) in &self.scripted {
            if let Some(slot) = inputs.get_mut(id as usize) {
                *slot = i;
            }
        }
        if trace {
            eprintln!("perf tick={tick} world_step_begin");
        }
        tick_stage(3, tick);
        self.world.step(&inputs);
        self.bots.warzone_events(&self.world);
        if trace {
            eprintln!("perf tick={tick} mode_begin");
        }
        // Killer Wasp must know its bots before its turn: people who come into a
        // match watch, bots don't.
        if let Some(w) = self.mode.wasp_mut() {
            if !member {
                w.bots = self.bots.ids();
            }
            self.world.yielding.clone_from(&w.bots);
        }
        // The game mode runs on this tick's events.
        let (bots, names) = (&self.bots, &self.names);
        let me = self.me;
        let name = |id: u16| name_for_mode(bots, names, me, id);
        tick_stage(4, tick);
        let out = if self.world.role == sim::remote::Role::Member {
            // The beacon runs the mode; we only watch it.
            self.mode.watch(&mut self.world, self.me);
            Vec::new()
        } else {
            self.mode.tick(&mut self.world, &name)
        };
        let log = self.log_name();
        if let Some(w) = self.mode.wasp_mut() {
            for line in w.take_log() {
                crate::freeze_log::event(format_args!("{log}killer wasp: {line}"));
            }
        }
        // (Nobody is at the screen of an arena that a beacon runs.)
        let seen = match self.me {
            NOBODY => None,
            _ if self.spectating() => self.watched,
            me => Some(me),
        };
        self.waits = seen.and_then(|id| {
            let (x, y) = self.mode.wasp()?.waits_at(&self.world, id)?;
            let ship = self.world.players[id as usize].ship;
            Some(Ship { x, y, ..ship })
        });
        tick_stage(5, tick);
        self.log_versus(&out);
        self.log_crowns(&out);
        self.mode_out.extend(out);
        let mut events = std::mem::take(&mut self.world.events);
        self.region_events(&events);
        // A bot sent away adds its own events.
        events.append(&mut self.world.events);
        self.world.events = events;
        self.events.extend(self.world.events.iter().cloned());
        self.tick += 1;
        tick_stage(0, self.tick);
        if trace {
            eprintln!("perf tick={tick} done");
        }
    }

    /// Advance by `seconds` of real time with the keys held this frame
    /// (`held`) and the keys pressed this frame (`pressed`, acted on once,
    /// on the next tick). Returns how many ticks ran.
    pub fn advance(&mut self, seconds: f64, held: Input, pressed: Input) -> u32 {
        self.pressed = merge_pressed(self.pressed, pressed);
        self.accumulator += seconds;
        let started = std::time::Instant::now();
        let mut ran = 0;
        while self.accumulator >= TICK_SECONDS && ran < MAX_TICKS_PER_FRAME {
            self.run_tick(held);
            self.accumulator -= TICK_SECONDS;
            ran += 1;
            if started.elapsed() >= MAX_SIMULATION_PER_FRAME {
                break;
            }
        }
        if ran == MAX_TICKS_PER_FRAME || self.accumulator >= TICK_SECONDS {
            self.accumulator = 0.0;
        }
        ran
    }

    /// Switch ship (Esc then 1-9): the new ship appears at a start
    /// position on the next tick, with full energy.
    pub fn change_ship(&mut self, kind: ShipKind) {
        if !self.world.allows_ship(kind) {
            self.bot_notices
                .push("That ship is not enabled in this arena's settings.".into());
            return;
        }
        // Killer Wasp: roles decide the ships, always (owner, 2026-12-31).
        if self.mode.wasp().is_some() {
            if self.spectating() {
                self.toggle_spectate();
            } else {
                self.tell_me("No ship changes in Killer Wasp: your role decides your ship.");
            }
            return;
        }
        if self.versus_ship(kind) {
            return;
        }
        // The ship we fly: nothing happens, as in Continuum (owner, 2026-12-30).
        if self.kind() == kind && !self.spectating() {
            return;
        }
        if self.low_on_energy() {
            self.tell_me("Must have full energy to change ship types.");
            return;
        }
        self.pick_ship(kind);
    }

    /// [`Self::change_ship`] whatever our energy: the ship settings editor,
    /// whose panel and ship go together.
    pub fn pick_ship(&mut self, kind: ShipKind) {
        if self.world.allows_ship(kind) {
            self.world.spectate(self.me, false);
            self.world.change_ship(self.me, kind);
        }
    }

    /// Flying (or dead) without full energy: Continuum lets nobody change
    /// ship or stop flying then (its client's strings; nullspace
    /// `Game::HandleMenuKey`; owner, 2026-12-30: in every arena). Not in
    /// Killer Wasp (owner, 2026-12-31): there he may at any energy.
    fn low_on_energy(&self) -> bool {
        if self.mode.wasp().is_some() {
            return false;
        }
        let p = self.player();
        !p.spectating && (p.is_dead() || p.in_game && !p.ship.is_max_energy())
    }

    fn tell_me(&mut self, text: &str) {
        self.events.push(Event::Notice {
            player: self.me,
            text: text.into(),
        });
    }

    /// `?set Section:Key:Value`: change one arena setting now.
    pub fn set_setting(&mut self, section: &str, key: &str, value: &str) {
        self.cfg.set(section, key, value);
        self.apply_settings();
    }

    /// A player's name as shown: "You", a bot's or a target's name, else
    /// "Player n".
    /// Greens on (the server will send the seeds): one fixed seed (the
    /// developer option `SSR_SEED`), or else a local stand-in that starts
    /// from the clock and changes the seed every minute, as a server does.
    pub fn start_greens(&mut self, seed: Option<i32>) {
        match seed {
            Some(seed) => self.world.greens.set_seed(seed),
            None => {
                let start = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(1, |d| d.as_millis() as i32);
                self.world.seed_source = Some(sim::greens::SeedSource::new(
                    start,
                    sim::greens::SeedSource::INTERVAL_TICKS,
                ));
            }
        }
    }

    /// The mode's rules for the world: Base Duel turns the flag game and
    /// warping to a random spot off, King of the Hill the flags.
    pub fn apply_mode_rules(&mut self) {
        self.world.flags_off = self.mode_info.no_flags() || self.world.arena.sniper_1996;
        self.world.warp_off = self.mode_info.no_warp();
        self.world.own_rules = matches!(self.mode_info.kind, modes::ModeKind::KillerWasp(_));
        let crowns = self.crowns_on();
        self.mode.set_crowns(crowns);
    }

    /// Whether King of the Hill is the mode itself.
    pub fn king_mode(&self) -> bool {
        self.mode_info.kind == modes::ModeKind::King
    }

    /// Whether there are crowns here: the mode's own, or switched on.
    pub fn crowns_on(&self) -> bool {
        self.king_mode() || self.crowns
    }

    /// The Crowns switch of this arena (arena builder, Zone Admin; owner,
    /// 2026-12-30). On: a round begins within five seconds. Off: all crowns
    /// go, nobody wins.
    pub fn set_crowns(&mut self, on: bool) {
        if self.crowns != on {
            let word = if on { "on" } else { "off" };
            crate::freeze_log::event(format_args!("{}crowns switched {word}", self.log_name()));
        }
        self.crowns = on;
        let on = self.crowns_on();
        self.mode.set_crowns(on);
    }

    /// The answer to `?crown` for player `id`.
    pub fn crown_line(&self, id: u16) -> String {
        match self.mode.king() {
            Some(k) => k.line(&self.world.arena.king, id),
            None => "No crowns in this arena.".into(),
        }
    }

    /// `?resetkoth`: a new round now. False: no crowns here.
    pub fn restart_king(&mut self) -> bool {
        if self.world.role == sim::remote::Role::Member {
            self.king_reset = true;
            return true;
        }
        match self.mode.restart_king(&self.world) {
            Some(out) => {
                self.log_crowns(&out);
                self.mode_out.extend(out);
                true
            }
            None => false,
        }
    }

    /// While we have a crown: its seconds left, as Continuum shows them.
    pub fn crown_timer_text(&self) -> Option<String> {
        let t = self.mode.king()?.time_left(self.me)?;
        Some(format!("{}.{}", t / 100, t / 10 % 10))
    }

    /// A chat line we typed, offered to the game mode first (Base Duel's
    /// `.startbd`). True if the mode took it; what it says goes to
    /// `mode_out`.
    pub fn mode_command(&mut self, text: &str) -> bool {
        self.mode_command_of(self.me, text)
    }

    /// [`Game::mode_command`] for a line player `who` typed.
    pub fn mode_command_of(&mut self, who: u16, text: &str) -> bool {
        if self.world.role == sim::remote::Role::Member && self.mode.versus().is_some() {
            self.asks.push(modes::versus::Versus::for_host(text));
            return true;
        }
        let (bots, names) = (&self.bots, &self.names);
        let me = self.me;
        let name = |id: u16| name_for_mode(bots, names, me, id);
        match self.mode.command(&mut self.world, who, text, &name) {
            Some(out) => {
                let log = self.log_name();
                crate::freeze_log::event(format_args!("{log}mode command {}", text.trim()));
                self.mode_out.extend(out);
                true
            }
            None => false,
        }
    }

    /// Team versus in the session log: how the match stands whenever that
    /// changes, and in a beacon's log what it says (ours is in the chat).
    fn log_versus(&mut self, out: &[modes::Out]) {
        let Some(v) = self.mode.versus() else {
            return;
        };
        let line = v.log_line();
        let log = self.log_name();
        for o in out.iter().filter(|_| !log.is_empty()) {
            if let modes::Out::Message { text, .. } = o {
                crate::freeze_log::event(format_args!("{log}versus says: {text}"));
            }
        }
        if line != self.versus_logged {
            crate::freeze_log::event(format_args!("{log}versus: {line}"));
            self.versus_logged = line;
        }
    }

    /// Bots who came in for a Team versus match take their seats.
    fn versus_bots_came(&mut self) {
        let (bots, names, me) = (&self.bots, &self.names, self.me);
        let name = |id: u16| name_for_mode(bots, names, me, id);
        if let Some(v) = self.mode.versus_mut() {
            let out = (self.versus_bots).after(bots, v, &self.world, &name);
            self.mode_out.extend(out);
        }
    }

    /// Team versus: whether our wish to fly `kind` is settled by the match
    /// (done, or refused with a word why).
    fn versus_ship(&mut self, kind: ShipKind) -> bool {
        use modes::versus::ShipAnswer;
        let (bots, names, me) = (&self.bots, &self.names, self.me);
        let name = |id: u16| name_for_mode(bots, names, me, id);
        let Some(v) = self.mode.versus_mut() else {
            return false;
        };
        if self.world.role == sim::remote::Role::Member {
            // The computer that runs the match decides.
            if v.on() {
                self.asks.push(modes::versus::Versus::ship_wish(kind));
            }
            return v.on();
        }
        let (answer, out) = v.take_ship(&mut self.world, me, kind, &name);
        self.mode_out.extend(out);
        match answer {
            ShipAnswer::Free => return false,
            ShipAnswer::Refused(text) => self.tell_me(&text),
            ShipAnswer::Done => {}
        }
        true
    }

    /// Whether players may change their team now (not during a Team versus or
    /// Killer Wasp match).
    pub fn may_change_team(&self) -> bool {
        self.mode.versus().is_none_or(|v| v.may_change_team())
            && self.mode.wasp().is_none_or(|w| w.may_enter())
    }

    /// The energy to show beside player `id`'s ship, and how much it is of
    /// what such a ship starts with: 0 less than a quarter, 1 less than
    /// half, 2 more (`Misc:SeeEnergy`, `SpecSeeEnergy`; colours as
    /// nullspace `PlayerManager::RenderPlayerName`).
    pub fn energy_shown(&self, id: u16) -> Option<(u32, u8)> {
        use sim::settings::SeeEnergy;
        let p = self.world.players.get(id as usize)?;
        if id == self.me || p.left || !p.in_game || p.is_dead() {
            return None;
        }
        let a = &self.world.arena;
        let rule = if self.spectating() {
            a.spec_see_energy
        } else {
            a.see_energy
        };
        let shown = match rule {
            SeeEnergy::Nobody => false,
            SeeEnergy::Everybody => true,
            SeeEnergy::Team => p.frequency == self.player().frequency,
            SeeEnergy::Watched => self.spectating() && self.watched == Some(id),
        };
        let energy = p.ship.energy / sim::ship::ENERGY_UNITS;
        let full = u32::from(self.world.ships[p.kind.index()].initial_energy);
        let part = match energy {
            e if e * 4 < full => 0,
            e if e * 2 < full => 1,
            _ => 2,
        };
        shown.then_some((energy, part))
    }

    fn log_crowns(&self, out: &[modes::Out]) {
        use modes::Out;
        for o in out {
            let line = match o {
                Out::CrownsGiven { pilots } => format!("round starts, {} crowns", pilots.len()),
                Out::Crown { player, on, cause } => {
                    let word = if *on {
                        "gets a crown"
                    } else {
                        "loses his crown"
                    };
                    let (name, left) = (self.player_name(*player), cause.text());
                    let there = self.mode.king().map_or(0, |k| k.crowns().len());
                    format!("{name} {word} ({left}), {there} left")
                }
                Out::KingWon { winners, points } => {
                    let names: Vec<_> = winners.iter().map(|w| self.player_name(*w)).collect();
                    format!("won by {}, {points} points each", names.join(", "))
                }
                _ => continue,
            };
            crate::freeze_log::event(format_args!("{}king: {line}", self.log_name()));
        }
    }

    /// What tells a beacon's lines in the session log from ours.
    fn log_name(&self) -> &'static str {
        if self.me == NOBODY {
            "beacon: "
        } else {
            ""
        }
    }

    /// Log region events; act on auto-warps to other arenas (ours waits in
    /// `pending_arena_warp` for the screen; a bot leaves this arena).
    pub fn region_events(&mut self, events: &[Event]) {
        for e in events {
            if let Some(line) = self.region_log_line(e) {
                crate::freeze_log::event(format_args!("{}{line}", self.log_name()));
            }
            if let Event::ArenaWarp {
                player,
                arena,
                x,
                y,
            } = e
            {
                if *player == self.me {
                    self.pending_arena_warp = Some((arena.clone(), *x, *y));
                } else {
                    self.bots.send_away(&mut self.world, *player);
                }
            }
        }
    }

    /// The session log line for a region event, if `e` is one.
    pub fn region_log_line(&self, e: &Event) -> Option<String> {
        let (word, player, region) = match e {
            Event::RegionEntered { player, region } => ("enter", *player, *region),
            Event::RegionLeft { player, region } => ("leave", *player, *region),
            Event::ArenaWarp { player, arena, .. } => {
                return Some(format!(
                    "region arena-warp {} to {arena}",
                    self.player_name(*player)
                ));
            }
            _ => return None,
        };
        let name = self
            .world
            .map
            .regions()
            .get(region as usize)
            .map_or("?", |r| r.name.as_str());
        let s = &self.world.players.get(player as usize)?.ship;
        let (x, y) = (s.x / sim::UNITS_PER_TILE, s.y / sim::UNITS_PER_TILE);
        Some(format!(
            "region {word} {} {name} at {x},{y}",
            self.player_name(player)
        ))
    }

    pub fn player_name(&self, id: u16) -> String {
        if id == self.me {
            return self.my_name.clone().unwrap_or_else(|| "You".into());
        }
        self.bots
            .name_of(id)
            .or_else(|| {
                self.names
                    .iter()
                    .find(|(i, _)| *i == id)
                    .map(|(_, n)| n.as_str())
            })
            .map_or_else(|| format!("Player {id}"), str::to_owned)
    }

    /// Ship settings editor: editing `key` of ship `kind`, a setting that
    /// only matters once a prize unlocks it, gives ships of that kind in
    /// play that prize so the change shows at once (owner, 2026-12-08).
    /// Nothing the file forbids is given (a `...Status` of 0, a max of 0),
    /// and a slider sending the same value again changes nothing more.
    pub fn grant_for_setting(&mut self, kind: ShipKind, key: &str) {
        use sim::prize::{apply_prize, Prize};
        use sim::ship::ENERGY_UNITS;
        let (s, arena, tick) = (
            self.world.ships[kind.index()],
            self.world.arena,
            self.world.tick,
        );
        let w = s.weapons;
        let key = key.to_ascii_lowercase();
        // (prize, given again until it is at its limit)
        let (prize, to_limit) = match key.as_str() {
            "multifireenergy" | "multifiredelay" | "multifireangle" => {
                (Some(Prize::Multifire), false)
            }
            "shrapnelmax" | "shrapnelrate" => (Some(Prize::Shrapnel), true),
            "cloakenergy" if w.cloak_status != 0 => (Some(Prize::Cloak), false),
            "stealthenergy" if w.stealth_status != 0 => (Some(Prize::Stealth), false),
            "xradarenergy" if w.xradar_status != 0 => (Some(Prize::XRadar), false),
            "antiwarpenergy" if w.antiwarp_status != 0 => (Some(Prize::Antiwarp), false),
            "maxguns" => (Some(Prize::Guns), true),
            "maxbombs" => (Some(Prize::Bombs), true),
            "repelmax" => (Some(Prize::Repel), true),
            "burstmax" => (Some(Prize::Burst), true),
            "decoymax" => (Some(Prize::Decoy), true),
            "thormax" => (Some(Prize::Thor), true),
            "brickmax" => (Some(Prize::Brick), true),
            "rocketmax" => (Some(Prize::Rocket), true),
            "portalmax" => (Some(Prize::Portal), true),
            _ => (None, false),
        };
        for p in &mut self.world.players {
            if p.kind != kind || !p.in_game || p.is_dead() || p.left {
                continue;
            }
            let sh = &mut p.ship;
            if let Some(prize) = prize {
                for _ in 0..if to_limit { 255 } else { 1 } {
                    match apply_prize(&s, &arena, sh, tick, prize as i32) {
                        Some(r) if !r.at_limit && to_limit => {}
                        _ => break,
                    }
                }
            }
            // Upgrades: one step above the start, however often it is sent.
            match key.as_str() {
                "upgradespeed" => {
                    sh.speed = sh.speed.max(
                        s.initial_speed
                            .saturating_add(s.upgrade_speed)
                            .min(s.maximum_speed),
                    )
                }
                "upgradethrust" => {
                    sh.thrust = sh.thrust.max(
                        s.initial_thrust
                            .saturating_add(s.upgrade_thrust)
                            .min(s.maximum_thrust),
                    )
                }
                "upgraderotation" => {
                    sh.rotation_rate = sh.rotation_rate.max(
                        s.initial_rotation
                            .saturating_add(s.upgrade_rotation)
                            .min(s.maximum_rotation),
                    )
                }
                "upgraderecharge" => {
                    let v = (s.initial_recharge as u32 + s.upgrade_recharge as u32)
                        .min(s.maximum_recharge as u32);
                    sh.recharge = sh.recharge.max(v);
                }
                "upgradeenergy" => {
                    let v = (s.initial_energy as u32 + s.upgrade_energy as u32)
                        .min(s.maximum_energy as u32)
                        * ENERGY_UNITS;
                    sh.max_energy = sh.max_energy.max(v);
                }
                _ => {}
            }
        }
    }

    /// Ship settings editor: editing an arena-wide setting that only
    /// matters with a prize gives your own ship that prize.
    pub fn grant_for_arena_setting(&mut self, section: &str, key: &str) {
        use sim::prize::{apply_prize, Prize};
        let prize = match (
            section.to_ascii_lowercase().as_str(),
            key.to_ascii_lowercase().as_str(),
        ) {
            ("bomb", "proximitydistance") => Prize::Proximity,
            _ => return,
        };
        let (arena, tick) = (self.world.arena, self.world.tick);
        let me = self.me;
        if let Some(p) = self.world.players.iter_mut().find(|p| p.id == me) {
            if p.in_game && !p.is_dead() {
                let s = self.world.ships[p.kind.index()];
                apply_prize(&s, &arena, &mut p.ship, tick, prize as i32);
            }
        }
    }

    /// After setting `key` of ship `kind` changed: ships of that kind in
    /// play take just that change, as far as it is a starting value (an
    /// item count, starting speed, energy...) or a limit; what they picked
    /// up stays (owner, 2026-12-08: the ship settings editor's sliders
    /// wiped prizes). Other settings are read live and need nothing.
    pub fn apply_start_value(&mut self, kind: ShipKind, key: &str) {
        use sim::ship::{flags, Ship, ENERGY_UNITS};
        let s = self.world.ships[kind.index()];
        let w = s.weapons;
        let key = key.to_ascii_lowercase();
        // (starting value, limit, the ship's own value)
        type Count = fn(&mut Ship) -> &mut u8;
        let counts: [(&str, &str, u8, u8, Count); 9] = [
            (
                "initialrepel",
                "repelmax",
                w.initial_repel,
                w.max_repel,
                |sh| &mut sh.repels,
            ),
            (
                "initialburst",
                "burstmax",
                w.initial_burst,
                w.max_burst,
                |sh| &mut sh.bursts,
            ),
            (
                "initialdecoy",
                "decoymax",
                w.initial_decoy,
                w.max_decoy,
                |sh| &mut sh.decoys,
            ),
            ("initialthor", "thormax", w.initial_thor, w.max_thor, |sh| {
                &mut sh.thors
            }),
            (
                "initialbrick",
                "brickmax",
                w.initial_brick,
                w.max_brick,
                |sh| &mut sh.bricks,
            ),
            (
                "initialrocket",
                "rocketmax",
                w.initial_rocket,
                w.max_rocket,
                |sh| &mut sh.rockets,
            ),
            (
                "initialportal",
                "portalmax",
                w.initial_portal,
                w.max_portal,
                |sh| &mut sh.portals,
            ),
            ("initialguns", "maxguns", w.initial_guns, w.max_guns, |sh| {
                &mut sh.guns
            }),
            (
                "initialbombs",
                "maxbombs",
                w.initial_bombs,
                w.max_bombs,
                |sh| &mut sh.bombs,
            ),
        ];
        type Stat = fn(&mut Ship) -> &mut u16;
        let stats: [(&str, &str, u16, u16, Stat); 3] = [
            (
                "initialspeed",
                "maximumspeed",
                s.initial_speed,
                s.maximum_speed,
                |sh| &mut sh.speed,
            ),
            (
                "initialthrust",
                "maximumthrust",
                s.initial_thrust,
                s.maximum_thrust,
                |sh| &mut sh.thrust,
            ),
            (
                "initialrotation",
                "maximumrotation",
                s.initial_rotation,
                s.maximum_rotation,
                |sh| &mut sh.rotation_rate,
            ),
        ];
        let toggles = [
            ("stealthstatus", w.stealth_status, flags::STEALTH),
            ("cloakstatus", w.cloak_status, flags::CLOAK),
            ("xradarstatus", w.xradar_status, flags::XRADAR),
            ("antiwarpstatus", w.antiwarp_status, flags::ANTIWARP),
        ];
        for p in &mut self.world.players {
            if p.kind != kind || !p.in_game || p.is_dead() || p.left {
                continue;
            }
            let sh = &mut p.ship;
            for (initial, max, start, limit, field) in counts {
                if key == initial {
                    *field(sh) = start.min(limit);
                } else if key == max {
                    let v = field(sh);
                    *v = (*v).min(limit);
                }
            }
            for (initial, max, start, limit, field) in stats {
                if key == initial {
                    *field(sh) = start.min(limit);
                } else if key == max {
                    let v = field(sh);
                    *v = (*v).min(limit);
                }
            }
            match key.as_str() {
                "initialenergy" | "maximumenergy" => {
                    if key == "initialenergy" {
                        sh.max_energy =
                            s.initial_energy.min(s.maximum_energy) as u32 * ENERGY_UNITS;
                        sh.energy = sh.max_energy;
                    } else {
                        sh.max_energy = sh.max_energy.min(s.maximum_energy as u32 * ENERGY_UNITS);
                        sh.energy = sh.energy.min(sh.max_energy);
                    }
                }
                "initialrecharge" => {
                    sh.recharge = s.initial_recharge.min(s.maximum_recharge) as u32
                }
                "maximumrecharge" => sh.recharge = sh.recharge.min(s.maximum_recharge as u32),
                "shrapnelmax" => sh.shrapnel = sh.shrapnel.min(w.shrapnel_max),
                _ => {}
            }
            for (name, status, flag) in toggles {
                if key == name {
                    match status {
                        0 => {
                            sh.capability &= !flag;
                            sh.status &= !flag;
                        }
                        2 => sh.capability |= flag,
                        _ => {}
                    }
                }
            }
        }
    }

    /// Replace every setting with those of settings text `text` (the ship
    /// settings editor's Revert).
    pub fn load_settings(&mut self, text: &str) {
        self.cfg = sim::cfg::Cfg::parse(text);
        self.apply_settings();
    }

    /// Put `cfg` into the world, keeping the zone's own team spawns.
    fn apply_settings(&mut self) {
        self.world.apply_cfg(&self.cfg);
        self.apply_mode_rules();
        if let Some(s) = self.spawn_override {
            self.world.arena.spawns = s;
        }
    }

    /// The ship settings editor's preview arena: its small walled map, the
    /// settings of `settings_text`, no bots, and everyone (whatever the
    /// file's `[Spawn]` says) starting in the middle of the arena.
    pub fn preview(settings_text: &str, kind: ShipKind) -> Self {
        use crate::ship_editor::arena_map;
        let map = TileMap::from_lvl(arena_map::BYTES).expect("built-in preview map is valid");
        let cfg = sim::cfg::Cfg::parse(settings_text);
        let mut world = World::new(map);
        world.apply_cfg(&cfg);
        let (x, y) = arena_map::SPAWN;
        let middle = [sim::settings::SpawnArea {
            x: x as i16,
            y: y as i16,
            radius: 0,
        }; 4];
        world.arena.spawns = middle;
        let mut game = Self::build(world, kind, None);
        game.cfg = cfg;
        game.spawn_override = Some(middle);
        game
    }

    /// The arena builder's game (owner, 2026-12-09): the arena as it would
    /// play live, with every setting in force and the mode running; no bots.
    /// Also returns warnings about the mode on this map.
    pub fn arena(
        start: &crate::arena_builder::Start,
        kind: ShipKind,
    ) -> Result<(Self, Vec<String>), String> {
        let map = TileMap::from_lvl(&start.map)
            .map_err(|_| format!("The map {} can't be read.", start.map_name))?;
        log_map(&map, &start.map_name);
        let cfg = sim::cfg::Cfg::parse(&start.settings_text);
        let mut mode = modes::parse(&start.mode_text)
            .map_err(|e| format!("The game mode {} can't be read: {e}", start.mode_name))?;
        let warnings = crate::arena_builder::drop_blocked_warps(&mut mode, &map);
        let mut world = World::new(map);
        world.apply_cfg(&cfg);
        let mut g = Self::build(world, kind, None);
        g.cfg = cfg;
        g.mode = modes::Runner::on_map(&mode, &g.world.map);
        g.extended = crate::extended::ExtendedPlan::for_arena(&mode, start);
        g.mode_info = mode;
        g.crowns = start.crowns;
        g.apply_mode_rules();
        Ok((g, warnings))
    }

    /// Start the flag game, the mode and the scores again (the arena
    /// builder, after a change to the kind of flag game).
    pub fn restart_flag_game(&mut self) {
        self.recycle();
        self.mode = modes::Runner::on_map(&self.mode_info, &self.world.map);
        self.apply_mode_rules();
        self.mode_out.clear();
    }

    /// `?recycle`: restart the arena (scores, flag game, everyone back to a
    /// start position).
    pub fn recycle(&mut self) {
        self.world.flag_game = sim::flaggame::FlagGame::default();
        for i in 0..self.world.players.len() {
            let p = &self.world.players[i];
            if p.left {
                continue;
            }
            let (id, kind) = (p.id, p.kind);
            self.world.change_ship(id, kind);
            let p = &mut self.world.players[i];
            p.set_score(Default::default());
        }
        // A round for the crown begins anew too.
        if self.world.role != sim::remote::Role::Member
            && self.mode.king().is_some_and(|k| k.playing())
        {
            self.restart_king();
        }
    }

    /// `?time`: time left in a timed game.
    pub fn time_text(&self) -> String {
        self.mode.status()
    }

    /// The Spectate key: leave play to watch, or come back in the same ship.
    pub fn toggle_spectate(&mut self) {
        let on = !self.spectating();
        if on {
            if self.low_on_energy() {
                self.tell_me("Must have full energy to change to spectator mode.");
                return;
            }
            // The view starts where we were.
            self.roam = Some(*self.ship());
            self.watched = None;
        } else if self.versus_ship(self.kind()) {
            return;
        } else if self.mode.wasp().is_some_and(|w| !w.may_enter()) {
            // Not into a match that is on: the window with the places opens.
            self.wants_role = true;
            return;
        }
        self.world.spectate(self.me, on);
    }

    /// Tab while spectating: view `ticked` (the roster's ticked player;
    /// ticking alone doesn't move the view, as in Continuum).
    pub fn view_player(&mut self, ticked: Option<u16>) {
        if self.spectating() {
            self.watched = ticked;
        }
    }

    /// While spectating someone in a ship: Continuum's lines about them
    /// (owner, 2026-12-03; wording and layout as nullspace
    /// `SpectateView::Render`): energy and latency, their items, "Super!"
    /// and "Shields" when they have them, and a flagger's timer (seconds).
    /// Bots here have no latency: 0 ms.
    pub fn watched_info(&self) -> Option<Vec<String>> {
        if !self.spectating() {
            return None;
        }
        let p = self.world.players.get(self.watched? as usize)?;
        if p.left || !p.in_game {
            return None;
        }
        let s = &p.ship;
        let mut v = vec![
            format!("Engy:{:<5} S2CLatency:{}ms", s.energy / 1000, 0),
            format!(
                "Brst:{:<2} Repl:{:<2} Prtl:{:<2}",
                s.bursts, s.repels, s.portals
            ),
            format!("Decy:{:<2} Thor:{:<2}", s.decoys, s.thors),
            format!("Wall:{:<2} Rckt:{:<2}", s.bricks, s.rockets),
        ];
        let (sup, shields) = (s.super_ticks > 0, s.shield_ticks > 0);
        if sup || shields {
            v.push(format!(
                "{:>6}  {}",
                if sup { "Super!" } else { "" },
                if shields { "Shields" } else { "" }
            ));
        }
        if s.flag_timer > 0 {
            v.push(format!("Timer:{}", s.flag_timer / 100));
        }
        Some(v)
    }

    /// After our death, once the explosion has played: the seconds until
    /// we come back, as Continuum's red countdown in the middle of the
    /// screen (nullspace `PlayerManager::Render`: "%.1f", dark red).
    pub fn respawn_countdown(&self) -> Option<String> {
        let p = self.player();
        (!p.spectating && !p.left && p.is_dead() && p.explosion_ticks == 0)
            .then(|| format!("{:.1}", p.enter_delay as f32 / 100.0))
    }

    /// The numbers on the top-right display (`disp.bm2`, owner 2026-12-09):
    /// our frequency, the flags we carry, the flags our whole frequency
    /// carries, and our bounty.
    pub fn display_numbers(&self) -> [u32; 4] {
        let me = self.player();
        let team: u32 = self
            .world
            .players
            .iter()
            .filter(|p| p.frequency == me.frequency)
            .map(|p| p.ship.flags as u32)
            .sum();
        [
            me.frequency as u32,
            me.ship.flags as u32,
            team,
            me.ship.bounty as u32,
        ]
    }

    /// While we carry flags: the seconds left on our flag drop timer, as
    /// Continuum shows them top right beside the spinning flag (nullspace
    /// `ShipController::RenderIndicators`: "%.1f", dark red, y 117).
    pub fn flag_timer_text(&self) -> Option<String> {
        let t = self.player().ship.flag_timer;
        (t > 0).then(|| format!("{:.1}", t as f32 / 100.0))
    }

    /// Whether we are watching instead of playing.
    pub fn spectating(&self) -> bool {
        self.player().spectating
    }

    /// Current speed in the original unit (pixels per 10 seconds).
    pub fn speed(&self) -> i64 {
        let s = self.ship();
        sim::isqrt((s.vx * s.vx + s.vy * s.vy) as u128) as i64
    }
}

/// Add the one-shot actions of `b` to `a`.
fn merge_pressed(a: Input, b: Input) -> Input {
    Input {
        repel: a.repel || b.repel,
        burst: a.burst || b.burst,
        thor: a.thor || b.thor,
        decoy: a.decoy || b.decoy,
        brick: a.brick || b.brick,
        rocket: a.rocket || b.rocket,
        portal: a.portal || b.portal,
        warp: a.warp || b.warp,
        multifire: a.multifire || b.multifire,
        stealth: a.stealth || b.stealth,
        cloak: a.cloak || b.cloak,
        xradar: a.xradar || b.xradar,
        antiwarp: a.antiwarp || b.antiwarp,
        attach: a.attach.or(b.attach),
        detach_turrets: a.detach_turrets || b.detach_turrets,
        ..a
    }
}

/// The open spot nearest to tile `near` with room for the ship.
/// (Used only for the SSR_START developer option; normal starts use the
/// original rules in `sim::spawn`.)
/// Session log lines for a map's eLVL data: a summary, one line per
/// region with its settings, and what couldn't be read.
pub fn map_log_lines(map: &TileMap, name: &str) -> Vec<String> {
    let e = &map.elvl;
    let mut out = vec![format!("map {name} eLVL: {}", e.summary())];
    for r in &e.regions {
        let mut line = format!("region {}: {} tiles", r.name, r.tile_count());
        for (on, word) in [
            (r.is_base, " base"),
            (r.no_antiwarp, " no-antiwarp"),
            (r.no_weapons, " no-weapons"),
            (r.no_flag_drops, " no-flag-drops"),
            (r.no_recv_antiwarp, " no-recv-antiwarp"),
            (r.no_recv_weapons, " no-recv-weapons"),
        ] {
            if on {
                line.push_str(word);
            }
        }
        if let Some(a) = &r.autowarp {
            line.push_str(&format!(" autowarp {},{}", a.x, a.y));
            if let Some(arena) = &a.arena {
                line.push_str(&format!(" {arena}"));
            }
        }
        if r.code.is_some() {
            line.push_str(" code kept, not run");
        }
        out.push(line);
    }
    for p in &e.problems {
        out.push(format!("map {name} eLVL problem: {p}"));
    }
    out
}

/// Write [`map_log_lines`] to the session log.
pub fn log_map(map: &TileMap, name: &str) {
    for line in map_log_lines(map, name) {
        crate::freeze_log::event(&line);
    }
}

pub fn spawn(map: &TileMap, settings: &ShipSettings, near: (i64, i64)) -> Ship {
    let r = (settings.radius_pixels() + 16) * UNITS_PER_PIXEL;
    for ring in 0i64..512 {
        for dy in -ring..=ring {
            for dx in -ring..=ring {
                if dx.abs() != ring && dy.abs() != ring {
                    continue;
                }
                let ship = Ship::spawn(settings, (near.0 + dx) * 16 + 8, (near.1 + dy) * 16 + 8);
                let (x0, x1) = ((ship.x - r) / UNITS_PER_TILE, (ship.x + r) / UNITS_PER_TILE);
                let (y0, y1) = ((ship.y - r) / UNITS_PER_TILE, (ship.y + r) / UNITS_PER_TILE);
                if (y0..=y1).all(|y| (x0..=x1).all(|x| !map.is_solid(x, y))) {
                    return ship;
                }
            }
        }
    }
    Ship::spawn(settings, 512 * 16, 512 * 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVS_TEXT: &str = include_str!("../../../assets/ships/svs.conf");

    /// Run ticks until the player is alive and in game again.
    fn trench_start() -> crate::arena_builder::Start {
        crate::arena_builder::Start {
            number: String::new(),
            assignments: None,
            crowns: false,
            mode_name: "trench-turf.mode".into(),
            mode_text: include_str!("../../../assets/modes/trench-turf.mode").into(),
            settings_name: "trench.conf".into(),
            settings_text: include_str!("../../../assets/ships/trench.conf").into(),
            map_name: "trench.lvl".into(),
            map: include_bytes!("../../../assets/maps/trench.lvl").to_vec(),
            pack: None,
            graphics: None,
            from: Default::default(),
            extended: Default::default(),
        }
    }

    #[test]
    fn arena_game_runs_the_mode_without_bots() {
        let (mut g, warnings) = Game::arena(&trench_start(), ShipKind::Warbird).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(g.mode_info.name, "Trench Wars turf");
        assert!(g.zone.is_none());
        let me = g.me;
        run_until_alive(&mut g, me);
        assert_eq!(
            g.world.players.iter().filter(|p| !p.left).count(),
            1,
            "no bots"
        );
        assert_eq!(
            g.cfg.number("Flag", "FlagMode"),
            Some(2),
            "every setting in force"
        );
    }

    #[test]
    fn restarting_the_flag_game_clears_scores() {
        let (mut g, _) = Game::arena(&trench_start(), ShipKind::Warbird).unwrap();
        g.player_mut().points = 500;
        g.restart_flag_game();
        assert_eq!(g.player().points, 0);
        assert_eq!(
            g.mode.status(),
            Game::arena(&trench_start(), ShipKind::Warbird)
                .unwrap()
                .0
                .mode
                .status()
        );
    }

    fn run_until_alive(g: &mut Game, id: u16) {
        for _ in 0..2000 {
            g.run_tick(Input::NONE);
            let p = &g.world.players[id as usize];
            if p.in_game && !p.is_dead() {
                return;
            }
        }
        panic!("player {id} never came back");
    }

    fn near_spawn(g: &Game, id: u16) -> bool {
        let s = g.world.players[id as usize].ship;
        let (tx, ty) = (s.x / sim::UNITS_PER_TILE, s.y / sim::UNITS_PER_TILE);
        let (sx, sy) = crate::ship_editor::arena_map::SPAWN;
        (tx - sx).abs() <= 1 && (ty - sy).abs() <= 1
    }

    #[test]
    fn preview_puts_you_at_the_spawn() {
        let mut g = Game::preview(SVS_TEXT, ShipKind::Javelin);
        let me = g.me;
        run_until_alive(&mut g, me);
        assert_eq!(g.player().kind, ShipKind::Javelin);
        assert!(near_spawn(&g, g.me));
        assert_eq!(g.world.players.len(), 1);
        assert!(g.zone.is_none());
    }

    #[test]
    fn preview_spawns_stay_inside() {
        let mut g = Game::preview(SVS_TEXT, ShipKind::Warbird);
        let me = g.me;
        run_until_alive(&mut g, me);
        // An edit re-reads the settings; the arena's spawn must survive it.
        g.set_setting("Warbird", "MaximumSpeed", "4000");
        g.world.kill(me as usize, me);
        run_until_alive(&mut g, me);
        assert!(near_spawn(&g, g.me));
    }

    #[test]
    fn load_settings_applies() {
        let mut g = Game::preview(SVS_TEXT, ShipKind::Warbird);
        let changed = SVS_TEXT.replacen("MaximumSpeed=", "MaximumSpeed=4321\n;was ", 1);
        g.load_settings(&changed);
        assert_eq!(g.world.ships[ShipKind::Warbird.index()].maximum_speed, 4321);
        g.load_settings(SVS_TEXT);
        assert_ne!(g.world.ships[ShipKind::Warbird.index()].maximum_speed, 4321);
    }

    #[test]
    fn scripted_inputs_drive_players() {
        let mut g = Game::preview(SVS_TEXT, ShipKind::Warbird);
        let other = g.world.add_player(ShipKind::Warbird, 1);
        run_until_alive(&mut g, other);
        let before = g.world.players[other as usize].ship;
        g.scripted = vec![(
            other,
            Input {
                forward: true,
                ..Input::NONE
            },
        )];
        for _ in 0..50 {
            g.run_tick(Input::NONE);
        }
        let after = g.world.players[other as usize].ship;
        assert!((after.x, after.y) != (before.x, before.y));
    }

    fn svs_game() -> Game {
        Game::new(TileMap::from_lvl(include_bytes!("../../../assets/maps/svs.lvl")).unwrap())
    }

    fn from_builtin(file: &str) -> Game {
        let lib = crate::library::Library::builtin();
        let c = crate::zonecrate::parse(&lib.crates[file]).unwrap();
        Game::from_crate(file, &c, &lib, ShipKind::Warbird, None).unwrap()
    }

    #[test]
    fn svs_crate_builds_the_same_world_as_before() {
        let mut new = from_builtin("svs");
        let mut old = Game::with(
            TileMap::from_lvl(include_bytes!("../../../assets/maps/svs.lvl")).unwrap(),
            ShipKind::Warbird,
            None,
        );
        assert_eq!(new.world.arena, sim::settings::ArenaSettings::svs());
        assert_eq!(new.world.ships, old.world.ships);
        assert!(new.bots.lineup.bots.is_empty(), "no bots, as v0.0.26");
        let go = Input {
            forward: true,
            right: true,
            ..Input::NONE
        };
        for _ in 0..1000 {
            new.run_tick(go);
            old.run_tick(go);
        }
        let (a, b) = (&new.player().ship, &old.player().ship);
        assert_eq!((a.x, a.y, a.vx, a.vy), (b.x, b.y, b.vx, b.vy));
        assert_eq!(new.world.map, old.world.map);
    }

    #[test]
    fn trench_crate_builds_trench_world() {
        let g = from_builtin("trench");
        assert_eq!(g.world.arena.flags.flag_mode, 2);
        assert_eq!(
            g.world.ships[ShipKind::Terrier.index()]
                .weapons
                .turret_limit,
            7
        );
        assert_eq!(g.bots.lineup.bots.len(), 16, "TW base (16)");
        assert!(g.bots.lineup.deploy_all);
        assert_eq!(g.mode_info.name, "Trench Wars turf");
        assert!(g.mode_info.details().iter().any(|l| l.contains("Terriers")));
        assert_eq!(g.zone_name(), "Trench Wars test zone");
    }

    #[test]
    fn turf_round_runs_in_the_trench_zone() {
        let mut g = from_builtin("trench");
        let mut started = false;
        for _ in 0..4100 {
            g.run_tick(Input::NONE);
            started |= g.mode_out.contains(&modes::Out::RoundStarted);
        }
        assert!(started, "the first round starts after 40 s");
        assert_eq!(g.world.flag_game.flags.len(), 3);
        assert!(g.time_text().contains("flag"), "{}", g.time_text());
    }

    /// The original's zone, played by bots: rounds are fought out and won,
    /// and there is nothing but crowns.
    #[test]
    fn the_king_of_the_hill_zone_plays() {
        let mut g = from_builtin("king");
        assert!(g.king_mode() && g.crowns_on() && g.world.flags_off);
        let k = g.world.arena.king;
        assert_eq!((k.death_count, k.expire_time), (1, 30000), "the disc's");
        assert_eq!((k.min_bounty, k.recover_kills), (75, 2));
        assert_eq!(k.adjust_time, 3000);
        assert_eq!(g.bots.lineup.bots.len(), 8);
        g.start_greens(Some(4711));
        let (mut won, mut back) = (Vec::new(), 0);
        // Half an hour.
        for t in 0..180_000u32 {
            g.run_tick(Input::NONE);
            for o in std::mem::take(&mut g.mode_out) {
                match o {
                    modes::Out::KingWon { winners, points } => won.push((t, winners, points)),
                    modes::Out::Crown { on: true, .. } => back += 1,
                    _ => {}
                }
            }
            g.events.clear();
        }
        println!("{won:?} won back {back}");
        assert!(won.len() >= 2, "{won:?}");
        assert!(won.iter().all(|w| w.2 == 81 / w.1.len() as i64), "{won:?}");
        assert!(g.world.flag_game.flags.is_empty());
    }

    /// Killer Wasp (owner, 2026-12-31): nobody changes ship, ever; roles and
    /// watching ask for no energy, as they do elsewhere.
    #[test]
    fn killer_wasp_asks_for_no_energy_and_has_no_ship_changes() {
        use sim::world::Event;
        let mut g = from_builtin("killer-wasp");
        // (Bots would take the free places as soon as he has picked.)
        g.bots.lineup.bots.clear();
        // Somebody the others wait for.
        g.world.add_player(ShipKind::Spider, 1);
        let me = g.me as usize;
        let run = |g: &mut Game, n: u32| {
            for _ in 0..n {
                g.run_tick(Input::NONE);
                let refused = |e: &Event| matches!(e, Event::Notice { text, .. } if text.contains("full energy"));
                assert!(!g.events.iter().any(refused));
                g.events.clear();
            }
        };
        let hurt = |g: &mut Game| {
            g.world.players[me].ship.energy = 1;
            assert!(!g.ship().is_max_energy());
        };
        let no_other_ship = |g: &mut Game| {
            let kind = g.kind();
            for k in [ShipKind::Nightwasp, ShipKind::Spider, ShipKind::Shark] {
                g.change_ship(k);
                assert_eq!(g.kind(), kind);
            }
            g.events.clear();
        };
        run(&mut g, 300);
        // Between matches: a worker; out to watch and back.
        assert_eq!(g.kind(), ShipKind::Spider);
        no_other_ship(&mut g);
        hurt(&mut g);
        g.toggle_spectate();
        assert!(g.spectating());
        g.change_ship(ShipKind::Shark);
        run(&mut g, 300);
        assert!(!g.spectating() && g.kind() == ShipKind::Spider);
        // Roles: the queen's, a worker's of the other team, the queen's again,
        // and a worker's; hurt each time.
        assert!(g.mode_command(".startkw"));
        run(&mut g, 5);
        for (team, s) in [(0, 0), (1, 3), (1, 0), (0, 2)] {
            hurt(&mut g);
            assert!(g.mode_command(&format!(".kwpick {team} {s}")));
            run(&mut g, 2);
            let seat = g.mode.wasp().unwrap().view().seats[team][s];
            assert_eq!(seat, Some(g.me), "{team} {s}");
            assert_eq!(g.player().frequency, team as u16);
        }
        let mut left = 12_000;
        while !g.mode.wasp().unwrap().playing() {
            run(&mut g, 1);
            left -= 1;
            assert!(left > 0);
        }
        // In the round: hurt, or dead, he may watch. Coming back asks for a role.
        run(&mut g, 100);
        no_other_ship(&mut g);
        assert!(!g.may_change_team());
        hurt(&mut g);
        g.toggle_spectate();
        assert!(g.spectating());
        for back in [Game::toggle_spectate, |g: &mut Game| {
            g.change_ship(ShipKind::Spider)
        }] {
            back(&mut g);
            assert!(g.spectating() && std::mem::take(&mut g.wants_role));
        }
        assert!(g.mode_command(".kwjoin 0 2"));
        run(&mut g, 300);
        assert!(!g.spectating() && g.mode_command(".kw die"));
        run(&mut g, 2);
        assert!(g.player().is_dead());
        g.toggle_spectate();
        assert!(g.spectating());
    }

    /// The built-in Killer Wasp zone: its mode was made for the map as it is,
    /// and its bots play a match in it.
    #[test]
    fn the_killer_wasp_zone_plays() {
        let mut g = from_builtin("killer-wasp");
        let modes::ModeKind::KillerWasp(r) = &g.mode_info.kind else {
            panic!()
        };
        let map = include_bytes!("../../../assets/maps/killer-wasp.lvl");
        assert!(
            r.fits_map("killer-wasp.lvl", map),
            "run the example wasp_mode_file"
        );
        assert!(g.world.flags_off && g.world.warp_off);
        assert_eq!(g.bots.lineup.bots.len(), 10);
        for _ in 0..4000 {
            g.run_tick(Input::NONE);
            g.events.clear();
        }
        // We have a place, and so nine of them are there.
        assert_eq!(g.bots.ids().len(), 9);
        assert!(g.mode_command(".startkw"));
        let mut won = false;
        for _ in 0..200_000 {
            g.run_tick(Input::NONE);
            g.events.clear();
            won |= std::mem::take(&mut g.mode_out)
                .iter()
                .any(|o| matches!(o, modes::Out::RoundWon { .. }));
            if won {
                break;
            }
        }
        assert!(won);
    }

    /// Who wins rounds: bots who know about crowns, or the same bots
    /// without that? Same pilots, sides swapped.
    /// cargo test -p zones king_bots_report -- --ignored --nocapture
    #[test]
    #[ignore = "a report"]
    fn king_bots_report() {
        use bots::behaviours::Behaviour;
        let (mut wins, mut rounds) = ([0, 0], 0);
        for seed in 0..8i32 {
            let mut g = from_builtin("king");
            // (Nobody idles on a team.)
            let me = g.me;
            g.world.spectate(me, true);
            for (i, b) in g.bots.lineup.bots.iter_mut().enumerate() {
                b.spec.ship = ShipKind::Warbird;
                b.spec.skill = bots::skill::Skill::Normal;
                b.spec.freq = bots::set::Freq::Fixed(i as u16);
                let knows = (i as i32 + seed) % 2 == 0;
                b.spec.behaviour = match knows {
                    true => Behaviour::KingFighter,
                    false => Behaviour::PubFighter,
                };
            }
            g.start_greens(Some(100 + seed));
            for _ in 0..240_000u32 {
                g.run_tick(Input::NONE);
                for o in std::mem::take(&mut g.mode_out) {
                    let modes::Out::KingWon { winners, .. } = o else {
                        continue;
                    };
                    rounds += 1;
                    for w in winners {
                        let name = g.player_name(w);
                        let b = (g.bots.lineup.bots.iter())
                            .find(|b| b.spec.name == name)
                            .unwrap();
                        wins[usize::from(b.spec.behaviour == Behaviour::KingFighter)] += 1;
                    }
                }
                g.events.clear();
            }
        }
        println!("{rounds} rounds: {} without, {} with", wins[0], wins[1]);
    }

    /// How long bots with crowns take to think, beside the same without.
    /// cargo test --release -p zones king_bots_timing -- --ignored --nocapture
    #[test]
    #[ignore = "timing: run with --release -- --ignored"]
    fn king_bots_timing() {
        use bots::behaviours::Behaviour::{KingFighter, PubFighter};
        for (zone, count) in [("king", 8), ("king", 32), ("svs", 32), ("trench", 32)] {
            for behaviour in [PubFighter, KingFighter] {
                let mut g = from_builtin(zone);
                let me = g.me;
                g.world.spectate(me, true);
                g.world.arena.king.expire_time = 30_000;
                g.world.arena.king.recover_kills = 2;
                g.set_crowns(true);
                // (Some zones begin without bots.)
                g.bots.lineup.load(&bots::set::builtin_sets()[0]);
                let one = g.bots.lineup.bots[0].clone();
                g.bots.lineup.bots = (0..count)
                    .map(|i| {
                        let mut b = one.clone();
                        b.spec.name = format!("Bot {i}");
                        b.spec.ship = ShipKind::ALL[i % 8];
                        b.spec.behaviour = behaviour;
                        b.spec.freq = bots::set::Freq::Fixed(i as u16);
                        b
                    })
                    .collect();
                // (All at once they would only blow each other up.)
                g.bots.lineup.dispersal.bring_in = bots::lineup::BringIn::Every(1);
                g.bots.lineup.deploy_all = true;
                g.start_greens(Some(7));
                for _ in 0..6000 {
                    g.run_tick(Input::NONE);
                }
                let mut all = Vec::new();
                let (mut kills, mut shots) = (0, 0);
                for _ in 0..30_000 {
                    let start = std::time::Instant::now();
                    g.run_tick(Input::NONE);
                    all.push(start.elapsed().as_micros());
                    for e in &g.events {
                        kills += u32::from(matches!(e, Event::Killed { .. }));
                        shots += u32::from(matches!(e, Event::Fired { .. }));
                    }
                    g.events.clear();
                    g.mode_out.clear();
                }
                all.sort_unstable();
                let mean = all.iter().sum::<u128>() / all.len() as u128;
                let (high, most) = (all[all.len() * 999 / 1000], all[all.len() - 1]);
                let flying = g.world.players.iter().filter(|p| !p.left && !p.spectating);
                println!(
                    "{zone}, {} {behaviour:?}: {mean} us a tick, 1 in 1000 over {high}, most {most}; \
                     {kills} kills, {shots} shots",
                    flying.count()
                );
            }
        }
    }

    #[test]
    fn crowns_switch_on_and_off_beside_another_mode() {
        let mut g = from_builtin("svs");
        g.bots.lineup.load(&bots::set::builtin_sets()[0]);
        g.bots.lineup.dispersal.bring_in = bots::lineup::BringIn::AllAtOnce;
        g.bots.lineup.deploy_all = true;
        for _ in 0..1000 {
            g.run_tick(Input::NONE);
        }
        assert_eq!(g.crown_line(g.me), "No crowns in this arena.");
        assert!(!g.restart_king());
        g.set_crowns(true);
        for _ in 0..500 {
            g.run_tick(Input::NONE);
        }
        assert!(g.mode.has_crown(g.me));
        assert_eq!(g.crown_timer_text().as_deref(), Some("300.0"));
        assert!(!g.world.flags_off, "the flag game goes on");
        g.mode_out.clear();
        g.set_crowns(false);
        g.run_tick(Input::NONE);
        assert!(!g.mode.has_crown(g.me) && g.crown_timer_text().is_none());
        assert!(g.mode_out.is_empty(), "nobody wins");
    }

    /// The whole game of a built-in zone, bots, greens and mode, as it was
    /// when the parts that run a zone moved out of the game's program
    /// (owner, 2026-12-25: playing alone must not change). Recorded anew when
    /// walls became as solid as they look: `main` before the two branches met
    /// gives the very same numbers (2026-12-28). And anew with the original's
    /// round blasts, bombs fired on top of somebody and warping (2027-01-02):
    /// with `own_rules` the numbers were the ones before, until the pub bots
    /// learnt to warp only when they can.
    #[test]
    fn the_same_game_as_before() {
        for (file, as_before) in [
            ("svs", 0xe86f_dae5_b330_aab0u64),
            ("trench", 0x692d_4402_fc1f_8b53),
        ] {
            let mut g = from_builtin(file);
            g.world.greens.set_seed(4711);
            g.world.doors.reseed(815, 0);
            g.start_greens(Some(4711));
            // (Trench Wars has bots of its own.)
            if g.bots.lineup.bots.is_empty() {
                g.bots.lineup.load(&bots::set::builtin_sets()[0]);
                g.bots.lineup.dispersal.bring_in = bots::lineup::BringIn::AllAtOnce;
                g.bots.lineup.deploy_all = true;
            }
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            let mut add = |n: i64| {
                for b in n.to_le_bytes() {
                    hash = (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
                }
            };
            for t in 0..6_000u32 {
                g.run_tick(Input {
                    forward: t % 200 < 90,
                    right: t % 170 < 25,
                    bullet: t % 60 < 5,
                    ..Input::NONE
                });
                if t % 10 == 0 {
                    for p in &g.world.players {
                        add(p.ship.x);
                        add(p.ship.y);
                        add(p.ship.energy.into());
                        add(p.points);
                    }
                }
            }
            assert!(g.world.players.len() > 1, "{file}: bots are in");
            assert!(hash == as_before, "{file}: {hash:#x}");
        }
    }

    /// Sniper plays as the program of 1996 did, and Killer Wasp is a mode of our
    /// own: what the other modes take over from the original changes nothing in
    /// them (owner, 2027-01-02). Recorded with `main` as it was before
    /// (d9aaf6c).
    #[test]
    fn modes_with_rules_of_their_own_play_as_before() {
        for (file, as_before) in [
            ("sniper-1996", 0x8913_776f_fff4_aa66u64),
            ("killer-wasp", 0xd6ee_2c11_5e31_04c4),
        ] {
            let mut g = from_builtin(file);
            if file == "sniper-1996" {
                // (Ships start spread out since that day, as he wanted. All
                // else is compared with the recording, so from the old spot.)
                assert_eq!(g.world.arena.warp_radius_limit, 256);
                g.world.arena.warp_radius_limit = 0;
            }
            g.world.greens.set_seed(4711);
            g.world.doors.reseed(815, 0);
            g.start_greens(Some(4711));
            if g.bots.lineup.bots.is_empty() {
                g.bots.lineup.load(&bots::set::builtin_sets()[0]);
            }
            g.bots.lineup.dispersal.bring_in = bots::lineup::BringIn::AllAtOnce;
            g.bots.lineup.deploy_all = true;
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            let mut shots = 0;
            for t in 0..9_000u32 {
                if t == 10 && file == "killer-wasp" {
                    assert!(g.mode_command(".startkw"), "a match starts");
                }
                g.run_tick(Input {
                    forward: t % 200 < 90,
                    right: t % 170 < 25,
                    bullet: t % 60 < 5,
                    bomb: t % 400 == 50,
                    warp: t % 900 == 0,
                    portal: t % 1800 == 0,
                    ..Input::NONE
                });
                shots += g.world.weapons.list.len();
                for p in g.world.players.iter().filter(|_| t % 10 == 0) {
                    let s = &p.ship;
                    for n in [s.x, s.y, s.energy.into(), p.points] {
                        for b in n.to_le_bytes() {
                            hash = (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
                        }
                    }
                }
            }
            // (Killer Wasp's fighting isn't done with the weapons counted here.)
            let fought = shots > 0 || file == "killer-wasp";
            assert!(g.world.players.len() > 1 && fought, "{file}");
            assert_eq!(hash, as_before, "{file}: {hash:#x}");
        }
    }

    #[test]
    fn full_turf_round_ends_with_a_winner() {
        // The Trench Wars zone with its 16 basing bots: within an hour of
        // game time one team holds the flags long enough to win. (Both
        // teams start each round in the flag room's domes, so rounds are
        // hard fought: about 16 minutes in this test.)
        let mut g = from_builtin("trench");
        assert_eq!(g.world.players.len(), 1, "bots come in on the first tick");
        let mut winner = None;
        for t in 0..360_000u32 {
            g.run_tick(Input::NONE);
            if t == 10 {
                assert!(g.world.players.len() >= 17, "the 16 bots are in");
            }
            winner = g.mode_out.iter().find_map(|o| match o {
                modes::Out::RoundWon { team } => Some(*team),
                _ => None,
            });
            if winner.is_some() {
                println!("round won by {winner:?} after {} s", t / 100);
                break;
            }
        }
        assert!(winner.is_some(), "a team wins a turf round");
    }

    /// Diagnostics: claims, kills and where the bots are during a long
    /// turf game. `cargo test --release -p client turf_report -- --ignored --nocapture`
    #[test]
    #[ignore = "report"]
    fn turf_report() {
        let mut g = from_builtin("trench");
        let (mut claims, mut kills) = (0, 0);
        for t in 0..90_000u32 {
            g.run_tick(Input::NONE);
            for e in &g.events {
                match e {
                    Event::FlagClaimed { .. } => claims += 1,
                    Event::Killed { .. } => kills += 1,
                    _ => {}
                }
            }
            g.events.clear();
            for o in &g.mode_out {
                match o {
                    modes::Out::Message { text, .. } => println!("{:>4}s {text}", t / 100),
                    modes::Out::RoundWon { team } => println!("{:>4}s WON by {team}", t / 100),
                    modes::Out::RoundStarted => println!("{:>4}s started", t / 100),
                    _ => {}
                }
            }
            g.mode_out.clear();
            if t % 6000 == 0 {
                let still = g
                    .world
                    .players
                    .iter()
                    .filter(|p| {
                        p.in_game && !p.is_dead() && p.ship.vx.abs().max(p.ship.vy.abs()) < 160
                    })
                    .count();
                let pos: Vec<_> = g
                    .world
                    .players
                    .iter()
                    .filter(|p| p.in_game && !p.is_dead())
                    .map(|p| (p.frequency, p.ship.x / 16000, p.ship.y / 16000))
                    .collect();
                println!(
                    "{:>4}s claims {claims} kills {kills} still {still} {:?}",
                    t / 100,
                    pos
                );
            }
        }
    }

    #[test]
    fn spectators_see_the_watched_players_energy_and_items() {
        let mut g = svs_game();
        let other = g.world.add_player(ShipKind::Terrier, 1);
        g.world.players[other as usize].in_game = true;
        assert_eq!(g.watched_info(), None, "playing");
        g.toggle_spectate();
        assert_eq!(g.watched_info(), None, "watching nobody");
        g.view_player(Some(other));
        {
            let s = &mut g.world.players[other as usize].ship;
            s.energy = 1_234_000;
            s.bursts = 2;
            s.repels = 3;
            s.portals = 1;
            s.thors = 1;
            s.rockets = 4;
            s.shield_ticks = 50;
            s.flag_timer = 4500;
        }
        let lines = g.watched_info().unwrap();
        assert_eq!(
            lines,
            [
                "Engy:1234  S2CLatency:0ms",
                "Brst:2  Repl:3  Prtl:1 ",
                "Decy:0  Thor:1 ",
                "Wall:0  Rckt:4 ",
                "        Shields",
                "Timer:45",
            ]
        );
    }

    #[test]
    fn arrow_keys_roam_and_leave_the_watched_player() {
        let mut g = svs_game();
        let other = g.world.add_player(ShipKind::Terrier, 1);
        g.world.players[other as usize].ship.x = 400 * 16 * 1000;
        g.world.players[other as usize].ship.y = 300 * 16 * 1000;
        let start = g.ship().x;
        g.roam(1, 0, false, 1.0);
        assert_eq!(g.ship().x, start, "playing: no roaming");
        g.toggle_spectate();
        assert_eq!(g.view_ship().x, start, "the view starts where we were");
        // A second of Right: 30 tiles.
        g.roam(1, 0, false, 1.0);
        assert_eq!(g.view_ship().x, start + 30 * 16 * 1000);
        // Afterburner: 2.5 times (half a second up: 37.5 tiles).
        let y0 = g.view_ship().y;
        g.roam(0, -1, true, 0.5);
        assert_eq!(g.view_ship().y, y0 - 375 * 16 * 100);
        // Watching: no arrows, the view keeps to them.
        g.view_player(Some(other));
        g.roam(0, 0, false, 0.016);
        assert_eq!(g.view_ship().x, 400 * 16 * 1000);
        // An arrow: free again, from where they are.
        g.roam(-1, 0, false, 0.1);
        assert_eq!(g.watched, None);
        assert_eq!(g.view_ship().x, 400 * 16 * 1000 - 48 * 1000);
        assert_eq!(g.view_ship().y, 300 * 16 * 1000);
        // Not past the map's edge.
        for _ in 0..100 {
            g.roam(-1, -1, true, 1.0);
        }
        assert_eq!((g.view_ship().x, g.view_ship().y), (0, 0));
    }

    #[test]
    fn tab_views_the_ticked_player_only_while_spectating() {
        let mut g = svs_game();
        let other = g.world.add_player(ShipKind::Terrier, 1);
        g.view_player(Some(other));
        assert_eq!(g.watched, None, "playing: Tab is the bomb key");
        g.toggle_spectate();
        g.view_player(Some(other));
        assert_eq!(g.watched, Some(other));
    }

    #[test]
    fn spectating_views_the_watched_player() {
        let mut g = svs_game();
        let other = g.world.add_player(ShipKind::Terrier, 1);
        g.world.players[other as usize].ship.x = 512_000 * 16;
        g.watched = Some(other);
        assert_eq!(g.view_ship().x, g.ship().x, "playing: our own view");
        g.toggle_spectate();
        assert_eq!(g.watched, None, "spectating starts free");
        g.view_player(Some(other));
        assert_eq!(g.view_ship().x, 512_000 * 16, "watching: theirs");
        g.watched = None;
        assert_eq!(g.view_ship().x, g.ship().x, "nobody watched: where we were");
    }

    #[test]
    fn spectate_key_toggles_spectator() {
        let mut g = Game::new(TileMap::empty());
        assert!(g.player().in_game);
        g.toggle_spectate();
        for _ in 0..300 {
            g.run_tick(Input::NONE);
        }
        assert!(!g.player().in_game, "spectating stays out of play");
        assert!(g.spectating());
        g.toggle_spectate();
        for _ in 0..300 {
            g.run_tick(Input::NONE);
        }
        assert!(g.player().in_game, "back in the same ship");
        assert_eq!(g.kind(), ShipKind::Warbird);
    }

    #[test]
    fn bots_step_with_the_world() {
        let mut g = svs_game();
        g.bots.lineup.load(&bots::set::builtin_sets()[0]);
        g.bots.lineup.dispersal.bring_in = bots::lineup::BringIn::AllAtOnce;
        g.bots.lineup.deploy_all = true;
        g.run_tick(Input::NONE);
        let starts: Vec<(i64, i64)> = g
            .world
            .players
            .iter()
            .map(|p| (p.ship.x, p.ship.y))
            .collect();
        for _ in 0..1000 {
            g.run_tick(Input::NONE);
        }
        let in_game = g
            .world
            .players
            .iter()
            .filter(|p| p.in_game && !p.left)
            .count();
        assert!(in_game >= 8, "{in_game} in game");
        let moved = (1..9)
            .filter(|&i| (g.world.players[i].ship.x, g.world.players[i].ship.y) != starts[i])
            .count();
        assert!(moved >= 6, "only {moved} bots moved");
    }

    #[test]
    fn human_id_never_changes() {
        let mut g = svs_game();
        g.bots.lineup.load(&bots::set::builtin_sets()[0]);
        g.bots.lineup.deploy_all = true;
        g.bots.lineup.dispersal.bring_in = bots::lineup::BringIn::AllAtOnce;
        g.run_tick(Input::NONE);
        g.bots.recall_all(&mut g.world);
        g.bots.lineup.deploy_all = true;
        g.bots.lineup.bots.iter_mut().for_each(|b| b.held = false);
        g.run_tick(Input::NONE);
        assert_eq!(g.me, 0);
        assert!(!g.player().left);
        assert_eq!(g.bots.name_of(0), None, "slot 0 is still the human");
    }

    #[test]
    fn bot_command_refused_for_non_admin() {
        let mut g = svs_game();
        g.permissions = bots::admin::Permissions::from_text("Admin=Someone\n");
        assert!(!g.allowed("You", false, "add"));
        assert!(g.allowed("You", true, "add"), "the launcher always may");
    }

    #[test]
    fn runs_exactly_100_ticks_per_second_at_any_frame_rate() {
        for fps in [30.0, 60.0, 144.0, 240.0] {
            let mut g = svs_game();
            let frames = fps as u32 * 3;
            for _ in 0..frames {
                g.advance(1.0 / fps, Input::default(), Input::NONE);
            }
            assert!((299..=300).contains(&g.tick), "fps {fps}: {} ticks", g.tick);
        }
    }

    #[test]
    fn long_pause_catches_up_a_little_then_carries_on() {
        let mut g = svs_game();
        assert_eq!(
            g.advance(5.0, Input::default(), Input::NONE),
            MAX_TICKS_PER_FRAME
        );
        assert_eq!(g.advance(0.0, Input::default(), Input::NONE), 0);
    }

    #[test]
    fn hard_wall_hits_ask_for_the_bounce_sound() {
        let mut g = svs_game();
        // Fly straight up at full speed until hitting something.
        let up = Input {
            forward: true,
            ..Input::default()
        };
        let mut ticks = 0;
        while !g.bounce_sound && ticks < 3000 {
            g.run_tick(up);
            ticks += 1;
        }
        assert!(g.bounce_sound, "never hit a wall");
        // A slow touch makes no sound.
        g.bounce_sound = false;
        g.player_mut().ship.vx = 0;
        g.player_mut().ship.vy = -100;
        let mut touched = false;
        for _ in 0..3000 {
            g.run_tick(Input::default());
            if g.player().ship.bounced {
                touched = true;
                break;
            }
        }
        assert!(touched);
        assert!(!g.bounce_sound);
    }

    #[test]
    fn the_arenas_own_spawns_are_used_and_saved_with_it() {
        let mut g = svs_game();
        let file = g.file_spawns();
        let mut s = file;
        s[0] = sim::settings::SpawnArea {
            x: 300,
            y: 600,
            radius: 5,
        };
        g.set_spawns(s);
        assert_eq!(g.world.arena.spawns, s, "from the next spawn on");
        assert_eq!(g.spawn_override, Some(s));
        // Saved with the lineup, read back.
        let mut text = crate::bot_files::zone_text(&g.bots.lineup, &g.permissions);
        text += &crate::bot_files::spawn_text(&s);
        assert_eq!(crate::bot_files::parse_spawns(&text), Some(s));
        // Back to the file's: nothing of its own to save.
        g.set_spawns(file);
        assert_eq!(g.spawn_override, None);
        // A ship that spawns uses them.
        g.set_spawns(s);
        let arena = g.world.arena;
        g.player_mut().kill(&arena);
        while g.player().is_dead() {
            g.run_tick(Input::default());
        }
        let (x, y) = (g.ship().x / 16_000, g.ship().y / 16_000);
        assert!(
            (x - 300).abs() <= 6 && (y - 600).abs() <= 6,
            "at ({x}, {y})"
        );
    }

    fn arena_zone() -> crate::zonecrate::ZoneCrate {
        use crate::zonecrate::{read_zone, write_zone, ArenaSource, ZoneArena};
        let arenas = [
            ZoneArena {
                name: "SVS".into(),
                source: ArenaSource::Builtin("svs".into()),
                copy_of: None,
            },
            ZoneArena {
                name: "Mine".into(),
                source: ArenaSource::Pack(crate::arena_builder::pack::sample_bytes("Mine")),
                copy_of: None,
            },
        ];
        read_zone(&write_zone("My zone", &arenas)).unwrap()
    }

    #[test]
    fn entering_each_arena_of_a_zone() {
        let lib = crate::library::Library::builtin();
        let c = arena_zone();
        let main = Game::from_crate("my zone", &c, &lib, ShipKind::Warbird, None).unwrap();
        let za = main.zone_arenas.as_ref().unwrap();
        assert_eq!((za.file.as_str(), za.current), ("my zone", 0));
        assert!(main.carried.is_none());
        assert_eq!(
            main.mode_info.name,
            lib.mode("none").unwrap().name,
            "the SVS zone's mode"
        );
        assert_eq!(main.zone_name(), "My zone");
        let sub = Game::from_zone_arena("my zone", &c, 1, &lib, ShipKind::Warbird).unwrap();
        assert_eq!(sub.zone_arenas.as_ref().unwrap().current, 1);
        assert_eq!(sub.carried.as_ref().unwrap().mode_name, "vie-flags.mode");
        assert_eq!(sub.mode_info.name, lib.mode("vie-flags").unwrap().name);
        assert_eq!(sub.arena_names(), ["svs", "mine"]);
        assert!(Game::from_zone_arena("my zone", &c, 2, &lib, ShipKind::Warbird).is_err());
    }

    #[test]
    fn find_arena_ignores_case() {
        let lib = crate::library::Library::builtin();
        let g = Game::from_crate("z", &arena_zone(), &lib, ShipKind::Warbird, None).unwrap();
        assert_eq!(g.find_arena("mINE"), Some(1));
        assert_eq!(g.find_arena(""), None);
        assert_eq!(g.find_arena("svs"), Some(0));
        assert_eq!(g.find_arena("min"), None);
        assert_eq!(svs_game().find_arena("svs"), None, "not an arena zone");
    }

    #[test]
    fn an_arenas_crowns_switch_is_kept_in_its_zone() {
        use crate::zonecrate::{read_zone, with_arena_crowns, write_zone};
        let lib = crate::library::Library::builtin();
        let mut bytes = write_zone("My zone", &arena_zone().arenas);
        let on = |bytes: &[u8], i| {
            let c = read_zone(bytes).unwrap();
            let g = Game::from_zone_arena("z", &c, i, &lib, ShipKind::Warbird).unwrap();
            assert_eq!(g.mode.king().is_some(), g.crowns_on());
            g.crowns_on()
        };
        assert!(!on(&bytes, 0) && !on(&bytes, 1));
        for (name, i) in [("svs", 0), ("mine", 1)] {
            bytes = with_arena_crowns(&bytes, name, true).unwrap();
            assert!(on(&bytes, i));
            assert_eq!(on(&bytes, 1), i == 1);
        }
        bytes = with_arena_crowns(&bytes, "mine", false).unwrap();
        assert!(on(&bytes, 0) && !on(&bytes, 1));
    }

    #[test]
    fn arena_zones_dont_save_lineups() {
        let lib = crate::library::Library::builtin();
        let mut g = Game::from_crate("z", &arena_zone(), &lib, ShipKind::Warbird, None).unwrap();
        assert_eq!(
            g.save_lineup(),
            Err("Saving bots isn't available for zones of several arenas yet.".into())
        );
    }

    #[test]
    fn the_display_shows_freq_flags_team_flags_and_bounty() {
        let mut g = svs_game();
        let me = g.me as usize;
        let freq = g.player().frequency;
        g.world.add_player(ShipKind::Warbird, freq);
        g.world.add_player(ShipKind::Warbird, freq + 1);
        g.player_mut().ship.flags = 2;
        g.player_mut().ship.bounty = 34;
        let mate = (0..g.world.players.len()).find(|&i| i != me).unwrap();
        g.world.players[mate].frequency = freq;
        g.world.players[mate].ship.flags = 3;
        for (i, p) in g.world.players.iter_mut().enumerate() {
            if i != me && i != mate {
                p.frequency = freq + 1;
                p.ship.flags = 5;
            }
        }
        let d = g.display_numbers();
        assert_eq!(d, [freq as u32, 2, 5, 34]);
        assert_eq!(led_digits(1, 4), [0, 0, 0, 1]);
        assert_eq!(led_digits(34, 4), [0, 0, 3, 4]);
        assert_eq!(led_digits(5, 2), [0, 5]);
        assert_eq!(led_digits(123, 2), [9, 9], "too big: all nines");
    }

    #[test]
    fn the_flag_drop_timer_shows_in_seconds_while_running() {
        let mut g = svs_game();
        assert_eq!(g.flag_timer_text(), None, "no flags");
        g.player_mut().ship.flag_timer = 22_680;
        assert_eq!(g.flag_timer_text().as_deref(), Some("226.8"));
        g.player_mut().ship.flag_timer = 7;
        assert_eq!(g.flag_timer_text().as_deref(), Some("0.1"));
    }

    #[test]
    fn a_red_countdown_after_the_explosion() {
        let mut g = svs_game();
        assert_eq!(g.respawn_countdown(), None, "alive");
        let arena = g.world.arena;
        g.player_mut().kill(&arena);
        assert_eq!(g.respawn_countdown(), None, "exploding");
        for _ in 0..72 {
            g.run_tick(Input::default());
        }
        // svs EnterDelay 200: two seconds left.
        assert_eq!(g.respawn_countdown().as_deref(), Some("2.0"));
        for _ in 0..56 {
            g.run_tick(Input::default());
        }
        assert_eq!(g.respawn_countdown().as_deref(), Some("1.4"));
        while g.player().is_dead() {
            g.run_tick(Input::default());
        }
        assert_eq!(g.respawn_countdown(), None, "back in");
    }

    #[test]
    fn dies_and_comes_back_after_enter_delay() {
        let mut g = svs_game();
        let arena = g.world.arena;
        g.player_mut().kill(&arena);
        // EnterDelay 200 + the 72-tick explosion.
        let mut ticks = 0;
        while g.player().is_dead() {
            g.run_tick(Input::default());
            ticks += 1;
        }
        assert_eq!(ticks, 272);
        assert!(g.player().in_game && g.ship().is_max_energy());
    }

    #[test]
    fn spawn_is_clear_of_walls_and_flying_works() {
        let mut g = svs_game();
        let start = g.ship().pixel_pos();
        let fwd = Input {
            forward: true,
            ..Input::default()
        };
        for _ in 0..50 {
            g.advance(0.02, fwd, Input::NONE);
        }
        assert!(g.speed() > 0);
        assert_ne!(g.ship().pixel_pos(), start);
        g.change_ship(ShipKind::Javelin);
        g.run_tick(fwd);
        assert_eq!((g.kind(), g.speed()), (ShipKind::Javelin, 0));
        assert!(g.ship().is_max_energy());
    }

    /// Continuum's rule, in every arena (owner, 2026-12-30).
    #[test]
    fn changing_ship_and_watching_need_full_energy() {
        let mut g = svs_game();
        for _ in 0..5 {
            g.run_tick(Input::NONE);
        }
        let kind = g.kind();
        let me = g.me as usize;
        let told = |g: &mut Game, what: &str| {
            let said = |e: &Event| matches!(e, Event::Notice { text, .. } if text.contains(what));
            std::mem::take(&mut g.events).iter().any(said)
        };
        g.world.players[me].ship.energy -= 1;
        g.change_ship(ShipKind::Shark);
        assert!(g.kind() == kind && told(&mut g, "change ship types"));
        g.toggle_spectate();
        assert!(!g.spectating() && told(&mut g, "spectator mode"));
        // The ship we fly: nothing, not even a word.
        g.events.clear();
        g.change_ship(kind);
        g.world.players[me].ship.energy = g.world.players[me].ship.max_energy;
        g.world.players[me].ship.bounty = 77;
        let at = g.ship().pixel_pos();
        g.change_ship(kind);
        g.run_tick(Input::NONE);
        assert_eq!((g.ship().bounty, g.ship().pixel_pos()), (77, at));
        assert!(!g.events.iter().any(|e| matches!(e, Event::Notice { .. })));
        // Nor out of an explosion.
        g.world.players[me].ship.energy = g.world.players[me].ship.max_energy;
        g.world.players[me].enter_delay = 100;
        g.change_ship(ShipKind::Shark);
        assert_eq!(g.kind(), kind);
        g.world.players[me].enter_delay = 0;
        g.toggle_spectate();
        assert!(g.spectating());
        // Coming back asks for nothing.
        g.change_ship(ShipKind::Shark);
        assert!(!g.spectating() && g.kind() == ShipKind::Shark);
    }
}

#[cfg(test)]
mod region_tests {
    use super::*;

    const BDEG: &[u8] = include_bytes!("../../../testdata/bdeg/bdeg.lvl");

    #[test]
    fn map_log_lines_describe_the_regions() {
        let map = TileMap::from_lvl(BDEG).unwrap();
        let lines = map_log_lines(&map, "bdeg.lvl");
        assert_eq!(
            lines[0],
            format!("map bdeg.lvl eLVL: {}", map.elvl.summary())
        );
        assert!(
            lines.contains(&"region EG1_0: 1 tiles".to_owned()),
            "{lines:?}"
        );
        assert!(lines.contains(&"region STYLE_BDEG: 0 tiles".to_owned()));
        assert_eq!(lines.len(), 1 + 98);
    }

    #[test]
    fn map_log_lines_name_every_setting_and_problem() {
        let mut map = TileMap::empty();
        let mut r = sim::elvl::Region::rect("Gate", 1, 1, 2, 2);
        r.is_base = true;
        r.no_antiwarp = true;
        r.no_weapons = true;
        r.no_flag_drops = true;
        r.no_recv_antiwarp = true;
        r.no_recv_weapons = true;
        r.autowarp = Some(sim::elvl::AutoWarp {
            x: 5,
            y: -1,
            arena: Some("duel".into()),
        });
        r.code = Some("x".into());
        map.elvl = std::sync::Arc::new(sim::elvl::Elvl {
            regions: vec![r],
            problems: vec!["bad".into()],
            ..Default::default()
        });
        let lines = map_log_lines(&map, "m");
        assert_eq!(
            lines[1],
            "region Gate: 4 tiles base no-antiwarp no-weapons no-flag-drops \
             no-recv-antiwarp no-recv-weapons autowarp 5,-1 duel code kept, not run"
        );
        assert_eq!(lines[2], "map m eLVL problem: bad");
    }

    #[test]
    fn region_events_make_log_lines() {
        let g = Game::new(TileMap::from_lvl(BDEG).unwrap());
        let r = g.world.map.elvl.region_named("EG1_0").unwrap();
        let s = g.world.players[g.me as usize].ship;
        let (x, y) = (s.x / 16_000, s.y / 16_000);
        assert_eq!(
            g.region_log_line(&Event::RegionEntered {
                player: g.me,
                region: r
            }),
            Some(format!("region enter You EG1_0 at {x},{y}"))
        );
        assert_eq!(
            g.region_log_line(&Event::RegionLeft {
                player: g.me,
                region: r
            }),
            Some(format!("region leave You EG1_0 at {x},{y}"))
        );
        assert_eq!(
            g.region_log_line(&Event::ArenaWarp {
                player: g.me,
                arena: "duel".into(),
                x: 1,
                y: 2
            }),
            Some("region arena-warp You to duel".to_owned())
        );
        assert_eq!(g.region_log_line(&Event::DoorsChanged), None);
    }

    #[test]
    fn harmless_shots_show_only_to_their_shooter() {
        let mut g = Game::new(TileMap::empty());
        let other = g.world.add_player(ShipKind::Warbird, 1);
        g.run_tick(Input::NONE);
        g.world.players[g.me as usize].ship.energy = 100_000;
        g.run_tick(Input {
            bullet: true,
            ..Input::NONE
        });
        let mut w = *g.world.weapons.list.first().expect("a shot");
        assert!(g.sees_weapon(&w));
        w.harmless = true;
        assert!(g.sees_weapon(&w), "my own harmless shot");
        w.owner = other;
        assert!(!g.sees_weapon(&w), "someone else's harmless shot");
        w.harmless = false;
        assert!(g.sees_weapon(&w));
    }

    fn base_duel_game() -> Game {
        let rules = modes::baseduel::BaseDuelRules {
            map: "bdeg.lvl".into(),
            map_size: BDEG.len() as u64,
            map_check: modes::baseduel::crc32(BDEG),
            bases: modes::bdscan::scan(&TileMap::from_lvl(BDEG).unwrap()).bases,
            ..Default::default()
        };
        let start = crate::arena_builder::Start {
            number: String::new(),
            assignments: None,
            crowns: false,
            mode_name: "bd.mode".into(),
            mode_text: modes::baseduel::mode_text("BD", &rules),
            settings_name: "svs.conf".into(),
            settings_text: include_str!("../../../assets/ships/svs.conf").into(),
            map_name: "bdeg.lvl".into(),
            map: BDEG.to_vec(),
            pack: None,
            graphics: None,
            from: Default::default(),
            extended: Default::default(),
        };
        Game::arena(&start, ShipKind::Warbird).unwrap().0
    }

    #[test]
    fn arena_from_a_pack_has_its_extended_plan() {
        // Owner, 2026-12-15: an arena pack's graphics reach the game.
        let rules = modes::baseduel::BaseDuelRules {
            map: "bdeg.lvl".into(),
            map_size: BDEG.len() as u64,
            map_check: modes::baseduel::crc32(BDEG),
            bases: modes::bdscan::scan(&TileMap::from_lvl(BDEG).unwrap()).bases,
            ..Default::default()
        };
        let text = modes::set_extended(
            &modes::baseduel::mode_text("BD", &rules),
            None,
            &[(modes::baseduel::GraphicSlot::WarpIn, "deva/warp.png".into())],
        );
        let pack = crate::arena_builder::pack::ArenaPack {
            number: String::new(),
            assignments: None,
            crowns: false,
            name: "Duel".into(),
            settings_name: "svs.conf".into(),
            settings: include_str!("../../../assets/ships/svs.conf").into(),
            map_name: "bdeg.lvl".into(),
            map: BDEG.to_vec(),
            mode_name: "bd.mode".into(),
            mode: text,
            graphics: None,
            from: Default::default(),
            extended: [("deva/warp.png".to_owned(), vec![1, 2, 3])].into(),
        };
        let start = crate::arena_builder::start_from_bytes(
            &crate::arena_builder::pack::encode(&pack),
            None,
        )
        .unwrap();
        let g = Game::arena(&start, ShipKind::Warbird).unwrap().0;
        assert_eq!(
            g.extended.graphics,
            vec![(
                modes::baseduel::GraphicSlot::WarpIn,
                "deva/warp.png".to_owned()
            )]
        );
        assert_eq!(g.extended.warp_in.len(), 96, "both pads of all 48 bases");
        assert_eq!(
            g.extended.pictures.get("deva/warp.png"),
            Some(&vec![1, 2, 3])
        );
        assert!(base_duel_game().extended.graphics.is_empty());
    }

    #[test]
    fn builder_games_get_greens_around_the_middle() {
        let mut g = base_duel_game();
        assert!(g.world.seed_source.is_none() && g.world.greens.seed.is_none());
        g.start_greens(Some(7));
        for _ in 0..1500 {
            g.run_tick(Input::NONE);
        }
        assert!(!g.world.greens.list.is_empty(), "a field of greens");
        // svs.conf: MinimumVirtual 256 + UpgradeVirtual 6 per player, around
        // the middle of the map.
        let half = (256 + 6 * 2) / 2 + 1;
        assert!(g
            .world
            .greens
            .list
            .iter()
            .all(|p| (p.x - 512).abs() <= half && (p.y - 512).abs() <= half));
        let mut clock = base_duel_game();
        clock.start_greens(None);
        assert!(clock.world.seed_source.is_some(), "seeds from the clock");
    }

    #[test]
    fn base_duel_turns_off_flags_and_warping() {
        let g = base_duel_game();
        assert!(g.world.flags_off && g.world.warp_off);
        let plain = Game::new(TileMap::from_lvl(BDEG).unwrap());
        assert!(!plain.world.flags_off && !plain.world.warp_off);
    }

    #[test]
    fn mode_command_starts_a_base_duel() {
        let mut g = base_duel_game();
        assert!(!g.mode_command("hi"));
        assert!(g.mode_command(".startbd"));
        assert!(g.mode_out.contains(&modes::Out::DuelCountdown {
            slot: modes::baseduel::GraphicSlot::MatchStartCountdown,
            seconds: 10
        }));
        for _ in 0..1000 {
            g.run_tick(Input::NONE);
        }
        assert!(g.mode.score_line().is_some_and(|l| l.ends_with("0 - 0")));
    }

    #[test]
    fn my_arena_warp_waits_for_the_screen() {
        let mut g = Game::new(TileMap::from_lvl(BDEG).unwrap());
        g.region_events(&[Event::ArenaWarp {
            player: g.me,
            arena: "duel".into(),
            x: 3,
            y: -1,
        }]);
        assert_eq!(g.pending_arena_warp, Some(("duel".to_owned(), 3, -1)));
    }
}
