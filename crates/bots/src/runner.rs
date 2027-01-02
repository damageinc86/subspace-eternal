//! Runs an arena's bots: brings them in and out as the lineup says, and
//! asks each one for its keys every tick.
//!
//! The runner is the only part that changes the `World`, and only as an
//! arena manager would: players enter, change ship and leave. Bots fly
//! through [`Brain::think`], which only reads the world.

use crate::behaviours::Behaviour;
use crate::brain::{Brain, MapCache};
use crate::lineup::{plan, Action, Lineup, State};
use crate::set::Freq;
use sim::ship::Input;
use sim::world::World;

/// An arena's bots at work.
pub struct Runner {
    pub lineup: Lineup,
    /// Brains by player id.
    brains: Vec<Option<Brain>>,
    cache: MapCache,
    last_entry_tick: u32,
    seed: i32,
    /// Why the lineup's wish can't be met right now (for Zone Admin).
    pub note: Option<String>,
    /// The arena's name and the zone owner's, for zero's `!info` and
    /// `!help`.
    pub arena_name: String,
    pub owner: String,
    /// Lines for the session log (bots added, routes built, attaches...);
    /// the game takes them each tick.
    pub events: Vec<String>,
    /// Base Duel bots given their attach bounty this life (by id).
    prized: Vec<bool>,
    warzone: Option<crate::warzone_live::Live>,
    wasp: Option<crate::wasp::Live>,
    pub warzone_chat: Vec<(u16, u16, String)>,
    /// When each bot last said that it has a flag.
    flag_said: std::collections::BTreeMap<u16, u32>,
}

impl Runner {
    pub fn new(seed: i32) -> Self {
        Self {
            lineup: Lineup::default(),
            brains: Vec::new(),
            cache: MapCache::new(),
            last_entry_tick: 0,
            seed,
            note: None,
            arena_name: String::new(),
            owner: String::new(),
            events: Vec::new(),
            prized: Vec::new(),
            warzone: None,
            wasp: None,
            warzone_chat: Vec::new(),
            flag_said: Default::default(),
        }
    }

    /// Work out beforehand what the bots must know of the map, for every
    /// ship: else the arena stands still when the first ones come in.
    pub fn prepare(&mut self, world: &World) {
        self.prepare_ways(world);
        for s in &world.ships {
            self.cache.md_graph(&world.map, s.radius_pixels());
        }
        self.cache.flag_room(&world.map);
    }

    /// Only what [`crate::nodes::path_to`] needs.
    pub fn prepare_ways(&mut self, world: &World) {
        for s in &world.ships {
            let r = s.radius_pixels();
            self.cache.zero_tw(world, r);
            self.cache.for_radius(&world.map, r);
        }
    }

    /// The most route search work of one tick so far (see [`MapCache`]).
    pub fn most_work(&self) -> usize {
        self.cache.most_work
    }

    fn brain_mut(&mut self, id: u16) -> &mut Option<Brain> {
        let i = id as usize;
        if self.brains.len() <= i {
            self.brains.resize_with(i + 1, || None);
        }
        &mut self.brains[i]
    }

    /// A bot leaves: its player goes, everyone forgets it.
    fn leave(&mut self, world: &mut World, id: u16) {
        if let Some(name) = self.name_of(id) {
            self.events.push(format!("{name} leaves"));
        }
        if let Some(live) = &mut self.warzone {
            live.forget(id);
        }
        if let Some(live) = &mut self.wasp {
            live.forget(id);
        }
        world.remove_player(id);
        *self.brain_mut(id) = None;
        for b in self.brains.iter_mut().flatten() {
            b.bb.forget(id);
        }
    }

    /// A bot in play leaves; it comes back when there is room.
    pub fn make_room(&mut self, world: &mut World, id: u16) {
        let of = |b: &crate::lineup::LineupBot| matches!(b.state, State::InPlay { id: i, .. } if i == id);
        if let Some(i) = self.lineup.bots.iter().position(of) {
            self.leave(world, id);
            self.lineup.left(i);
        }
    }

