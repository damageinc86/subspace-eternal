//! The mode builder and arena graphics editor windows sit over the
//! game (the map flies beside it), with clickable lines and lists that the
//! mouse wheel scrolls.

use super::graphics::{is_digit_sheet, Assignment, Browser};
use super::{ModeBuilder, Workspace, NO_BASES};
use crate::ui::{fit_text, wrap_text, BitmapFont, TextColour};
use macroquad::prelude::*;
use std::time::Instant;

/// What a click on the window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// An arena pack in the graphics editor's list (owner, 2026-12-16).
    Pack(usize),
    Kind(usize),
    SetFolder(usize),
    /// A settings file (index in `sets`).
    Set(usize),
    Folder(usize),
    Map(usize),
    PreviewYes,
    PreviewNo,
    EditGraphics,
    GraphicsFolder(usize),
    GraphicsFile(usize),
    AssignGraphic(Assignment),
    ClearAssignment(Assignment),
    ClearAllGraphics,
    ConfirmClearGraphics,
    CancelClearGraphics,
    CloseGraphics,
    Save,
    Exit,
    /// Back to the three columns.
    Back,
    Yes,
    No,
    /// "Save assignments and return to main Arena Extended graphics editor
    /// window?" answered (owner, 2026-12-15).
    SaveGraphicsYes,
    SaveGraphicsNo,
    /// "Overwrite the current saved version?" answered.
    OverwriteYes,
    OverwriteNo,
    /// Bots section: a team's size up or down.
    BotSize(u16, i8),
    BotSkill,
    BotShip(usize),
    BotTeam(usize),
    BotRole(usize),
    AddBots,
    RemoveBots,
    /// Team versus: a start spot to look at (pair, side); a rule down or up;
    /// what it does; the rules of a saved mode.
    Spot(usize, usize),
    Rule(usize, bool),
    RuleHelp(usize),
    RulesFrom,
}

/// What the window asks of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    /// Back to the hangar.
    Exit,
}

const X: f32 = 8.0;
const Y: f32 = 70.0;
/// The panel beside the map, and the three columns' width.
const W: f32 = 330.0;
const COL: f32 = 240.0;
const PAD: f32 = 8.0;
const SECTION_GAP: f32 = 20.0;
const EXIT_GAP: f32 = 6.0;
const LEAVE_PROMPT: &str = "Leave without saving this mode?";
const LEAVE_GRAPHICS_PROMPT: &str = "Leave without saving these assignments?";

/// The question under [ Clear All Assignments ] (owner, 2026-12-15).
pub const SAVE_GRAPHICS_PROMPT: &str =
    "Save assignments and return to main Arena Extended graphics editor window?";

/// What Exit asks in this window.
fn leave_prompt(b: &ModeBuilder) -> &'static str {
    if b.workspace == Workspace::ArenaGraphicsEditor {
        LEAVE_GRAPHICS_PROMPT
    } else {
        LEAVE_PROMPT
    }
}

/// What Save mode says when the name is taken (owner, 2026-12-15), above
/// its [ Yes ] [ No ].
pub fn overwrite_lines(name: &str) -> [String; 2] {
    [
        format!("A mode called \"{name}\" already exists."),
        "Overwrite the current saved version? (this will update all arena packs that contain this game mode)".into(),
    ]
}
const SCAN_STEP: f32 = look::widgets::BAR_STEP;

/// The window's lines: (x, y, text, colour, click).
pub(super) struct Line(
    pub(super) f32,
    pub(super) f32,
    pub(super) String,
    pub(super) TextColour,
    pub(super) Option<Click>,
);

struct ScanBar {
    y: f32,
    blocks: usize,
    done: f32,
}

struct PickerRules {
    top: f32,
    split: f32,
    map_bottom: f32,
    footer: f32,
}

pub(super) struct Layout {
    pub(super) lines: Vec<Line>,
    width: f32,
    bottom: f32,
    rules: Option<PickerRules>,
    scan_bar: Option<ScanBar>,
    /// The picture preview's box: x, y, width, height.
    graphic_preview: Option<(f32, f32, f32, f32)>,
    column_width: f32,
    lists: [(f32, f32, usize); 7],
    result_rows: usize,
    /// The Bots section's rows: x, top and rows shown.
    pub(super) bot_list: (f32, f32, usize),
}

impl Layout {
    fn hit(&self, (mx, my): (f32, f32)) -> Option<Click> {
        self.lines.iter().find_map(|Line(x, y, text, _, click)| {
            let w = BitmapFont::width(text);
            ((*x..*x + w).contains(&mx) && (*y..*y + BitmapFont::H).contains(&my))
                .then_some(*click)
                .flatten()
        })
    }
}

/// A clickable list of `rows` (text, chosen, click), scrolled by `scroll`
/// and showing `shown` rows from `y`, at column `x`.
fn list(
    out: &mut Vec<Line>,
    x: f32,
    y: f32,
    rows: Vec<(String, bool, Click)>,
    scroll: usize,
    shown: usize,
    column_width: f32,
) {
    let scroll = scroll.min(rows.len().saturating_sub(shown));
    for (n, (t, on, c)) in rows.into_iter().skip(scroll).take(shown).enumerate() {
        let colour = if on {
            TextColour::Green
        } else {
            TextColour::Blue
        };
        let label = format!("  {t}");
        out.push(Line(
            x,
            y + n as f32 * BitmapFont::H,
            fit_text(&label, column_width - PAD).into(),
            colour,
            Some(c),
        ));
    }
}

/// What was found on the map for Killer Wasp.
fn wasp_rows(w: &modes::wasp::scan::Scan) -> Vec<(String, TextColour)> {
    let mut rows = Vec::new();
    if let Some(l) = &w.layout {
        rows.push((
            "Everything Killer Wasp needs is here:".into(),
            TextColour::Green,
        ));
        let pods: u32 = l.fields.iter().filter_map(|f| f.pods).sum();
        for text in [
            format!("  Freighter track: {} tiles long", l.track.tiles.len()),
            format!(
                "  Cargo bays: {} orange, {} blue",
                l.bays[0].len(),
                l.bays[1].len()
            ),
            if pods > 0 {
                format!("  Cargo fields: {} ({pods} pods asked for)", l.fields.len())
            } else {
                format!("  Cargo fields: {}", l.fields.len())
            },
        ] {
            rows.push((text, TextColour::White));
        }
        for s in &l.stations {
            let [(a, _), (b, _)] = &s.sides;
            rows.push((
                format!("  Station {}: {} / {}", s.number, a.name(), b.name()),
                TextColour::White,
            ));
        }
    } else {
        rows.push((
            "This map isn't ready for Killer Wasp yet:".into(),
            TextColour::Red,
        ));
    }
    rows.extend(w.problems.iter().map(|p| (p.clone(), TextColour::Red)));
    rows.extend(w.warnings.iter().map(|p| (p.clone(), TextColour::Yellow)));
    rows
}

/// The Bots section shows: the Game mode builder flying a scanned map that
/// is ready for its mode.
fn bots_section(b: &ModeBuilder) -> bool {
    b.workspace == Workspace::GameModeBuilder
        && if b.is_killer_wasp() {
            b.wasp.is_some() && b.not_ready().is_none()
        } else {
            b.is_base_duel() && b.scan.as_ref().is_some_and(|s| !s.bases.is_empty())
        }
}

