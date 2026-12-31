//! The Zone Admin section of the Settings window: a page for each line
//! of its folding list (owner, 2026-12-03; the list itself is drawn by
//! `settings_screen`). All bot pages are views of the one lineup: a bot's
//! behaviour decides its page.
//! - **General settings** (and the Zone Admin line): the zone; later the
//!   arena welcome message, menu colours...
//! - **Arena settings**: later ship settings files, spawn spots...
//! - **Bot settings**: how every bot is dispersed; deploy / recall all.
//! - **Bots**, **Zero bots basing**, **Zero bot solo**, **Zero bot
//!   turret**: that kind's bot sets (Load replaces only that kind's bots),
//!   its bots, deploy / recall / add / remove for them.
//!
//! Keys: Up/Down choose a row; Left/Right change a value or choose a
//! button; on a bot row Enter moves to the next column and Del recalls
//! (or brings back) the bot; Enter presses a button; digits type a
//! frequency; Ctrl+S saves the lineup with the zone.
//!
//! Mouse: click a row, a value (or its `<` `>`), a bot's column (click it
//! again to change it), a bot's State (recall / bring back) or a button;
//! the wheel scrolls the bot list. Clicks and drawing share one layout
//! ([`ZoneAdmin::lines`]).

use crate::ui::{BitmapFont, TextColour};
use bots::behaviours::Behaviour;
use bots::command::{apply, BotCommand};
use bots::lineup::{BringIn, Lineup, State, Teams};
use bots::set::{BotSet, BotSpec, Freq, SHIPS};
use bots::skill::Skill;
use macroquad::prelude::*;
use sim::settings::{ShipKind, SpawnArea};

/// A page of the section: one for each line of the Zone Admin list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    /// General settings (also the Zone Admin line's page).
    #[default]
    General,
    Arena,
    /// Bot settings: how every bot comes in.
    BotSettings,
    /// Our own bots.
    Bots,
    /// zero's Base Spider / Shark / Terrier / Javelin bots.
    Basing,
    Solo,
    Turret,
    /// Base Duel anchors and rushers (owner, 2026-12-16).
    BaseDuel,
    Warzone,
}

impl Page {
    pub const ALL: [Page; 9] = [
        Page::General,
        Page::Arena,
        Page::BotSettings,
        Page::Bots,
        Page::Basing,
        Page::Solo,
        Page::Turret,
        Page::BaseDuel,
        Page::Warzone,
    ];

    /// Its line in the Zone Admin list.
    pub fn name(self) -> &'static str {
        match self {
            Page::General => "General settings",
            Page::Arena => "Arena settings",
            Page::BotSettings => "Bot settings",
            Page::Bots => "Bots",
            Page::Basing => "Zero bots basing",
            Page::Solo => "Zero bot solo",
            Page::Turret => "Zero bot turret",
            Page::BaseDuel => "Base Duel bots",
            Page::Warzone => "Warzone Flagging",
        }
    }

    /// A page of bots (with sets).
    pub fn is_bots(self) -> bool {
        matches!(
            self,
            Page::Bots | Page::Basing | Page::Solo | Page::Turret | Page::BaseDuel | Page::Warzone
        )
    }

    /// Whether bots with behaviour `b` belong on this page.
    pub fn holds(self, b: Behaviour) -> bool {
        match self {
            Page::Bots => {
                b.zero_start().is_none() && !is_base_duel(b) && b != Behaviour::WarzoneFlagging
            }
            Page::Warzone => b == Behaviour::WarzoneFlagging,
            Page::BaseDuel => is_base_duel(b),
            Page::Basing => b.is_zero_basing(),
            Page::Solo => b == Behaviour::ZeroSolo,
            Page::Turret => b == Behaviour::ZeroTurret,
            _ => false,
        }
    }

    /// "solo bots", for messages.
    fn what(self) -> &'static str {
        match self {
            Page::Basing => "basing bots",
            Page::Solo => "solo bots",
            Page::Turret => "turret bots",
            Page::BaseDuel => "Base Duel bots",
            Page::Warzone => "Warzone Flagging bots",
            _ => "bots",
        }
    }

    fn buttons(self) -> Vec<&'static str> {
        match self {
            _ if self.is_bots() => vec!["Deploy", "Recall", "Add bot", "Remove"],
            Page::Arena => vec!["Restore the zone's spawns"],
            _ => vec!["Deploy all", "Recall all"],
        }
    }

    /// The bot columns this page edits.
    fn fields(self) -> &'static [Field] {
        match self {
            // The name last in Enter's order, so a bot row starts on Ship
            // (drawn first, on the left).
            Page::Solo => &[Field::Ship, Field::Freq, Field::Skill, Field::Name],
            Page::Turret => &[Field::Ship, Field::Skill, Field::Name],
            _ => &[
                Field::Ship,
                Field::Freq,
                Field::Skill,
                Field::Behaviour,
                Field::Name,
            ],
        }
    }

    /// x of bot column `c`.
    fn field_x(self, c: usize) -> f32 {
        match self {
            Page::Turret => [238.0, 326.0, X][c],
            _ => [238.0, 326.0, 366.0, 422.0, X][c],
        }
    }
}

/// A Base Duel anchor or rusher.
fn is_base_duel(b: Behaviour) -> bool {
    matches!(b, Behaviour::BaseDuelAnchor | Behaviour::BaseDuelRusher)
}

/// A bot column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// The bot's name: typed (owner, 2026-12-03).
    Name,
    Ship,
    Freq,
    Skill,
    Behaviour,
}

impl Field {
    fn header(self) -> &'static str {
        match self {
            Field::Name => "Bot",
            Field::Ship => "Ship",
            Field::Freq => "Freq",
            Field::Skill => "Skill",
            Field::Behaviour => "Behaviour",
        }
    }
}

/// A row of the section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Arena,
    Set,
    SetButtons,
    /// The turret team's frequency.
    TeamFreq,
    /// The Crowns switch (Arena settings; owner, 2026-12-30).
    Crowns,
    /// A team's spawn spot (0-3): X, Y, radius (Arena settings).
    Spawn(usize),
    /// A bot, by its place in the lineup.
    Bot(usize),
    Teams,
    Keep,
    BringIn,
    EnterAt,
    Buttons,
}

/// A key for the section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Delete,
    Save,
    /// A digit typed (on a frequency, a spawn or a name).
    Digit(u8),
    /// Any other letter typed (on a bot's name).
    Char(char),
    /// Backspace (on a frequency).
    Backspace,
}

/// What the game must do after a key or click.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdminResult {
    None,
    Changed,
    SaveZone,
    /// Save this set (a page's bots) to the Workshop's sets.
    SaveSet(BotSet),
}

/// Where a click landed on a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// The row, nowhere in particular.
    Select,
    /// A value's `<`.
    Left,
    /// A value's `>`.
    Right,
    /// A value itself (next value).
    Value,
    /// A bot's column.
    Column(usize),
    /// A bot's State (recall / bring back).
    State,
    Button(usize),
}

/// A line of the pane, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Row(Row),
    Players,
    Header,
    /// An empty bot line (the first says how to add bots).
    Blank(bool),
    /// A line of explanation.
    Note(&'static str),
    /// A frequency's heading in a bot list and how many bots it has.
    Freq(Option<u16>, usize),
    /// The column names over the team spawns.
    SpawnHeader,
}

const SET_BUTTONS: [&str; 3] = ["Load", "Add to current", "Save as set"];
/// The pane's left edge and line height.
const X: f32 = 138.0;
const TOP: f32 = 28.0;
const ROW_H: f32 = 14.0;
/// Lines the pane holds above the line under it: a page's buttons go on
/// the last (owner, 2026-12-03: buttons near the bottom of the pane).
const PANE_LINES: usize = ((crate::settings_screen::LINE_Y - TOP) / ROW_H) as usize;
const PANE_W: f32 = 592.0 - 133.0 - 9.0;
/// Where bots' State is written.
const STATE_X: f32 = 526.0;
/// Where a team spawn's X, Y and radius are written (Arena settings).
const SPAWN_X: [f32; 3] = [238.0, 302.0, 366.0];
/// The zero turret team the turret page's first "Add bot" makes.
const DEFAULT_TEAM: [ShipKind; 4] = [
    ShipKind::Terrier,
    ShipKind::Warbird,
    ShipKind::Spider,
    ShipKind::Javelin,
];

/// The section's state.
#[derive(Clone, Debug, Default)]
pub struct ZoneAdmin {
    pub page: Page,
    pub row: usize,
    pub column: usize,
    pub set_index: usize,
    /// The bot row last chosen (for the Remove button).
    last_bot: Option<usize>,
    /// First bot shown (of the page's bots) when there are more than fit.
    bot_scroll: usize,
    /// The wheel scrolled the list: don't pull it back to the selection.
    wheeled: bool,
    status: Option<String>,
    /// The zone shown at the top (the current zone's name).
    pub zone_name: String,
    /// The turret team's frequency while it has no bots.
    team_freq: Option<u16>,
    /// Digits are being typed into a frequency (the first one typed
    /// replaces the number; later ones add to it).
    typing: bool,
    /// The arena's team spawns as edited here; the game copies them in
    /// and out each frame (`Game::set_spawns`).
    pub spawns: [SpawnArea; 4],
    /// The ship settings file's `[Spawn]`, for Restore.
    pub file_spawns: [SpawnArea; 4],
    /// Crowns beside the zone's mode; the game copies it in and out like
    /// the spawns. `crowns_fixed`: not to be changed here, and why.
    pub crowns: bool,
    pub crowns_fixed: Option<&'static str>,
    /// The chosen row as a row (not a place): a bot keeps the choice when
    /// it moves to another frequency's group (owner, 2026-12-03: an
    /// in-play bot regroups a moment later, when it changes frequency).
    chosen: Option<Row>,
}

/// The frequency a bot is listed under: the one it plays on, else the
/// one it is set to (`None`: auto, not in play yet).
pub fn listed_freq(b: &bots::lineup::LineupBot) -> Option<u16> {
    match (b.state, b.spec.freq) {
        (State::InPlay { freq, .. }, _) => Some(freq),
        (_, Freq::Fixed(f)) => Some(f),
        (_, Freq::Auto) => None,
    }
}

/// The lineup places of `page`'s bots, grouped by frequency as the F2
/// roster's Team Sort (lowest first, auto last; lineup order within a
/// frequency).
pub fn page_bots(lineup: &Lineup, page: Page) -> Vec<usize> {
    let mut v: Vec<usize> = (0..lineup.bots.len())
        .filter(|&i| page.holds(lineup.bots[i].spec.behaviour))
        .collect();
    v.sort_by_key(|&i| {
        let f = listed_freq(&lineup.bots[i]);
        (f.is_none(), f)
    });
    v
}

