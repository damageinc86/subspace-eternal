//! "Change bots": where a zone's owner lets every player change an arena's
//! bots (owner, 2026-12-25: some of the original's arenas did). The owners
//! themselves have Zone Admin.

use crate::records_window::RecordsWindow;
use crate::ui::{self, BitmapFont, TextColour};
use look::widgets::List;
use macroquad::prelude::*;
use net::msg::{BotAsk, BotRights};

const LABEL: &str = "Change bots";
const ROWS: usize = 24;
const COLUMNS: usize = 52;

#[derive(Default)]
pub struct BotsWindow {
    pub open: bool,
    list: List,
}

/// A line; a click on one with a request sends it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    text: String,
    button: &'static str,
    ask: Option<BotAsk>,
}

impl Line {
    fn head(text: String) -> Line {
        Line {
            text,
            button: "",
            ask: None,
        }
    }
    fn on(text: &str, button: &'static str, ask: BotAsk) -> Line {
        Line {
            text: text.to_owned(),
            button,
            ask: Some(ask),
        }
    }
}

fn lines(rights: &BotRights, bots: &[String]) -> Vec<Line> {
    let BotRights::Some { sets, most } = rights else {
        return Vec::new();
    };
    let mut out = vec![Line::head(format!(
        "Bot sets to add (at most {most} bots here):"
    ))];
    out.extend((sets.iter()).map(|s| Line::on(s, "[Add]", BotAsk::AddSet(s.clone()))));
    if sets.is_empty() {
        out.push(Line::head("  The owner allows none yet.".into()));
    }
    out.push(Line::head(String::new()));
    out.push(Line::head(format!("Bots here now: {}", bots.len())));
    out.extend((bots.iter()).map(|b| Line::on(b, "[Remove]", BotAsk::Remove(b.clone()))));
    if !bots.is_empty() {
        out.push(Line::on("All of them", "[Remove all]", BotAsk::RemoveAll));
    }
    out
}

/// `?bot ...` typed by somebody who may change the bots here: what to ask
/// for, or what to say.
pub fn command(line: &str, rights: &BotRights, bots: &[String]) -> Result<BotAsk, Vec<String>> {
    use bots::command::BotCommand as C;
    let BotRights::Some { sets, most } = rights else {
        return Err(vec!["The owner of this zone sets its bots.".into()]);
    };
    let help = || {
        vec![
            "?bot sets - bot sets you may add here".to_owned(),
            "?bot addset <set> - add one".into(),
            "?bot list - the bots here".into(),
            "?bot remove <name> / ?bot recall all - send one / all out".into(),
            format!("At most {most} bots here. The \"{LABEL}\" button does the same."),
        ]
    };
    match bots::command::parse(line) {
        Ok(C::AddSet(s)) => Ok(BotAsk::AddSet(s)),
        Ok(C::Remove(n)) => Ok(BotAsk::Remove(n)),
        Ok(C::RecallAll) => Ok(BotAsk::RemoveAll),
        Ok(C::Sets) if sets.is_empty() => Err(vec!["The owner allows no bot sets yet.".into()]),
        Ok(C::Sets) => Err(sets.clone()),
        Ok(C::List) if bots.is_empty() => Err(vec!["There are no bots here.".into()]),
        Ok(C::List) => Err(vec![bots.join(", ")]),
        Ok(C::Help) => Err(help()),
        Ok(_) => Err(vec!["Only the owner of this zone can do that.".into()]),
        Err(e) => Err(vec![e]),
    }
}

impl BotsWindow {
    /// Right of the "Records" button.
    pub fn button_rect(ui_w: f32) -> Rect {
        let r = RecordsWindow::button_rect(ui_w);
        let w = LABEL.len() as f32 * BitmapFont::W + 10.0;
        Rect::new(r.x + r.w + 3.0, r.y, w, r.h)
    }

    fn frame(ui_w: f32) -> Rect {
        let w = COLUMNS as f32 * BitmapFont::W + 20.0;
        let h = (ROWS as f32 + 3.0) * (BitmapFont::H + 2.0) + 10.0;
        Rect::new(((ui_w - w) / 2.0).max(2.0).floor(), 50.0, w, h)
    }

    fn row_rect(f: Rect, i: usize) -> Rect {
        let h = BitmapFont::H + 2.0;
        Rect::new(f.x + 6.0, f.y + 6.0 + (i as f32 + 2.0) * h, f.w - 12.0, h)
    }

    /// Whether the mouse is over the open window.
    pub fn under(&self, ui_w: f32, p: (f32, f32)) -> bool {
        self.open && ui::hovered(Self::frame(ui_w), p)
    }

    pub fn wheel(&mut self, by: i32, rights: &BotRights, bots: &[String]) {
        self.list.wheel(by, lines(rights, bots).len(), ROWS);
    }

