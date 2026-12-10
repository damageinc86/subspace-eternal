//! The hangar's rules, kept apart from drawing so they can be tested:
//! fitting the picture to the window, what the mouse is over, and the
//! picked ship's fading outline.

use super::layout::Layout;

/// How long the picked ship's green outline takes to fade (updates, 1/100 s).
pub const OUTLINE_TICKS: u32 = 300;
/// A ship's picture is 36 pixels across (picture pixels = game pixels).
pub const SHIP_PX: f32 = 36.0;

/// How a picture of `size` fills a window: (scale, left, top). It keeps its
/// shape, centred (owner, 2026-11-29).
pub fn fit(window: (f32, f32), size: (i32, i32)) -> (f32, f32, f32) {
    let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let s = (window.0 / w).min(window.1 / h).max(0.01);
    (
        s,
        ((window.0 - w * s) / 2.0).max(0.0).floor(),
        ((window.1 - h * s) / 2.0).max(0.0).floor(),
    )
}

/// A window position (e.g. the mouse) in picture pixels.
pub fn to_picture(p: (f32, f32), fit: (f32, f32, f32)) -> (i32, i32) {
    let (s, x0, y0) = fit;
    (
        ((p.0 - x0) / s).floor() as i32,
        ((p.1 - y0) / s).floor() as i32,
    )
}

/// The parking spot (index into `l.spots`) whose ship covers `p`.
pub fn spot_at(l: &Layout, p: (i32, i32)) -> Option<usize> {
    l.spots.iter().position(|s| {
        let half = SHIP_PX / 2.0 * s.scale as f32;
        ((p.0 - s.x) as f32).abs() < half && ((p.1 - s.y) as f32).abs() < half
    })
}

/// Which frame of an `n`-frame loop shows at hangar tick `tick` (100 a
/// second) when it runs at `fps_milli` thousandths of a frame a second.
pub fn anim_frame(tick: u32, fps_milli: u32, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    (tick as u64 * fps_milli as u64 / 100_000 % n as u64) as usize
}

/// Scale and top-left that make a `size` picture fill the whole `window`
/// (keeping its shape; the overflow is cut off evenly).
pub fn cover(window: (f32, f32), size: (i32, i32)) -> (f32, f32, f32) {
    let s = (window.0 / size.0.max(1) as f32).max(window.1 / size.1.max(1) as f32);
    (
        s,
        (window.0 - size.0 as f32 * s) / 2.0,
        (window.1 - size.1 as f32 * s) / 2.0,
    )
}

/// The picked ship's outline: full when picked, settling at a quarter
/// (owner, 2026-12-01: it stays, faint).
pub fn outline_alpha(elapsed: u32) -> f32 {
    (1.0 - elapsed as f32 / OUTLINE_TICKS as f32).clamp(0.25, 1.0)
}

/// The hangar floating: the starfield behind it drifts a few pixels, very
/// slowly (owner, 2026-12-01), whatever the ship does.
pub fn float_offset(tick: u32) -> (f32, f32) {
    let t = tick as f32;
    let tau = std::f32::consts::TAU;
    (
        5.0 * (tau * t / 4000.0).sin(),
        4.0 * (tau * t / 5300.0 + 1.0).sin(),
    )
}

/// A station label's box in HUD pixels (x, y, w, h): `name_len` letters
/// centred on `sign` (picture pixels), kept on screen.
pub fn label_rect(
    sign: (i32, i32),
    name_len: usize,
    fit: (f32, f32, f32),
    ui_scale: f32,
    ui_w: f32,
) -> (f32, f32, f32, f32) {
    use crate::ui::BitmapFont;
    let (s, ox, oy) = fit;
    let ui = ui_scale.max(0.01);
    let tw = name_len as f32 * BitmapFont::W;
    let cx = (ox + sign.0 as f32 * s) / ui;
    let cy = ((oy + sign.1 as f32 * s) / ui - BitmapFont::H / 2.0).round();
    let lx = (cx - tw / 2.0)
        .clamp(4.0, (ui_w - tw - 4.0).max(4.0))
        .round();
    (lx - 4.0, cy - 3.0, tw + 8.0, BitmapFont::H + 6.0)
}