/// A page's bot list as drawn: each frequency's heading line (owner,
/// 2026-12-03: like the F2 roster), then its bots.
pub fn bot_list(lineup: &Lineup, page: Page) -> Vec<Line> {
    let bots = page_bots(lineup, page);
    let mut v = Vec::new();
    let mut last = None;
    for &i in &bots {
        let f = listed_freq(&lineup.bots[i]);
        if last != Some(f) {
            last = Some(f);
            let count = bots
                .iter()
                .filter(|&&k| listed_freq(&lineup.bots[k]) == f)
                .count();
            v.push(Line::Freq(f, count));
        }
        v.push(Line::Row(Row::Bot(i)));
    }
    v
}

/// A frequency heading: "0001-----...--- 8" across the pane (as the F2
/// roster's "0001-------------  8"), "auto" for bots on an auto freq.
pub fn freq_heading(freq: Option<u16>, count: usize) -> String {
    let f = freq.map_or("auto".to_string(), |f| format!("{f:04}"));
    let count = format!("{count:>3}");
    let dashes = HEADING_CHARS.saturating_sub(f.len() + count.len());
    format!("{f}{}{count}", "-".repeat(dashes))
}

/// Characters a frequency heading spans (the pane's width).
const HEADING_CHARS: usize = 55;

/// The places in `library` of the sets with bots for `page`.
pub fn page_sets(library: &[BotSet], page: Page) -> Vec<usize> {
    (0..library.len())
        .filter(|&i| library[i].bots.iter().any(|b| page.holds(b.behaviour)))
        .collect()
}

/// The section's rows for this lineup and page (Arena settings has none
/// yet).
pub fn rows(lineup: &Lineup, page: Page) -> Vec<Row> {
    match page {
        Page::General => vec![Row::Arena],
        Page::Arena => {
            let mut r = vec![Row::Arena, Row::Crowns];
            r.extend((0..4).map(Row::Spawn));
            r.push(Row::Buttons);
            r
        }
        Page::BotSettings => vec![
            Row::Teams,
            Row::Keep,
            Row::BringIn,
            Row::EnterAt,
            Row::Buttons,
        ],
        _ => {
            let mut r = vec![Row::Set, Row::SetButtons];
            if page == Page::Turret {
                r.push(Row::TeamFreq);
            }
            r.extend(page_bots(lineup, page).into_iter().map(Row::Bot));
            r.push(Row::Buttons);
            r
        }
    }
}

/// "You + 6 bots in play, 2 waiting".
pub fn players_line(lineup: &Lineup) -> String {
    format!(
        "You + {} bots in play, {} waiting",
        lineup.in_play(),
        lineup.waiting()
    )
}

/// "3 solo bots: 1 in play, 2 waiting".
fn page_players_line(lineup: &Lineup, page: Page) -> String {
    let bots = page_bots(lineup, page);
    let playing = bots
        .iter()
        .filter(|&&i| matches!(lineup.bots[i].state, State::InPlay { .. }))
        .count();
    let what = page.what();
    format!(
        "{} {what}: {playing} in play, {} waiting",
        bots.len(),
        bots.len() - playing
    )
}

fn cycle<T: Copy + PartialEq>(all: &[T], now: T, up: bool) -> T {
    let i = all.iter().position(|x| *x == now).unwrap_or(0);
    let n = all.len();
    all[if up { (i + 1) % n } else { (i + n - 1) % n }]
}

/// The lowest frequency 2-9 no lineup bot is set to (players are usually
/// on 0 and 1).
fn free_freq(lineup: &Lineup) -> Option<u16> {
    (2..=9).find(|&f| lineup.bots.iter().all(|b| b.spec.freq != Freq::Fixed(f)))
}

/// Bring in `page`'s bots only: they may come in, every other bot still
/// waiting stays out. Returns how many are coming.
pub fn deploy_only(lineup: &mut Lineup, page: Page) -> usize {
    let mut coming = 0;
    for b in lineup.bots.iter_mut() {
        let waiting = b.state == State::Waiting;
        if page.holds(b.spec.behaviour) {
            b.held = false;
            coming += waiting as usize;
        } else if waiting {
            b.held = true;
        }
    }
    lineup.deploy_all = true;
    coming
}

/// Send `page`'s bots out (and keep them out).
pub fn recall_only(lineup: &mut Lineup, page: Page) {
    for b in lineup.bots.iter_mut() {
        if page.holds(b.spec.behaviour) {
            b.held = true;
        }
    }
}

/// Load (`replace`) or add the bots of `set` that belong on `page`: only
/// that page's bots change. Returns how many came from the set.
pub fn load_into(lineup: &mut Lineup, set: &BotSet, page: Page, replace: bool) -> usize {
    if replace {
        lineup.bots.retain(|b| !page.holds(b.spec.behaviour));
    }
    let mut n = 0;
    for spec in set.bots.iter().filter(|b| page.holds(b.behaviour)) {
        lineup.add(spec.clone());
        n += 1;
    }
    n
}

impl ZoneAdmin {
    /// The chosen row (`None` on a page without rows).
    fn current(&self, lineup: &Lineup) -> Option<Row> {
        let r = rows(lineup, self.page);
        r.get(self.row.min(r.len().saturating_sub(1))).copied()
    }

    /// Show page `page`, from its top (nothing changes when it is already
    /// showing).
    pub fn set_page(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        self.page = page;
        self.set_index = 0;
        self.status = None;
        self.row = 0;
        self.column = 0;
        self.bot_scroll = 0;
        self.wheeled = false;
        self.last_bot = None;
        self.typing = false;
        self.chosen = None;
    }

    /// The turret team's frequency: its first bot's, else the one chosen,
    /// else a free one.
    pub fn team_freq(&self, lineup: &Lineup) -> u16 {
        page_bots(lineup, Page::Turret)
            .into_iter()
            .find_map(|i| match lineup.bots[i].spec.freq {
                Freq::Fixed(f) => Some(f),
                Freq::Auto => None,
            })
            .or(self.team_freq)
            .or_else(|| free_freq(lineup))
            .unwrap_or(2)
    }

    /// Before a new number is typed: the frequency under the cursor
    /// starts empty (a bot's becomes auto, the team's 0).
    fn clear_freq(&mut self, row: Row, lineup: &mut Lineup) {
        match row {
            Row::TeamFreq => self.set_team_freq(lineup, 0),
            Row::Spawn(t) => self.set_spawn_value(t, self.column, 0),
            Row::Bot(i) if self.page.fields().get(self.column) == Some(&Field::Freq) => {
                lineup.bots[i].spec.freq = Freq::Auto;
            }
            _ => {}
        }
    }

    /// Team `t`'s spawn value in column `c` (0 X, 1 Y, 2 radius).
    fn spawn_value(&self, t: usize, c: usize) -> i32 {
        let a = &self.spawns[t];
        match c {
            0 => i32::from(a.x),
            1 => i32::from(a.y),
            _ => i32::from(a.radius),
        }
    }

    /// Set it, kept to its range: X and Y -1023 to 1023 (0 is the map's
    /// centre, a negative value counts from the far edge, as ASSS), the
    /// radius 0 to 1023.
    fn set_spawn_value(&mut self, t: usize, c: usize, v: i32) {
        let a = &mut self.spawns[t];
        match c {
            0 => a.x = v.clamp(-1023, 1023) as i16,
            1 => a.y = v.clamp(-1023, 1023) as i16,
            _ => a.radius = v.clamp(0, 1023) as u16,
        }
    }

    fn set_team_freq(&mut self, lineup: &mut Lineup, f: u16) {
        self.team_freq = Some(f);
        for i in page_bots(lineup, Page::Turret) {
            lineup.bots[i].spec.freq = Freq::Fixed(f);
        }
    }

