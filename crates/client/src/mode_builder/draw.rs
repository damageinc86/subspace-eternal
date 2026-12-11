//! The Game mode builder's window: drawn on the left of the screen over the
//! game (the map flies beside it), with clickable lines and lists that the
//! mouse wheel scrolls.

use super::{ModeBuilder, ScanState, KINDS, NO_BASES};
use crate::ui::{BitmapFont, TextColour};
use macroquad::prelude::*;

/// What a click on the window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Kind(usize),
    SetFolder(usize),
    /// A settings file (index in `sets`).
    Set(usize),
    Folder(usize),
    Map(usize),
    Scan,
    Save,
    Exit,
    /// Back to the three columns.
    Change,
    Yes,
    No,
}

/// What the window asks of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    /// Back to the hangar.
    Exit,
}

/// Rows shown in each list: maps folders, maps, results, settings
/// folders, settings files (same order as `ModeBuilder::scroll`).
const ROWS: [usize; 5] = [6, 14, 16, 6, 14];
const X: f32 = 8.0;
const Y: f32 = 70.0;
/// The panel beside the map, and the three columns' width.
const W: f32 = 330.0;
const COL: f32 = 240.0;

/// The window's lines: (x, y, text, colour, click).
struct Line(f32, f32, String, TextColour, Option<Click>);

/// A clickable list of `rows` (text, chosen, click), scrolled by `scroll`
/// and showing `shown` rows from `y`, at column `x`.
fn list(
    out: &mut Vec<Line>,
    x: f32,
    y: f32,
    rows: Vec<(String, bool, Click)>,
    scroll: usize,
    shown: usize,
) {
    for (n, (t, on, c)) in rows.into_iter().skip(scroll).take(shown).enumerate() {
        let colour = if on {
            TextColour::Green
        } else {
            TextColour::Blue
        };
        out.push(Line(
            x,
            y + n as f32 * BitmapFont::H,
            format!("  {t}"),
            colour,
            Some(c),
        ));
    }
}

/// The window's width now.
fn width(b: &ModeBuilder) -> f32 {
    if b.choosing {
        COL * 3.0 + 16.0
    } else {
        W
    }
}