    /// Bring the arena in line with the lineup. Call once per tick, before
    /// [`Runner::inputs`]. `humans` are the people's player ids.
    pub fn manage(&mut self, world: &mut World, humans: &[u16]) {
        self.cache.searches = 0;
        let tick = world.tick;

        // Players we run whose lineup entry is gone (a new set was loaded).
        let ours: Vec<u16> = (0..self.brains.len() as u16)
            .filter(|&id| self.brains[id as usize].is_some())
            .collect();
        for id in ours {
            if self.lineup.bot_of(id).is_none() {
                self.leave(world, id);
            }
        }

        // What zero bots asked of the arena: a ship, a frequency, to leave.
        for i in 0..self.lineup.bots.len() {
            let State::InPlay { id, .. } = self.lineup.bots[i].state else {
                continue;
            };
            let Some(z) = self
                .brains
                .get_mut(id as usize)
                .and_then(|b| b.as_mut())
                .and_then(|b| b.zero.as_mut())
            else {
                continue;
            };
            let ship = z.bot.requested_ship.take();
            let freq = z.bot.requested_freq.take();
            let quit = std::mem::take(&mut z.quit);
            if quit {
                self.lineup.bots[i].held = true;
                continue;
            }
            // zero's ship request: 0-8 a ship (8 the Nightwasp), 9
            // spectating (owner, 2026-12-03).
            if ship == Some(crate::zero::behavior::SPECTATOR) {
                world.spectate(id, true);
            } else if let Some(s) =
                ship.and_then(|s| sim::settings::ShipKind::ALL.get(s as usize).copied())
            {
                if world.players[id as usize].spectating {
                    world.spectate(id, false);
                    // Back on the frequency its menu gives it (owner: the
                    // menu wins), not ASSS's emptiest team.
                    if let State::InPlay { freq, .. } = self.lineup.bots[i].state {
                        world.players[id as usize].frequency = freq;
                    }
                }
                self.lineup.bots[i].spec.ship = s;
            }
            if let Some(f) = freq {
                if world.players[id as usize].frequency != f {
                    world.change_frequency(id, f);
                }
                if let State::InPlay { freq, .. } = &mut self.lineup.bots[i].state {
                    *freq = f;
                }
                if matches!(self.lineup.bots[i].spec.freq, Freq::Fixed(_)) {
                    self.lineup.bots[i].spec.freq = Freq::Fixed(f);
                }
            }
        }

        // Changes to bots in play.
        for i in 0..self.lineup.bots.len() {
            let State::InPlay { id, freq, .. } = self.lineup.bots[i].state else {
                continue;
            };
            let spec = self.lineup.bots[i].spec.clone();
            if matches!(spec.freq, Freq::Fixed(f) if f != freq) {
                self.leave(world, id);
                self.lineup.left(i);
                continue;
            }
            // (A mode that has the ships in hand decides what he flies.)
            if world.players[id as usize].kind != spec.ship && world.duty(id).is_none() {
                world.change_ship(id, spec.ship);
            }
            let seed = self.seed ^ ((id as i32) << 16) ^ tick as i32;
            let brain = self.brain_mut(id);
            if brain
                .as_ref()
                .is_none_or(|b| b.skill != spec.skill || b.behaviour != Some(spec.behaviour))
            {
                *brain = Some(Brain::new(spec.behaviour, spec.skill, seed));
            }
        }

        let human_freqs: Vec<u16> = humans
            .iter()
            .filter_map(|&h| world.players.get(h as usize))
            .map(|p| p.frequency)
            .collect();
        let max =
            (world.arena.flags.max_per_team > 0).then_some(world.arena.flags.max_per_team as u16);
        let (actions, note) = plan(&self.lineup, &human_freqs, max, tick, self.last_entry_tick);
        self.note = note;
        for a in actions {
            match a {
                Action::Leave { bot } => {
                    if let State::InPlay { id, .. } = self.lineup.bots[bot].state {
                        self.leave(world, id);
                    }
                    self.lineup.left(bot);
                }
                Action::Enter { bot, freq } => {
                    let spec = self.lineup.bots[bot].spec.clone();
                    let id = world.add_player(spec.ship, freq);
                    for b in self.brains.iter_mut().flatten() {
                        b.bb.forget(id);
                    }
                    let seed = self.seed ^ ((id as i32) << 16) ^ tick as i32;
                    *self.brain_mut(id) = Some(Brain::new(spec.behaviour, spec.skill, seed));
                    self.events.push(format!(
                        "{} joins freq {freq}: {:?}, {}, {}",
                        spec.name,
                        spec.ship,
                        spec.behaviour.name(),
                        spec.skill.name()
                    ));
                    self.lineup.entered(bot, id, freq, tick);
                    self.last_entry_tick = tick.max(1);
                }
            }
        }
        self.auto_prize(world);
    }