    /// Handle one key. `library` is the Workshop's sets.
    pub fn handle(
        &mut self,
        key: AdminKey,
        lineup: &mut Lineup,
        library: &[BotSet],
    ) -> AdminResult {
        let wheeled = self.wheeled;
        self.settle(lineup);
        self.wheeled = wheeled;
        let count = rows(lineup, self.page).len();
        self.row = self.row.min(count.saturating_sub(1));
        self.status = None;
        self.wheeled = false;
        let sets = page_sets(library, self.page).len();
        if sets > 0 {
            self.set_index %= sets;
        }
        match key {
            AdminKey::Save => return AdminResult::SaveZone,
            _ if count == 0 => return AdminResult::None,
            AdminKey::Up | AdminKey::Down => {
                self.typing = false;
                self.row = if key == AdminKey::Up {
                    self.row.saturating_sub(1)
                } else {
                    (self.row + 1).min(count.saturating_sub(1))
                };
                self.column = 0;
                self.chosen = rows(lineup, self.page).get(self.row).copied();
                return AdminResult::None;
            }
            _ => {}
        }
        let Some(row) = self.current(lineup) else {
            return AdminResult::None;
        };
        if let Row::Bot(i) = row {
            self.last_bot = Some(i);
        }
        // The first digit typed starts a new number.
        let fresh = !self.typing;
        self.typing = matches!(key, AdminKey::Digit(_) | AdminKey::Backspace);
        let key = match key {
            AdminKey::Digit(d) if fresh => {
                self.clear_freq(row, lineup);
                AdminKey::Digit(d)
            }
            k => k,
        };
        let up = key == AdminKey::Right;
        let side = matches!(key, AdminKey::Left | AdminKey::Right);
        let fields = self.page.fields();
        let page = self.page;
        let result = self.act(row, key, side, up, fields, lineup, library);
        // Adding or removing bots moves the rows: stay on the same one.
        if self.page == page {
            let now = rows(lineup, page);
            if let Some(r) = now.iter().position(|x| *x == row) {
                self.row = r;
            }
            self.row = self.row.min(now.len().saturating_sub(1));
            self.chosen = now.get(self.row).copied();
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn act(
        &mut self,
        row: Row,
        key: AdminKey,
        side: bool,
        up: bool,
        fields: &[Field],
        lineup: &mut Lineup,
        library: &[BotSet],
    ) -> AdminResult {
        match (row, key) {
            (Row::Arena, _) | (Row::EnterAt, _) => AdminResult::None,
            (Row::Set, _) if side && !page_sets(library, self.page).is_empty() => {
                let n = page_sets(library, self.page).len();
                self.set_index = if up {
                    (self.set_index + 1) % n
                } else {
                    (self.set_index + n - 1) % n
                };
                AdminResult::None
            }
            (Row::SetButtons, _) if side => {
                self.column = if up {
                    (self.column + 1).min(SET_BUTTONS.len() - 1)
                } else {
                    self.column.saturating_sub(1)
                };
                AdminResult::None
            }
            (Row::SetButtons, AdminKey::Enter) if self.column == 2 => {
                self.save_as_set(lineup, library)
            }
            (Row::SetButtons, AdminKey::Enter) => {
                let Some(set) = self.chosen_set(library) else {
                    return AdminResult::None;
                };
                let replace = self.column == 0;
                let n = load_into(lineup, set, self.page, replace);
                let what = self.page.what();
                self.status = Some(if replace {
                    format!("Loaded {}: {n} {what} (other bots stay).", set.name)
                } else {
                    format!("Added {n} {what} from {}.", set.name)
                });
                AdminResult::Changed
            }
            (Row::TeamFreq, _) if side => {
                let f = match Freq::Fixed(self.team_freq(lineup)).step(up) {
                    Freq::Fixed(f) => f,
                    // The team always has a number: 9999 wraps to 0.
                    Freq::Auto if up => 0,
                    Freq::Auto => Freq::MAX,
                };
                self.set_team_freq(lineup, f);
                AdminResult::Changed
            }
            (Row::TeamFreq, AdminKey::Digit(d)) => {
                if let Freq::Fixed(f) = Freq::Fixed(self.team_freq(lineup)).type_digit(d) {
                    self.set_team_freq(lineup, f);
                }
                AdminResult::Changed
            }
            (Row::TeamFreq, AdminKey::Backspace) => {
                let f = match Freq::Fixed(self.team_freq(lineup)).erase() {
                    Freq::Fixed(f) => f,
                    Freq::Auto => 0,
                };
                self.set_team_freq(lineup, f);
                AdminResult::Changed
            }
            (Row::Bot(i), _) if side => {
                let spec = &mut lineup.bots[i].spec;
                match fields[self.column.min(fields.len() - 1)] {
                    // Left/Right don't change a name.
                    Field::Name => return AdminResult::None,
                    Field::Ship => spec.set_ship(cycle(&SHIPS, spec.ship, up)),
                    Field::Freq => spec.freq = spec.freq.step(up),
                    Field::Skill => spec.skill = cycle(&Skill::ALL, spec.skill, up),
                    Field::Behaviour => {
                        // Within this page's behaviours.
                        let page = self.page;
                        let own: Vec<Behaviour> = Behaviour::ALL
                            .into_iter()
                            .filter(|&b| page.holds(b))
                            .collect();
                        spec.set_behaviour(cycle(&own, spec.behaviour, up));
                    }
                }
                AdminResult::Changed
            }
            (Row::Bot(i), AdminKey::Digit(_) | AdminKey::Char(_) | AdminKey::Backspace)
                if fields.get(self.column) == Some(&Field::Name) =>
            {
                let name = &mut lineup.bots[i].spec.name;
                match key {
                    // At least one letter stays.
                    AdminKey::Backspace if name.chars().count() > 1 => {
                        name.pop();
                    }
                    AdminKey::Digit(d) if name.chars().count() < bots::set::MAX_NAME => {
                        name.push(char::from(b'0' + d));
                    }
                    AdminKey::Char(c)
                        if name.chars().count() < bots::set::MAX_NAME
                            && !c.is_control()
                            && c != ','
                            && c != '=' =>
                    {
                        name.push(c);
                    }
                    _ => {}
                }
                AdminResult::Changed
            }
            (Row::Bot(i), AdminKey::Digit(_) | AdminKey::Backspace)
                if fields.get(self.column) == Some(&Field::Freq) =>
            {
                let spec = &mut lineup.bots[i].spec;
                spec.freq = match key {
                    AdminKey::Digit(d) => spec.freq.type_digit(d),
                    _ => spec.freq.erase(),
                };
                AdminResult::Changed
            }
            (Row::Crowns, _) if side || key == AdminKey::Enter => {
                if let Some(why) = self.crowns_fixed {
                    self.status = Some(why.into());
                    return AdminResult::None;
                }
                self.crowns = !self.crowns;
                AdminResult::Changed
            }
            (Row::Spawn(t), _) if side => {
                let c = self.column.min(2);
                let v = self.spawn_value(t, c) + if up { 1 } else { -1 };
                self.set_spawn_value(t, c, v);
                AdminResult::Changed
            }
            (Row::Spawn(t), AdminKey::Digit(d)) => {
                let c = self.column.min(2);
                let v = self.spawn_value(t, c);
                let typed = v * 10 + i32::from(d) * if v < 0 { -1 } else { 1 };
                // Past the range: start over with the digit.
                let typed = if typed.abs() > 1023 {
                    i32::from(d)
                } else {
                    typed
                };
                self.set_spawn_value(t, c, typed);
                AdminResult::Changed
            }
            (Row::Spawn(t), AdminKey::Backspace) => {
                let c = self.column.min(2);
                let v = self.spawn_value(t, c) / 10;
                self.set_spawn_value(t, c, v);
                AdminResult::Changed
            }
            (Row::Spawn(_), AdminKey::Enter) => {
                self.column = (self.column + 1) % 3;
                AdminResult::None
            }
            (Row::Bot(_), AdminKey::Enter) => {
                self.column = (self.column + 1) % fields.len();
                AdminResult::None
            }
            (Row::Bot(i), AdminKey::Delete) => {
                let b = &mut lineup.bots[i];
                b.held = !b.held;
                self.status = Some(if b.held {
                    format!("{} recalled. Del again brings it back.", b.spec.name)
                } else {
                    format!("{} can come back in.", b.spec.name)
                });
                AdminResult::Changed
            }
            (Row::Teams, _) if side => {
                lineup.dispersal.teams = cycle(&Teams::ALL, lineup.dispersal.teams, up);
                AdminResult::Changed
            }
            (Row::Keep, _) if side => {
                let all: Vec<Option<u8>> =
                    std::iter::once(None).chain((1..=32).map(Some)).collect();
                lineup.dispersal.keep = cycle(&all, lineup.dispersal.keep, up);
                AdminResult::Changed
            }
            (Row::BringIn, _) if side => {
                let all: Vec<BringIn> = std::iter::once(BringIn::AllAtOnce)
                    .chain((1..=10).map(BringIn::Every))
                    .collect();
                lineup.dispersal.bring_in = cycle(&all, lineup.dispersal.bring_in, up);
                AdminResult::Changed
            }
            (Row::Buttons, _) if side => {
                self.column = if up {
                    (self.column + 1).min(self.page.buttons().len() - 1)
                } else {
                    self.column.saturating_sub(1)
                };
                AdminResult::None
            }
            (Row::Buttons, AdminKey::Enter) => self.press(lineup, library),
            _ => AdminResult::None,
        }
    }

    /// The set chosen on this page.
    fn chosen_set<'a>(&self, library: &'a [BotSet]) -> Option<&'a BotSet> {
        page_sets(library, self.page)
            .get(self.set_index)
            .map(|&i| &library[i])
    }

    /// "Save as set": this page's bots under a free name "My set N"
    /// (renamed in the Workshop).
    fn save_as_set(&mut self, lineup: &Lineup, library: &[BotSet]) -> AdminResult {
        let bots: Vec<BotSpec> = page_bots(lineup, self.page)
            .into_iter()
            .map(|i| lineup.bots[i].spec.clone())
            .collect();
        if bots.is_empty() {
            self.status = Some(format!("No {} to save.", self.page.what()));
            return AdminResult::None;
        }
        let name = (1..)
            .map(|k| format!("My set {k}"))
            .find(|n| !library.iter().any(|s| s.name.eq_ignore_ascii_case(n)))
            .expect("a free name");
        self.status = Some(format!(
            "Saved as set \"{name}\" (rename it in the Workshop)."
        ));
        AdminResult::SaveSet(BotSet { name, bots })
    }

    /// Problems found in the bot files, shown on the help line.
    pub fn show_problems(&mut self, problems: &[String]) {
        if let Some(first) = problems.first() {
            let n = problems.len();
            let s = if n == 1 { "" } else { "s" };
            self.status = Some(format!("{n} problem{s} in bot files: {first}"));
        }
    }

    /// Show a message on the help line (until the next key).
    pub fn set_status(&mut self, message: String) {
        self.status = Some(message);
    }