    /// A click at `p`: whether it was used, and what to ask for.
    pub fn click(
        &mut self,
        ui_w: f32,
        p: (f32, f32),
        rights: &BotRights,
        bots: &[String],
    ) -> (bool, Option<BotAsk>) {
        if !matches!(rights, BotRights::Some { .. }) {
            self.open = false;
            return (false, None);
        }
        if ui::hovered(Self::button_rect(ui_w), p) {
            self.open = !self.open;
            return (true, None);
        }
        if !self.under(ui_w, p) {
            return (false, None);
        }
        let (f, all) = (Self::frame(ui_w), lines(rights, bots));
        let hit = (self.list.visible(all.len(), ROWS).enumerate())
            .find(|(at, _)| ui::hovered(Self::row_rect(f, *at), p))
            .and_then(|(_, i)| all[i].ask.clone());
        (true, hit)
    }

    pub fn draw(&mut self, font: &BitmapFont, rights: &BotRights, bots: &[String]) {
        if !matches!(rights, BotRights::Some { .. }) {
            self.open = false;
            return;
        }
        let ui_w = crate::view::ui_w();
        let b = Self::button_rect(ui_w);
        let lit = self.open || ui::hovered(b, crate::view::ui_mouse());
        let fill = if lit {
            Color::new(0.10, 0.35, 0.12, 0.95)
        } else {
            Color::new(0.02, 0.08, 0.03, 0.85)
        };
        ui::tube_frame(b, fill);
        font.draw(LABEL, b.x + 5.0, b.y + 3.0, TextColour::Green);
        if !self.open {
            return;
        }
        let f = Self::frame(ui_w);
        ui::tube_frame(f, Color::new(0.02, 0.06, 0.03, 0.95));
        let (x, all) = (f.x + 10.0, lines(rights, bots));
        font.draw(
            "Change this arena's bots",
            x,
            f.y + 6.0,
            TextColour::Crimson,
        );
        for (at, i) in self.list.visible(all.len(), ROWS).enumerate() {
            let (l, r) = (&all[i], Self::row_rect(f, at));
            if l.ask.is_some() {
                ui::hover_fill(r);
                font.draw(&l.text, x + 16.0, r.y + 1.0, TextColour::Green);
                let end = r.x + r.w - 6.0 - BitmapFont::width(l.button);
                font.draw(l.button, end, r.y + 1.0, TextColour::Yellow);
            } else {
                font.draw(&l.text, x, r.y + 1.0, TextColour::White);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rights() -> BotRights {
        BotRights::Some {
            sets: (0..30).map(|i| format!("Set {i}")).collect(),
            most: 20,
        }
    }

    #[test]
    fn clicks_ask_for_what_they_hit() {
        let mut w = BotsWindow::default();
        let bots = ["Ace".to_owned(), "Bug".to_owned()];
        let (ui_w, r) = (1000.0, rights());
        let button = BotsWindow::button_rect(ui_w).center();
        let none = BotRights::None;
        assert_eq!(
            w.click(ui_w, button.into(), &none, &bots),
            (false, None),
            "no button for him"
        );
        assert_eq!(w.click(ui_w, button.into(), &r, &bots), (true, None));
        assert!(w.open);
        let row = |i: usize| -> (f32, f32) {
            BotsWindow::row_rect(BotsWindow::frame(ui_w), i)
                .center()
                .into()
        };
        assert_eq!(w.click(ui_w, row(0), &r, &bots), (true, None), "a heading");
        let add = |n: &str| (true, Some(BotAsk::AddSet(n.into())));
        assert_eq!(w.click(ui_w, row(3), &r, &bots), add("Set 2"));
        w.wheel(3, &r, &bots);
        assert_eq!(w.click(ui_w, row(3), &r, &bots), add("Set 5"));
        w.wheel(999, &r, &bots);
        assert_eq!(
            w.click(ui_w, row(ROWS - 1), &r, &bots),
            (true, Some(BotAsk::RemoveAll))
        );
        assert_eq!(
            w.click(ui_w, row(ROWS - 2), &r, &bots),
            (true, Some(BotAsk::Remove("Bug".into())))
        );
        assert_eq!(w.click(ui_w, (1.0, 700.0), &r, &bots), (false, None));
    }

    #[test]
    fn typed_commands_do_the_same() {
        let (r, bots) = (rights(), ["Ace".to_owned()]);
        let ok = |l: &str| command(l, &r, &bots).unwrap();
        assert_eq!(ok("?bot addset Set 3"), BotAsk::AddSet("Set 3".into()));
        assert_eq!(ok("?bot remove ace"), BotAsk::Remove("ace".into()));
        assert_eq!(ok("?bot recall all"), BotAsk::RemoveAll);
        let no = |l: &str| command(l, &r, &bots).unwrap_err();
        assert_eq!(no("?bot list"), ["Ace"]);
        assert_eq!(no("?bot sets").len(), 30);
        assert!(no("?bot").len() > 3);
        assert!(no("?bot keep 5")[0].contains("Only the owner"));
        let e = command("?bot addset x", &BotRights::None, &bots).unwrap_err();
        assert_eq!(e, ["The owner of this zone sets its bots."]);
    }
}
