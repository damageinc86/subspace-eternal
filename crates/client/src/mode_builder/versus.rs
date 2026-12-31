//! The Game mode builder's Team versus (owner, 2026-12-31: paired with one's
//! own map as Base Duel is, with its match rules to click on): the start
//! spots the map scan found, and the rules.

use super::draw::{Click, Line};
use super::ModeBuilder;
use crate::ui::{fit_text, wrap_text, BitmapFont, TextColour};
use modes::versus::VersusRules;
use modes::versus_rules::KNOBS;
use modes::versus_spots::{self, From, Starts};
use std::path::Path;

pub struct Match {
    pub rules: VersusRules,
    /// Where the teams may start on the chosen map, or why nowhere.
    pub starts: Option<Result<Starts, String>>,
    /// Saved modes whose rules can be taken over: the usual ones first.
    saved: Vec<(String, VersusRules)>,
    from: usize,
    /// Rules scrolled past.
    pub scroll: usize,
    /// The rule clicked last: what it does is told.
    told: Option<usize>,
    /// For the arena being flown: rules to play by, and a place to see.
    play_by: bool,
    look_at: Option<(i64, i64)>,
}

impl Match {
    pub fn new(base: &Path) -> Match {
        let mut saved = vec![("usual rules".to_owned(), VersusRules::default())];
        for m in crate::mode_editor::files::list(base) {
            if m.builtin {
                continue;
            }
            if let Ok(modes::ModeKind::TeamVersus(r)) = modes::parse(&m.text).map(|m| m.kind) {
                saved.push((m.name, r));
            }
        }
        Match {
            rules: VersusRules::default(),
            starts: None,
            saved,
            from: 0,
            scroll: 0,
            told: None,
            play_by: false,
            look_at: None,
        }
    }

    /// New rules for the arena being flown, once.
    pub fn take_rules(&mut self) -> Option<VersusRules> {
        std::mem::take(&mut self.play_by).then(|| self.rules.clone())
    }

    /// A start spot to be shown, once.
    pub fn take_look(&mut self) -> Option<(i64, i64)> {
        self.look_at.take()
    }
}

impl ModeBuilder {
    /// Look for the start spots of the chosen map with the chosen settings.
    pub(super) fn find_spots(&mut self) {
        let Some(m) = self.chosen() else { return };
        let Ok(map) = sim::map::TileMap::from_lvl(&m.bytes) else {
            return;
        };
        let text = self.set.and_then(|i| self.sets.get(i));
        let text = text.map(|s| s.doc.text()).unwrap_or_default();
        let cfg = sim::cfg::Cfg::parse(&text);
        let arena = sim::settings::ArenaSettings::from_cfg(&cfg);
        let ship = versus_spots::biggest(&sim::settings::ShipSettings::all_from_cfg(&cfg));
        let first = self.versus.rules.settings_spots;
        let starts = versus_spots::find(&map, &arena, ship, first);
        match &starts {
            Ok(s) => {
                for p in &s.pairs {
                    crate::freeze_log::event(format_args!(
                        "mode builder start spots on {} ({:?}): {}: {:?}",
                        m.file, s.from, p.name, p.spots
                    ));
                }
            }
            Err(e) => crate::freeze_log::event(format_args!("mode builder start spots: {e}")),
        }
        self.versus.starts = Some(starts);
    }

    pub(super) fn step_rule(&mut self, i: usize, up: bool) {
        let Some(k) = KNOBS.get(i) else { return };
        let v = k.stepped(self.versus.rules.value(k.key), up);
        self.versus.rules.put(k.key, v);
        self.versus.told = Some(i);
        self.rules_changed();
        if k.key == "start spots" {
            self.find_spots();
        }
    }

    /// The rules of the next saved mode.
    pub(super) fn next_saved_rules(&mut self) {
        let v = &mut self.versus;
        v.from = (v.from + 1) % v.saved.len();
        v.rules = v.saved[v.from].1.clone();
        v.told = None;
        self.rules_changed();
        self.find_spots();
    }

    fn rules_changed(&mut self) {
        self.versus.play_by = true;
        self.saved = false;
        self.status = None;
    }

    pub(super) fn look_at_spot(&mut self, pair: usize, side: usize) {
        if let Some(Ok(s)) = &self.versus.starts {
            let spot = s.pairs.get(pair).and_then(|p| p.spots.get(side));
            self.versus.look_at = spot.map(|s| (s.x, s.y));
        }
    }
}

/// "upper left", "lower right".
fn names(pair: &versus_spots::Pair) -> [String; 2] {
    match pair.name.split_once(" and ") {
        Some((a, b)) => [a.to_owned(), b.to_owned()],
        None => [format!("{}, one side", pair.name), "the other".into()],
    }
}