    fn press(&mut self, lineup: &mut Lineup, library: &[BotSet]) -> AdminResult {
        let run = |cmd: BotCommand, lineup: &mut Lineup| {
            apply(&cmd, lineup, library).0.into_iter().next()
        };
        let page = self.page;
        let what = page.what();
        match (page, self.column) {
            (Page::Arena, 0) => {
                self.spawns = self.file_spawns;
                self.status = Some("Spawns back as the zone's ship settings have them.".into());
            }
            (Page::BotSettings, 0) => self.status = run(BotCommand::DeployAll, lineup),
            (Page::BotSettings, 1) => self.status = run(BotCommand::RecallAll, lineup),
            (_, 0) if page.is_bots() => {
                self.status = Some(if page_bots(lineup, page).is_empty() {
                    format!("No {what} yet: press Add bot or Load a set first.")
                } else {
                    match deploy_only(lineup, page) {
                        0 => format!("All the {what} are in play."),
                        n => format!("Bringing in {n} {what}; other waiting bots stay out."),
                    }
                });
            }
            (_, 1) if page.is_bots() => {
                recall_only(lineup, page);
                self.status = Some(if page == Page::Turret {
                    "Turret team recalled.".into()
                } else {
                    format!("The {what} are recalled.")
                });
            }
            (Page::Bots, 2) => {
                let cmd = BotCommand::Add {
                    count: 1,
                    ship: SHIPS[0],
                    freq: Freq::Auto,
                    skill: Skill::Normal,
                    behaviour: Behaviour::PubFighter,
                };
                self.status = run(cmd, lineup);
            }
            (Page::Basing, 2) => {
                let i = lineup.add(BotSpec {
                    name: "Base".into(),
                    ship: ShipKind::Spider,
                    freq: Freq::Auto,
                    skill: Skill::Normal,
                    behaviour: Behaviour::BaseSpider,
                });
                self.status = Some(format!(
                    "{} added: a Base Spider. Set its ship and behaviour above.",
                    lineup.bots[i].spec.name
                ));
            }
            (Page::Warzone, 2) => {
                let i = lineup.add(BotSpec {
                    name: "Flagger".into(),
                    ship: ShipKind::Warbird,
                    freq: Freq::Auto,
                    skill: Skill::Normal,
                    behaviour: Behaviour::WarzoneFlagging,
                });
                self.status = Some(format!(
                    "{} added: Warzone flagger.",
                    lineup.bots[i].spec.name
                ));
            }
            (Page::BaseDuel, 2) => {
                let i = lineup.add(BotSpec {
                    name: "Rusher".into(),
                    ship: crate::mode_builder::bots::RUSHER_SHIP,
                    freq: Freq::Auto,
                    skill: Skill::Normal,
                    behaviour: Behaviour::BaseDuelRusher,
                });
                self.status = Some(format!(
                    "{} added: a Base Duel rusher. Set its ship, freq and behaviour above.",
                    lineup.bots[i].spec.name
                ));
            }
            (Page::Solo, 2) => {
                let freq = free_freq(lineup).map_or(Freq::Auto, Freq::Fixed);
                let i = lineup.add(BotSpec {
                    name: "Solo".into(),
                    ship: ShipKind::Warbird,
                    freq,
                    skill: Skill::Normal,
                    behaviour: Behaviour::ZeroSolo,
                });
                self.status = Some(format!(
                    "{} added: a Warbird on freq {}. Set its ship and freq above.",
                    lineup.bots[i].spec.name,
                    freq.text()
                ));
            }
            (Page::Turret, 2) => {
                let f = self.team_freq(lineup);
                let empty = page_bots(lineup, Page::Turret).is_empty();
                let ships: &[ShipKind] = if empty {
                    &DEFAULT_TEAM
                } else {
                    &[ShipKind::Warbird]
                };
                for &ship in ships {
                    lineup.add(BotSpec {
                        name: if ship == ShipKind::Terrier {
                            "Carrier".into()
                        } else {
                            "Turret".into()
                        },
                        ship,
                        freq: Freq::Fixed(f),
                        skill: Skill::Normal,
                        behaviour: Behaviour::ZeroTurret,
                    });
                }
                self.team_freq = Some(f);
                self.status = Some(if empty {
                    format!(
                        "Turret team added on freq {f}: a Terrier, Warbird, Spider and Javelin."
                    )
                } else {
                    "Turret added: a Warbird. Set its ship above.".into()
                });
            }
            (_, 3) if page.is_bots() => match self
                .last_bot
                .filter(|&i| i < lineup.bots.len() && page.holds(lineup.bots[i].spec.behaviour))
            {
                Some(i) => {
                    let b = lineup.bots.remove(i);
                    self.status = Some(format!("{} removed from the lineup.", b.spec.name));
                    self.last_bot = None;
                }
                None => self.status = Some("First choose a bot's row, then Remove.".into()),
            },
            _ => {}
        }
        AdminResult::Changed
    }

    /// The help line: the selected bot's summary, a hint, or the last
    /// action's message.
    pub fn help_line(&self, lineup: &Lineup, library: &[BotSet]) -> String {
        if let Some(s) = &self.status {
            return s.clone();
        }
        let Some(row) = self.current(lineup) else {
            return String::new();
        };
        let text = match row {
            Row::TeamFreq => "Team's freq (0-9999): type it or Left/Right.".into(),
            Row::Crowns => {
                "King of the Hill beside the zone's own game. Left/Right; Ctrl+S saves.".into()
            }
            Row::Spawn(t) => format!(
                "Freqs {t}, {}, {}... Type a number or Left/Right; Enter: next column.",
                t + 4,
                t + 8
            ),
            Row::Buttons if self.page == Page::Arena => {
                "Back to the spawns in the zone's ship settings file.".into()
            }
            Row::Bot(_) if self.page.fields().get(self.column) == Some(&Field::Name) => {
                format!(
                    "Type the bot's name (up to {} letters); Backspace erases.",
                    bots::set::MAX_NAME
                )
            }
            Row::Bot(_) if self.page.fields().get(self.column) == Some(&Field::Freq) => {
                "Freq 0-9999: type the number (Backspace erases) or Left/Right.".into()
            }
            Row::Bot(i) => {
                let b = &lineup.bots[i];
                let (freq, state) = match b.state {
                    State::InPlay { freq, .. } => (freq.to_string(), "in play"),
                    State::Waiting if b.held => (b.spec.freq.text(), "recalled"),
                    State::Waiting => (b.spec.freq.text(), "waiting"),
                };
                let shown = b.spec.behaviour.shown_name(b.spec.ship);
                let behaviour = match b.spec.behaviour.basing_ship() {
                    // Which style a borrowed "Basing" flies.
                    Some(own) if shown == "Basing" => {
                        format!("basing ({}'s style)", own.section_name())
                    }
                    _ => shown.to_lowercase(),
                };
                format!(
                    "{}: {}, freq {freq}, {} {behaviour}, {state}.",
                    b.spec.name,
                    b.spec.ship.section_name(),
                    b.spec.skill.name().to_lowercase(),
                )
            }
            Row::Set => self.chosen_set(library).map_or(
                format!(
                    "No sets of {} yet: Save as set makes one.",
                    self.page.what()
                ),
                |s| {
                    let n = s
                        .bots
                        .iter()
                        .filter(|b| self.page.holds(b.behaviour))
                        .count();
                    format!(
                        "{}: {n} {}. Left/Right choose a set.",
                        s.name,
                        self.page.what()
                    )
                },
            ),
            Row::SetButtons => format!(
                "Load replaces only the {}; Add to current adds them.",
                self.page.what()
            ),
            Row::Teams => "How bots with an auto freq pick a team.".into(),
            Row::Keep => "Keep this many pilots (you + bots) in the arena.".into(),
            Row::BringIn => "How fast bots come in.".into(),
            Row::EnterAt => "Where bots appear (more places come with map sectors).".into(),
            Row::Buttons if self.column == 3 => {
                match self.last_bot.and_then(|i| lineup.bots.get(i)) {
                    Some(b) => format!(
                        "Remove takes {} (the bot you last worked on) out of the lineup.",
                        b.spec.name
                    ),
                    None => "Remove: first choose a bot's row, then come back here.".into(),
                }
            }
            Row::Buttons if self.page == Page::BotSettings => {
                "Deploy all / Recall all: every bot, on every page.".into()
            }
            Row::Buttons if self.page == Page::Turret && self.column == 0 => {
                "Deploy team brings the whole turret team in at once.".into()
            }
            Row::Buttons if self.column == 0 => format!(
                "Deploy brings in the {}; other waiting bots stay out.",
                self.page.what()
            ),
            Row::Buttons => {
                "Enter or click presses a button. Ctrl+S saves the lineup with the zone.".into()
            }
            Row::Arena => "This zone has one arena: its public arena, where players arrive.".into(),
        };
        text
    }

    /// Keep the bot scroll in range, and the chosen bot in view (unless
    /// the wheel moved the list).
    fn settle(&mut self, lineup: &Lineup) {
        let rows = rows(lineup, self.page);
        // Back onto the chosen row if it moved (a bot regrouped).
        if let Some(r) = self.chosen.and_then(|c| rows.iter().position(|x| *x == c)) {
            self.row = r;
        }
        self.row = self.row.min(rows.len().saturating_sub(1));
        self.chosen = rows.get(self.row).copied();
        let list = bot_list(lineup, self.page);
        if !self.wheeled {
            if let Some(&Row::Bot(i)) = rows.get(self.row) {
                let k = list
                    .iter()
                    .position(|l| *l == Line::Row(Row::Bot(i)))
                    .unwrap_or(0);
                // Its frequency's heading shows too when there's room.
                let top = if k > 0 && matches!(list[k - 1], Line::Freq(..)) {
                    k - 1
                } else {
                    k
                };
                if top < self.bot_scroll {
                    self.bot_scroll = top;
                } else if k >= self.bot_scroll + self.bot_lines() {
                    self.bot_scroll = k + 1 - self.bot_lines();
                }
            }
        }
        self.bot_scroll = self
            .bot_scroll
            .min(list.len().saturating_sub(self.bot_lines()));
    }

    /// The lines above a bot page's bot list: Bot set, its buttons,
    /// (Team freq), Players, the column names.
    fn head_lines(&self) -> usize {
        4 + usize::from(self.page == Page::Turret)
    }

    /// Bot lines shown at once: all the pane has between the head and a
    /// blank line above the buttons.
    fn bot_lines(&self) -> usize {
        PANE_LINES - self.head_lines() - 2
    }

    /// The pane's lines and their y (from the window's top), as drawn. A
    /// page's buttons are on the pane's last line.
    pub fn lines(&self, lineup: &Lineup) -> Vec<(Line, f32)> {
        let mut v = Vec::new();
        match self.page {
            Page::General => v.extend([
                Line::Row(Row::Arena),
                Line::Blank(false),
                Line::Note("Coming here: the arena's welcome message,"),
                Line::Note("menu colours and more."),
            ]),
            Page::Arena => {
                v.extend([Line::Row(Row::Arena), Line::Row(Row::Crowns)]);
                v.extend([Line::Blank(false), Line::SpawnHeader]);
                v.extend((0..4).map(|t| Line::Row(Row::Spawn(t))));
                v.extend([
                    Line::Blank(false),
                    Line::Note("A team's ships appear within Radius tiles of X, Y."),
                    Line::Note("0, 0, 0: no spot for that team. Ctrl+S saves."),
                    Line::Blank(false),
                    Line::Note("Coming here too: ship settings files from"),
                    Line::Note("the Hangar's Engineering Bay."),
                ]);
            }
            Page::BotSettings => {
                v.push(Line::Players);
                v.push(Line::Blank(false));
                v.extend([Row::Teams, Row::Keep, Row::BringIn, Row::EnterAt].map(Line::Row));
            }
            page => {
                v.extend([Row::Set, Row::SetButtons].map(Line::Row));
                if page == Page::Turret {
                    v.push(Line::Row(Row::TeamFreq));
                }
                v.extend([Line::Players, Line::Header]);
                let list = bot_list(lineup, page);
                v.extend(
                    list.iter()
                        .copied()
                        .skip(self.bot_scroll)
                        .take(self.bot_lines()),
                );
                if list.is_empty() {
                    v.push(Line::Blank(true));
                }
            }
        }
        if rows(lineup, self.page).contains(&Row::Buttons) {
            // Down to the last line.
            while v.len() < PANE_LINES - 1 {
                v.push(Line::Blank(false));
            }
            v.push(Line::Row(Row::Buttons));
        }
        v.into_iter()
            .enumerate()
            .map(|(k, l)| (l, TOP + k as f32 * ROW_H))
            .collect()
    }

