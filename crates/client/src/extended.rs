//! Drawing an arena's extended graphics (owner, 2026-12-15); which there
//! are is in [`zones::extended`].

use modes::baseduel::GraphicSlot;
use std::collections::{BTreeMap, BTreeSet};
pub use zones::extended::*;

/// An arena's extended graphics ready to draw (textures from its plan).
#[derive(Default)]
pub struct ArenaGraphics {
    id: u64,
    loaded: BTreeMap<GraphicSlot, crate::mode_builder::graphics::Graphic>,
    warp_in: BTreeSet<(i64, i64)>,
}

impl ArenaGraphics {
    pub fn none() -> Self {
        Self::default()
    }

    /// Textures for `plan`'s pictures; a picture that's missing or can't
    /// be read is left out with a warning.
    pub fn load(plan: &ExtendedPlan) -> (Self, Vec<String>) {
        let mut loaded = BTreeMap::new();
        let mut warnings = Vec::new();
        for (slot, name) in &plan.graphics {
            let made = plan
                .pictures
                .get(name)
                .ok_or_else(|| format!("{name} isn't in this arena"))
                .and_then(|bytes| crate::mode_builder::graphics::Graphic::from_bytes(name, bytes));
            match made {
                Ok(g) => {
                    loaded.insert(*slot, g);
                }
                Err(e) => warnings.push(format!("{}: {e}", slot.label())),
            }
        }
        (
            Self {
                id: plan.id,
                loaded,
                warp_in: plan.warp_in.clone(),
            },
            warnings,
        )
    }

    /// The plan these textures were made from.
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn has(&self, slot: GraphicSlot) -> bool {
        self.loaded.contains_key(&slot)
    }

    /// The warp-in picture on every warp-in tile.
    pub fn draw_world(&self, cam: (f32, f32), tick: u64) {
        if let Some(g) = self.loaded.get(&GraphicSlot::WarpIn) {
            g.draw_world(&self.warp_in, cam, tick);
        }
    }

    /// A counter just under the energy bar, where Trench Wars turf draws
    /// its countdown, at the sheet's own size (shrunk only to fit; owner,
    /// 2026-12-15). Whether there was one to draw.
    pub fn draw_countdown(&self, slot: GraphicSlot, seconds: u32) -> bool {
        let Some(g) = self.loaded.get(&slot) else {
            return false;
        };
        let (w, h) = (crate::view::ui_w(), crate::view::ui_h());
        let top = crate::counter_digits::counter_top();
        let max_h = if slot == GraphicSlot::FlagHoldTimer {
            24.0
        } else {
            h * 0.18
        };
        g.draw_number(seconds, (w / 2.0).floor(), top, w * 0.45, max_h);
        true
    }

    /// A result banner (its own picture, or its fallback's). Whether there
    /// was one to draw.
    pub fn draw_result(&self, slot: GraphicSlot, elapsed: f64) -> bool {
        let Some(g) = self
            .loaded
            .get(&slot)
            .or_else(|| self.loaded.get(&slot.fallback()?))
        else {
            return false;
        };
        g.draw_banner(elapsed, crate::view::ui_w(), crate::view::ui_h() * 0.18);
        true
    }
}