    /// Auto-prize (owner, 2026-12-16): a living Base Duel bot below its
    /// ship's AttachBounty is given exactly that bounty, so it can attach
    /// to a teammate in the base at once (Marvin needs no bounty to
    /// attach in Devastation). Logged once per life.
    fn auto_prize(&mut self, world: &mut World) {
        self.warzone_attach_help(world);
        for id in 0..self.brains.len() {
            let duel = self.brains[id].as_ref().is_some_and(|b| b.duel.is_some());
            if self.prized.len() <= id {
                self.prized.resize(id + 1, false);
            }
            let Some(p) = world.players.get_mut(id) else {
                continue;
            };
            let alive = !p.left && p.in_game && !p.spectating && !p.is_dead();
            if !duel || !alive {
                self.prized[id] = false;
                continue;
            }
            let need = world.ships[p.kind.index()].weapons.attach_bounty;
            // Marvin's `Attach()` cheat: full energy the moment it attaches.
            let wants = self.brains[id]
                .as_ref()
                .and_then(|b| b.duel.as_ref())
                .is_some_and(|d| d.state.borrow().attach_wanted);
            if wants && p.ship.energy < p.ship.max_energy {
                p.ship.energy = p.ship.max_energy;
            }
            if p.ship.bounty < need {
                p.ship.bounty = need;
                if !self.prized[id] {
                    self.prized[id] = true;
                    if let Some(name) = self.name_of(id as u16) {
                        self.events
                            .push(format!("{name} given bounty {need} to attach"));
                    }
                }
            }
        }
    }

    /// Warzone bots get Base Duel's help to attach (owner, 2026-12-16 and
    /// 2026-12-22): the bounty and the energy for it, but never under an
    /// enemy's guns, so nobody is healed in a fight.
    fn warzone_attach_help(&mut self, world: &mut World) {
        use crate::warzone_team::Role;
        use crate::warzone_tree::{alive, enemy_in_sight, position};
        let Some(live) = &self.warzone else { return };
        for id in 0..world.players.len() as u16 {
            if !matches!(
                live.role(id),
                Some(Role::Reinforce(..) | Role::Rejoin(..) | Role::Attach(_))
            ) {
                continue;
            }
            let p = &world.players[id as usize];
            if !alive(p)
                || p.attached_to.is_some()
                || enemy_in_sight(world, p.frequency, position(p), 40.0).is_some()
            {
                continue;
            }
            let need = world.ships[p.kind.index()].weapons.attach_bounty;
            let ship = &mut world.players[id as usize].ship;
            ship.energy = ship.max_energy;
            ship.bounty = ship.bounty.max(need);
        }
    }

    /// The Base Duel match as bots see it this tick (`None`: no Base Duel).
    pub fn set_duel(&mut self, view: Option<crate::duelview::DuelView>) {
        self.cache.duel = view;
    }

    /// The Killer Wasp match as bots see it this tick (`None`: another mode).
    pub fn set_wasp(&mut self, view: Option<crate::wasp::View>) {
        match view {
            Some(v) => {
                let seed = self.seed;
                let live = self
                    .wasp
                    .get_or_insert_with(|| crate::wasp::Live::new(seed));
                live.view = v;
            }
            None => self.wasp = None,
        }
    }

    pub fn wasp(&self) -> Option<&crate::wasp::Live> {
        self.wasp.as_ref()
    }

    /// The Team versus match this tick (`None`: another mode).
    pub fn set_versus(&mut self, view: Option<crate::versus::VersusView>) {
        if view.as_ref().is_none_or(|v| !v.playing) {
            self.cache.calls.clear();
        }
        self.cache.versus = view;
    }

    /// The King of the Hill round as bots see it this tick (`None`: none is
    /// on).
    pub fn set_king(&mut self, view: Option<crate::king::KingView>) {
        self.cache.king = view;
    }

    /// Enable objective-driven bots only for an explicit Warzone arena.
    pub fn set_warzone(&mut self, enabled: bool) {
        if enabled {
            self.warzone.get_or_insert_with(Default::default);
        } else {
            self.warzone = None;
            self.warzone_chat.clear();
        }
    }

    /// The Warzone teams' plans, for the match tester.
    pub fn warzone(&self) -> Option<&crate::warzone_live::Live> {
        self.warzone.as_ref()
    }