    /// A value row's label, value and the value's x.
    fn value(
        &self,
        row: Row,
        lineup: &Lineup,
        library: &[BotSet],
    ) -> Option<(&'static str, String, f32)> {
        Some(match row {
            Row::Arena => (
                "Arena",
                if self.zone_name.is_empty() {
                    "Local test zone (SVS)".into()
                } else {
                    self.zone_name.clone()
                },
                218.0,
            ),
            Row::Set => (
                "Bot set",
                self.chosen_set(library)
                    .map_or("(none)".into(), |s| s.name.clone()),
                218.0,
            ),
            Row::TeamFreq => ("Team freq", self.team_freq(lineup).to_string(), 258.0),
            Row::Teams => ("Teams", lineup.dispersal.teams.name().into(), 258.0),
            Row::Keep => (
                "Keep arena at",
                lineup
                    .dispersal
                    .keep
                    .map_or("Off".to_string(), |k| format!("{k} pilots")),
                258.0,
            ),
            Row::BringIn => ("Bring in", lineup.dispersal.bring_in.name(), 258.0),
            Row::Crowns => (
                "Crowns",
                if self.crowns { "On" } else { "Off" }.into(),
                218.0,
            ),
            Row::EnterAt => ("Enter at", "Normal spawn".into(), 258.0),
            _ => return None,
        })
    }

    /// A button row's labels and first x.
    fn button_row(&self, row: Row) -> Option<(Vec<&'static str>, f32)> {
        match row {
            Row::SetButtons => Some((SET_BUTTONS.to_vec(), 218.0)),
            Row::Buttons => Some((self.page.buttons().to_vec(), X)),
            _ => None,
        }
    }

    /// Where `(x, y)` (from the window's top-left) is: a row and the spot
    /// on it.
    pub fn hit(&self, lineup: &Lineup, library: &[BotSet], x: f32, y: f32) -> Option<(Row, Hit)> {
        if !(136.0..136.0 + PANE_W).contains(&x) {
            return None;
        }
        let row = self.lines(lineup).into_iter().find_map(|(l, ly)| match l {
            Line::Row(r) if (ly - 1.0..ly - 1.0 + ROW_H).contains(&y) => Some(r),
            _ => None,
        })?;
        if let Some((labels, x0)) = self.button_row(row) {
            let mut bx = x0;
            for (c, label) in labels.iter().enumerate() {
                let w = (label.len() as f32 + 4.0) * 8.0;
                if (bx..bx + w).contains(&x) {
                    return Some((row, Hit::Button(c)));
                }
                bx += w + 8.0;
            }
            return Some((row, Hit::Select));
        }
        if let Some((_, v, vx)) = self.value(row, lineup, library) {
            let rx = vx + 16.0 + v.len() as f32 * 8.0 + 8.0;
            let hit = if (vx - 4.0..vx + 12.0).contains(&x) {
                Hit::Left
            } else if (rx - 4.0..rx + 12.0).contains(&x) {
                Hit::Right
            } else if (vx + 12.0..rx - 4.0).contains(&x) {
                Hit::Value
            } else {
                Hit::Select
            };
            return Some((row, hit));
        }
        if let Row::Spawn(_) = row {
            for (c, &start) in SPAWN_X.iter().enumerate() {
                let end = SPAWN_X.get(c + 1).copied().unwrap_or(start + 64.0);
                if (start..end).contains(&x) {
                    return Some((row, Hit::Column(c)));
                }
            }
        }
        if let Row::Bot(_) = row {
            if x >= STATE_X {
                return Some((row, Hit::State));
            }
            // A column runs from its x to the next column's on its right.
            let n = self.page.fields().len();
            let xs: Vec<f32> = (0..n).map(|c| self.page.field_x(c)).collect();
            for (c, &start) in xs.iter().enumerate() {
                let end = xs
                    .iter()
                    .copied()
                    .filter(|&e| e > start)
                    .fold(STATE_X, f32::min);
                if (start..end).contains(&x) {
                    return Some((row, Hit::Column(c)));
                }
            }
        }
        Some((row, Hit::Select))
    }

    /// A left click at `(x, y)` (from the window's top-left).
    pub fn click(
        &mut self,
        x: f32,
        y: f32,
        lineup: &mut Lineup,
        library: &[BotSet],
    ) -> AdminResult {
        self.settle(lineup);
        let Some((row, hit)) = self.hit(lineup, library, x, y) else {
            return AdminResult::None;
        };
        let Some(r) = rows(lineup, self.page).iter().position(|x| *x == row) else {
            return AdminResult::None;
        };
        let same_row = self.row == r;
        self.row = r;
        self.chosen = Some(row);
        self.wheeled = false;
        self.typing = false;
        if !same_row {
            self.column = 0;
        }
        if let Row::Bot(i) = row {
            self.last_bot = Some(i);
        }
        match hit {
            Hit::Select => {
                self.status = None;
                AdminResult::None
            }
            Hit::Left => self.handle(AdminKey::Left, lineup, library),
            Hit::Right | Hit::Value => self.handle(AdminKey::Right, lineup, library),
            Hit::Column(c) => {
                let again = same_row && self.column == c;
                self.column = c;
                if again {
                    self.handle(AdminKey::Right, lineup, library)
                } else {
                    self.status = None;
                    AdminResult::None
                }
            }
            Hit::State => self.handle(AdminKey::Delete, lineup, library),
            Hit::Button(c) => {
                self.column = c;
                self.handle(AdminKey::Enter, lineup, library)
            }
        }
    }

    /// The mouse wheel over the pane: `up` scrolls the bot list up.
    pub fn wheel(&mut self, lineup: &Lineup, up: bool) {
        let n = bot_list(lineup, self.page).len();
        self.bot_scroll = if up {
            self.bot_scroll.saturating_sub(1)
        } else {
            (self.bot_scroll + 1).min(n.saturating_sub(self.bot_lines()))
        };
        self.wheeled = true;
    }

    /// Draw the section in the Settings window's right pane. `origin` is
    /// the window's top-left; `note` is the runner's message, if any.
    pub fn draw(
        &mut self,
        origin: (f32, f32),
        font: &BitmapFont,
        lineup: &Lineup,
        library: &[BotSet],
        note: Option<&str>,
    ) {
        self.settle(lineup);
        let (ox, oy) = origin;
        let text = |s: &str, x: f32, y: f32, c: TextColour| font.draw(s, ox + x, oy + y, c);
        let rows = rows(lineup, self.page);
        let selected = rows.get(self.row).copied();
        let colour = |on: bool| {
            if on {
                TextColour::Yellow
            } else {
                TextColour::Green
            }
        };
        let arrows = |v: &str, x: f32, y: f32| {
            text("<", x, y, TextColour::Yellow);
            text(v, x + 16.0, y, TextColour::White);
            text(
                ">",
                x + 16.0 + v.len() as f32 * 8.0 + 8.0,
                y,
                TextColour::Yellow,
            );
        };
        let fields = self.page.fields();
        // The row under the mouse lights up too (owner, 2026-12-16).
        let (mx, my) = crate::view::ui_mouse();
        let hovered = self.hit(lineup, library, mx - ox, my - oy).map(|(r, _)| r);
        for (line, ly) in self.lines(lineup) {
            let lit = |r: Option<Row>| r.is_some_and(|r| line == Line::Row(r));
            if lit(selected) || lit(hovered) {
                draw_rectangle(
                    ox + 136.0,
                    oy + ly - 1.0,
                    PANE_W,
                    ROW_H,
                    Color::from_rgba(24, 57, 16, 255),
                );
            }
            match line {
                Line::Players => {
                    text("Players", X, ly, TextColour::Crimson);
                    let s = match self.page {
                        Page::BotSettings => players_line(lineup),
                        page => page_players_line(lineup, page),
                    };
                    text(&s, 218.0, ly, TextColour::White);
                }
                Line::Header => {
                    for (c, f) in fields.iter().enumerate() {
                        text(f.header(), self.page.field_x(c), ly, TextColour::Crimson);
                    }
                    text("State", STATE_X, ly, TextColour::Crimson);
                }
                Line::Blank(true) => {
                    let hint = if self.page == Page::Turret {
                        "No turret team yet: Add bot below adds a team."
                    } else {
                        "None yet: Load a set or click Add bot below."
                    };
                    text(hint, X, ly, TextColour::White);
                }
                Line::Blank(false) => {}
                Line::Note(note) => text(note, X, ly, TextColour::White),
                Line::SpawnHeader => {
                    text("Spawn", X, ly, TextColour::Crimson);
                    for (c, h) in ["X", "Y", "Radius"].into_iter().enumerate() {
                        text(h, SPAWN_X[c], ly, TextColour::Crimson);
                    }
                }
                Line::Freq(f, n) => text(&freq_heading(f, n), X, ly, TextColour::Crimson),
                Line::Row(row) => {
                    let on = Some(row) == selected;
                    if let Some((labels, x0)) = self.button_row(row) {
                        let mut bx = x0;
                        for (c, label) in labels.iter().enumerate() {
                            let lit = on && self.column == c;
                            text(&format!("[ {label} ]"), bx, ly, colour(lit));
                            bx += (label.len() as f32 + 5.0) * 8.0;
                        }
                    } else if let Some((label, v, vx)) = self.value(row, lineup, library) {
                        let c = if row == Row::Arena {
                            TextColour::Crimson
                        } else {
                            colour(on)
                        };
                        text(label, X, ly, c);
                        arrows(&v, vx, ly);
                        if row == Row::Arena {
                            text("1 of 1", 530.0, ly, TextColour::Green);
                        }
                    } else if let Row::Spawn(t) = row {
                        text(&format!("Team {t}"), X, ly, colour(on));
                        for (c, &sx) in SPAWN_X.iter().enumerate() {
                            let lit = on && self.column == c;
                            text(
                                &self.spawn_value(t, c).to_string(),
                                sx,
                                ly,
                                if lit {
                                    TextColour::Yellow
                                } else {
                                    TextColour::White
                                },
                            );
                        }
                    } else if let Row::Bot(i) = row {
                        let b = &lineup.bots[i];
                        let (freq, state) = match b.state {
                            State::InPlay { freq, .. } => (freq.to_string(), "In play"),
                            State::Waiting if b.held => (b.spec.freq.text(), "Out"),
                            State::Waiting => (b.spec.freq.text(), "Waiting"),
                        };
                        let base = if matches!(b.state, State::InPlay { .. }) {
                            TextColour::Green
                        } else {
                            TextColour::White
                        };
                        for (k, f) in fields.iter().enumerate() {
                            let v = match f {
                                Field::Name => b.spec.name.clone(),
                                Field::Ship => b.spec.ship.section_name().to_string(),
                                Field::Freq => freq.clone(),
                                Field::Skill => b.spec.skill.name().to_string(),
                                Field::Behaviour => {
                                    b.spec.behaviour.shown_name(b.spec.ship).to_string()
                                }
                            };
                            let c = if on && k == self.column {
                                TextColour::Yellow
                            } else {
                                base
                            };
                            text(&v, self.page.field_x(k), ly, c);
                        }
                        text(state, STATE_X, ly, base);
                    }
                }
            }
        }

        // Help line (the runner's note wins: it explains a problem).
        let help = note.map_or_else(|| self.help_line(lineup, library), str::to_owned);
        text(
            &fit(&help, 72),
            8.0,
            crate::settings_screen::STATUS_Y,
            TextColour::Green,
        );
    }
}