/// The Bots section's lines from `y`; returns where its rows sit.
fn bot_lines(b: &ModeBuilder, out: &mut Vec<Line>, y: &mut f32) -> (f32, f32, usize) {
    use super::bots::SHOWN_ROWS;
    let h = BitmapFont::H;
    let x = X + PAD;
    out.push(Line(x, *y, "Bots".into(), TextColour::White, None));
    *y += h;
    for team in 0..2u16 {
        let name = match (b.bots.wasp, team) {
            (false, _) => format!("Team {team}"),
            (true, 0) => "Orange".into(),
            (true, _) => "Blue".into(),
        };
        let label = if b.bots.owner == Some(team) {
            format!("{name}: You +")
        } else {
            format!("{name}:")
        };
        let mut cx = x + BitmapFont::width(&label) + BitmapFont::W;
        out.push(Line(x, *y, label, TextColour::White, None));
        out.push(Line(
            cx,
            *y,
            "<".into(),
            TextColour::Yellow,
            Some(Click::BotSize(team, -1)),
        ));
        cx += 2.0 * BitmapFont::W;
        let n = b.bots.sizes[team as usize].to_string();
        out.push(Line(cx, *y, n, TextColour::Green, None));
        cx += 2.0 * BitmapFont::W;
        out.push(Line(
            cx,
            *y,
            ">".into(),
            TextColour::Yellow,
            Some(Click::BotSize(team, 1)),
        ));
        *y += h;
    }
    out.push(Line(
        x,
        *y,
        format!("Skill: < {} >", b.bots.skill.name()),
        TextColour::Yellow,
        Some(Click::BotSkill),
    ));
    *y += h;
    let (ship_x, team_x, role_x) = (
        x + 9.0 * BitmapFont::W,
        x + 20.0 * BitmapFont::W,
        x + 25.0 * BitmapFont::W,
    );
    out.push(Line(x, *y, "Name".into(), TextColour::White, None));
    // (Killer Wasp gives out ships and roles itself.)
    let wasp = b.bots.wasp;
    let team_x = if wasp { ship_x } else { team_x };
    out.push(Line(team_x, *y, "Team".into(), TextColour::White, None));
    if !wasp {
        out.push(Line(ship_x, *y, "Ship".into(), TextColour::White, None));
        out.push(Line(role_x, *y, "Role".into(), TextColour::White, None));
    }
    *y += h;
    let shown = SHOWN_ROWS;
    let top = *y;
    let scroll = b.bots.scroll.min(b.bots.rows.len().saturating_sub(shown));
    for (i, r) in b.bots.rows.iter().enumerate().skip(scroll).take(shown) {
        out.push(Line(
            x,
            *y,
            fit_text(&r.name, 8.0 * BitmapFont::W).into(),
            TextColour::Blue,
            None,
        ));
        if wasp {
            out.push(Line(
                team_x,
                *y,
                modes::wasp::game::TEAMS[r.team as usize % 2].into(),
                TextColour::Yellow,
                Some(Click::BotTeam(i)),
            ));
            *y += h;
            continue;
        }
        out.push(Line(
            ship_x,
            *y,
            format!("{:?}", r.ship),
            TextColour::Yellow,
            Some(Click::BotShip(i)),
        ));
        out.push(Line(
            team_x,
            *y,
            r.team.to_string(),
            TextColour::Yellow,
            Some(Click::BotTeam(i)),
        ));
        let role = if r.anchor { "Anchor" } else { "Rusher" };
        out.push(Line(
            role_x,
            *y,
            role.into(),
            TextColour::Yellow,
            Some(Click::BotRole(i)),
        ));
        *y += h;
    }
    *y = top + shown as f32 * h;
    if wasp {
        out.push(Line(
            x,
            *y,
            "Add bots, then type .startkw".into(),
            TextColour::Green,
            None,
        ));
        *y += h;
    }
    out.push(Line(
        x,
        *y,
        "[ Add bots ]".into(),
        TextColour::Yellow,
        Some(Click::AddBots),
    ));
    out.push(Line(
        x + 14.0 * BitmapFont::W,
        *y,
        "[ Remove bots ]".into(),
        if b.bots_in_play {
            TextColour::Yellow
        } else {
            TextColour::Blue
        },
        Some(Click::RemoveBots),
    ));
    *y += h + 4.0;
    (x, top, shown)
}

/// The window's lines now, top to bottom, and where the lists sit (y and
/// row count, `ModeBuilder::scroll` order) for the wheel.
pub(super) fn layout(b: &ModeBuilder, ui_width: f32, ui_height: f32) -> Layout {
    layout_at(b, ui_width, ui_height, Instant::now(), false)
}