/// The window's lines now, top to bottom, and where the lists sit (y and
/// row count, `ModeBuilder::scroll` order) for the wheel.
fn lines(b: &ModeBuilder, now: f64) -> (Vec<Line>, [(f32, f32, f32); 5]) {
    let h = BitmapFont::H;
    let mut out = Vec::new();
    let mut lists = [(0.0, 0.0, 0.0); 5];
    let top = Y + 6.0;
    out.push(Line(
        X + 8.0,
        top,
        "Game mode builder".into(),
        TextColour::Yellow,
        None,
    ));
    let mut y = top + h + 4.0;
    if b.choosing {
        // Left: game modes. Middle: settings. Right: maps.
        let (c0, c1, c2) = (X + 8.0, X + 8.0 + COL, X + 8.0 + COL * 2.0);
        out.push(Line(c0, y, "Game modes:".into(), TextColour::White, None));
        out.push(Line(
            c1,
            y,
            "Settings folders:".into(),
            TextColour::White,
            None,
        ));
        out.push(Line(c2, y, "Map folders:".into(), TextColour::White, None));
        y += h;
        let kinds = KINDS
            .iter()
            .enumerate()
            .map(|(i, k)| (k.to_string(), i == b.kind, Click::Kind(i)))
            .collect();
        list(&mut out, c0, y, kinds, 0, KINDS.len());
        let set_folders = b
            .set_folders()
            .into_iter()
            .enumerate()
            .map(|(i, f)| (f, i == b.set_folder, Click::SetFolder(i)))
            .collect();
        lists[3] = (c1, y, ROWS[3] as f32);
        list(&mut out, c1, y, set_folders, b.scroll[3], ROWS[3]);
        let map_folders = b
            .folders
            .iter()
            .enumerate()
            .map(|(i, f)| (f.name.clone(), i == b.folder, Click::Folder(i)))
            .collect();
        lists[0] = (c2, y, ROWS[0] as f32);
        list(&mut out, c2, y, map_folders, b.scroll[0], ROWS[0]);
        y += ROWS[0] as f32 * h + 6.0;
        out.push(Line(
            c1,
            y,
            "Settings files:".into(),
            TextColour::White,
            None,
        ));
        out.push(Line(c2, y, "Maps:".into(), TextColour::White, None));
        y += h;
        let sets = b
            .sets_in_folder()
            .into_iter()
            .map(|i| (b.sets[i].name.clone(), b.set == Some(i), Click::Set(i)))
            .collect();
        lists[4] = (c1, y, ROWS[4] as f32);
        list(&mut out, c1, y, sets, b.scroll[4], ROWS[4]);
        let maps = b
            .folders
            .get(b.folder)
            .map(|f| {
                f.maps
                    .iter()
                    .enumerate()
                    .map(|(i, m)| (m.name.clone(), b.map == Some(i), Click::Map(i)))
                    .collect()
            })
            .unwrap_or_default();
        lists[1] = (c2, y, ROWS[1] as f32);
        list(&mut out, c2, y, maps, b.scroll[1], ROWS[1]);
        y += ROWS[1] as f32 * h + 8.0;
        let ready = b.map.is_some() && b.set.is_some();
        let lit = if ready {
            TextColour::Yellow
        } else {
            TextColour::Blue
        };
        out.push(Line(c0, y, "[ Scan map ]".into(), lit, Some(Click::Scan)));
        out.push(Line(
            c2,
            y,
            "[ Exit ]".into(),
            TextColour::Yellow,
            Some(Click::Exit),
        ));
        y += h;
    }
    let put = |out: &mut Vec<Line>, y: &mut f32, t: String, c| {
        out.push(Line(X + 8.0, *y, t, c, None));
        *y += h;
    };
    match &b.scan {
        ScanState::NotYet => {}
        ScanState::Running { .. } => {
            y += 4.0;
            put(
                &mut out,
                &mut y,
                "Scanning map region tiles for".into(),
                TextColour::White,
            );
            put(
                &mut out,
                &mut y,
                "base duel warp-in/tag points".into(),
                TextColour::White,
            );
            let filled = (b.progress(now) * 30.0).round() as usize;
            put(
                &mut out,
                &mut y,
                format!("[{}{}]", "#".repeat(filled), ".".repeat(30 - filled)),
                TextColour::Green,
            );
        }
        ScanState::Done(scan) if !b.choosing => {
            if let (Some(m), Some(set)) = (b.chosen(), b.set.and_then(|i| b.sets.get(i))) {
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
            lists[2] = (X, y, ROWS[2] as f32);
            let mut rows: Vec<(String, TextColour)> = Vec::new();
            if scan.bases.is_empty() {
                rows.push((NO_BASES.into(), TextColour::Red));
            } else {
                rows.push((
                    format!("{} bases found:", scan.bases.len()),
                    TextColour::Green,
                ));
                let numbers: Vec<String> =
                    scan.bases.iter().map(|b| b.number.to_string()).collect();
                for chunk in numbers.chunks(12) {
                    rows.push((format!("  {}", chunk.join(" ")), TextColour::White));
                }
            }
            for w in &scan.warnings {
                rows.push((w.clone(), TextColour::Yellow));
            }
            for (t, c) in rows.into_iter().skip(b.scroll[2]).take(ROWS[2]) {
                put(&mut out, &mut y, t, c);
            }
            y = lists[2].1 + ROWS[2] as f32 * h + 4.0;
        }
        ScanState::Done(_) => {}
    }
    if !b.choosing {
        y += 4.0;
        if let Some(name) = &b.naming {
            put(&mut out, &mut y, "Save mode as:".into(), TextColour::White);
            put(&mut out, &mut y, format!("{name}_"), TextColour::Yellow);
            put(
                &mut out,
                &mut y,
                "Enter saves, Esc cancels.".into(),
                TextColour::White,
            );
        } else if b.leaving {
            put(
                &mut out,
                &mut y,
                "Leave without saving this mode?".into(),
                TextColour::White,
            );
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
            let save = if matches!(&b.scan, ScanState::Done(s) if !s.bases.is_empty()) {
                TextColour::Yellow
            } else {
                TextColour::Blue
            };
            out.push(Line(
                X + 8.0,
                y,
                "[ Save mode as... ]".into(),
                save,
                Some(Click::Save),
            ));
            out.push(Line(
                X + 176.0,
                y,
                "[ Change ]".into(),
                TextColour::Yellow,
                Some(Click::Change),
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
    if let Some(s) = &b.status {
        y += 4.0;
        put(&mut out, &mut y, s.clone(), TextColour::Green);
    }
    (out, lists)
}

/// Draw the window.
pub fn draw(b: &ModeBuilder, font: &BitmapFont, now: f64) {
    let (lines, _) = lines(b, now);
    let bottom = lines.last().map_or(Y + 100.0, |l| l.1) + BitmapFont::H + 8.0;
    let w = width(b);
    draw_rectangle(X, Y, w, bottom - Y, Color::new(0.0, 0.0, 0.0, 0.85));
    draw_rectangle_lines(X, Y, w, bottom - Y, 1.0, Color::new(0.3, 0.6, 0.3, 1.0));
    for Line(x, y, t, c, _) in &lines {
        font.draw(t, *x, *y, *c);
    }
}

/// Whether the window may take the mouse this frame: only in the game,
/// with no Settings screen, menu bar or other window (stats, details) open
/// over it.
pub fn takes_mouse(playing: bool, settings_open: bool, menu_open: bool, window_over: bool) -> bool {
    playing && !settings_open && !menu_open && !window_over
}

/// The click at `(mx, my)`, if any.
pub fn hit(b: &ModeBuilder, now: f64, (mx, my): (f32, f32)) -> Option<Click> {
    let (lines, _) = lines(b, now);
    lines.into_iter().find_map(|Line(x, y, t, _, click)| {
        let w = t.chars().count() as f32 * BitmapFont::W;
        ((x..x + w).contains(&mx) && (y..y + BitmapFont::H).contains(&my))
            .then_some(click)
            .flatten()
    })
}

/// Scroll the list under the mouse by `rows`.
pub fn wheel(b: &mut ModeBuilder, now: f64, (mx, my): (f32, f32), rows: i32) {
    let (_, lists) = lines(b, now);
    let lens = [
        b.folders.len(),
        b.folders.get(b.folder).map_or(0, |f| f.maps.len()),
        match &b.scan {
            ScanState::Done(s) => 1 + s.bases.len().div_ceil(12) + s.warnings.len(),
            _ => 0,
        },
        b.set_folders().len(),
        b.sets_in_folder().len(),
    ];
    let col = if b.choosing { COL } else { W };
    for (i, (x, top, n)) in lists.iter().enumerate() {
        if *n > 0.0
            && (*x..*x + col).contains(&mx)
            && (*top..*top + n * BitmapFont::H).contains(&my)
        {
            let max = lens[i].saturating_sub(ROWS[i]);
            let s = &mut b.scroll[i];
            *s = (*s as i32 + rows).clamp(0, max as i32) as usize;
        }
    }
}

/// Act on a click. `base` is the program folder (for saving).
pub fn click(b: &mut ModeBuilder, c: Click, now: f64) -> Outcome {
    match c {
        Click::Kind(i) => b.kind = i,
        Click::SetFolder(i) => {
            if b.set_folder != i {
                b.set_folder = i;
                b.scroll[4] = 0;
            }
        }
        Click::Set(i) => b.choose_set(i),
        Click::Change => {
            b.choosing = true;
            b.naming = None;
            b.leaving = false;
        }
        Click::Folder(i) => {
            if b.folder != i {
                b.folder = i;
                b.map = None;
                b.scroll[1] = 0;
            }
        }
        Click::Map(i) => b.choose_map(b.folder, i),
        Click::Scan => b.start_scan(now),
        Click::Save => match &b.scan {
            ScanState::Done(s) if !s.bases.is_empty() => b.naming = Some(b.default_name()),
            ScanState::Done(_) => b.status = Some(NO_BASES.into()),
            _ => b.status = Some("Scan a map first.".into()),
        },
        Click::Exit => {
            if matches!(b.scan, ScanState::Done(ref s) if !s.bases.is_empty()) && !b.saved {
                b.leaving = true;
            } else {
                return Outcome::Exit;
            }
        }
        Click::Yes => return Outcome::Exit,
        Click::No => b.leaving = false,
    }
    Outcome::Stay
}

/// Keys while naming: typed characters, Backspace, Enter (save), Esc.
/// Returns whether the window took the keyboard.
pub fn keys(
    b: &mut ModeBuilder,
    base: &std::path::Path,
    typed: &[char],
    backspace: bool,
    enter: bool,
    escape: bool,
) -> bool {
    let Some(name) = &mut b.naming else {
        if escape && b.leaving {
            b.leaving = false;
            return true;
        }
        return false;
    };
    for &c in typed {
        if !c.is_control() && name.chars().count() < 40 {
            name.push(c);
        }
    }
    if backspace {
        name.pop();
    }
    if escape {
        b.naming = None;
    } else if enter {
        let n = name.trim().to_owned();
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

    fn builder() -> ModeBuilder {
        ModeBuilder::new(&std::env::temp_dir().join("ssr-mb-draw-none"))
    }

    #[test]
    fn clicks_find_their_lines() {
        let b = builder();
        let (lines, _) = lines(&b, 0.0);
        let scan = lines
            .iter()
            .find(|l| l.4 == Some(Click::Scan))
            .expect("scan line");
        assert_eq!(
            hit(&b, 0.0, (scan.0 + 4.0, scan.1 + 4.0)),
            Some(Click::Scan)
        );
        assert_eq!(hit(&b, 0.0, (X + W + 50.0, scan.1 + 4.0)), None);
    }

    #[test]
    fn flying_panel_saves_as_and_changes() {
        let mut b = builder();
        b.choosing = false;
        let (panel, _) = lines(&b, 0.0);
        assert!(panel.iter().any(|l| l.2 == "[ Save mode as... ]"));
        assert!(panel.iter().any(|l| l.4 == Some(Click::Change)));
        assert_eq!(click(&mut b, Click::Change, 0.0), Outcome::Stay);
        assert!(b.choosing);
        let (cols, _) = lines(&b, 0.0);
        assert!(cols.iter().any(|l| l.2 == "Settings folders:"));
        assert!(cols.iter().any(|l| l.2 == "Map folders:"));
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
    fn exit_without_saving_asks_first() {
        let mut b = builder();
        b.scan = ScanState::Done(modes::bdscan::Scan {
            bases: vec![modes::baseduel::Base {
                number: 1,
                prefix: "EG".into(),
                warp: [(1, 1), (2, 2)],
            }],
            warnings: vec![],
        });
        assert_eq!(click(&mut b, Click::Exit, 0.0), Outcome::Stay);
        assert!(b.leaving);
        assert_eq!(click(&mut b, Click::No, 0.0), Outcome::Stay);
        assert_eq!(click(&mut b, Click::Exit, 0.0), Outcome::Stay);
        assert_eq!(click(&mut b, Click::Yes, 0.0), Outcome::Exit);
        let mut empty = builder();
        assert_eq!(click(&mut empty, Click::Exit, 0.0), Outcome::Exit);
    }
}
