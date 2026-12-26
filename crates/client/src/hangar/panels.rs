//! The small windows that open in the hangar: a station's menu (its
//! tools; those not built yet say "Coming soon."), the Local VS. note, and
//! "Quit game?".

use crate::mode_builder::Workspace;
use crate::ui::{self, BitmapFont, MenuKeys, TextColour};
use macroquad::prelude::*;

/// What each station holds (owner, 2026-12-01: Workshop and Map Making
/// are part of Engineering), in the layout's station order.
pub fn station_entries(station: usize) -> &'static [&'static str] {
    const ENTRIES: [&[&str]; 4] = [
        &[
            "Ship settings editor",
            "Arena builder",
            Workspace::ArenaGraphicsEditor.title(),
            Workspace::GameModeBuilder.title(),
            "Game mode editor",
            "Bot set editor",
            "Map editor",
            "Tileset editor",
            "Shipset selector",
            "Graphics pack selector",
            "Sound pack selector",
        ],
        &[
            "Pilot records",
            "Stats",
            "Screenshots",
            "Save recent gameplay video archive",
        ],
        &["Zone crate builder", "Reset zone scores"],
        &[
            "Deploy LAN beacon",
            "Currently deployed LAN beacons",
            "Export beacon",
        ],
    ];
    ENTRIES.get(station).copied().unwrap_or(&[])
}

/// An open hangar window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    /// A station's menu; `soon` shows "Coming soon." under the line.
    Station {
        index: usize,
        line: usize,
        soon: bool,
    },
    /// LAN play's lists: Local VS., and Deployment's two.
    List {
        kind: ListKind,
        line: usize,
        /// The line's second button is chosen (Left/Right).
        second: bool,
    },
    /// "Do you really want to shut down this LAN beacon?" (`beacon`: its
    /// place in the list).
    Shutdown {
        beacon: usize,
        yes: bool,
    },
    /// "Do you really want to reset all scores of this zone?" (`kind` and
    /// `line`: where it was asked).
    Reset {
        kind: ListKind,
        line: usize,
        yes: bool,
    },
    Quit {
        yes: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    LocalVs,
    /// Zones > Online Zones.
    Online,
    /// Deployment > Deploy LAN beacon.
    Deploy,
    /// Deployment > Currently deployed LAN beacons.
    Beacons,
    /// Storage Depot > Reset zone scores.
    Scores,
    /// Deployment > Export beacon: the zone, then the own bot sets that go
    /// along.
    Export,
    ExportSets,
}

/// A line of a list; `buttons` (two at most): the only parts of it that are
/// clicked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub text: String,
    /// Can be chosen.
    pub on: bool,
    pub buttons: Vec<&'static str>,
}

impl Row {
    pub fn on(text: String) -> Row {
        Row {
            text,
            on: true,
            buttons: Vec::new(),
        }
    }
    pub fn off(text: String) -> Row {
        Row {
            text,
            on: false,
            buttons: Vec::new(),
        }
    }
}

/// What the lists show now (from `lan::Lan::lists`, every frame).
#[derive(Clone, Debug, Default)]
pub struct Lists {
    pub local: Vec<Row>,
    pub online: Vec<Row>,
    pub deploy: Vec<Row>,
    pub beacons: Vec<Row>,
    pub scores: Vec<Row>,
    pub export: Vec<Row>,
    pub export_sets: Vec<Row>,
    /// Lines under the deployed beacons.
    pub beacons_note: Vec<String>,
}

impl Lists {
    pub fn rows(&self, kind: ListKind) -> &[Row] {
        match kind {
            ListKind::LocalVs => &self.local,
            ListKind::Online => &self.online,
            ListKind::Deploy => &self.deploy,
            ListKind::Beacons => &self.beacons,
            ListKind::Scores => &self.scores,
            ListKind::Export => &self.export,
            ListKind::ExportSets => &self.export_sets,
        }
    }
}

/// Lines of a list shown before it scrolls.
pub const LIST_ROWS: usize = 14;