/// Whether HUD point `p` is on a label or within a few pixels of it.
pub fn label_hit(r: (f32, f32, f32, f32), p: (f32, f32)) -> bool {
    const MARGIN: f32 = 4.0;
    p.0 >= r.0 - MARGIN
        && p.0 <= r.0 + r.2 + MARGIN
        && p.1 >= r.1 - MARGIN
        && p.1 <= r.1 + r.3 + MARGIN
}

#[cfg(test)]
mod tests {
    #[test]
    fn animation_frames_loop_at_their_speed() {
        // Speeds in thousandths of a frame a second: 10_000 = 10 a second.
        assert_eq!(super::anim_frame(0, 10_000, 32), 0);
        assert_eq!(
            super::anim_frame(9, 10_000, 32),
            0,
            "10 a second: 10 ticks each"
        );
        assert_eq!(super::anim_frame(10, 10_000, 32), 1);
        assert_eq!(
            super::anim_frame(320, 10_000, 32),
            0,
            "loops after 32 frames"
        );
        assert_eq!(super::anim_frame(5, 10_000, 0), 0, "no frames: no crash");
        // 7.5 a second: frame 3 after 0.4 s (3 frames), not yet 4.
        assert_eq!(super::anim_frame(40, 7500, 32), 3);
    }

    #[test]
    fn backdrop_covers_the_whole_window() {
        // A 1920 x 1080 picture in a 4:3 window: scaled to fill the height,
        // the sides cut off evenly.
        let (s, x, y) = super::cover((1600.0, 1200.0), (1920, 1080));
        assert!((s - 1200.0 / 1080.0).abs() < 1e-4);
        assert!(1920.0 * s >= 1600.0 && 1080.0 * s >= 1200.0);
        assert!((x - (1600.0 - 1920.0 * s) / 2.0).abs() < 1e-3 && y.abs() < 1e-3);
    }
    use super::*;
    use crate::hangar::layout::parse;

    #[test]
    fn fit_scales_and_centres() {
        assert_eq!(fit((1920.0, 1080.0), (1920, 1080)), (1.0, 0.0, 0.0));
        let (s, x, y) = fit((1280.0, 1024.0), (1920, 1080));
        assert!((s - 1280.0 / 1920.0).abs() < 1e-6);
        assert_eq!(x, 0.0);
        assert!(y > 0.0);
    }

    #[test]
    fn mouse_maps_back() {
        let f = fit((960.0, 540.0), (1920, 1080));
        assert_eq!(to_picture((480.0, 270.0), f), (960, 540));
    }

    #[test]
    fn hits() {
        let l = parse(include_str!("../../../../assets/hangar/layout.txt")).unwrap();
        assert_eq!(spot_at(&l, (620, 560)), Some(0));
        assert_eq!(spot_at(&l, (930, 700)), None);
    }

    #[test]
    fn outline_fades_to_a_quarter() {
        assert_eq!(outline_alpha(0), 1.0);
        assert_eq!(outline_alpha(OUTLINE_TICKS / 2), 0.5);
        assert_eq!(outline_alpha(OUTLINE_TICKS), 0.25);
        assert_eq!(outline_alpha(OUTLINE_TICKS * 10), 0.25, "it stays");
    }

    #[test]
    fn hangar_floats_slowly_a_few_pixels() {
        let mut last = float_offset(0);
        for t in 1..20_000 {
            let o = float_offset(t);
            assert!(o.0.abs() <= 6.0 && o.1.abs() <= 6.0, "{o:?}");
            assert!(
                (o.0 - last.0).abs() < 0.05 && (o.1 - last.1).abs() < 0.05,
                "slow"
            );
            last = o;
        }
        assert_ne!(float_offset(0), float_offset(1500), "it does move");
    }

    #[test]
    fn label_area_is_the_label_plus_a_few_pixels() {
        // A 1920x1080 picture in a 1920x1080 window, HUD scale 1.
        let f = fit((1920.0, 1080.0), (1920, 1080));
        let r = label_rect((590, 335), 11, f, 1.0, 1920.0);
        // "Engineering": 11 letters of 8 pixels, centred on 590.
        assert!(label_hit(r, (590.0, 335.0)));
        assert!(
            label_hit(r, (590.0 - 44.0 - 6.0, 335.0)),
            "a few pixels outside the box"
        );
        assert!(!label_hit(r, (590.0 - 44.0 - 20.0, 335.0)));
        assert!(!label_hit(r, (590.0, 335.0 + 25.0)));
    }
}