fn layout_at(
    b: &ModeBuilder,
    ui_width: f32,
    ui_height: f32,
    now: Instant,
    cursor_on: bool,
) -> Layout {
    if let Some(browser) = &b.graphics {
        return graphics_layout(b, browser, ui_width, ui_height);
    }
    if b.workspace == Workspace::ArenaGraphicsEditor && b.choosing {
        return pack_list_layout(b, ui_width, ui_height);
    }
    let h = BitmapFont::H;
    let mut out = Vec::new();
    let mut lists = [(0.0, 0.0, 0); 7];
    let mut result_rows = 0;
    let mut picker_sections = None;
    let mut scan_bar = None;
    let mut bot_list = (0.0, 0.0, 0);
    let progress = b.scan_progress(now);
    let available = (ui_width - X - PAD).max(0.0).floor();
    let col = ((available - 2.0 * PAD) / 3.0).floor().clamp(0.0, COL);
    let columns = BitmapFont::columns(available - 2.0 * PAD);
    let preview_prompt = if b.choosing
        && b.scan.is_some()
        && progress.is_none()
        && !b.preview_declined
        && !b.leaving
        && !((b.is_killer_wasp() || b.is_team_versus()) && b.not_ready().is_some())
    {
        b.chosen().map(|map| {
            wrap_text(
                &format!(
                    "Enter arena ({}) to test game mode functionality?",
                    map.name
                ),
                columns,
            )
        })
    } else {
        None
    };
    let prompt_rows = preview_prompt.as_ref().map_or(0, |rows| rows.len() + 1);
    let status = b.status.as_ref().map(|s| wrap_text(s, columns));
    let status_height = status
        .as_ref()
        .map_or(0.0, |rows| rows.len() as f32 * h + 4.0);
    let leave_height = if b.leaving {
        (wrap_text(leave_prompt(b), columns).len() + 1) as f32 * h + 4.0
    } else {
        0.0
    };
    let picker_trailing =
        status_height + leave_height + prompt_rows as f32 * h + 4.0 + EXIT_GAP + h + PAD;
    let mut width = if b.choosing { col * 3.0 + 2.0 * PAD } else { W };
    let top = Y + 6.0;
    out.push(Line(
        X + 8.0,
        top,
        b.workspace.title().into(),
        TextColour::Yellow,
        None,
    ));
    let mut y = top + h + 4.0;
    if b.choosing {
        // Give the upper section about a third of the height. Reserve room
        // below the maps for the scan and preview question.
        let rows = ((ui_height - Y - 86.0 - 2.0 * SECTION_GAP) / h) as usize;
        let scan_height = if progress.is_some() {
            2.0 * h
        } else if b.scan.is_some() {
            2.0 * h + 4.0
        } else {
            0.0
        };
        let list_room = ui_height - y - 2.0 * (h + SECTION_GAP) - scan_height - picker_trailing;
        let list_rows = rows
            .saturating_sub((rows / 4).max(3))
            .min((list_room / h) as usize);
        let settings_rows = rows
            .div_ceil(3)
            .clamp(1, list_rows.saturating_sub(1).max(1));
        let map_rows = list_rows.saturating_sub(settings_rows).max(1);
        let (c0, c1, c2) = (X + PAD, X + PAD + col, X + PAD + col * 2.0);
        let heading = |out: &mut Vec<Line>, x, y, label: &str| {
            out.push(Line(
                x,
                y,
                fit_text(label, col - PAD).into(),
                TextColour::White,
                None,
            ));
        };
        let top = y;
        heading(&mut out, c0, y, "Game modes:");
        heading(&mut out, c1, y, "Settings folders:");
        heading(&mut out, c2, y, "Settings files:");
        y += h;

        let kinds = b
            .mode_names()
            .enumerate()
            .map(|(i, k)| (k.to_string(), b.mode_picked && i == b.kind, Click::Kind(i)))
            .collect();
        lists[5] = (c0, y, settings_rows);
        list(&mut out, c0, y, kinds, b.scroll[5], settings_rows, col);
        let set_folders = b
            .set_folders()
            .into_iter()
            .enumerate()
            .map(|(i, f)| {
                (
                    f,
                    b.set_folder_open && i == b.set_folder,
                    Click::SetFolder(i),
                )
            })
            .collect();
        lists[3] = (c1, y, settings_rows);
        list(
            &mut out,
            c1,
            y,
            set_folders,
            b.scroll[3],
            settings_rows,
            col,
        );
        let sets = b
            .sets_in_folder()
            .into_iter()
            .map(|i| (b.sets[i].name.clone(), b.set == Some(i), Click::Set(i)))
            .collect();
        lists[4] = (c2, y, settings_rows);
        list(&mut out, c2, y, sets, b.scroll[4], settings_rows, col);

        y += settings_rows as f32 * h;
        let split = y + SECTION_GAP / 2.0;
        y += SECTION_GAP;
        heading(&mut out, c1, y, "Map folders:");
        heading(&mut out, c2, y, "Maps:");
        y += h;

        let map_folders = b
            .folders
            .iter()
            .enumerate()
            .map(|(i, f)| {
                (
                    f.name.clone(),
                    b.map_folder_open && i == b.folder,
                    Click::Folder(i),
                )
            })
            .collect();
        lists[0] = (c1, y, map_rows);
        list(&mut out, c1, y, map_folders, b.scroll[0], map_rows, col);
        let maps = b
            .maps_in_folder()
            .iter()
            .enumerate()
            .map(|(i, m)| (m.name.clone(), b.map == Some(i), Click::Map(i)))
            .collect();
        lists[1] = (c2, y, map_rows);
        list(&mut out, c2, y, maps, b.scroll[1], map_rows, col);
        y += map_rows as f32 * h;
        picker_sections = Some((top, split, y + SECTION_GAP / 2.0));
        y += SECTION_GAP;
    }
    let put = |out: &mut Vec<Line>, y: &mut f32, t: String, c| {
        for text in wrap_text(&t, columns) {
            out.push(Line(X + PAD, *y, text, c, None));
            *y += h;
        }
    };
    if let Some(progress) = progress {
        put(
            &mut out,
            &mut y,
            if b.is_base_duel() {
                "Scanning Base Duel regions..."
            } else if b.is_killer_wasp() {
                "Scanning map regions for Killer Wasp..."
            } else if b.is_team_versus() {
                "Looking for places where the teams can start..."
            } else {
                "Scanning game mode..."
            }
            .into(),
            TextColour::White,
        );
        let blocks = (((available.min(width) - 2.0 * PAD + 2.0) / SCAN_STEP) as usize).min(30);
        scan_bar = Some(ScanBar {
            y,
            blocks,
            done: progress,
        });
        y += h;
    } else if let Some(scan) = &b.scan {
        if let (false, Some(m), Some(set)) =
            (b.choosing, b.chosen(), b.set.and_then(|i| b.sets.get(i)))
        {
            put(
                &mut out,
                &mut y,
                format!("Map: {}", m.name),
                TextColour::White,
            );
            put(
                &mut out,
                &mut y,
                format!("Settings: {}/{}", set.folder, set.name),
                TextColour::White,
            );
            y += 4.0;
        }
        let mut rows: Vec<(String, TextColour)> = Vec::new();
        if let Some(w) = &b.wasp {
            rows.extend(wasp_rows(w));
        } else if b.is_team_versus() {
            // (While flying they are listed to click on.)
            if b.choosing || b.not_ready().is_some() {
                rows.extend(super::versus::rows(b));
            }
        } else if !b.is_base_duel() {
            rows.push(("Game mode loaded.".into(), TextColour::White));
        } else if scan.bases.is_empty() {
            rows.push((NO_BASES.into(), TextColour::Red));
        } else {
            rows.push((
                format!("{} bases found:", scan.bases.len()),
                TextColour::Green,
            ));
            let numbers: Vec<String> = scan.bases.iter().map(|b| b.number.to_string()).collect();
            for chunk in numbers.chunks(12) {
                rows.push((format!("  {}", chunk.join(" ")), TextColour::White));
            }
        }
        for w in &scan.warnings {
            rows.push((w.clone(), TextColour::Yellow));
        }
        let rows: Vec<_> = rows
            .into_iter()
            .flat_map(|(text, colour)| {
                wrap_text(&text, columns)
                    .into_iter()
                    .map(move |text| (text, colour))
            })
            .collect();
        result_rows = rows.len();
        let trailing = if b.choosing {
            picker_trailing + 4.0
        } else {
            status_height + 5.0 * h
        };
        let room = ((ui_height - y - trailing) / h) as usize;
        let shown = room.max(1).min(result_rows);
        lists[2] = (X, y, shown);
        let scroll = b.scroll[2].min(result_rows.saturating_sub(shown));
        for (text, _) in &rows {
            width = width.max(2.0 * PAD + BitmapFont::width(text));
        }
        for (text, colour) in rows.into_iter().skip(scroll).take(shown) {
            out.push(Line(X + PAD, y, text, colour, None));
            y += h;
        }
        y += 4.0;
    }
    if let Some(prompt) = preview_prompt {
        for text in prompt {
            out.push(Line(X + PAD, y, text, TextColour::White, None));
            y += h;
        }
        out.push(Line(
            X + PAD,
            y,
            "[ Yes ]".into(),
            TextColour::Yellow,
            Some(Click::PreviewYes),
        ));
        out.push(Line(
            X + 80.0,
            y,
            "[ No ]".into(),
            TextColour::Yellow,
            Some(Click::PreviewNo),
        ));
        y += h;
    }
    if !b.choosing || b.leaving {
        y += 4.0;
        if let Some(name) = &b.overwrite {
            let [taken, question] = overwrite_lines(name);
            put(&mut out, &mut y, taken, TextColour::White);
            put(&mut out, &mut y, question, TextColour::White);
            out.push(Line(
                X + 8.0,
                y,
                "[ Yes ]".into(),
                TextColour::Yellow,
                Some(Click::OverwriteYes),
            ));
            out.push(Line(
                X + 80.0,
                y,
                "[ No ]".into(),
                TextColour::Yellow,
                Some(Click::OverwriteNo),
            ));
            y += h;
        } else if let Some(name) = &b.naming {
            put(&mut out, &mut y, "Save mode as:".into(), TextColour::White);
            let cursor = if cursor_on { "_" } else { "" };
            put(
                &mut out,
                &mut y,
                format!("{name}{cursor}"),
                TextColour::Yellow,
            );
            put(
                &mut out,
                &mut y,
                "Enter saves, Esc cancels.".into(),
                TextColour::White,
            );
        } else if b.leaving {
            put(&mut out, &mut y, leave_prompt(b).into(), TextColour::White);
            out.push(Line(
                X + 8.0,
                y,
                "[ Yes ]".into(),
                TextColour::Yellow,
                Some(Click::Yes),
            ));
            out.push(Line(
                X + 80.0,
                y,
                "[ No ]".into(),
                TextColour::Yellow,
                Some(Click::No),
            ));
            y += h;
        } else {
            if bots_section(b) {
                bot_list = bot_lines(b, &mut out, &mut y);
            }
            if b.is_team_versus() && b.not_ready().is_none() {
                let end = ui_height - status_height;
                bot_list = super::versus::lines(b, &mut out, X + PAD, &mut y, end, 38);
            }
            let mut back_x = X + PAD;
            {
                let save = if b.not_ready().is_none() {
                    TextColour::Yellow
                } else {
                    TextColour::Blue
                };
                out.push(Line(
                    X + PAD,
                    y,
                    "[ Save mode as... ]".into(),
                    save,
                    Some(Click::Save),
                ));
                if available >= 248.0 {
                    back_x = X + 176.0;
                } else {
                    y += h;
                }
            }
            out.push(Line(
                back_x,
                y,
                "[ Back ]".into(),
                TextColour::Yellow,
                Some(Click::Back),
            ));
            y += h;
            out.push(Line(
                X + 8.0,
                y,
                "[ Exit ]".into(),
                TextColour::Yellow,
                Some(Click::Exit),
            ));
            y += h;
        }
    }
    if let Some(status) = status {
        y += 4.0;
        for text in status {
            out.push(Line(X + PAD, y, text, TextColour::Green, None));
            y += h;
        }
    }
    let rules = picker_sections.map(|(top, split, map_end)| {
        let footer = (y + 4.0).max(ui_height - 16.0 - PAD - h - EXIT_GAP);
        let map_bottom = if progress.is_some() || b.scan.is_some() || b.status.is_some() {
            map_end
        } else {
            footer
        };
        y = footer + EXIT_GAP;
        out.push(Line(
            X + PAD + col * 2.0,
            y,
            "[ Exit ]".into(),
            TextColour::Yellow,
            Some(Click::Exit),
        ));
        y += h;
        PickerRules {
            top,
            split,
            map_bottom,
            footer,
        }
    });
    for Line(x, _, text, _, _) in &mut out {
        text.truncate(fit_text(text, X + available - PAD - *x).len());
        width = width.max(*x - X + BitmapFont::width(text) + PAD);
    }
    let bottom = y + PAD;
    Layout {
        lines: out,
        width: width.min(available),
        bottom,
        rules,
        scan_bar,
        graphic_preview: None,
        column_width: col,
        lists,
        result_rows,
        bot_list,
    }
}

/// Said when there are no arena packs to dress up.
const NO_PACKS: &str = "No arena packs yet: build one in the Arena builder.";
/// The pack list's widest window.
const PACKS_W: f32 = 640.0;