    /// Broadcast confirmed simulation events to the bot's own frequency.
    pub fn warzone_events(&mut self, world: &World) {
        use sim::world::Event;
        let Some(live) = &self.warzone else { return };
        let told = |id: u16| live.told_to_attach(id);
        for event in &world.events {
            let (id, text) = match *event {
                Event::FlagTaken { player, .. } => {
                    // Six at once were six lines.
                    let ago = self
                        .flag_said
                        .get(&player)
                        .map(|&t| world.tick.wrapping_sub(t));
                    if ago.is_some_and(|t| t < 300) {
                        continue;
                    }
                    self.flag_said.insert(player, world.tick);
                    (player, "I have a flag.".to_owned())
                }
                Event::FlagsDropped { player, count } => (
                    player,
                    if count == 1 {
                        "Dropped a flag.".to_owned()
                    } else {
                        format!("Dropped {count} flags.")
                    },
                ),
                // They attach all the time: said only when a human asked.
                Event::Attached { player, carrier } if told(player) => (
                    player,
                    match self.name_of(carrier) {
                        Some(name) => format!("Attached to {name}."),
                        None => "Attached to you.".to_owned(),
                    },
                ),
                Event::Detached { player } if told(player) => (player, "Detached.".to_owned()),
                Event::AntiwarpEngaged { player, by } if told(player) => (
                    player,
                    format!(
                        "AntiWarp engaged by: {}",
                        self.name_of(by).unwrap_or("somebody")
                    ),
                ),
                Event::AttachRefused { player, reason }
                    if told(player) && !reason.message().is_empty() =>
                {
                    (player, reason.message().to_owned())
                }
                _ => continue,
            };
            if !self.is_warzone_bot(id) {
                continue;
            }
            if let Some(p) = world.players.get(id as usize) {
                if self.warzone_chat.len() < 128 {
                    self.warzone_chat.push((p.frequency, id, text));
                }
            }
        }
    }

    /// Every bot's keys for this tick, by player id.
    pub fn inputs(&mut self, world: &World) -> Vec<(u16, Input)> {
        let mut out = Vec::new();
        if let Some(live) = &mut self.warzone {
            let ids: Vec<u16> = self
                .brains
                .iter()
                .enumerate()
                .filter_map(|(id, b)| {
                    b.as_ref()
                        .filter(|b| b.behaviour == Some(Behaviour::WarzoneFlagging))
                        .map(|_| id as u16)
                })
                .collect();
            live.sight = Some(self.cache.picture.sight.clone());
            live.refresh(world, &ids);
            self.events.append(&mut live.events);
            for (freq, id, text) in std::mem::take(&mut live.calls) {
                // Callsigns stand in the text as `<id>`.
                let mut said = String::new();
                for (i, part) in text.split(['<', '>']).enumerate() {
                    match part.parse::<usize>() {
                        Ok(id) if i % 2 == 1 => said.push_str(
                            self.lineup
                                .bot_of(id as u16)
                                .map_or("you", |i| self.lineup.bots[i].spec.name.as_str()),
                        ),
                        _ => said.push_str(part),
                    }
                }
                if self.warzone_chat.len() < 128 {
                    self.warzone_chat.push((freq, id, said));
                }
            }
            if world.tick.is_multiple_of(50) {
                self.cache.picture.corridors = live.corridors();
            }
        }
        let wasps: Vec<u16> = (0..self.brains.len() as u16)
            .filter(|&id| {
                self.brain(id)
                    .is_some_and(|b| b.behaviour == Some(Behaviour::KillerWasp))
            })
            .collect();
        if let (Some(live), false) = (&mut self.wasp, wasps.is_empty()) {
            self.events.append(&mut live.refresh(world, &wasps));
        }
        let first = out.len();
        for (id, brain) in self.brains.iter_mut().enumerate() {
            if let Some(b) = brain {
                let _timer = crate::perf::BotTimer::new(id as u16);
                let role = self
                    .warzone
                    .as_mut()
                    .and_then(|live| live.effective_role(world, id as u16));
                if b.behaviour == Some(Behaviour::KillerWasp) {
                    // (Without a match he waits.)
                    let keys = self.wasp.as_mut().map_or(Input::NONE, |live| {
                        live.keys(world, id as u16, b.skill, &mut self.cache)
                    });
                    out.push((id as u16, keys));
                    continue;
                }
                let input =
                    if self.warzone.is_some() && b.behaviour == Some(Behaviour::WarzoneFlagging) {
                        b.warzone_situation = self
                            .warzone
                            .as_ref()
                            .map(|l| l.situation(id as u16))
                            .unwrap_or_default();
                        b.warzone_watch = self.warzone.as_ref().and_then(|l| l.watch(id as u16));
                        b.think_warzone(world, id as u16, &mut self.cache, role)
                    } else {
                        b.think(world, id as u16, &mut self.cache)
                    };
                out.push((id as u16, input));
            }
        }
        // A bomb the zone holds back (`BombSafety`) would only keep him from
        // shooting.
        for (id, keys) in &mut out[first..] {
            let i = usize::from(*id);
            if (keys.bomb || keys.mine) && !world.bomb_safe(i, false) {
                (keys.bomb, keys.mine) = (false, false);
            }
            keys.thor = keys.thor && world.bomb_safe(i, true);
        }
        self.warzone_chat.append(&mut self.cache.calls.said);
        let lines = std::mem::take(&mut self.cache.events);
        for line in lines {
            let named = self.named(&line);
            self.events.push(named);
        }
        out
    }