/// What the scan found.
pub(super) fn rows(b: &ModeBuilder) -> Vec<(String, TextColour)> {
    let mut rows = Vec::new();
    match &b.versus.starts {
        Some(Ok(s)) => {
            let from = match s.from {
                From::Regions => "marked in the map",
                From::Scan => "found by the scan",
                From::Settings => "from the settings file",
            };
            let n = s.pairs.len();
            let many = if n == 1 { "place" } else { "places" };
            rows.push((
                format!("{n} {many} for the teams to start, {from}:"),
                TextColour::Green,
            ));
            for p in &s.pairs {
                let [a, b] = names(p);
                let at = |s: &versus_spots::Spot| format!("{},{} (radius {})", s.x, s.y, s.radius);
                rows.push((
                    format!("  {a} {} - {b} {}", at(&p.spots[0]), at(&p.spots[1])),
                    TextColour::White,
                ));
            }
            if s.astray > 0 && !b.versus.rules.back_to_start {
                rows.push((astray(s.astray), TextColour::Yellow));
            }
        }
        Some(Err(e)) => rows.push((format!("Nowhere to start: {e}."), TextColour::Red)),
        None => {}
    }
    rows
}

fn astray(n: u32) -> String {
    format!(
        "After a death {n} of 100 pilots would appear outside the play area with this settings \
         file. Set \"After a death\" to \"start spot\", or choose the map's own settings file."
    )
}

/// The start spots and the rules beside the arena being flown, from `y` down
/// to `end`; returns where the rules' rows sit: x, top, rows.
pub(super) fn lines(
    b: &ModeBuilder,
    out: &mut Vec<Line>,
    x: f32,
    y: &mut f32,
    end: f32,
    columns: usize,
) -> (f32, f32, usize) {
    let h = BitmapFont::H;
    let w = BitmapFont::W;
    let put = |out: &mut Vec<Line>, y: &mut f32, text: &str, colour| {
        for t in wrap_text(text, columns) {
            out.push(Line(x, *y, t, colour, None));
            *y += h;
        }
    };
    if let Some(Ok(s)) = &b.versus.starts {
        put(
            out,
            y,
            "Start spots (click one to see it):",
            TextColour::White,
        );
        for (i, p) in s.pairs.iter().enumerate() {
            let [a, c] = names(p);
            let next = x + (a.chars().count() as f32 + 2.0) * w;
            out.push(Line(
                x + w,
                *y,
                a,
                TextColour::Yellow,
                Some(Click::Spot(i, 0)),
            ));
            out.push(Line(next, *y, "-".into(), TextColour::White, None));
            let right = Some(Click::Spot(i, 1));
            out.push(Line(next + 2.0 * w, *y, c, TextColour::Yellow, right));
            *y += h;
        }
        if s.astray > 0 && !b.versus.rules.back_to_start {
            put(out, y, &astray(s.astray), TextColour::Yellow);
        }
        *y += 4.0;
    }
    put(out, y, "Match rules:", TextColour::White);
    // (Room for the lines below: help, whose rules, ?next, buttons.)
    let room = ((end - *y) / h) as usize;
    let shown = room.saturating_sub(9).clamp(4, KNOBS.len());
    let top = *y;
    let scroll = b.versus.scroll.min(KNOBS.len() - shown);
    let widest = KNOBS.iter().map(|k| k.label.len()).max().unwrap_or(0) as f32;
    for (i, k) in KNOBS.iter().enumerate().skip(scroll).take(shown) {
        let label = fit_text(k.label, widest * w).to_owned();
        out.push(Line(
            x,
            *y,
            label,
            TextColour::Blue,
            Some(Click::RuleHelp(i)),
        ));
        let at = x + (widest + 1.0) * w;
        let step = |up| Some(Click::Rule(i, up));
        out.push(Line(at, *y, "<".into(), TextColour::Yellow, step(false)));
        let value = k.text(b.versus.rules.value(k.key));
        out.push(Line(at + 2.0 * w, *y, value, TextColour::Green, None));
        out.push(Line(
            at + 13.0 * w,
            *y,
            ">".into(),
            TextColour::Yellow,
            step(true),
        ));
        *y += h;
    }
    if shown < KNOBS.len() {
        put(out, y, "(The mouse wheel shows more.)", TextColour::White);
    }
    *y += 4.0;
    if let Some(k) = b.versus.told.and_then(|i| KNOBS.get(i)) {
        put(
            out,
            y,
            &format!("{}: {}", k.label, k.help),
            TextColour::White,
        );
    }
    if b.versus.saved.len() > 1 {
        let (name, _) = &b.versus.saved[b.versus.from];
        let t = format!("[ Take rules from: {} ]", fit_text(name, 18.0 * w));
        out.push(Line(x, *y, t, TextColour::Yellow, Some(Click::RulesFrom)));
    } else {
        let t = "[ Back to the usual rules ]".into();
        out.push(Line(x, *y, t, TextColour::Yellow, Some(Click::RulesFrom)));
    }
    *y += h;
    put(
        out,
        y,
        &if b.versus.rules.bots {
            "Type ?next to play: bots come by themselves.".to_owned()
        } else {
            format!(
                "Without bots a match needs {} people: play it with others, in a zone.",
                2 * b.versus.rules.size
            )
        },
        TextColour::Green,
    );
    *y += 4.0;
    (x, top, shown)
}

/// The mouse wheel over the rules, `shown` of them.
pub(super) fn wheel(b: &mut ModeBuilder, shown: usize, rows: i32) {
    let max = KNOBS.len().saturating_sub(shown);
    let s = &mut b.versus.scroll;
    *s = (*s).min(max).saturating_add_signed(rows as isize).min(max);
}

pub(super) fn help(b: &mut ModeBuilder, i: usize) {
    b.versus.told = Some(i);
}