/// The graphics editor's first window (owner, 2026-12-16): the arena
/// packs, each with its game mode, settings file and map under its name;
/// then [ Edit Extended Graphics ] once one is chosen, and Exit. The list
/// is `lists[0]`, scrolled a pack at a time by `scroll[0]`.
fn pack_list_layout(b: &ModeBuilder, ui_width: f32, ui_height: f32) -> Layout {
    let h = BitmapFont::H;
    let width = (ui_width - X - PAD).clamp(0.0, PACKS_W).floor();
    let inner = (width - 2.0 * PAD).max(0.0);
    let columns = BitmapFont::columns(inner);
    let mut out = Vec::new();
    let mut y = Y + 6.0;
    out.push(Line(
        X + 8.0,
        y,
        b.workspace.title().into(),
        TextColour::Yellow,
        None,
    ));
    y += h + 4.0;
    out.push(Line(
        X + PAD,
        y,
        "Arena packs:".into(),
        TextColour::White,
        None,
    ));
    y += h;
    let status = b
        .status
        .as_ref()
        .map(|s| wrap_text(s, columns))
        .unwrap_or_default();
    let edit = b.can_edit_graphics();
    let footer =
        4.0 + status.len() as f32 * h + if edit { h + 4.0 } else { 0.0 } + EXIT_GAP + h + PAD;
    let top = y;
    let shown = (((ui_height - top - footer) / (2.0 * h)).floor().max(1.0)) as usize;
    let scroll = b.scroll[0].min(b.packs.len().saturating_sub(shown));
    if b.packs.is_empty() {
        out.push(Line(X + PAD, y, NO_PACKS.into(), TextColour::Green, None));
        y += h;
    }
    for (i, p) in b.packs.iter().enumerate().skip(scroll).take(shown) {
        let colour = if p.problem.is_some() {
            TextColour::Red
        } else if b.pack == Some(i) {
            TextColour::Yellow
        } else {
            TextColour::Blue
        };
        let name = fit_text(&format!("  {}", p.name), inner).to_owned();
        out.push(Line(X + PAD, y, name, colour, Some(Click::Pack(i))));
        y += h;
        let under = p.problem.as_deref().unwrap_or(&p.detail);
        let under = fit_text(&format!("      {under}"), inner).to_owned();
        out.push(Line(X + PAD, y, under, TextColour::Green, None));
        y += h;
    }
    y += 4.0;
    for text in status {
        out.push(Line(X + PAD, y, text, TextColour::Green, None));
        y += h;
    }
    if edit {
        out.push(Line(
            X + PAD,
            y,
            "[ Edit Extended Graphics ]".into(),
            TextColour::Yellow,
            Some(Click::EditGraphics),
        ));
        y += h + 4.0;
    }
    y += EXIT_GAP;
    out.push(Line(
        X + PAD,
        y,
        "[ Exit ]".into(),
        TextColour::Yellow,
        Some(Click::Exit),
    ));
    y += h;
    let mut lists = [(0.0, 0.0, 0); 7];
    lists[0] = (X + PAD, top, shown.min(b.packs.len()));
    Layout {
        lines: out,
        width,
        bottom: y + PAD,
        rules: None,
        scan_bar: None,
        graphic_preview: None,
        column_width: inner,
        lists,
        result_rows: 0,
        bot_list: (0.0, 0.0, 0),
    }
}

fn graphics_layout(b: &ModeBuilder, browser: &Browser, ui_width: f32, ui_height: f32) -> Layout {
    let h = BitmapFont::H;
    let width = (ui_width - X - PAD).clamp(0.0, 3.0 * COL + 2.0 * PAD);
    let col = (width - 2.0 * PAD).max(0.0) / 2.0;
    let (left, right) = (X + PAD, X + PAD + col);
    let cols = BitmapFont::columns(width - 2.0 * PAD);
    let status = b
        .status
        .as_ref()
        .map(|s| wrap_text(s, cols))
        .unwrap_or_default();
    let assignments = b.graphics_assignments();
    let has_assignments = assignments
        .iter()
        .any(|&slot| b.assigned_graphic(slot).is_some());
    let selected_digits = browser.selected_file().map(is_digit_sheet);
    // The picture at its own size, or as large as the window allows
    // (owner, 2026-12-16).
    let preview_size = browser.preview.as_ref().map(|g| {
        super::graphics::preview_box(
            g.preview_native(),
            (width - 2.0 * PAD, (ui_height * 0.4).max(48.0)),
        )
    });
    let preview_rows = preview_size.map_or(0, |(_, ph)| ((ph + PAD) / h).ceil() as usize);
    let footer_rows = 8 + status.len() + assignments.len() + preview_rows;
    let file_rows = browser.current_folder().map_or(1, |f| f.files.len());
    let shown = (((ui_height - Y - 2.0 * PAD) / h) as usize)
        .saturating_sub(footer_rows)
        .clamp(1, 12)
        .min(browser.folders.len().max(file_rows).max(1));
    let title_y = Y + PAD;
    let mut lines = vec![
        Line(
            left,
            title_y,
            b.workspace.title().into(),
            TextColour::Yellow,
            None,
        ),
        Line(left, title_y + h, "Folders".into(), TextColour::White, None),
        Line(
            right,
            title_y + h,
            "PNG files".into(),
            TextColour::White,
            None,
        ),
    ];
    let top = title_y + 2.0 * h;
    list(
        &mut lines,
        left,
        top,
        browser
            .folders
            .iter()
            .enumerate()
            .map(|(index, f)| {
                (
                    f.name.clone(),
                    browser.folder == Some(index),
                    Click::GraphicsFolder(index),
                )
            })
            .collect(),
        browser.scroll[0],
        shown,
        col,
    );
    if let Some(folder) = browser.current_folder() {
        list(
            &mut lines,
            right,
            top,
            folder
                .files
                .iter()
                .enumerate()
                .map(|(index, file)| {
                    (
                        file.clone(),
                        browser.file == Some(index),
                        Click::GraphicsFile(index),
                    )
                })
                .collect(),
            browser.scroll[1],
            shown,
            col,
        );
        if folder.files.is_empty() {
            lines.push(Line(
                right,
                top,
                "No PNG files.".into(),
                TextColour::White,
                None,
            ));
        }
    }
    let mut y = top + shown as f32 * h + PAD;
    let graphic_preview = preview_size.map(|(pw, ph)| {
        let at = (left, y, pw, ph);
        y += ph + PAD;
        at
    });
    let text_width = width - 2.0 * PAD;
    let help = if b.scan.is_none() {
        "Choose an arena map to assign graphics."
    } else if b.is_base_duel() && b.warp_in_tiles.is_empty() {
        "Choose a map with Base Duel warp-in points to assign graphics."
    } else if browser.folders.is_empty() {
        "Add a subfolder and PNG under extended graphics."
    } else {
        "Digital timers use .digits.png sheets."
    };
    for line in wrap_text(help, cols) {
        lines.push(Line(left, y, line, TextColour::White, None));
        y += h;
    }
    lines.push(Line(
        left,
        y,
        format!("{} assignments", b.mode_name()),
        TextColour::White,
        None,
    ));
    y += h;
    for &slot in assignments {
        let compatible = Some(slot.uses_digits()) == selected_digits;
        let available = compatible && b.assignment_available(slot) && browser.preview.is_some();
        let assigned = b.assigned_graphic(slot);
        let label = if compatible {
            format!("[Assign] {}", slot.label())
        } else {
            format!(
                "{} ({})",
                slot.label(),
                if slot.uses_digits() {
                    "digit sheet"
                } else {
                    "image"
                }
            )
        };
        let first_width = if assigned.is_some() {
            (text_width - 64.0).clamp(0.0, 272.0)
        } else {
            text_width
        };
        lines.push(Line(
            left,
            y,
            fit_text(&label, first_width).into(),
            if available {
                TextColour::Yellow
            } else {
                TextColour::Blue
            },
            available.then_some(Click::AssignGraphic(slot)),
        ));
        if let Some(asset) = assigned {
            let label = format!("[Clear] {}", asset.name());
            lines.push(Line(
                left + first_width,
                y,
                fit_text(&label, text_width - first_width).into(),
                TextColour::Green,
                Some(Click::ClearAssignment(slot)),
            ));
        }
        y += h;
    }
    if b.leaving {
        for row in wrap_text(leave_prompt(b), cols) {
            lines.push(Line(left, y, row, TextColour::White, None));
            y += h;
        }
        lines.push(Line(
            left,
            y,
            "[ Yes ]".into(),
            TextColour::Yellow,
            Some(Click::Yes),
        ));
        lines.push(Line(
            left + 72.0,
            y,
            "[ No ]".into(),
            TextColour::Yellow,
            Some(Click::No),
        ));
    } else if browser.confirm_clear {
        lines.push(Line(
            left,
            y,
            "Clear all assignments for this arena?".into(),
            TextColour::White,
            None,
        ));
        y += h;
        lines.push(Line(
            left,
            y,
            "[ Yes, clear all ]".into(),
            TextColour::Yellow,
            Some(Click::ConfirmClearGraphics),
        ));
        lines.push(Line(
            left + 160.0,
            y,
            "[ Cancel ]".into(),
            TextColour::Yellow,
            Some(Click::CancelClearGraphics),
        ));
    } else if !b.choosing {
        // Flying the test arena (owner, 2026-12-15): Clear All first, the
        // save question below it.
        lines.push(Line(
            left,
            y,
            "[ Clear All Assignments ]".into(),
            if has_assignments {
                TextColour::Yellow
            } else {
                TextColour::Blue
            },
            has_assignments.then_some(Click::ClearAllGraphics),
        ));
        y += h;
        for row in wrap_text(SAVE_GRAPHICS_PROMPT, cols) {
            lines.push(Line(left, y, row, TextColour::White, None));
            y += h;
        }
        lines.push(Line(
            left,
            y,
            "[ Yes ]".into(),
            TextColour::Yellow,
            Some(Click::SaveGraphicsYes),
        ));
        lines.push(Line(
            left + 72.0,
            y,
            "[ No ]".into(),
            TextColour::Yellow,
            Some(Click::SaveGraphicsNo),
        ));
    } else {
        lines.push(Line(
            left,
            y,
            "[ Back ]".into(),
            TextColour::Yellow,
            Some(Click::CloseGraphics),
        ));
        if has_assignments {
            lines.push(Line(
                left + 80.0,
                y,
                "[ Clear All Assignments ]".into(),
                TextColour::Yellow,
                Some(Click::ClearAllGraphics),
            ));
        }
    }
    y += h;
    for line in status {
        lines.push(Line(left, y, line, TextColour::Red, None));
        y += h;
    }
    Layout {
        lines,
        width,
        bottom: y + PAD,
        rules: None,
        scan_bar: None,
        graphic_preview,
        column_width: col,
        lists: [
            (left, top, shown),
            (right, top, shown),
            (0.0, 0.0, 0),
            (0.0, 0.0, 0),
            (0.0, 0.0, 0),
            (0.0, 0.0, 0),
            (0.0, 0.0, 0),
        ],
        result_rows: 0,
        bot_list: (0.0, 0.0, 0),
    }
}