/// The first line shown of a list of `n` with line `line` chosen.
fn first_shown(line: usize, n: usize) -> usize {
    line.saturating_sub(LIST_ROWS / 2)
        .min(n.saturating_sub(LIST_ROWS))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelResult {
    Stay,
    Close,
    QuitGame,
    /// Engineering > Bot set editor was chosen.
    OpenBotEditor,
    /// Engineering > Ship settings editor was chosen.
    OpenShipSettings,
    /// Engineering > Game mode editor was chosen.
    OpenModeEditor,
    /// Engineering > Arena builder was chosen.
    OpenArenaBuilder,
    /// Engineering > Game mode builder or Arena Extended graphics editor.
    OpenModeWorkspace(Workspace),
    OpenShipsetSelector,
    OpenGraphicsPackSelector,
    OpenSoundPackSelector,
    /// Data Terminal > Pilot records.
    OpenRecords,
    /// Storage Depot > Zone crate builder.
    OpenZoneCrateBuilder,
    /// Show another window in place of this one.
    Show(Panel),
    /// A line of a LAN list was chosen.
    Pick(ListKind, usize),
    /// Yes to shutting down this beacon.
    ShutDown(usize),
    /// Yes to resetting this zone's scores.
    ResetScores(ListKind, usize),
    /// Line of a copy of records a player has.
    PutBack(usize),
}

/// The tool opened by a station entry. Unfinished entries show Coming soon.
fn station_tool(station: usize, line: usize) -> Option<PanelResult> {
    match (station, line) {
        (0, 0) => Some(PanelResult::OpenShipSettings),
        (0, 1) => Some(PanelResult::OpenArenaBuilder),
        (0, 2) => Some(PanelResult::OpenModeWorkspace(
            Workspace::ArenaGraphicsEditor,
        )),
        (0, 3) => Some(PanelResult::OpenModeWorkspace(Workspace::GameModeBuilder)),
        (0, 4) => Some(PanelResult::OpenModeEditor),
        (0, 5) => Some(PanelResult::OpenBotEditor),
        (0, 8) => Some(PanelResult::OpenShipsetSelector),
        (0, 9) => Some(PanelResult::OpenGraphicsPackSelector),
        (0, 10) => Some(PanelResult::OpenSoundPackSelector),
        (1, 0) => Some(PanelResult::OpenRecords),
        (2, 0) => Some(PanelResult::OpenZoneCrateBuilder),
        (2, 1) => Some(PanelResult::Show(Panel::list(ListKind::Scores))),
        (3, 0) => Some(PanelResult::Show(Panel::list(ListKind::Deploy))),
        (3, 1) => Some(PanelResult::Show(Panel::list(ListKind::Beacons))),
        (3, 2) => Some(PanelResult::Show(Panel::list(ListKind::Export))),
        _ => None,
    }
}

/// The entry that shows how many beacons run.
const DEPLOYED_ENTRY: (usize, usize) = (3, 1);
const NO_BEACONS: &str = "None. Choose \"Deploy LAN beacon\" to start one.";
const NO_SCORES: &str = "No zone you hosted has scores yet.";
const SOON: &str = "Coming soon.";

/// An entry as shown: the deployed beacons are counted (owner,
/// 2026-12-23).
fn entry_text(index: usize, line: usize, lists: &Lists) -> String {
    let entry = station_entries(index)[line];
    if (index, line) == DEPLOYED_ENTRY {
        // (Copies of records have lines there too.)
        let is_beacon =
            |r: &&Row| r.buttons.first() != Some(&crate::lan::dialog::PUT_BACK_BUTTON) && r.on;
        format!(
            "{entry} [{}]",
            lists.beacons.iter().filter(is_beacon).count()
        )
    } else {
        entry.to_owned()
    }
}

impl Panel {
    /// The Local VS. window as it opens.
    pub const LOCAL_VS: Panel = Panel::list(ListKind::LocalVs);

    pub const fn list(kind: ListKind) -> Self {
        Panel::List {
            kind,
            line: 0,
            second: false,
        }
    }

    /// Developer option SSR_LAN: a LAN window by name (screenshots).
    pub fn dev(name: &str) -> Option<Self> {
        Some(match name {
            "station" => Panel::station(3),
            "deploy" => Panel::list(ListKind::Deploy),
            "beacons" => Panel::list(ListKind::Beacons),
            "shutdown" => Panel::Shutdown {
                beacon: 0,
                yes: false,
            },
            "scores" => Panel::list(ListKind::Scores),
            "export" => Panel::list(ListKind::Export),
            "reset" => Panel::Reset {
                kind: ListKind::Beacons,
                line: 0,
                yes: false,
            },
            "local" => Panel::LOCAL_VS,
            "online" => Panel::list(ListKind::Online),
            _ => return None,
        })
    }

    pub fn is_local_vs(&self) -> bool {
        matches!(
            self,
            Panel::List {
                kind: ListKind::LocalVs,
                ..
            }
        )
    }

    /// Keep the chosen line on the list as it comes and goes, and off lines
    /// that can't be chosen.
    pub fn settle(&mut self, lists: &Lists) {
        if let Panel::List { kind, line, .. } = self {
            let rows = lists.rows(*kind);
            *line = (*line).min(rows.len().saturating_sub(1));
            if rows.get(*line).is_some_and(|r| !r.on) {
                if let Some(i) = (*line..rows.len()).find(|&i| rows[i].on) {
                    *line = i;
                }
            }
        }
        if let Panel::Reset { kind, line, .. } = *self {
            if line >= lists.rows(kind).len() {
                *self = Panel::list(kind);
            }
        }
        if let Panel::Shutdown { beacon, .. } = *self {
            if beacon >= lists.beacons.len() {
                *self = Panel::list(ListKind::Beacons);
            }
        }
    }

    pub fn station(index: usize) -> Self {
        Panel::Station {
            index,
            line: 0,
            soon: false,
        }
    }

    /// The mouse wheel moves a station's chosen line `rows` down
    /// (negative: up), as the arrow keys do (owner, 2026-12-09).
    pub fn wheel(&mut self, rows: i32, lists: &Lists) {
        if let Panel::List { kind, line, .. } = self {
            let n = lists.rows(*kind).len() as i64;
            *line = (*line as i64 + i64::from(rows)).clamp(0, (n - 1).max(0)) as usize;
        }
        if let Panel::Station { index, line, soon } = self {
            let n = station_entries(*index).len() as i64;
            let to = (*line as i64 + rows as i64).clamp(0, n - 1) as usize;
            if to != *line {
                *line = to;
                *soon = false;
            }
        }
    }

    /// One frame of keys.
    pub fn update(&mut self, k: &MenuKeys, lists: &Lists) -> PanelResult {
        if k.menu || k.back {
            // The lists of a station lead back to it.
            return match self {
                Panel::Shutdown { .. } => PanelResult::Show(Panel::list(ListKind::Beacons)),
                Panel::Reset { kind, .. } => PanelResult::Show(Panel::list(*kind)),
                Panel::List {
                    kind: ListKind::Deploy | ListKind::Beacons | ListKind::Export,
                    ..
                } if k.back => PanelResult::Show(Panel::station(3)),
                Panel::List {
                    kind: ListKind::ExportSets,
                    ..
                } if k.back => PanelResult::Show(Panel::list(ListKind::Export)),
                Panel::List {
                    kind: ListKind::Scores,
                    ..
                } if k.back => PanelResult::Show(Panel::station(2)),
                _ => PanelResult::Close,
            };
        }
        match self {
            Panel::Station { index, line, soon } => {
                let n = station_entries(*index).len();
                if k.up && *line > 0 {
                    *line -= 1;
                    *soon = false;
                }
                if k.down && *line + 1 < n {
                    *line += 1;
                    *soon = false;
                }
                if k.enter {
                    if let Some(tool) = station_tool(*index, *line) {
                        return tool;
                    }
                    *soon = !*soon;
                }
                PanelResult::Stay
            }
            Panel::List { kind, line, second } => {
                let rows = lists.rows(*kind);
                if k.left || k.right {
                    *second = !*second && rows.get(*line).is_some_and(|r| r.buttons.len() > 1);
                }
                if k.up {
                    if let Some(i) = (0..*line).rev().find(|&i| rows[i].on) {
                        *line = i;
                    }
                }
                if k.down {
                    if let Some(i) = (*line + 1..rows.len()).find(|&i| rows[i].on) {
                        *line = i;
                    }
                }
                if k.enter {
                    let button = usize::from(*second);
                    return Self::pick(*kind, *line, button, lists);
                }
                PanelResult::Stay
            }
            Panel::Shutdown { beacon, yes } => {
                if k.left || k.right {
                    *yes = !*yes;
                }
                match (k.enter, *yes) {
                    (true, true) => PanelResult::ShutDown(*beacon),
                    (true, false) => PanelResult::Show(Panel::list(ListKind::Beacons)),
                    _ => PanelResult::Stay,
                }
            }
            Panel::Reset { kind, line, yes } => {
                if k.left || k.right {
                    *yes = !*yes;
                }
                match (k.enter, *yes) {
                    (true, true) => PanelResult::ResetScores(*kind, *line),
                    (true, false) => PanelResult::Show(Panel::list(*kind)),
                    _ => PanelResult::Stay,
                }
            }
            Panel::Quit { yes } => {
                if k.left || k.right {
                    *yes = !*yes;
                }
                match (k.enter, *yes) {
                    (true, true) => PanelResult::QuitGame,
                    (true, false) => PanelResult::Close,
                    _ => PanelResult::Stay,
                }
            }
        }
    }

    /// Line `line` of a list was chosen, or its button number `button`.
    fn pick(kind: ListKind, line: usize, button: usize, lists: &Lists) -> PanelResult {
        let Some(r) = lists.rows(kind).get(line).filter(|r| r.on) else {
            return PanelResult::Stay;
        };
        match r.buttons.get(button).or(r.buttons.first()) {
            Some(&crate::lan::dialog::RESET_BUTTON) => PanelResult::Show(Panel::Reset {
                kind,
                line,
                yes: false,
            }),
            Some(&crate::lan::dialog::PUT_BACK_BUTTON) => PanelResult::PutBack(line),
            Some(_) if kind == ListKind::Online => {
                PanelResult::Pick(kind, line + button * lists.rows(kind).len())
            }
            Some(_) => PanelResult::Show(Panel::Shutdown {
                beacon: line,
                yes: false,
            }),
            None => PanelResult::Pick(kind, line),
        }
    }

    /// A click on line `clicked` (as Enter on it would): a station's
    /// entry, or "Quit game?"'s Yes (0) / No (1). A list's second buttons
    /// count on after its lines.
    pub fn click_line(&mut self, clicked: usize, lists: &Lists) -> PanelResult {
        match self {
            Panel::Station { index, line, soon } => {
                if let Some(tool) = station_tool(*index, clicked) {
                    return tool;
                }
                if clicked < station_entries(*index).len() {
                    *soon = *line != clicked || !*soon;
                    *line = clicked;
                }
                PanelResult::Stay
            }
            Panel::Quit { .. } if clicked == 0 => PanelResult::QuitGame,
            Panel::Quit { .. } => PanelResult::Close,
            Panel::List { kind, line, .. } => {
                let n = lists.rows(*kind).len().max(1);
                let (at, button) = (clicked % n, clicked / n);
                let has = lists.rows(*kind).get(at).map_or(0, |r| r.buttons.len());
                if button > 0 && button >= has {
                    return PanelResult::Stay;
                }
                *line = at;
                Self::pick(*kind, at, button, lists)
            }
            Panel::Reset { kind, line, .. } if clicked == 0 => {
                PanelResult::ResetScores(*kind, *line)
            }
            Panel::Reset { kind, .. } => PanelResult::Show(Panel::list(*kind)),
            Panel::Shutdown { beacon, .. } if clicked == 0 => PanelResult::ShutDown(*beacon),
            Panel::Shutdown { .. } => PanelResult::Show(Panel::list(ListKind::Beacons)),
        }
    }

    /// Where "Quit game?"'s Yes (0) and No (1) sit, for mouse clicks.
    pub fn answer_rect(area: Rect, i: usize) -> Rect {
        let r = Self::line_rect(area, 0);
        let x = area.x + 20.0 + i as f32 * 6.0 * BitmapFont::W - 4.0;
        Rect::new(x, r.y, 4.0 * BitmapFont::W, r.h)
    }

    /// The window's size in screen pixels, for `title`.
    pub fn size(&self, title: &str, lists: &Lists) -> (f32, f32) {
        let lines: Vec<String> = match self {
            Panel::Station { index, .. } => (0..station_entries(*index).len())
                .map(|i| entry_text(*index, i, lists))
                .collect(),
            Panel::List { kind, .. } => {
                let mut l: Vec<String> = lists
                    .rows(*kind)
                    .iter()
                    .map(|r| format!("{}  {}", r.text, r.buttons.join("  ")))
                    .map(|l| l.trim_end().to_owned())
                    .collect();
                // As wide as its widest line, on the page or not.
                let widest = l.iter().map(String::len).max().unwrap_or(0);
                l.truncate(LIST_ROWS);
                if let Some(first) = l.first_mut() {
                    *first = " ".repeat(widest);
                }
                if *kind == ListKind::Scores && l.is_empty() {
                    l.push(NO_SCORES.into());
                }
                if *kind == ListKind::Beacons {
                    if l.is_empty() {
                        l.push(NO_BEACONS.into());
                    }
                    if !lists.beacons_note.is_empty() {
                        l.push(String::new());
                        l.extend(lists.beacons_note.clone());
                    }
                }
                l
            }
            Panel::Shutdown { .. } | Panel::Reset { .. } | Panel::Quit { .. } => {
                vec!["Yes   No".into()]
            }
        };
        let widest = lines
            .iter()
            .map(|l| l.len())
            .chain([title.len(), SOON.len() + 4])
            .max()
            .unwrap_or(10);
        let rows = lines.len() + 3;
        (
            widest as f32 * BitmapFont::W + 40.0,
            rows as f32 * (BitmapFont::H + 6.0) + 24.0,
        )
    }

    /// Where line `i` sits, for mouse clicks.
    pub fn line_rect(area: Rect, i: usize) -> Rect {
        Rect::new(
            area.x + 14.0,
            area.y + 14.0 + (i as f32 + 2.0) * (BitmapFont::H + 6.0) - 3.0,
            area.w - 28.0,
            BitmapFont::H + 6.0,
        )
    }

    /// Where the buttons of the list's `at`th shown line sit: at its right
    /// end, in their order.
    fn button_rects(area: Rect, at: usize, labels: &[&str]) -> Vec<Rect> {
        let r = Self::line_rect(area, at);
        let mut right = r.x + r.w - 4.0;
        let mut out: Vec<Rect> = (labels.iter().rev())
            .map(|l| {
                let w = l.len() as f32 * BitmapFont::W + 4.0;
                right -= w;
                let b = Rect::new(right, r.y, w, r.h);
                right -= 2.0 * BitmapFont::W - 4.0;
                b
            })
            .collect();
        out.reverse();
        out
    }

    /// The line a HUD point clicks on, if any (the questions: 0 = Yes,
    /// 1 = No; a list's second buttons count on after its lines).
    pub fn line_at(&self, area: Rect, p: Vec2, lists: &Lists) -> Option<usize> {
        match self {
            Panel::Station { index, .. } => {
                (0..station_entries(*index).len()).find(|&i| Self::line_rect(area, i).contains(p))
            }
            Panel::List { kind, line, .. } => {
                let rows = lists.rows(*kind);
                let first = first_shown(*line, rows.len());
                (0..rows.len().min(LIST_ROWS)).find_map(|at| {
                    let i = first + at;
                    if rows[i].buttons.is_empty() {
                        return Self::line_rect(area, at).contains(p).then_some(i);
                    }
                    Self::button_rects(area, at, &rows[i].buttons)
                        .iter()
                        .position(|b| b.contains(p))
                        .map(|b| i + b * rows.len())
                })
            }
            Panel::Shutdown { .. } | Panel::Reset { .. } | Panel::Quit { .. } => {
                (0..2).find(|&i| Self::answer_rect(area, i).contains(p))
            }
        }
    }

    /// Draw in the Settings window's style: dark see-through inside a
    /// grey tube frame, a heading, the lines with the chosen one lit.
    pub fn draw(&self, font: &BitmapFont, area: Rect, title: &str, lists: &Lists) {
        ui::tube_frame(area, Color::new(0.03, 0.06, 0.04, 0.88));
        let x = area.x + 20.0;
        let row = |i: usize| area.y + 14.0 + i as f32 * (BitmapFont::H + 6.0);
        font.draw(title, x, row(0), TextColour::Crimson);
        match self {
            Panel::Station { index, line, soon } => {
                for i in 0..station_entries(*index).len() {
                    let entry = &entry_text(*index, i, lists);
                    let y = row(i + 2);
                    if i == *line {
                        let r = Self::line_rect(area, i);
                        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.2, 0.9, 0.3, 0.12));
                        font.draw(entry, x, y, TextColour::Green);
                    } else {
                        font.draw_faded(entry, x, y, TextColour::Green, 0.6);
                    }
                }
                if *soon {
                    let n = station_entries(*index).len();
                    font.draw(SOON, x + 16.0, row(n + 2), TextColour::Yellow);
                }
            }
            Panel::List { kind, line, second } => {
                let rows = lists.rows(*kind);
                let first = first_shown(*line, rows.len());
                for (at, r) in rows.iter().skip(first).take(LIST_ROWS).enumerate() {
                    let y = row(at + 2);
                    let lit = r.on && first + at == *line;
                    if lit {
                        let r = Self::line_rect(area, at);
                        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.2, 0.9, 0.3, 0.12));
                    }
                    let buttons = Self::button_rects(area, at, &r.buttons);
                    if r.on && buttons.is_empty() {
                        ui::hover_fill(Self::line_rect(area, at));
                    }
                    let alpha = match (r.on, lit) {
                        (_, true) => 1.0,
                        (true, false) => 0.75,
                        (false, _) => 0.45,
                    };
                    font.draw_faded(&r.text, x, y, TextColour::Green, alpha);
                    for (i, (b, at)) in r.buttons.iter().zip(buttons).enumerate() {
                        ui::hover_fill(at);
                        // Of two, the one Enter presses is lit.
                        let chosen = lit && i == usize::from(*second);
                        let one = r.buttons.len() == 1;
                        let alpha = if one || chosen { 1.0 } else { 0.7 };
                        font.draw_faded(b, at.x + 2.0, y, TextColour::Red, alpha);
                    }
                }
                let shown = rows.len().min(LIST_ROWS);
                if rows.len() > LIST_ROWS {
                    let more = format!("{}-{} of {}", first + 1, first + shown, rows.len());
                    let right = area.x + area.w - 20.0 - more.len() as f32 * BitmapFont::W;
                    font.draw_faded(&more, right, row(0), TextColour::Green, 0.6);
                }
                if *kind == ListKind::Scores && rows.is_empty() {
                    font.draw_faded(NO_SCORES, x, row(2), TextColour::Green, 0.6);
                }
                if *kind == ListKind::Beacons {
                    let mut at = shown;
                    if rows.is_empty() {
                        font.draw_faded(NO_BEACONS, x, row(2), TextColour::Green, 0.6);
                        at = 1;
                    }
                    for (i, note) in lists.beacons_note.iter().enumerate() {
                        font.draw(note, x, row(at + 3 + i), TextColour::Yellow);
                    }
                }
            }
            Panel::Shutdown { yes, .. } | Panel::Reset { yes, .. } | Panel::Quit { yes } => {
                for i in 0..2 {
                    ui::hover_fill(Self::answer_rect(area, i));
                }
                let (on, off) = (TextColour::Green, TextColour::White);
                font.draw("Yes", x, row(2), if *yes { on } else { off });
                font.draw(
                    "No",
                    x + 6.0 * BitmapFont::W,
                    row(2),
                    if *yes { off } else { on },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(f: impl FnOnce(&mut MenuKeys)) -> MenuKeys {
        let mut k = MenuKeys::default();
        f(&mut k);
        k
    }

    fn none() -> Lists {
        Lists::default()
    }

    fn lists() -> Lists {
        let mut beacon = Row::on("SVS".into());
        beacon.buttons = vec!["[Shutdown LAN beacon]", "[Reset scores]"];
        Lists {
            local: vec![
                Row::off("Looking".into()),
                Row::on("Address".into()),
                Row::off("Old".into()),
                Row::on("Name".into()),
            ],
            online: Vec::new(),
            deploy: (0..40).map(|i| Row::on(format!("zone {i}"))).collect(),
            beacons: vec![beacon.clone(), beacon],
            scores: Vec::new(),
            export: vec![Row::on("zone".into())],
            export_sets: Vec::new(),
            beacons_note: Vec::new(),
        }
    }

    #[test]
    fn deployment_leads_to_its_lists_and_counts_beacons() {
        let l = lists();
        let mut p = Panel::station(3);
        assert_eq!(
            p.click_line(0, &l),
            PanelResult::Show(Panel::list(ListKind::Deploy))
        );
        assert_eq!(
            p.click_line(1, &l),
            PanelResult::Show(Panel::list(ListKind::Beacons))
        );
        assert_eq!(
            p.click_line(2, &l),
            PanelResult::Show(Panel::list(ListKind::Export))
        );
        assert_eq!(
            Panel::list(ListKind::Export).click_line(0, &l),
            PanelResult::Pick(ListKind::Export, 0)
        );
        assert_eq!(entry_text(3, 1, &l), "Currently deployed LAN beacons [2]");
        assert_eq!(
            entry_text(3, 1, &none()),
            "Currently deployed LAN beacons [0]"
        );
    }

    #[test]
    fn lists_skip_what_cannot_be_chosen() {
        let l = lists();
        let mut p = Panel::LOCAL_VS;
        p.settle(&l);
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &l),
            PanelResult::Pick(ListKind::LocalVs, 1)
        );
        p.update(&keys(|k| k.down = true), &l);
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &l),
            PanelResult::Pick(ListKind::LocalVs, 3)
        );
        p.update(&keys(|k| k.down = true), &l);
        p.update(&keys(|k| k.up = true), &l);
        assert!(matches!(p, Panel::List { line: 1, .. }));
        assert_eq!(p.click_line(2, &l), PanelResult::Stay);
        assert_eq!(p.click_line(9, &l), PanelResult::Stay);
        // The list shrinks under us.
        let mut p = Panel::List {
            kind: ListKind::Deploy,
            line: 39,
            second: false,
        };
        p.settle(&none());
        assert_eq!(p, Panel::list(ListKind::Deploy));
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &none()),
            PanelResult::Stay
        );
    }

    #[test]
    fn long_lists_scroll_and_clicks_follow() {
        let l = lists();
        let mut p = Panel::list(ListKind::Deploy);
        let (w, h) = p.size("Deploy", &l);
        let area = Rect::new(100.0, 50.0, w, h);
        assert!(h < 400.0, "a page, not forty lines: {h}");
        let at = |p: &Panel, i| p.line_at(area, Panel::line_rect(area, i).center(), &l);
        assert_eq!(at(&p, 0), Some(0));
        p.wheel(20, &l);
        assert_eq!(at(&p, 0), Some(13));
        p.wheel(99, &l);
        assert_eq!(at(&p, LIST_ROWS - 1), Some(39));
        assert_eq!(at(&p, LIST_ROWS), None);
        p.wheel(-99, &l);
        assert_eq!(at(&p, 3), Some(3));
    }

    #[test]
    fn shutting_down_asks_first() {
        let l = lists();
        let mut p = Panel::list(ListKind::Beacons);
        // Only the button, not the zone's name.
        let (w, h) = p.size("x", &l);
        let area = Rect::new(0.0, 0.0, w, h);
        let line = Panel::line_rect(area, 1);
        let y = line.center().y;
        assert_eq!(p.line_at(area, vec2(line.x + 5.0, y), &l), None);
        let button = Panel::button_rects(area, 1, &l.beacons[1].buttons)[0].center();
        assert_eq!(p.line_at(area, button, &l), Some(1));
        let ask = Panel::Shutdown {
            beacon: 1,
            yes: false,
        };
        assert_eq!(p.click_line(1, &l), PanelResult::Show(ask));
        let back = PanelResult::Show(Panel::list(ListKind::Beacons));
        let mut p = ask;
        assert_eq!(p.click_line(1, &l), back, "No");
        assert_eq!(p.update(&keys(|k| k.enter = true), &l), back, "No is lit");
        assert_eq!(p.update(&keys(|k| k.menu = true), &l), back);
        p.update(&keys(|k| k.left = true), &l);
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &l),
            PanelResult::ShutDown(1)
        );
        assert_eq!(p.click_line(0, &l), PanelResult::ShutDown(1));
        // It went by itself meanwhile.
        p.settle(&none());
        assert_eq!(p, Panel::list(ListKind::Beacons));
    }

    #[test]
    fn copies_of_records_have_lines_under_the_beacons() {
        let mut l = lists();
        let n = l.beacons.len();
        let before = entry_text(3, 1, &l);
        let mut row = Row::on("SVS: Ann has 3 lost matches".into());
        row.buttons = vec!["[Put back records]"];
        l.beacons.push(row);
        assert_eq!(entry_text(3, 1, &l), before, "no beacon");
        let mut p = Panel::list(ListKind::Beacons);
        assert_eq!(p.click_line(n, &l), PanelResult::PutBack(n));
    }

    #[test]
    fn resetting_scores_asks_first() {
        let mut l = lists();
        let mut row = Row::on("Night   3 players".into());
        row.buttons = vec!["[Reset scores]"];
        l.scores = vec![row.clone(), row];
        let ask = |kind, line| {
            PanelResult::Show(Panel::Reset {
                kind,
                line,
                yes: false,
            })
        };
        // Beside a beacon, with the mouse and with the keys.
        let mut p = Panel::list(ListKind::Beacons);
        let (w, h) = p.size("x", &l);
        let area = Rect::new(0.0, 0.0, w, h);
        let two = Panel::button_rects(area, 1, &l.beacons[1].buttons);
        assert!(two[0].x + two[0].w <= two[1].x && two[0].x > area.x);
        let hit = p.line_at(area, two[1].center(), &l).unwrap();
        assert_eq!(p.click_line(hit, &l), ask(ListKind::Beacons, 1));
        p.update(&keys(|k| k.right = true), &l);
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &l),
            ask(ListKind::Beacons, 1)
        );
        // From Storage Depot.
        let mut p = Panel::station(2);
        let list = Panel::list(ListKind::Scores);
        assert_eq!(p.click_line(1, &l), PanelResult::Show(list));
        let mut p = list;
        assert_eq!(p.click_line(0, &l), ask(ListKind::Scores, 0));
        let mut p = Panel::Reset {
            kind: ListKind::Scores,
            line: 0,
            yes: false,
        };
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &l),
            PanelResult::Show(list)
        );
        assert_eq!(p.click_line(1, &l), PanelResult::Show(list));
        assert_eq!(
            p.click_line(0, &l),
            PanelResult::ResetScores(ListKind::Scores, 0)
        );
        p.settle(&none());
        assert_eq!(p, list);
    }

    #[test]
    fn engineering_order_settings_arena_graphics_modes_bots() {
        assert_eq!(
            &station_entries(0)[..6],
            [
                "Ship settings editor",
                "Arena builder",
                "Arena Extended graphics editor",
                "Game mode builder",
                "Game mode editor",
                "Bot set editor"
            ]
        );
        let mut p = Panel::station(0);
        p.update(&keys(|k| k.down = true), &none());
        p.update(&keys(|k| k.down = true), &none());
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &none()),
            PanelResult::OpenModeWorkspace(Workspace::ArenaGraphicsEditor)
        );
        assert_eq!(
            p.click_line(2, &none()),
            PanelResult::OpenModeWorkspace(Workspace::ArenaGraphicsEditor)
        );
        p.update(&keys(|k| k.down = true), &none());
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &none()),
            PanelResult::OpenModeWorkspace(Workspace::GameModeBuilder)
        );
        assert_eq!(
            p.click_line(3, &none()),
            PanelResult::OpenModeWorkspace(Workspace::GameModeBuilder)
        );
        assert_eq!(p.click_line(4, &none()), PanelResult::OpenModeEditor);
        assert_eq!(p.click_line(5, &none()), PanelResult::OpenBotEditor);
    }

    #[test]
    fn arena_builder_entry_opens_it() {
        let mut p = Panel::station(0);
        p.update(&keys(|k| k.down = true), &none());
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &none()),
            PanelResult::OpenArenaBuilder
        );
        let mut p = Panel::station(0);
        assert_eq!(p.click_line(1, &none()), PanelResult::OpenArenaBuilder);
    }

    #[test]
    fn bot_editor_entry_opens_editor() {
        let mut p = Panel::station(0);
        for _ in 0..5 {
            p.update(&keys(|k| k.down = true), &none());
        }
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &none()),
            PanelResult::OpenBotEditor
        );
        let mut p = Panel::station(0);
        assert_eq!(p.click_line(5, &none()), PanelResult::OpenBotEditor);
        // Other entries still say "Coming soon."
        let mut p = Panel::station(0);
        for _ in 0..6 {
            p.update(&keys(|k| k.down = true), &none());
        }
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &none()),
            PanelResult::Stay
        );
    }

    #[test]
    fn engineering_ship_settings_opens_editor() {
        let mut p = Panel::station(0);
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &none()),
            PanelResult::OpenShipSettings
        );
        let mut p = Panel::station(0);
        assert_eq!(p.click_line(0, &none()), PanelResult::OpenShipSettings);
        // Line 0 of other stations doesn't.
        let mut p = Panel::station(1);
        assert_eq!(p.click_line(0, &none()), PanelResult::OpenRecords);
    }

    #[test]
    fn entries_match_spec() {
        assert_eq!(station_entries(0).len(), 11);
        assert!(
            (0..4)
                .flat_map(station_entries)
                .all(|e| !e.contains("Stellar")),
            "Stellar Frontier set aside (owner, 2026-12-01)"
        );
        assert_eq!(station_entries(0)[6], "Map editor");
        assert_eq!(station_entries(0)[7], "Tileset editor");
        assert_eq!(station_entries(1)[0], "Pilot records");
        assert_eq!(station_entries(1)[3], "Save recent gameplay video archive");
        assert_eq!(
            station_entries(2),
            ["Zone crate builder", "Reset zone scores"]
        );
        assert_eq!(
            station_entries(3),
            [
                "Deploy LAN beacon",
                "Currently deployed LAN beacons",
                "Export beacon"
            ]
        );
        assert!(station_entries(4).is_empty());
    }

    #[test]
    fn engineering_selectors_open_by_mouse_or_keyboard() {
        for (offset, (label, expected)) in [
            ("Shipset selector", PanelResult::OpenShipsetSelector),
            (
                "Graphics pack selector",
                PanelResult::OpenGraphicsPackSelector,
            ),
            ("Sound pack selector", PanelResult::OpenSoundPackSelector),
        ]
        .into_iter()
        .enumerate()
        {
            let index = 8 + offset;
            assert_eq!(station_entries(0)[index], label);
            let mut panel = Panel::station(0);
            assert_eq!(panel.click_line(index, &none()), expected);
            for _ in 0..index {
                panel.update(&keys(|k| k.down = true), &none());
            }
            assert_eq!(panel.update(&keys(|k| k.enter = true), &none()), expected);
        }
    }

    #[test]
    fn storage_depot_opens_crate_builder_by_key_or_mouse() {
        let mut p = Panel::station(2);
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &none()),
            PanelResult::OpenZoneCrateBuilder
        );
        assert_eq!(p.click_line(0, &none()), PanelResult::OpenZoneCrateBuilder);
    }

    #[test]
    fn enter_shows_soon_then_clears() {
        let mut p = Panel::station(1);
        assert_eq!(
            p.update(&keys(|k| k.down = true), &none()),
            PanelResult::Stay
        );
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &none()),
            PanelResult::Stay
        );
        assert_eq!(
            p,
            Panel::Station {
                index: 1,
                line: 1,
                soon: true
            }
        );
        p.update(&keys(|k| k.enter = true), &none());
        assert_eq!(
            p,
            Panel::Station {
                index: 1,
                line: 1,
                soon: false
            }
        );
    }

    #[test]
    fn lines_stop_at_the_ends() {
        let mut p = Panel::station(4);
        p.update(&keys(|k| k.down = true), &none());
        p.update(&keys(|k| k.up = true), &none());
        p.update(&keys(|k| k.up = true), &none());
        assert_eq!(
            p,
            Panel::Station {
                index: 4,
                line: 0,
                soon: false
            }
        );
    }

    #[test]
    fn quit_yes_quits_no_closes() {
        let mut p = Panel::Quit { yes: false };
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &none()),
            PanelResult::Close
        );
        let mut p = Panel::Quit { yes: false };
        p.update(&keys(|k| k.left = true), &none());
        assert_eq!(p, Panel::Quit { yes: true });
        assert_eq!(
            p.update(&keys(|k| k.enter = true), &none()),
            PanelResult::QuitGame
        );
    }

    #[test]
    fn menu_key_closes() {
        for mut p in [
            Panel::station(0),
            Panel::LOCAL_VS,
            Panel::Quit { yes: true },
        ] {
            assert_eq!(
                p.update(&keys(|k| k.menu = true), &none()),
                PanelResult::Close
            );
        }
        assert_eq!(
            { Panel::LOCAL_VS }.update(&keys(|k| k.back = true), &none()),
            PanelResult::Close
        );
    }

    #[test]
    fn the_mouse_wheel_moves_a_station_list() {
        let mut p = Panel::station(0);
        p.wheel(3, &none());
        assert_eq!(
            p,
            Panel::Station {
                index: 0,
                line: 3,
                soon: false
            }
        );
        p.wheel(-9, &none());
        assert!(matches!(p, Panel::Station { line: 0, .. }));
        p.wheel(99, &none());
        let n = station_entries(0).len();
        assert!(matches!(p, Panel::Station { line, .. } if line == n - 1));
    }
}