    /// `line` with each "player N" of a bot replaced by its name.
    fn named(&self, line: &str) -> String {
        let words: Vec<&str> = line.split(' ').collect();
        let mut out: Vec<String> = Vec::with_capacity(words.len());
        let mut i = 0;
        while i < words.len() {
            let name = (words[i] == "player")
                .then(|| words.get(i + 1))
                .flatten()
                .and_then(|n| n.parse::<u16>().ok())
                .and_then(|id| self.name_of(id));
            match name {
                Some(n) => {
                    out.push(n.to_string());
                    i += 2;
                }
                None => {
                    out.push(words[i].to_string());
                    i += 1;
                }
            }
        }
        out.join(" ")
    }

    /// A chat line `sender` (named `sender_name`, of security `level`)
    /// typed: zero bots that hear it answer commands (`!behavior` ...).
    /// Private lines go to bot `to`; public lines to every bot; team lines
    /// to the sender's teammates. Returns (bot id, reply) pairs.
    #[allow(clippy::too_many_arguments)]
    pub fn hear(
        &mut self,
        world: &World,
        sender: Option<u16>,
        sender_name: &str,
        level: i32,
        chat: crate::zero::commands::ChatType,
        to: Option<u16>,
        text: &str,
    ) -> Vec<(u16, crate::brain::Reply)> {
        use crate::zero::commands::ChatType;
        let mut out = Vec::new();
        let sender_freq = sender
            .and_then(|s| world.players.get(s as usize))
            .map(|p| p.frequency);
        if self.warzone.is_some() && chat == ChatType::Team {
            if let Some(sender) = sender.filter(|&id| self.brain(id).is_none()) {
                let mut friendly = Vec::new();
                let mut enemies = Vec::new();
                for p in &world.players {
                    if p.left || p.spectating {
                        continue;
                    }
                    if let Some(name) = self.name_of(p.id) {
                        if Some(p.frequency) == sender_freq {
                            if self.is_warzone_bot(p.id) {
                                friendly.push((p.id, name.to_owned()));
                            }
                        } else {
                            enemies.push((p.id, name.to_owned()));
                        }
                    }
                }
                let friendly: Vec<_> = friendly
                    .iter()
                    .map(|(id, name)| (*id, name.as_str()))
                    .collect();
                let enemies: Vec<_> = enemies
                    .iter()
                    .map(|(id, name)| (*id, name.as_str()))
                    .collect();
                if let Some(live) = &mut self.warzone {
                    // Answered on team chat, like everything they say.
                    let freq = world.players[sender as usize].frequency;
                    if let Some((id, text)) = live.status(world, freq, text) {
                        self.warzone_chat.push((freq, id, text));
                        return out;
                    }
                    for (id, text) in live.command(world, sender, &friendly, &enemies, text) {
                        self.warzone_chat.push((freq, id, text));
                    }
                }
            }
            return out;
        }
        // Team versus: a teammate wants them to attach to him.
        let playing = self.cache.versus.as_ref().is_some_and(|v| v.playing);
        if let (true, ChatType::Team, Some(from)) = (playing, chat, sender) {
            let bots: Vec<(u16, String)> = (world.players.iter())
                .filter(|p| !p.left && Some(p.frequency) == sender_freq && p.id != from)
                .filter(|p| {
                    let does = |b: &Brain| b.behaviour == Some(Behaviour::VersusFighter);
                    self.brain(p.id).is_some_and(does)
                })
                .filter_map(|p| Some((p.id, self.name_of(p.id)?.to_owned())))
                .collect();
            self.cache.calls.hear(world, from, &bots, text);
        }
        // Base Duel bots: Marvin's `!lagattach [on|off]` (owner,
        // 2026-12-16). Said publicly it sets every Base Duel bot (one
        // answer); privately, just that bot.
        let lag_arg = {
            let t = text.trim();
            let lower = t.to_ascii_lowercase();
            (lower == "!lagattach" || lower.starts_with("!lagattach "))
                .then(|| t["!lagattach".len()..].to_string())
        };
        let mut lag_answered = false;
        for id in 0..self.brains.len() as u16 {
            if Some(id) == sender {
                continue;
            }
            let hears = match chat {
                ChatType::Private | ChatType::RemotePrivate => to == Some(id),
                ChatType::Team => {
                    sender_freq.is_some_and(|f| world.players[id as usize].frequency == f)
                }
                _ => true,
            };
            if !hears {
                continue;
            }
            if let (Some(arg), Some(Brain { duel: Some(d), .. })) =
                (&lag_arg, self.brains[id as usize].as_mut())
            {
                let answer = crate::baseduel::lagattach_command(&mut d.bb, arg);
                let private = matches!(chat, ChatType::Private | ChatType::RemotePrivate);
                if private || !lag_answered {
                    lag_answered = true;
                    out.push((
                        id,
                        crate::brain::Reply::Private {
                            to: sender_name.to_string(),
                            text: answer,
                        },
                    ));
                }
                continue;
            }
            let Some(Brain {
                zero: Some(z), rng, ..
            }) = self.brains[id as usize].as_mut()
            else {
                continue;
            };
            let o = z.hear(
                world,
                id,
                &mut self.cache,
                rng,
                &self.arena_name,
                &self.owner,
                sender_name,
                level,
                chat,
                text,
            );
            z.quit |= o.quit;
            out.extend(o.replies.into_iter().map(|r| (id, r)));
        }
        out
    }