fn fit(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n - 3).collect::<String>() + "..."
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bots::lineup::{BringIn, State};
    use bots::set::builtin_sets;
    use sim::settings::ShipKind;

    fn admin_on(row: Row, z: &mut ZoneAdmin, l: &Lineup) {
        z.row = rows(l, z.page)
            .iter()
            .position(|r| *r == row)
            .expect("row exists");
        z.chosen = Some(row);
        z.column = 0;
    }

    /// The Bots page with "SVS pub (8)" loaded (8 pub fighters: Raptor,
    /// a Warbird on freq 1, first).
    fn loaded() -> (ZoneAdmin, Lineup, Vec<BotSet>) {
        let lib = builtin_sets();
        let mut l = Lineup::default();
        l.load(&lib[0]);
        let mut z = ZoneAdmin::default();
        z.set_page(Page::Bots);
        (z, l, lib)
    }

    fn on_page(page: Page) -> (ZoneAdmin, Lineup, Vec<BotSet>) {
        let (mut z, l, lib) = loaded();
        z.set_page(page);
        (z, l, lib)
    }

    fn press(z: &mut ZoneAdmin, l: &mut Lineup, lib: &[BotSet], column: usize) -> AdminResult {
        admin_on(Row::Buttons, z, l);
        z.column = column;
        z.handle(AdminKey::Enter, l, lib)
    }

    fn y_of(z: &ZoneAdmin, l: &Lineup, row: Row) -> f32 {
        z.lines(l)
            .into_iter()
            .find(|(line, _)| *line == Line::Row(row))
            .expect("row shown")
            .1
            + 3.0
    }

    #[test]
    fn each_page_has_its_rows() {
        let (_, l, _) = loaded();
        assert_eq!(rows(&l, Page::General), [Row::Arena]);
        assert_eq!(
            rows(&l, Page::Arena).len(),
            7,
            "Arena, Crowns, 4 team spawns, Restore"
        );
        assert_eq!(
            rows(&l, Page::BotSettings),
            [
                Row::Teams,
                Row::Keep,
                Row::BringIn,
                Row::EnterAt,
                Row::Buttons
            ]
        );
        let r = rows(&l, Page::Bots);
        assert_eq!(r[..2], [Row::Set, Row::SetButtons]);
        let mut bots: Vec<Row> = r[2..10].to_vec();
        bots.sort_by_key(|r| match r {
            Row::Bot(i) => *i,
            _ => usize::MAX,
        });
        assert_eq!(bots, (0..8).map(Row::Bot).collect::<Vec<_>>());
        assert_eq!(r[10], Row::Buttons);
        assert_eq!(
            rows(&l, Page::Basing),
            [Row::Set, Row::SetButtons, Row::Buttons]
        );
        assert_eq!(
            rows(&l, Page::Turret),
            [Row::Set, Row::SetButtons, Row::TeamFreq, Row::Buttons]
        );
    }

    #[test]
    fn the_zone_line_takes_keys_quietly() {
        let (mut z, mut l, lib) = on_page(Page::General);
        for k in [
            AdminKey::Down,
            AdminKey::Right,
            AdminKey::Enter,
            AdminKey::Digit(3),
        ] {
            assert_eq!(z.handle(k, &mut l, &lib), AdminResult::None);
        }
        assert_eq!(
            z.handle(AdminKey::Save, &mut l, &lib),
            AdminResult::SaveZone
        );
    }

    #[test]
    fn base_duel_bots_have_their_own_page() {
        // Owner, 2026-12-16: "Base Duel bots" in Bot settings.
        assert!(Page::ALL.contains(&Page::BaseDuel));
        assert_eq!(Page::BaseDuel.name(), "Base Duel bots");
        assert!(Page::BaseDuel.is_bots());
        assert!(Page::BaseDuel.holds(Behaviour::BaseDuelAnchor));
        assert!(Page::BaseDuel.holds(Behaviour::BaseDuelRusher));
        assert!(!Page::BaseDuel.holds(Behaviour::PubFighter));
        assert!(
            !Page::Bots.holds(Behaviour::BaseDuelAnchor),
            "only on their page"
        );
        assert!(!Page::Bots.holds(Behaviour::BaseDuelRusher));
        let sets = builtin_sets();
        let names = |p: Page| -> Vec<String> {
            page_sets(&sets, p)
                .into_iter()
                .map(|i| sets[i].name.clone())
                .collect()
        };
        assert_eq!(names(Page::BaseDuel), ["Base Duel bots"]);
        assert!(!names(Page::Bots).contains(&"Base Duel bots".to_owned()));
        let (mut z, mut l, lib) = on_page(Page::BaseDuel);
        assert!(page_bots(&l, Page::BaseDuel).is_empty());
        press(&mut z, &mut l, &lib, 2);
        let added = page_bots(&l, Page::BaseDuel);
        assert_eq!(added.len(), 1, "Add bot adds a Base Duel bot");
        let b = &l.bots[added[0]].spec;
        assert_eq!(
            (b.ship, b.behaviour),
            (ShipKind::Spider, Behaviour::BaseDuelRusher)
        );
    }

    #[test]
    fn each_page_offers_its_own_sets() {
        let lib = builtin_sets();
        let names = |p: Page| -> Vec<String> {
            page_sets(&lib, p)
                .into_iter()
                .map(|i| lib[i].name.clone())
                .collect()
        };
        assert!(names(Page::Basing) == ["TW base (16)"]);
        assert!(names(Page::Bots).contains(&"SVS pub (8)".to_string()));
        assert!(!names(Page::Bots).contains(&"TW base (16)".to_string()));
        assert!(names(Page::Solo).is_empty());
    }

    #[test]
    fn load_replaces_only_that_pages_bots() {
        let (mut z, mut l, lib) = on_page(Page::Basing);
        admin_on(Row::SetButtons, &mut z, &l);
        z.handle(AdminKey::Enter, &mut l, &lib); // Load TW base (16)
        assert_eq!(page_bots(&l, Page::Basing).len(), 16);
        assert_eq!(page_bots(&l, Page::Bots).len(), 8, "the pub bots stay");
        assert!(z.help_line(&l, &lib).contains("16 basing bots"));
        // Loading again replaces the basing bots, not adds.
        z.handle(AdminKey::Enter, &mut l, &lib);
        assert_eq!(page_bots(&l, Page::Basing).len(), 16);
        // Add to current adds them.
        z.column = 1;
        z.handle(AdminKey::Enter, &mut l, &lib);
        assert_eq!(page_bots(&l, Page::Basing).len(), 32);
        // On the Bots page, Load replaces only the pub bots.
        z.set_page(Page::Bots);
        admin_on(Row::Set, &mut z, &l);
        z.handle(AdminKey::Right, &mut l, &lib); // 1v1 duelist
        admin_on(Row::SetButtons, &mut z, &l);
        z.handle(AdminKey::Enter, &mut l, &lib);
        assert_eq!(page_bots(&l, Page::Bots).len(), lib[1].bots.len());
        assert_eq!(page_bots(&l, Page::Basing).len(), 32);
    }

    #[test]
    fn save_as_set_saves_only_that_page() {
        let (mut z, mut l, lib) = on_page(Page::Basing);
        load_into(&mut l, &lib[3], Page::Basing, true);
        admin_on(Row::SetButtons, &mut z, &l);
        z.column = 2;
        match z.handle(AdminKey::Enter, &mut l, &lib) {
            AdminResult::SaveSet(set) => {
                assert_eq!(set.name, "My set 1");
                assert_eq!(set.bots.len(), 16);
                assert!(set.bots.iter().all(|b| b.behaviour.is_zero_basing()));
            }
            other => panic!("{other:?}"),
        }
        // Nothing to save on an empty page.
        z.set_page(Page::Solo);
        admin_on(Row::SetButtons, &mut z, &l);
        z.column = 2;
        assert_eq!(z.handle(AdminKey::Enter, &mut l, &lib), AdminResult::None);
        assert!(z.help_line(&l, &lib).contains("No solo bots"));
    }

    #[test]
    fn left_right_cycles_ship_skill_behaviour_within_the_page() {
        let (mut z, mut l, lib) = loaded();
        admin_on(Row::Bot(0), &mut z, &l); // Raptor: Warbird, freq 1
        z.handle(AdminKey::Right, &mut l, &lib);
        assert_eq!(l.bots[0].spec.ship, ShipKind::Javelin);
        z.handle(AdminKey::Left, &mut l, &lib);
        z.handle(AdminKey::Left, &mut l, &lib);
        assert_eq!(l.bots[0].spec.ship, ShipKind::Nightwasp, "wraps to ship 9");
        z.handle(AdminKey::Enter, &mut l, &lib); // Freq
        z.handle(AdminKey::Right, &mut l, &lib);
        assert_eq!(l.bots[0].spec.freq, Freq::Fixed(2));
        z.handle(AdminKey::Enter, &mut l, &lib); // Skill
        let skill = l.bots[0].spec.skill;
        z.handle(AdminKey::Right, &mut l, &lib);
        assert_ne!(l.bots[0].spec.skill, skill);
        z.handle(AdminKey::Enter, &mut l, &lib); // Behaviour: ours only
        for _ in 0..10 {
            z.handle(AdminKey::Right, &mut l, &lib);
            assert!(Page::Bots.holds(l.bots[0].spec.behaviour));
        }
        // On the basing page: zero's basing behaviours only.
        z.set_page(Page::Basing);
        load_into(&mut l, &lib[3], Page::Basing, true);
        let b = page_bots(&l, Page::Basing)[0];
        admin_on(Row::Bot(b), &mut z, &l);
        z.column = 3;
        for _ in 0..6 {
            z.handle(AdminKey::Right, &mut l, &lib);
            assert!(l.bots[b].spec.behaviour.is_zero_basing());
        }
    }

    #[test]
    fn the_choice_follows_a_bot_that_regroups_later() {
        let (mut z, mut l, lib) = loaded();
        // Raptor (lineup 0) plays on freq 1.
        l.entered(0, 7, 1, 10);
        admin_on(Row::Bot(0), &mut z, &l);
        z.handle(AdminKey::Enter, &mut l, &lib); // Freq column
        z.handle(AdminKey::Right, &mut l, &lib); // asks for freq 2
        z.settle(&l);
        assert_eq!(z.current(&l), Some(Row::Bot(0)));
        // A moment later it plays on 2: it regroups, the choice follows.
        l.entered(0, 7, 2, 20);
        z.settle(&l);
        assert_eq!(z.current(&l), Some(Row::Bot(0)), "still Raptor");
        assert_eq!(z.column, 1, "still on Freq");
        z.handle(AdminKey::Right, &mut l, &lib);
        assert_eq!(l.bots[0].spec.freq, Freq::Fixed(3), "keeps editing Raptor");
    }

    #[test]
    fn arena_settings_edit_the_team_spawns() {
        let (mut z, mut l, lib) = on_page(Page::Arena);
        z.file_spawns[0] = SpawnArea {
            x: 512,
            y: 447,
            radius: 43,
        };
        z.spawns = z.file_spawns;
        assert_eq!(
            rows(&l, Page::Arena),
            [
                Row::Arena,
                Row::Crowns,
                Row::Spawn(0),
                Row::Spawn(1),
                Row::Spawn(2),
                Row::Spawn(3),
                Row::Buttons
            ]
        );
        admin_on(Row::Spawn(0), &mut z, &l);
        z.handle(AdminKey::Right, &mut l, &lib);
        assert_eq!(z.spawns[0].x, 513);
        z.handle(AdminKey::Enter, &mut l, &lib); // Y
        for d in [3, 0, 0] {
            z.handle(AdminKey::Digit(d), &mut l, &lib);
        }
        assert_eq!(z.spawns[0].y, 300, "typing replaces");
        z.handle(AdminKey::Backspace, &mut l, &lib);
        assert_eq!(z.spawns[0].y, 30);
        z.handle(AdminKey::Enter, &mut l, &lib); // Radius
        z.handle(AdminKey::Left, &mut l, &lib);
        assert_eq!(z.spawns[0].radius, 42);
        // Kept to the map: 1023 at most, the radius not below 0.
        for d in [9, 9, 9, 9] {
            z.handle(AdminKey::Digit(d), &mut l, &lib);
        }
        assert!(z.spawns[0].radius <= 1023);
        z.spawns[1].radius = 0;
        admin_on(Row::Spawn(1), &mut z, &l);
        z.column = 2;
        z.handle(AdminKey::Left, &mut l, &lib);
        assert_eq!(z.spawns[1].radius, 0);
        // Restore: the file's again.
        press(&mut z, &mut l, &lib, 0);
        assert_eq!(z.spawns, z.file_spawns);
        // Click a column.
        let y = y_of(&z, &l, Row::Spawn(2));
        z.click(SPAWN_X[1] + 4.0, y, &mut l, &lib);
        assert_eq!((z.current(&l), z.column), (Some(Row::Spawn(2)), 1));
    }

    #[test]
    fn crowns_switch_on_and_off() {
        let (mut z, mut l, lib) = on_page(Page::Arena);
        admin_on(Row::Crowns, &mut z, &l);
        for on in [true, false] {
            assert_eq!(
                z.handle(AdminKey::Right, &mut l, &lib),
                AdminResult::Changed
            );
            assert_eq!(z.crowns, on);
        }
        let y = y_of(&z, &l, Row::Crowns);
        z.click(218.0 + 20.0, y, &mut l, &lib);
        assert!(z.crowns);
        z.crowns_fixed = Some("King of the Hill always has crowns.");
        z.handle(AdminKey::Enter, &mut l, &lib);
        assert!(z.crowns);
        assert_eq!(z.help_line(&l, &lib), "King of the Hill always has crowns.");
    }

    #[test]
    fn bot_names_can_be_typed() {
        let (mut z, mut l, lib) = loaded();
        admin_on(Row::Bot(0), &mut z, &l); // Raptor, on Ship
        assert_eq!(
            z.page.fields()[z.column],
            Field::Ship,
            "a row starts on Ship"
        );
        for _ in 0..4 {
            z.handle(AdminKey::Enter, &mut l, &lib);
        }
        assert_eq!(
            z.page.fields()[z.column],
            Field::Name,
            "Enter reaches the name"
        );
        for _ in 0..6 {
            z.handle(AdminKey::Backspace, &mut l, &lib);
        }
        assert_eq!(l.bots[0].spec.name, "R", "one letter stays");
        for c in "ed 2,=Baron Long".chars() {
            let k = match c.to_digit(10) {
                Some(d) => AdminKey::Digit(d as u8),
                None => AdminKey::Char(c),
            };
            z.handle(k, &mut l, &lib);
        }
        assert_eq!(l.bots[0].spec.name, "Red 2Baron L", "12 letters, no , or =");
        z.handle(AdminKey::Right, &mut l, &lib);
        assert_eq!(l.bots[0].spec.name, "Red 2Baron L", "Left/Right leave it");
        // A click on the name chooses it.
        let y = y_of(&z, &l, Row::Bot(0));
        z.handle(AdminKey::Enter, &mut l, &lib); // back to Ship
        z.click(X + 4.0, y, &mut l, &lib);
        assert_eq!(z.page.fields()[z.column], Field::Name);
    }

    #[test]
    fn a_borrowed_basing_style_reads_basing() {
        let (mut z, mut l, lib) = on_page(Page::Basing);
        load_into(&mut l, &lib[3], Page::Basing, true);
        let b = page_bots(&l, Page::Basing)[0]; // a Spider
        admin_on(Row::Bot(b), &mut z, &l);
        // Spider -> Leviathan -> Terrier -> Weasel.
        for _ in 0..3 {
            z.handle(AdminKey::Right, &mut l, &lib);
        }
        assert_eq!(l.bots[b].spec.ship, ShipKind::Weasel);
        assert_eq!(l.bots[b].spec.behaviour, Behaviour::BaseSpider);
        assert!(
            z.help_line(&l, &lib).contains("basing (Spider's style)"),
            "{}",
            z.help_line(&l, &lib)
        );
    }

    #[test]
    fn freqs_go_to_9999_and_can_be_typed() {
        let (mut z, mut l, lib) = loaded();
        admin_on(Row::Bot(0), &mut z, &l);
        z.handle(AdminKey::Enter, &mut l, &lib); // to Freq
        for d in [8, 0, 2, 5] {
            z.handle(AdminKey::Digit(d), &mut l, &lib);
        }
        assert_eq!(l.bots[0].spec.freq, Freq::Fixed(8025), "typing replaces");
        z.handle(AdminKey::Backspace, &mut l, &lib);
        assert_eq!(l.bots[0].spec.freq, Freq::Fixed(802));
        z.handle(AdminKey::Right, &mut l, &lib);
        assert_eq!(l.bots[0].spec.freq, Freq::Fixed(803));
        z.handle(AdminKey::Digit(4), &mut l, &lib);
        assert_eq!(l.bots[0].spec.freq, Freq::Fixed(4), "a new number");
        z.column = 0;
        z.handle(AdminKey::Digit(7), &mut l, &lib);
        assert_eq!(
            l.bots[0].spec.ship,
            ShipKind::Warbird,
            "digits only on a freq"
        );
    }

    #[test]
    fn delete_recalls_bot() {
        let (mut z, mut l, lib) = loaded();
        admin_on(Row::Bot(2), &mut z, &l);
        z.handle(AdminKey::Delete, &mut l, &lib);
        assert!(l.bots[2].held);
        z.handle(AdminKey::Delete, &mut l, &lib);
        assert!(!l.bots[2].held);
    }

    #[test]
    fn bot_settings_cycle_teams_keep_bring_in() {
        let (mut z, mut l, lib) = on_page(Page::BotSettings);
        admin_on(Row::Keep, &mut z, &l);
        z.handle(AdminKey::Left, &mut l, &lib);
        assert_eq!(l.dispersal.keep, Some(32));
        z.handle(AdminKey::Right, &mut l, &lib);
        z.handle(AdminKey::Right, &mut l, &lib);
        assert_eq!(l.dispersal.keep, Some(1));
        admin_on(Row::BringIn, &mut z, &l);
        l.dispersal.bring_in = BringIn::AllAtOnce;
        z.handle(AdminKey::Right, &mut l, &lib);
        assert_eq!(l.dispersal.bring_in, BringIn::Every(1));
        admin_on(Row::Teams, &mut z, &l);
        let t = l.dispersal.teams;
        z.handle(AdminKey::Right, &mut l, &lib);
        assert_ne!(l.dispersal.teams, t);
        // Deploy all / Recall all: every bot.
        press(&mut z, &mut l, &lib, 0);
        assert!(l.deploy_all);
        press(&mut z, &mut l, &lib, 1);
        assert!(!l.deploy_all || l.bots.iter().all(|b| b.held));
    }

    #[test]
    fn page_buttons_deploy_recall_add_remove_only_their_bots() {
        let (mut z, mut l, lib) = on_page(Page::Basing);
        load_into(&mut l, &lib[3], Page::Basing, true);
        press(&mut z, &mut l, &lib, 0); // Deploy
        assert!(l.deploy_all);
        for b in &l.bots {
            assert_eq!(
                b.held,
                !b.spec.behaviour.is_zero_basing(),
                "{}",
                b.spec.name
            );
        }
        press(&mut z, &mut l, &lib, 1); // Recall
        assert!(page_bots(&l, Page::Basing).iter().all(|&i| l.bots[i].held));
        let before = l.bots.len();
        press(&mut z, &mut l, &lib, 2); // Add bot: a Base Spider
        assert_eq!(l.bots.len(), before + 1);
        let last = l.bots.last().unwrap();
        assert_eq!(
            (last.spec.ship, last.spec.behaviour),
            (ShipKind::Spider, Behaviour::BaseSpider)
        );
        // Remove: only a bot of this page, the one last worked on.
        z.last_bot = Some(0); // Raptor, a pub bot
        press(&mut z, &mut l, &lib, 3);
        assert_eq!(l.bots.len(), before + 1, "not from another page");
        let b = page_bots(&l, Page::Basing)[0];
        admin_on(Row::Bot(b), &mut z, &l);
        z.handle(AdminKey::Right, &mut l, &lib);
        press(&mut z, &mut l, &lib, 3);
        assert_eq!(l.bots.len(), before);
        // Bots page: Add bot is a Warbird pub fighter.
        z.set_page(Page::Bots);
        press(&mut z, &mut l, &lib, 2);
        assert_eq!(l.bots.last().unwrap().spec.behaviour, Behaviour::PubFighter);
    }

    #[test]
    fn solo_page_adds_and_deploys_only_solo_bots() {
        let (mut z, mut l, lib) = on_page(Page::Solo);
        press(&mut z, &mut l, &lib, 2);
        press(&mut z, &mut l, &lib, 2);
        let solo = page_bots(&l, Page::Solo);
        assert_eq!(solo.len(), 2);
        let (a, b) = (&l.bots[solo[0]].spec, &l.bots[solo[1]].spec);
        assert_eq!(
            (a.ship, a.behaviour),
            (ShipKind::Warbird, Behaviour::ZeroSolo)
        );
        assert_ne!(a.freq, b.freq, "each on its own freq");
        admin_on(Row::Bot(solo[0]), &mut z, &l);
        for _ in 0..4 {
            z.handle(AdminKey::Enter, &mut l, &lib);
        }
        assert_eq!(z.column, 0, "Ship, Freq, Skill, Name");
        press(&mut z, &mut l, &lib, 0);
        for (i, b) in l.bots.iter().enumerate() {
            assert_eq!(b.held, !solo.contains(&i), "{}", b.spec.name);
        }
    }

    #[test]
    fn turret_page_adds_a_team_on_one_freq() {
        let (mut z, mut l, lib) = on_page(Page::Turret);
        press(&mut z, &mut l, &lib, 0);
        assert!(
            z.help_line(&l, &lib).contains("Add bot"),
            "nothing to deploy yet"
        );
        press(&mut z, &mut l, &lib, 2); // the default team
        let team = page_bots(&l, Page::Turret);
        let ships: Vec<ShipKind> = team.iter().map(|&i| l.bots[i].spec.ship).collect();
        assert_eq!(ships, DEFAULT_TEAM);
        let f = z.team_freq(&l);
        assert!(team.iter().all(|&i| l.bots[i].spec.freq == Freq::Fixed(f)));
        admin_on(Row::TeamFreq, &mut z, &l);
        z.handle(AdminKey::Right, &mut l, &lib);
        assert!(team
            .iter()
            .all(|&i| l.bots[i].spec.freq == Freq::Fixed(f + 1)));
        for d in [1, 2, 0] {
            z.handle(AdminKey::Digit(d), &mut l, &lib);
        }
        assert_eq!(z.team_freq(&l), 120);
        press(&mut z, &mut l, &lib, 2);
        let last = *page_bots(&l, Page::Turret).last().unwrap();
        assert_eq!(l.bots[last].spec.ship, ShipKind::Warbird);
        assert_eq!(l.bots[last].spec.freq, Freq::Fixed(120));
        admin_on(Row::Bot(last), &mut z, &l);
        for _ in 0..3 {
            z.handle(AdminKey::Enter, &mut l, &lib);
        }
        assert_eq!(z.column, 0, "Ship, Skill and Name only");
    }

    #[test]
    fn bots_are_grouped_under_frequency_headings() {
        let (mut z, mut l, lib) = loaded();
        // SVS pub (8): freqs 1, 1, 1, 0, 0, 0, auto, auto in its order.
        let list = bot_list(&l, Page::Bots);
        let headings: Vec<String> = list
            .iter()
            .filter_map(|line| match *line {
                Line::Freq(f, n) => Some(freq_heading(f, n)),
                _ => None,
            })
            .collect();
        assert_eq!(headings.len(), 3);
        assert!(headings[0].starts_with("0000----"), "{}", headings[0]);
        assert!(headings[1].starts_with("0001----"));
        assert!(headings[2].starts_with("auto----"), "auto last");
        assert_eq!(headings[0].len(), HEADING_CHARS);
        assert!(headings[0].ends_with("  3"));
        assert!((X + HEADING_CHARS as f32 * 8.0) <= 136.0 + PANE_W);
        // Up/Down follow the list as drawn.
        let bots: Vec<usize> = list
            .iter()
            .filter_map(|line| match *line {
                Line::Row(Row::Bot(i)) => Some(i),
                _ => None,
            })
            .collect();
        let r = rows(&l, Page::Bots);
        assert_eq!(
            r[2..10],
            bots.iter().map(|&i| Row::Bot(i)).collect::<Vec<_>>()[..]
        );
        // A bot set to auto joins the "auto" heading at the end.
        admin_on(Row::Bot(bots[0]), &mut z, &l);
        z.column = 1;
        z.handle(AdminKey::Left, &mut l, &lib); // 0 -> auto
        let now = bot_list(&l, Page::Bots);
        assert!(now.contains(&Line::Freq(None, 3)));
        let heading = now.iter().position(|l| *l == Line::Freq(None, 3)).unwrap();
        let at = now
            .iter()
            .position(|l| *l == Line::Row(Row::Bot(bots[0])))
            .unwrap();
        assert!(at > heading, "under the auto heading");
        assert_eq!(
            z.current(&l),
            Some(Row::Bot(bots[0])),
            "the choice follows it"
        );
        assert!(freq_heading(None, 1).starts_with("auto---"));
        assert_eq!(freq_heading(Some(8025), 12).len(), HEADING_CHARS);
    }

    #[test]
    fn buttons_sit_on_the_panes_last_line() {
        let (mut z, l, _) = loaded();
        for page in Page::ALL {
            z.set_page(page);
            let lines = z.lines(&l);
            assert!(lines.len() <= PANE_LINES, "{page:?}");
            if rows(&l, page).contains(&Row::Buttons) {
                let (last, y) = *lines.last().unwrap();
                assert_eq!(last, Line::Row(Row::Buttons), "{page:?}");
                assert_eq!(lines.len(), PANE_LINES, "{page:?}");
                assert!(y + ROW_H <= crate::settings_screen::LINE_Y);
            }
        }
    }

    #[test]
    fn every_button_row_fits_the_pane() {
        for page in Page::ALL {
            let mut z = ZoneAdmin::default();
            z.set_page(page);
            for row in [Row::SetButtons, Row::Buttons] {
                let (labels, x0) = z.button_row(row).unwrap();
                let end = x0
                    + labels
                        .iter()
                        .map(|l| (l.len() as f32 + 5.0) * 8.0)
                        .sum::<f32>()
                    - 8.0;
                assert!(end <= 136.0 + PANE_W, "{page:?} {row:?}: ends at {end}");
            }
        }
    }

    #[test]
    fn clicks_values_columns_state_and_buttons() {
        let (mut z, mut l, lib) = on_page(Page::BotSettings);
        let y = y_of(&z, &l, Row::Keep);
        z.click(258.0 + 2.0, y, &mut l, &lib); // "<"
        assert_eq!(l.dispersal.keep, Some(32));
        z.click(258.0 + 20.0, y, &mut l, &lib); // the value: next
        assert_eq!(l.dispersal.keep, None);
        z.set_page(Page::Bots);
        let y = y_of(&z, &l, Row::Bot(0));
        z.click(240.0, y, &mut l, &lib);
        assert_eq!(
            l.bots[0].spec.ship,
            ShipKind::Warbird,
            "first click chooses"
        );
        z.click(240.0, y, &mut l, &lib);
        assert_eq!(l.bots[0].spec.ship, ShipKind::Javelin, "second changes");
        z.click(430.0, y, &mut l, &lib);
        assert_eq!(z.column, 3);
        z.click(STATE_X + 4.0, y, &mut l, &lib);
        assert!(l.bots[0].held);
        let y = y_of(&z, &l, Row::Buttons);
        z.click(X + 4.0, y, &mut l, &lib); // Deploy
        assert!(l.deploy_all && !l.bots[0].held);
        assert_eq!(z.hit(&l, &lib, 50.0, y), None, "outside the pane");
    }

    #[test]
    fn wheel_scrolls_bots_and_keys_bring_the_choice_back() {
        let (mut z, mut l, lib) = loaded();
        for _ in 0..17 {
            press(&mut z, &mut l, &lib, 2); // 25 bots
        }
        assert_eq!(z.bot_lines(), 19, "TW base's 16 and 2 headings fit at once");
        z.wheel(&l, false);
        z.wheel(&l, false);
        z.settle(&l);
        assert_eq!(z.bot_scroll, 2);
        for _ in 0..30 {
            z.wheel(&l, false);
        }
        // 25 bots on freqs 0, 1 and auto: 28 lines, 19 shown.
        assert_eq!(z.bot_scroll, 9, "no further than the last bot");
        let first = page_bots(&l, Page::Bots)[0];
        admin_on(Row::Bot(first), &mut z, &l);
        z.handle(AdminKey::Up, &mut l, &lib);
        z.handle(AdminKey::Down, &mut l, &lib);
        z.settle(&l);
        assert_eq!(
            z.bot_scroll, 0,
            "a key brings the chosen bot (and its heading) into view"
        );
    }

    #[test]
    fn save_key_returns_save_zone() {
        let (mut z, mut l, lib) = loaded();
        assert_eq!(
            z.handle(AdminKey::Save, &mut l, &lib),
            AdminResult::SaveZone
        );
    }

    #[test]
    fn library_problems_show_until_a_key() {
        let (mut z, mut l, lib) = loaded();
        z.show_problems(&["foo.txt: Line 2: unknown ship \"Warbrd\"".to_string()]);
        assert_eq!(
            z.help_line(&l, &lib),
            "1 problem in bot files: foo.txt: Line 2: unknown ship \"Warbrd\""
        );
        z.handle(AdminKey::Down, &mut l, &lib);
        assert!(!z.help_line(&l, &lib).contains("problem"));
    }

    #[test]
    fn players_and_help_lines() {
        let (mut z, mut l, lib) = loaded();
        l.entered(0, 3, 1, 10);
        assert_eq!(players_line(&l), "You + 1 bots in play, 7 waiting");
        assert_eq!(
            page_players_line(&l, Page::Bots),
            "8 bots: 1 in play, 7 waiting"
        );
        admin_on(Row::Bot(0), &mut z, &l);
        assert!(z.help_line(&l, &lib).starts_with("Raptor: Warbird, freq 1"));
        let _ = State::Waiting;
    }
}