/// Draw the window.
pub fn draw(b: &ModeBuilder, font: &BitmapFont) {
    let layout = layout_at(
        b,
        crate::view::ui_w(),
        room(crate::view::ui_h()),
        Instant::now(),
        crate::ui::cursor_on(),
    );
    let w = layout.width;
    draw_rectangle(X, Y, w, layout.bottom - Y, Color::new(0.0, 0.0, 0.0, 0.85));
    draw_rectangle_lines(
        X,
        Y,
        w,
        layout.bottom - Y,
        1.0,
        Color::new(0.3, 0.6, 0.3, 1.0),
    );
    if let Some(rules) = &layout.rules {
        let gray = Color::from_rgba(132, 132, 132, 255);
        for y in [rules.split, rules.footer] {
            draw_rectangle(X + PAD, y, (w - 2.0 * PAD).max(0.0), 1.0, gray);
        }
        if layout.column_width >= PAD {
            for column in [1.0, 2.0] {
                let x = X + PAD + column * layout.column_width - PAD / 2.0;
                draw_rectangle(x, rules.top, 1.0, rules.split - rules.top, gray);
                draw_rectangle(
                    x,
                    rules.split + 1.0,
                    1.0,
                    rules.map_bottom - rules.split - 1.0,
                    gray,
                );
            }
        }
    }
    if let Some(bar) = &layout.scan_bar {
        look::widgets::progress_bar(X + PAD, bar.y + 2.0, bar.blocks, bar.done);
    }
    if let (Some((x, y, pw, ph)), Some(browser)) = (layout.graphic_preview, &b.graphics) {
        if let Some(graphic) = &browser.preview {
            let seconds = browser
                .countdown_preview
                .map_or(10 - get_time() as u32 % 10, |(total, start)| {
                    total - (start.elapsed().as_secs() % u64::from(total)) as u32
                });
            graphic.draw_preview(x, y, (pw, ph), seconds);
        }
    }
    if let Some(i) = hovered_line(&layout, crate::view::ui_mouse()) {
        let Line(x, y, t, _, _) = &layout.lines[i];
        draw_rectangle(
            x - 2.0,
            y - 1.0,
            BitmapFont::width(t) + 4.0,
            BitmapFont::H + 1.0,
            Color::from_rgba(24, 57, 16, 255),
        );
    }
    for Line(x, y, t, c, _) in &layout.lines {
        font.draw(t, *x, *y, *c);
    }
}

/// Whether the window may take the mouse this frame: only in the game,
/// with no Settings screen, menu bar or other window (stats, details) open
/// over it.
pub fn takes_mouse(playing: bool, settings_open: bool, menu_open: bool, window_over: bool) -> bool {
    playing && !settings_open && !menu_open && !window_over
}

/// The height the window may use: it ends above the menu bar (owner,
/// 2026-12-15).
pub fn room(ui_height: f32) -> f32 {
    crate::ui::bar_top(ui_height) - 4.0
}

/// The click at `(mx, my)`, if any.
pub fn hit(b: &ModeBuilder, mouse: (f32, f32)) -> Option<Click> {
    layout(b, crate::view::ui_w(), room(crate::view::ui_h())).hit(mouse)
}

/// Scroll the list under the mouse by `rows`.
pub fn wheel(b: &mut ModeBuilder, mouse: (f32, f32), rows: i32) {
    let layout = layout(b, crate::view::ui_w(), room(crate::view::ui_h()));
    wheel_at(b, &layout, mouse, rows);
}

/// [`wheel`] with the window laid out as `layout`.
fn wheel_at(b: &mut ModeBuilder, layout: &Layout, (mx, my): (f32, f32), rows: i32) {
    let (bx, btop, bshown) = layout.bot_list;
    if bshown > 0
        && (bx..bx + W).contains(&mx)
        && (btop..btop + bshown as f32 * BitmapFont::H).contains(&my)
    {
        if b.is_team_versus() {
            return super::versus::wheel(b, bshown, rows);
        }
        let max = b.bots.rows.len().saturating_sub(bshown);
        let s = &mut b.bots.scroll;
        *s = (*s).min(max).saturating_add_signed(rows as isize).min(max);
        return;
    }
    if let Some(browser) = &mut b.graphics {
        let counts = [
            browser.folders.len(),
            browser.current_folder().map_or(0, |f| f.files.len()),
        ];
        for (i, &(x, top, n)) in layout.lists[..2].iter().enumerate() {
            if (x..x + layout.column_width).contains(&mx)
                && (top..top + n as f32 * BitmapFont::H).contains(&my)
            {
                let max = counts[i].saturating_sub(n);
                browser.scroll[i] = browser.scroll[i]
                    .min(max)
                    .saturating_add_signed(rows as isize)
                    .min(max);
            }
        }
        return;
    }
    if b.workspace == Workspace::ArenaGraphicsEditor && b.choosing {
        // The pack list: two lines a pack.
        let (x, top, n) = layout.lists[0];
        if (x..x + layout.column_width).contains(&mx)
            && (top..top + n as f32 * 2.0 * BitmapFont::H).contains(&my)
        {
            let max = b.packs.len().saturating_sub(n);
            let s = &mut b.scroll[0];
            *s = (*s).min(max).saturating_add_signed(rows as isize).min(max);
        }
        return;
    }
    let lens = [
        b.folders.len(),
        b.maps_in_folder().len(),
        layout.result_rows,
        b.set_folders().len(),
        b.sets_in_folder().len(),
        b.mode_names().count(),
        b.graphics_assignments().len(),
    ];
    for (i, &(x, top, n)) in layout.lists.iter().enumerate() {
        let width = if i == 2 {
            layout.width
        } else {
            layout.column_width
        };
        if n > 0
            && (x..x + width).contains(&mx)
            && (top..top + n as f32 * BitmapFont::H).contains(&my)
        {
            let max = lens[i].saturating_sub(n);
            let s = &mut b.scroll[i];
            *s = (*s).min(max).saturating_add_signed(rows as isize).min(max);
        }
    }
}

/// The clickable line under the mouse at `(mx, my)`, if any (owner,
/// 2026-12-16: it is highlighted, as menus elsewhere in the game are).
fn hovered_line(layout: &Layout, (mx, my): (f32, f32)) -> Option<usize> {
    layout.lines.iter().position(|Line(x, y, text, _, click)| {
        click.is_some()
            && (*x..*x + BitmapFont::width(text)).contains(&mx)
            && (*y..*y + BitmapFont::H).contains(&my)
    })
}