    /// The name of the bot playing as player `id`.
    /// The brain driving player `id`, if a bot (for diagnostics).
    pub fn brain(&self, id: u16) -> Option<&Brain> {
        self.brains.get(id as usize).and_then(|b| b.as_ref())
    }

    fn is_warzone_bot(&self, id: u16) -> bool {
        self.brain(id)
            .is_some_and(|b| b.behaviour == Some(Behaviour::WarzoneFlagging))
    }

    /// The bots in play.
    pub fn ids(&self) -> Vec<u16> {
        (0..self.brains.len() as u16)
            .filter(|&id| self.lineup.bot_of(id).is_some())
            .collect()
    }

    pub fn name_of(&self, id: u16) -> Option<&str> {
        self.lineup
            .bot_of(id)
            .map(|i| self.lineup.bots[i].spec.name.as_str())
    }

    /// Bot `id` leaves the arena for another (a region's auto-warp): out
    /// now, and held until deployed again.
    pub fn send_away(&mut self, world: &mut World, id: u16) {
        let Some(i) = self.lineup.bot_of(id) else {
            return;
        };
        self.lineup.bots[i].held = true;
        self.leave(world, id);
        self.lineup.left(i);
    }

    /// Every bot out now, and held until deployed again.
    pub fn recall_all(&mut self, world: &mut World) {
        self.lineup.deploy_all = false;
        self.lineup.dispersal.keep = None;
        for i in 0..self.lineup.bots.len() {
            self.lineup.bots[i].held = true;
            if let State::InPlay { id, .. } = self.lineup.bots[i].state {
                self.leave(world, id);
                self.lineup.left(i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lineup::BringIn;
    use crate::set::builtin_sets;
    use sim::map::TileMap;
    use sim::settings::ShipKind;
    use sim::ship::Input;
    use sim::world::World;

    fn arena() -> (World, u16) {
        let mut w = World::new(TileMap::empty());
        let me = w.add_player(ShipKind::Warbird, 0);
        w.step(&[Input::NONE]);
        (w, me)
    }

    fn deployed(n_set: usize) -> (World, u16, Runner) {
        let (mut w, me) = arena();
        let mut r = Runner::new(42);
        r.lineup.load(&builtin_sets()[n_set]);
        r.lineup.dispersal.bring_in = BringIn::AllAtOnce;
        r.lineup.deploy_all = true;
        r.manage(&mut w, &[me]);
        (w, me, r)
    }

    fn one_bot(behaviour: crate::behaviours::Behaviour) -> (World, u16, u16, Runner) {
        use crate::set::{BotSpec, Freq};
        use crate::skill::Skill;
        let (mut w, me) = arena();
        let mut r = Runner::new(42);
        r.lineup.add(BotSpec {
            name: "Alpha".into(),
            ship: ShipKind::Warbird,
            freq: Freq::Fixed(0),
            skill: Skill::Normal,
            behaviour,
        });
        r.lineup.dispersal.bring_in = BringIn::AllAtOnce;
        r.lineup.deploy_all = true;
        r.manage(&mut w, &[me]);
        let bot = (0..w.players.len() as u16).find(|&i| i != me).unwrap();
        w.step(&vec![Input::NONE; w.players.len()]);
        (w, me, bot, r)
    }

    #[test]
    fn lagattach_command_switches_base_duel_bots() {
        use crate::zero::commands::ChatType;
        let (w, me, bot, mut r) = one_bot(crate::behaviours::Behaviour::BaseDuelRusher);
        let on = |r: &Runner| {
            let d = r.brains[bot as usize]
                .as_ref()
                .unwrap()
                .duel
                .as_ref()
                .unwrap();
            crate::baseduel::lag_attaching(&d.bb)
        };
        assert!(on(&r), "Marvin's default: on");
        let text = |v: &[(u16, crate::brain::Reply)]| match &v[0].1 {
            crate::brain::Reply::Private { text, .. } | crate::brain::Reply::Public(text) => {
                text.clone()
            }
        };
        let out = r.hear(
            &w,
            Some(me),
            "You",
            0,
            ChatType::Public,
            None,
            "!lagattach off",
        );
        assert!(!on(&r));
        assert_eq!(out.len(), 1, "one answer for all bots");
        assert_eq!(text(&out), "Turning lag attaching OFF.");
        let out = r.hear(
            &w,
            Some(me),
            "You",
            0,
            ChatType::Private,
            Some(bot),
            "!lagattach",
        );
        assert_eq!(text(&out), "lag attaching currently OFF.");
        r.hear(
            &w,
            Some(me),
            "You",
            0,
            ChatType::Private,
            Some(bot),
            "!lagattach on",
        );
        assert!(on(&r));
        let out = r.hear(
            &w,
            Some(me),
            "You",
            0,
            ChatType::Public,
            None,
            "!lagattach maybe",
        );
        assert_eq!(
            text(&out),
            "Use \"!lagattach on\" or \"!lagattach off\" or \"!lagattach\" (sends current status)."
        );
    }

    #[test]
    fn auto_prize_sets_attach_bounty() {
        let (mut w, me, bot, mut r) = one_bot(crate::behaviours::Behaviour::BaseDuelRusher);
        let need = w.ships[ShipKind::Warbird.index()]
            .weapons
            .attach_bounty
            .max(1);
        w.ships[ShipKind::Warbird.index()].weapons.attach_bounty = need;
        w.players[bot as usize].ship.bounty = 0;
        r.events.clear();
        r.manage(&mut w, &[me]);
        assert_eq!(w.players[bot as usize].ship.bounty, need);
        assert!(
            r.events
                .iter()
                .any(|e| e == &format!("Alpha given bounty {need} to attach")),
            "{:?}",
            r.events
        );
        // Once per life.
        w.players[bot as usize].ship.bounty = 0;
        r.events.clear();
        r.manage(&mut w, &[me]);
        assert_eq!(w.players[bot as usize].ship.bounty, need);
        assert!(r.events.is_empty(), "{:?}", r.events);
    }

    #[test]
    fn auto_prize_fills_energy_only_when_attaching() {
        let (mut w, me, bot, mut r) = one_bot(crate::behaviours::Behaviour::BaseDuelRusher);
        let max = w.players[bot as usize].ship.max_energy;
        w.players[bot as usize].ship.energy = max / 3;
        r.manage(&mut w, &[me]);
        assert_eq!(
            w.players[bot as usize].ship.energy,
            max / 3,
            "not attaching: no top-up"
        );
        let d = r.brains[bot as usize]
            .as_ref()
            .unwrap()
            .duel
            .as_ref()
            .unwrap();
        d.state.borrow_mut().attach_wanted = true;
        r.manage(&mut w, &[me]);
        assert_eq!(w.players[bot as usize].ship.energy, max);
    }

    #[test]
    fn auto_prize_only_base_duel_bots() {
        let (mut w, me, bot, mut r) = one_bot(crate::behaviours::Behaviour::ZeroTurret);
        w.ships[ShipKind::Warbird.index()].weapons.attach_bounty = 5;
        w.players[bot as usize].ship.bounty = 0;
        w.players[me as usize].ship.bounty = 0;
        r.manage(&mut w, &[me]);
        assert_eq!(w.players[bot as usize].ship.bounty, 0);
        assert_eq!(w.players[me as usize].ship.bounty, 0);
    }

    #[test]
    fn duel_view_reaches_the_brain() {
        use crate::behaviours::Behaviour;
        use crate::duelview::DuelView;
        use crate::set::{BotSpec, Freq};
        use crate::skill::Skill;
        let (mut w, me) = arena();
        let mut r = Runner::new(42);
        r.lineup.add(BotSpec {
            name: "Alpha".into(),
            ship: ShipKind::Lancaster,
            freq: Freq::Fixed(0),
            skill: Skill::Normal,
            behaviour: Behaviour::BaseDuelAnchor,
        });
        r.lineup.dispersal.bring_in = BringIn::AllAtOnce;
        r.lineup.deploy_all = true;
        r.manage(&mut w, &[me]);
        let bot = (0..w.players.len() as u16).find(|&i| i != me).unwrap();
        r.set_duel(Some(DuelView {
            base: Some(7),
            tiles: Some([(10, 10), (20, 20)]),
            playing: true,
        }));
        for _ in 0..80 {
            let inputs = r.inputs(&w);
            let mut all = vec![Input::NONE; w.players.len()];
            for (id, i) in inputs {
                all[id as usize] = i;
            }
            w.step(&all);
        }
        let z = r.brain(bot).unwrap().duel.as_ref().unwrap();
        // Freq 0's tile is (10, 10): the brain saw the match's base.
        assert_eq!(
            z.state.borrow().own_tile,
            Some(crate::zero::math::v2(10.5, 10.5))
        );
    }

    #[test]
    fn bot_events_use_names_and_log_joins() {
        let (mut w, _me, mut r) = deployed(0);
        assert!(
            r.events
                .iter()
                .any(|e| e.starts_with("Raptor joins freq 1:")),
            "{:?}",
            r.events
        );
        r.events.clear();
        r.cache.events.push("player 1 attaches to player 2".into());
        r.cache
            .events
            .push("player 12 touches the enemy tile".into());
        r.inputs(&w);
        assert_eq!(r.events[0], "Raptor attaches to Viper");
        assert_eq!(
            r.events[1], "player 12 touches the enemy tile",
            "unknown ids stay"
        );
        r.recall_all(&mut w);
        assert!(
            r.events.iter().any(|e| e == "Raptor leaves"),
            "{:?}",
            r.events
        );
    }

    #[test]
    fn deploy_adds_players_with_names() {
        let (w, me, r) = deployed(0);
        assert_eq!(w.players.len(), 9);
        assert_eq!(r.name_of(me), None);
        let names: Vec<&str> = (1..9).map(|id| r.name_of(id).unwrap()).collect();
        assert_eq!(
            names,
            ["Raptor", "Viper", "Hornet", "Ghost", "Brick", "Sting", "Moth", "Lance"]
        );
        assert_eq!(w.players[1].kind, ShipKind::Warbird);
        assert_eq!(w.players[1].frequency, 1);
    }

    #[test]
    fn recall_removes_players_and_keeps_human_id() {
        let (mut w, me, mut r) = deployed(0);
        r.recall_all(&mut w);
        assert!(w.players[1..].iter().all(|p| p.left));
        assert!(!w.players[me as usize].left);
        assert_eq!(r.lineup.in_play(), 0);
        r.manage(&mut w, &[me]);
        assert!(w.players[1..].iter().all(|p| p.left), "held bots stay out");
    }

    #[test]
    fn a_bot_sent_away_leaves_and_stays_out() {
        let (mut w, me, mut r) = deployed(0);
        r.send_away(&mut w, 2);
        assert!(w.players[2].left);
        assert!(r.name_of(2).is_none());
        r.manage(&mut w, &[me]);
        assert!(w.players[2].left, "it went to another arena");
        assert!(!w.players[1].left, "others stay");
    }

    #[test]
    fn ship_change_in_play_calls_change_ship() {
        let (mut w, me, mut r) = deployed(1);
        let id = 1;
        assert_eq!(w.players[id].kind, ShipKind::Warbird);
        r.lineup.bots[0].spec.ship = ShipKind::Shark;
        r.manage(&mut w, &[me]);
        assert_eq!(w.players[id].kind, ShipKind::Shark);
    }

    #[test]
    fn inputs_only_for_in_play_bots() {
        let (mut w, me, mut r) = deployed(0);
        w.step(&vec![Input::NONE; w.players.len()]); // bots appear
        r.lineup.bots[0].held = true;
        r.manage(&mut w, &[me]);
        let ids: Vec<u16> = r.inputs(&w).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, [2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn load_replaces_players() {
        let (mut w, me, mut r) = deployed(0);
        r.lineup.load(&builtin_sets()[1]);
        r.lineup.deploy_all = true;
        r.manage(&mut w, &[me]);
        let alive: Vec<usize> = (1..w.players.len())
            .filter(|&i| !w.players[i].left)
            .collect();
        assert_eq!(alive.len(), 1);
        assert_eq!(r.name_of(alive[0] as u16), Some("Duelist"));
    }

    #[test]
    fn freq_change_moves_bot_to_new_team() {
        let (mut w, me, mut r) = deployed(1);
        r.lineup.bots[0].spec.freq = crate::set::Freq::Fixed(7);
        r.manage(&mut w, &[me]); // leaves
        r.manage(&mut w, &[me]); // comes back
        let id = (1..w.players.len()).find(|&i| !w.players[i].left).unwrap();
        assert_eq!(w.players[id].frequency, 7);
    }
}
