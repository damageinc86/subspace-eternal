//! Two drawing scales from Settings: the world (Video > Zoom) and the HUD
//! (HUD > HUD size: text, gauges, chat and menus). Each layer draws in its
//! own "virtual screen" of `window size / scale` pixels, which a camera
//! stretches over the real window, so the drawing code keeps working in
//! plain pixels.

use macroquad::prelude::*;
use std::cell::Cell;

thread_local! {
    static SCALES: Cell<(f32, f32)> = const { Cell::new((1.0, 1.0)) };
    static MAP_BRIGHTNESS: Cell<f32> = const { Cell::new(1.0) };
}

/// Settings > Video > Map brightness (1.0 = the original pictures).
pub fn set_map_brightness(b: f32) {
    MAP_BRIGHTNESS.with(|m| m.set(b.clamp(0.0, 1.0)));
}

pub fn map_brightness() -> f32 {
    MAP_BRIGHTNESS.with(|m| m.get())
}

/// Set this frame's scales (1.0 = one window pixel per game pixel).
pub fn set(world: f32, ui: f32) {
    SCALES.with(|s| s.set((world.max(0.1), ui.max(0.1))));
}

pub fn world_scale() -> f32 {
    SCALES.with(|s| s.get().0)
}

pub fn ui_scale() -> f32 {
    SCALES.with(|s| s.get().1)
}

/// Width and height of the world layer, in world pixels.
pub fn world_w() -> f32 {
    screen_width() / world_scale()
}
pub fn world_h() -> f32 {
    screen_height() / world_scale()
}

/// Width and height of the HUD layer, in HUD pixels.
pub fn ui_w() -> f32 {
    screen_width() / ui_scale()
}
pub fn ui_h() -> f32 {
    screen_height() / ui_scale()
}

/// The mouse in HUD pixels.
pub fn ui_mouse() -> (f32, f32) {
    let (x, y) = mouse_position();
    (x / ui_scale(), y / ui_scale())
}

fn layer(scale: f32) {
    if scale == 1.0 {
        set_default_camera();
    } else {
        // (Camera2D::from_display_rect is upside down on the screen; this
        // keeps y going down, like the default camera.)
        let (w, h) = (screen_width() / scale, screen_height() / scale);
        set_camera(&Camera2D {
            target: vec2(w / 2.0, h / 2.0),
            zoom: vec2(2.0 / w, 2.0 / h),
            ..Default::default()
        });
    }
}

/// Draw the world from now on.
pub fn world_layer() {
    layer(world_scale());
}

/// Draw the HUD from now on.
pub fn ui_layer() {
    layer(ui_scale());
}

/// The HUD size the game picks itself: whole steps up from 1x as the window
/// gets taller (1x up to about 1350 pixels tall, 2x for 4K, ...), so the
/// HUD keeps the size it has on a 1080p screen.
pub fn auto_ui_scale(height: f32) -> f32 {
    ((height + 270.0) / 1080.0).floor().max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_hud_scale_steps_with_the_window() {
        assert_eq!(auto_ui_scale(720.0), 1.0);
        assert_eq!(auto_ui_scale(1080.0), 1.0);
        assert_eq!(auto_ui_scale(1440.0), 1.0);
        assert_eq!(auto_ui_scale(2160.0), 2.0);
        assert_eq!(auto_ui_scale(4320.0), 4.0);
    }
}