/// Act on a click.
pub fn click(b: &mut ModeBuilder, c: Click) -> Outcome {
    if b.graphics
        .as_ref()
        .is_some_and(|browser| browser.confirm_clear)
    {
        if matches!(c, Click::ConfirmClearGraphics | Click::CancelClearGraphics) {
            if let Some(browser) = &mut b.graphics {
                browser.confirm_clear = false;
            }
            if c == Click::ConfirmClearGraphics {
                b.clear_all_assignments();
            }
        }
        return Outcome::Stay;
    }
    match c {
        Click::Pack(i) => b.choose_pack(i),
        Click::Kind(i) => b.choose_mode(i),
        Click::SetFolder(i) => b.open_set_folder(i),
        Click::Set(i) => b.choose_set(i),
        Click::Back => b.return_to_picker(),
        Click::Folder(i) => b.choose_folder(i),
        Click::Map(i) => b.choose_map(b.folder, i),
        Click::PreviewYes => b.request_preview(),
        Click::PreviewNo => b.preview_declined = true,
        Click::EditGraphics => b.edit_graphics(),
        Click::GraphicsFolder(i) => {
            if let Some(browser) = &mut b.graphics {
                browser.folder = Some(i);
                browser.file = None;
                browser.scroll[1] = 0;
                b.preview_graphic();
            }
        }
        Click::GraphicsFile(i) => {
            if let Some(browser) = &mut b.graphics {
                browser.file = Some(i);
                b.preview_graphic();
            }
        }
        Click::AssignGraphic(assignment) => b.assign_graphic(assignment),
        Click::ClearAssignment(assignment) => b.clear_assignment(assignment),
        Click::ClearAllGraphics => {
            if let Some(browser) = &mut b.graphics {
                browser.confirm_clear = true;
            }
        }
        Click::ConfirmClearGraphics | Click::CancelClearGraphics => {}
        Click::CloseGraphics => b.close_graphics(),
        Click::Save => match b.not_ready() {
            None => b.naming = Some(b.default_name()),
            Some(why) => b.status = Some(why.into()),
        },
        Click::Exit => {
            let unsaved_mode =
                b.workspace == Workspace::GameModeBuilder && b.not_ready().is_none() && !b.saved;
            if unsaved_mode || b.unsaved_graphics() {
                b.leaving = true;
            } else {
                b.remove_bots();
                return Outcome::Exit;
            }
        }
        Click::Yes => {
            b.leaving = false;
            b.leave_ok = true;
            b.remove_bots();
            return Outcome::Exit;
        }
        Click::SaveGraphicsYes => {
            if let Err(e) = b.save_assignments() {
                b.status = Some(e);
            }
        }
        // Back to the pack list, nothing saved (owner, 2026-12-16).
        Click::SaveGraphicsNo => b.back_without_saving(),
        Click::No => b.leaving = false,
        Click::OverwriteYes => {
            if let Some(name) = b.overwrite.take() {
                if let Err(e) = b.save_over(&name) {
                    b.status = Some(e);
                }
            }
        }
        // Back to typing a name.
        Click::OverwriteNo => b.naming = b.overwrite.take(),
        Click::BotSize(team, d) => {
            let n = (b.bots.sizes[team as usize] as i16 + d as i16).clamp(0, 8) as u8;
            b.bots.set_size(team, n);
            b.bots_changed();
        }
        Click::BotSkill => {
            use ::bots::skill::Skill;
            b.bots.skill = match b.bots.skill {
                Skill::Easy => Skill::Normal,
                Skill::Normal => Skill::Hard,
                Skill::Hard => Skill::Easy,
            };
            b.bots_changed();
        }
        Click::BotShip(i) => {
            b.bots.cycle_ship(i);
            b.bots_changed();
        }
        Click::BotTeam(i) => {
            b.bots.cycle_team(i);
            b.bots_changed();
        }
        Click::BotRole(i) => {
            b.bots.set_anchor(i);
            b.bots_changed();
        }
        Click::AddBots => b.add_bots(),
        Click::RemoveBots => b.remove_bots(),
        Click::Spot(pair, side) => b.look_at_spot(pair, side),
        Click::Rule(i, up) => b.step_rule(i, up),
        Click::RuleHelp(i) => super::versus::help(b, i),
        Click::RulesFrom => b.next_saved_rules(),
    }
    Outcome::Stay
}

/// Keys while naming: typed characters, Backspace, Enter (save), Esc.
/// Returns whether the window took the keyboard.
pub fn keys(
    b: &mut ModeBuilder,
    base: &std::path::Path,
    typed: &[char],
    backspaces: u32,
    enter: bool,
    escape: bool,
) -> bool {
    if b.overwrite.is_some() {
        if escape {
            click(b, Click::OverwriteNo);
        } else if enter {
            click(b, Click::OverwriteYes);
        }
        return true;
    }
    let Some(name) = &mut b.naming else {
        if escape && b.leaving {
            b.leaving = false;
            return true;
        }
        if escape && b.graphics.is_some() {
            if b.graphics
                .as_ref()
                .is_some_and(|browser| browser.confirm_clear)
            {
                click(b, Click::CancelClearGraphics);
                return true;
            }
            // While flying the window stays (owner, 2026-12-15); Esc is
            // the menu bar's.
            if !b.choosing {
                return false;
            }
            b.close_graphics();
            return true;
        }
        return false;
    };
    for &c in typed {
        if !c.is_control() && name.chars().count() < 40 {
            name.push(c);
        }
    }
    for _ in 0..backspaces {
        name.pop();
    }
    if escape {
        b.naming = None;
    } else if enter {
        let n = name.trim().to_owned();
        if b.name_taken(&n) {
            // Ask before replacing it (owner, 2026-12-15).
            b.naming = None;
            b.status = None;
            b.overwrite = Some(n);
            return true;
        }
        match b.save(base, &n) {
            Ok(_) => b.naming = None,
            Err(e) => b.status = Some(e),
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack_editor(name: &str, packs: usize) -> ModeBuilder {
        let d = crate::mode_builder::tests::base(name);
        for i in 0..packs {
            crate::mode_builder::tests::write_pack(&d, &format!("Pack{i:02}"), None);
        }
        ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor)
    }

    fn clickable(l: &Layout, click: Click) -> Option<&Line> {
        l.lines.iter().find(|x| x.4 == Some(click))
    }

    #[test]
    fn pack_rows_are_clickable() {
        let mut b = pack_editor("draw-pack-rows", 2);
        let l = layout(&b, 1280.0, 700.0);
        let row = clickable(&l, Click::Pack(1)).expect("the second pack's row");
        assert!(row.2.contains("Pack01"));
        assert_eq!(l.hit((row.0 + 4.0, row.1 + 4.0)), Some(Click::Pack(1)));
        assert!(l
            .lines
            .iter()
            .any(|x| x.2.contains("Standard VIE flag game, pub.conf, svs.lvl")));
        click(&mut b, Click::Pack(1));
        assert_eq!(b.pack, Some(1));
        let l = layout(&b, 1280.0, 700.0);
        assert_eq!(clickable(&l, Click::Pack(1)).unwrap().3, TextColour::Yellow);
    }

    #[test]
    fn edit_graphics_shows_once_a_pack_is_chosen() {
        let mut b = pack_editor("draw-pack-edit", 2);
        assert!(clickable(&layout(&b, 1280.0, 700.0), Click::EditGraphics).is_none());
        click(&mut b, Click::Pack(0));
        let l = layout(&b, 1280.0, 700.0);
        assert_eq!(
            clickable(&l, Click::EditGraphics).unwrap().2,
            "[ Edit Extended Graphics ]"
        );
        assert!(clickable(&l, Click::Exit).is_some());
    }

    #[test]
    fn wheel_scrolls_the_pack_list() {
        let mut b = pack_editor("draw-pack-wheel", 60);
        let l = layout(&b, 1280.0, 700.0);
        let first = clickable(&l, Click::Pack(0)).unwrap();
        let at = (first.0 + 4.0, first.1 + 4.0);
        wheel_at(&mut b, &l, at, 3);
        let l = layout(&b, 1280.0, 700.0);
        assert!(clickable(&l, Click::Pack(0)).is_none(), "scrolled past");
        assert!(clickable(&l, Click::Pack(3)).is_some());
        assert!(clickable(&l, Click::Exit).is_some(), "Exit still shown");
    }

    #[test]
    fn the_graphics_panel_names_the_packs_mode() {
        let mut b = pack_editor("draw-pack-heading", 1);
        click(&mut b, Click::Pack(0));
        click(&mut b, Click::EditGraphics);
        b.take_preview().unwrap();
        let l = layout(&b, 1280.0, 700.0);
        assert!(l
            .lines
            .iter()
            .any(|x| x.2 == "Standard VIE flag game assignments"));
        assert!(!l.lines.iter().any(|x| x.2.contains("Base Duel")));
    }

    #[test]
    fn the_line_under_the_mouse_is_highlighted() {
        // Owner, 2026-12-16: [Assign] (and every clickable line) lights up
        // under the mouse, as menus elsewhere in the game do.
        let mut b = pack_editor("draw-hover", 1);
        click(&mut b, Click::Pack(0));
        click(&mut b, Click::EditGraphics);
        b.take_preview().unwrap();
        let l = layout(&b, 1280.0, 700.0);
        let i = l
            .lines
            .iter()
            .position(|x| x.4 == Some(Click::SaveGraphicsYes))
            .expect("a clickable line");
        let a = &l.lines[i];
        assert_eq!(hovered_line(&l, (a.0 + 4.0, a.1 + 4.0)), Some(i));
        let title = l.lines.iter().position(|x| x.4.is_none()).unwrap();
        let t = &l.lines[title];
        assert_eq!(
            hovered_line(&l, (t.0 + 4.0, t.1 + 4.0)),
            None,
            "not clickable"
        );
        assert_eq!(hovered_line(&l, (5000.0, 5000.0)), None);
    }

    #[test]
    fn no_packs_says_how_to_make_one() {
        let b = pack_editor("draw-pack-none", 0);
        let l = layout(&b, 1280.0, 700.0);
        assert!(l
            .lines
            .iter()
            .any(|x| x.2 == "No arena packs yet: build one in the Arena builder."));
    }

    #[test]
    fn broken_pack_row_is_red() {
        let b = pack_editor("draw-pack-broken", 1);
        let d = b.base.clone();
        let bad = crate::arena_builder::pack::path_for(&d, "Broken");
        std::fs::create_dir_all(bad.parent().unwrap()).unwrap();
        std::fs::write(&bad, b"not a zip").unwrap();
        let b = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        let l = layout(&b, 1280.0, 700.0);
        let i = b.packs.iter().position(|p| p.name == "Broken").unwrap();
        assert_eq!(clickable(&l, Click::Pack(i)).unwrap().3, TextColour::Red);
    }

    /// A window with Base Duel picked (nothing is chosen on opening).
    fn opened(mut b: ModeBuilder) -> ModeBuilder {
        b.choose_mode(0);
        b
    }

    fn builder() -> ModeBuilder {
        opened(ModeBuilder::new(
            &std::env::temp_dir().join("ssr-mb-draw-none"),
            Workspace::GameModeBuilder,
        ))
    }

    fn graphics_editor() -> ModeBuilder {
        opened(ModeBuilder::new(
            &std::env::temp_dir().join("ssr-age-draw-none"),
            Workspace::ArenaGraphicsEditor,
        ))
    }

    #[test]
    fn map_click_shows_results_then_asks_before_entering() {
        let mut b = builder();
        b.choose_folder(b.folder);
        let svs = b.folders[b.folder]
            .maps
            .iter()
            .position(|m| m.name == "svs")
            .unwrap();
        let initial = layout(&b, 1024.0, 768.0);
        let map = initial
            .lines
            .iter()
            .find(|l| l.4 == Some(Click::Map(svs)))
            .unwrap();
        assert_eq!(
            initial.hit((map.0 + 4.0, map.1 + 4.0)),
            Some(Click::Map(svs))
        );
        assert!(!initial.lines.iter().any(|l| l.4 == Some(Click::PreviewYes)));
        assert!(initial.lists[0].2 > 14 && initial.lists[1].2 > 14);

        click(&mut b, Click::Map(svs));
        let started = b.scan_animation_started.unwrap();
        let duration = super::super::SCAN_ANIMATION_TIME;
        let scanning = layout_at(&b, 1024.0, 768.0, started + duration / 2, false);
        let rules = scanning.rules.unwrap();
        let bar = scanning.scan_bar.unwrap();
        assert_eq!(((bar.done * 30.0).round(), bar.blocks), (15.0, 30));
        assert!(map.1 < rules.map_bottom && rules.map_bottom < bar.y && bar.y < rules.footer);
        assert!(!scanning
            .lines
            .iter()
            .any(|l| l.2 == NO_BASES || l.4 == Some(Click::PreviewYes)));
        let finished = started + duration;
        let preview = layout_at(&b, 1024.0, 768.0, finished, false);
        assert!(preview.scan_bar.is_none());
        let narrow = layout_at(&b, 360.0, 340.0, finished, false);
        assert!(narrow.bottom <= 340.0);
        assert!(narrow.lines.iter().any(|l| l.4 == Some(Click::PreviewYes)));
        let result = preview.lines.iter().find(|l| l.2 == NO_BASES).unwrap();
        let prompt = preview
            .lines
            .iter()
            .find(|l| l.2.starts_with("Enter arena (svs)"))
            .unwrap();
        let yes = preview
            .lines
            .iter()
            .find(|l| l.4 == Some(Click::PreviewYes))
            .unwrap();
        assert!(map.1 < result.1 && result.1 < prompt.1 && prompt.1 < yes.1);
        assert_eq!(
            preview.hit((yes.0 + 4.0, yes.1 + 4.0)),
            Some(Click::PreviewYes)
        );
        assert!(b.choosing && b.take_preview().is_none());

        click(&mut b, Click::PreviewNo);
        let declined = layout_at(&b, 1024.0, 768.0, finished, false);
        assert!(declined.lines.iter().any(|l| l.2 == NO_BASES));
        assert!(!declined
            .lines
            .iter()
            .any(|l| l.4 == Some(Click::PreviewYes)));
        assert!(b.choosing && b.take_preview().is_none());
    }

    #[test]
    fn picker_groups_settings_above_maps_and_keeps_exit_in_the_footer() {
        let b = builder();
        for (width, height) in [(1024.0, 768.0), (360.0, 340.0)] {
            let layout = layout(&b, width, height);
            let rules = layout.rules.as_ref().unwrap();
            let heading = |label: &str| {
                let line = layout
                    .lines
                    .iter()
                    .find(|l| l.2.starts_with(label))
                    .unwrap();
                (line.0, line.1)
            };
            let (_, modes_y) = heading("Game modes");
            let (set_folders_x, set_folders_y) = heading("Settings fo");
            let (sets_x, sets_y) = heading("Settings fi");
            let (map_folders_x, map_folders_y) = heading("Map folders");
            let (maps_x, maps_y) = heading("Maps:");
            assert_eq!(modes_y, set_folders_y);
            assert_eq!(modes_y, sets_y);
            assert_eq!(set_folders_x, map_folders_x);
            assert_eq!(sets_x, maps_x);
            assert_eq!(map_folders_y, maps_y);
            assert!(maps_y - Y >= (height - Y) / 3.0);
            assert!(rules.top <= modes_y && modes_y < rules.split && rules.split < maps_y);
            assert_eq!(rules.map_bottom, rules.footer);
            let exit = layout
                .lines
                .iter()
                .find(|l| l.4 == Some(Click::Exit))
                .unwrap();
            assert_eq!(exit.0, maps_x);
            assert!(exit.1 > rules.footer);
            assert_eq!(layout.hit((exit.0 + 4.0, exit.1 + 4.0)), Some(Click::Exit));
            assert!(X + layout.width <= width && layout.bottom <= height);
        }
    }

    /// Flying a scanned Base Duel map (two bases).
    fn flying() -> ModeBuilder {
        let mut b = builder();
        b.choosing = false;
        b.scan = Some(modes::bdscan::Scan {
            bases: vec![
                modes::baseduel::Base {
                    number: 1,
                    prefix: "EG".into(),
                    warp: [(10, 10), (20, 10)],
                },
                modes::baseduel::Base {
                    number: 2,
                    prefix: "EG".into(),
                    warp: [(30, 30), (40, 30)],
                },
            ],
            warnings: vec![],
        });
        b
    }

    fn line<'a>(l: &'a Layout, text: &str) -> Option<&'a Line> {
        l.lines.iter().find(|x| x.2 == text)
    }

    #[test]
    fn panel_shows_bots_section_after_scan() {
        let b = flying();
        let l = layout(&b, 1024.0, 768.0);
        let bots = line(&l, "Bots").expect("a Bots section");
        let add = line(&l, "[ Add bots ]").expect("Add bots");
        let save = line(&l, "[ Save mode as... ]").unwrap();
        assert!(bots.1 < add.1 && add.1 < save.1, "above Save");
        assert_eq!(add.4, Some(Click::AddBots));
        assert!(l.lines.iter().any(|x| x.4 == Some(Click::RemoveBots)));
        assert!(l.lines.iter().any(|x| x.2 == "Team 0: You +"));
        assert!(l.lines.iter().any(|x| x.2 == "Team 1:"));
        assert!(l.lines.iter().any(|x| x.4 == Some(Click::BotSize(1, 1))));
        assert!(l
            .lines
            .iter()
            .any(|x| x.2.starts_with("Alpha") || x.2 == "Alpha"));
        assert!(l.lines.iter().any(|x| x.4 == Some(Click::BotRole(0))));
        assert!(l.bottom <= room(768.0), "ends above the menu bar");
        // Not before a scan, nor in the graphics editor.
        let mut none = builder();
        none.choosing = false;
        assert!(line(&layout(&none, 1024.0, 768.0), "Bots").is_none());
    }

    #[test]
    fn bot_clicks_change_the_teams() {
        let mut b = flying();
        click(&mut b, Click::BotSize(1, 1));
        assert_eq!(b.bots.sizes, [4, 6]);
        click(&mut b, Click::BotSize(0, -1));
        assert_eq!(b.bots.sizes, [3, 6]);
        click(&mut b, Click::BotSkill);
        assert_eq!(b.bots.skill, ::bots::skill::Skill::Hard);
        let ship = b.bots.rows[0].ship;
        click(&mut b, Click::BotShip(0));
        assert_ne!(b.bots.rows[0].ship, ship);
        click(&mut b, Click::BotTeam(0));
        assert_eq!(b.bots.rows[0].team, 1);
    }

    /// Team versus: every rule can be reached with the wheel, and the window
    /// stays on the screen.
    #[test]
    fn team_versus_rules_scroll() {
        let mut b = builder();
        b.choose_mode(2);
        let i = b.folders.iter().position(|f| f.name == "Built-in").unwrap();
        let m = b.folders[i].maps.iter().position(|m| m.name == "svs");
        b.choose_map(i, m.unwrap());
        assert_eq!(b.not_ready(), None, "{:?}", b.versus.starts);
        b.choosing = false;
        for height in [430.0, 760.0, 1000.0] {
            b.versus.scroll = 0;
            let mut seen = std::collections::BTreeSet::new();
            for _ in 0..20 {
                let l = layout(&b, 1000.0, height);
                assert!(l.bottom <= height, "{} of {height}", l.bottom);
                for Line(.., c) in &l.lines {
                    if let Some(Click::Rule(i, true)) = c {
                        seen.insert(*i);
                    }
                }
                let (x, top, shown) = l.bot_list;
                assert!(shown >= 4);
                wheel_at(&mut b, &l, (x + 1.0, top + 1.0), 1);
            }
            assert_eq!(seen.len(), modes::versus_rules::KNOBS.len());
        }
    }

    #[test]
    fn wheel_scrolls_bot_rows() {
        let mut b = flying();
        click(&mut b, Click::BotSize(0, 6));
        click(&mut b, Click::BotSize(1, 5));
        let l = layout(&b, 1024.0, 768.0);
        let (x, top, shown) = l.bot_list;
        assert_eq!(shown, crate::mode_builder::bots::SHOWN_ROWS);
        wheel_at(&mut b, &l, (x + 4.0, top + 2.0), 3);
        assert_eq!(b.bots.scroll, 3);
        wheel_at(&mut b, &l, (x + 4.0, top + 2.0), 30);
        assert_eq!(b.bots.scroll, b.bots.rows.len() - shown, "stops at the end");
    }

    #[test]
    fn click_add_and_remove_bots() {
        let mut b = flying();
        click(&mut b, Click::AddBots);
        match b.take_bot_request() {
            Some(crate::mode_builder::BotRequest::Load(specs)) => assert_eq!(specs.len(), 9),
            other => panic!("{other:?}"),
        }
        // Edits while in play reload them.
        click(&mut b, Click::BotSize(1, 1));
        assert!(matches!(
            b.take_bot_request(),
            Some(crate::mode_builder::BotRequest::Load(s)) if s.len() == 10
        ));
        click(&mut b, Click::RemoveBots);
        assert_eq!(
            b.take_bot_request(),
            Some(crate::mode_builder::BotRequest::Recall)
        );
        click(&mut b, Click::BotSize(1, 1));
        assert_eq!(b.take_bot_request(), None, "not in play: nothing to reload");
    }

    #[test]
    fn owner_changing_team_reloads_only_when_roles_change() {
        let mut b = flying();
        click(&mut b, Click::AddBots);
        b.take_bot_request();
        b.follow_owner(1);
        assert_eq!(b.take_bot_request(), None, "both teams still have 2+ bots");
        b.follow_owner(0);
        click(&mut b, Click::BotSize(0, -3));
        b.take_bot_request();
        b.follow_owner(5);
        assert!(
            matches!(
                b.take_bot_request(),
                Some(crate::mode_builder::BotRequest::Load(_))
            ),
            "team 0's lone bot is a rusher now"
        );
    }

    #[test]
    fn change_and_exit_recall_bots() {
        let mut b = flying();
        click(&mut b, Click::AddBots);
        b.take_bot_request();
        click(&mut b, Click::Back);
        assert_eq!(
            b.take_bot_request(),
            Some(crate::mode_builder::BotRequest::Recall)
        );
        let mut b = flying();
        b.saved = true;
        click(&mut b, Click::AddBots);
        b.take_bot_request();
        assert_eq!(click(&mut b, Click::Exit), Outcome::Exit);
        assert_eq!(
            b.take_bot_request(),
            Some(crate::mode_builder::BotRequest::Recall)
        );
    }

    #[test]
    fn flying_panel_saves_as_and_goes_back() {
        let mut b = builder();
        b.choosing = false;
        let panel = layout(&b, 1024.0, 768.0).lines;
        assert!(panel.iter().any(|l| l.2 == "[ Save mode as... ]"));
        assert!(panel
            .iter()
            .any(|l| l.2 == "[ Back ]" && l.4 == Some(Click::Back)));
        assert_eq!(click(&mut b, Click::Back), Outcome::Stay);
        assert!(b.choosing);
        let cols = layout(&b, 1024.0, 768.0).lines;
        assert!(cols.iter().any(|l| l.2 == "Settings folders:"));
        assert!(cols.iter().any(|l| l.2 == "Map folders:"));
    }

    #[test]
    fn scan_messages_expand_the_border_and_wrap_on_narrow_screens() {
        let mut b = builder();
        b.choose_map(0, 0);
        b.choosing = false;
        b.scan = Some(modes::bdscan::Scan {
            bases: vec![],
            warnings: vec!["é".repeat(60)],
        });
        let wide = layout(&b, 1024.0, 768.0);
        assert!(wide.width > W);
        assert!(wide.lines.iter().any(|line| line.2 == NO_BASES));

        let narrow = layout(&b, 360.0, 340.0);
        assert!(X + narrow.width <= 360.0);
        assert!(narrow.lines.iter().all(|line| {
            line.0 + BitmapFont::width(&line.2) <= X + narrow.width - PAD
                && line.1 + BitmapFont::H + PAD <= 340.0
        }));
        assert!(narrow.result_rows > wide.result_rows);
        assert_eq!(
            narrow
                .lines
                .iter()
                .filter(|line| matches!(line.3, TextColour::Red))
                .map(|line| line.2.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            NO_BASES
        );
        let back = narrow.lines.iter().find(|l| l.2 == "[ Back ]").unwrap();
        assert_eq!(narrow.hit((back.0 + 4.0, back.1 + 4.0)), Some(Click::Back));
        assert_eq!(click(&mut b, Click::Back), Outcome::Stay);
        let finished = b.scan_animation_started.unwrap() + super::super::SCAN_ANIMATION_TIME;
        let main = layout_at(&b, 1024.0, 768.0, finished, false);
        assert!(main.lines.iter().any(|l| l.2 == "Map folders:"));
        assert!(main.lines.iter().any(|l| l.2 == NO_BASES));
    }

    #[test]
    fn other_windows_keep_the_mouse() {
        assert!(takes_mouse(true, false, false, false));
        assert!(!takes_mouse(false, false, false, false), "not in the game");
        assert!(!takes_mouse(true, true, false, false), "Settings open");
        assert!(!takes_mouse(true, false, true, false), "menu bar open");
        assert!(!takes_mouse(true, false, false, true), "a window on top");
    }

    #[test]
    fn the_window_ends_above_the_menu_bar() {
        // Owner, 2026-12-15: in both the Game mode builder and the graphics
        // editor, on any screen size, whatever is showing.
        for (w, h) in [
            (1280.0, 720.0),
            (1024.0, 768.0),
            (1920.0, 1080.0),
            (800.0, 600.0),
        ] {
            let bar = crate::ui::bar_top(h);
            for mut b in [builder(), graphics_editor()] {
                b.choose_folder(0);
                let picking = layout(&b, w, room(h));
                assert!(
                    picking.bottom <= bar - 2.0,
                    "{w}x{h}: {} vs bar {bar}",
                    picking.bottom
                );
                b.choosing = false;
                let flying = layout(&b, w, room(h));
                assert!(flying.bottom <= bar - 2.0, "{w}x{h} flying");
            }
        }
    }

    #[test]
    fn exit_without_saving_asks_first() {
        let mut b = builder();
        b.scan = Some(modes::bdscan::Scan {
            bases: vec![modes::baseduel::Base {
                number: 1,
                prefix: "EG".into(),
                warp: [(1, 1), (2, 2)],
            }],
            warnings: vec![],
        });
        assert_eq!(click(&mut b, Click::Exit), Outcome::Stay);
        assert!(b.leaving);
        assert_eq!(click(&mut b, Click::No), Outcome::Stay);
        assert_eq!(click(&mut b, Click::Exit), Outcome::Stay);
        assert_eq!(click(&mut b, Click::Yes), Outcome::Exit);
        let mut empty = builder();
        assert_eq!(click(&mut empty, Click::Exit), Outcome::Exit);
    }
}
