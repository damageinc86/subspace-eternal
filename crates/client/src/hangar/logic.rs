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

/// As `fit`, for pixel art with `pixel` picture pixels to an art pixel:
/// the scale is a whole number of screen pixels per art pixel (the
/// largest that fits), so every art pixel is the same size and sharp
/// (owner, 2026-12-13: Hangar 18 "pixel perfect at 300%"). A window
/// smaller than the art itself shrinks it to fit.
pub fn fit_pixels(window: (f32, f32), size: (i32, i32), pixel: u32) -> (f32, f32, f32) {
    if pixel <= 1 {
        return fit(window, size);
    }
    let p = pixel as f32;
    let (aw, ah) = (size.0.max(1) as f32 / p, size.1.max(1) as f32 / p);
    let k = (window.0 / aw).min(window.1 / ah).floor();
    if k < 1.0 {
        return fit(window, size);
    }
    let s = k / p;
    let (w, h) = (size.0 as f32 * s, size.1 as f32 * s);
    (
        s,
        ((window.0 - w) / 2.0).max(0.0).floor(),
        ((window.1 - h) / 2.0).max(0.0).floor(),
    )
}

/// A fit (scale, left, top) moved down so the picture's bottom is on the
/// window's bottom edge (owner, 2026-12-15: the hangar is always "secured"
/// to the bottom of the window).
pub fn on_bottom(fit: (f32, f32, f32), window: (f32, f32), size: (i32, i32)) -> (f32, f32, f32) {
    let (s, x, _) = fit;
    (s, x, (window.1 - size.1 as f32 * s).max(0.0).floor())
}

/// A parked or flying ship's size on screen: its in-game size (owner,
/// 2026-12-15), `world` screen pixels to a game pixel as in a zone, times
/// the spot's own scale.
pub fn ship_size(spot_scale: u32, world: f32) -> f32 {
    SHIP_PX * spot_scale as f32 * world
}

/// Which frame of an animation shows `ms` milliseconds in, each frame
/// shown for its own time, looping.
pub fn frame_at(ms: u64, durations: &[u32]) -> usize {
    let total: u64 = durations.iter().map(|&d| d as u64).sum();
    if total == 0 {
        return 0;
    }
    let mut t = ms % total;
    for (i, &d) in durations.iter().enumerate() {
        if t < d as u64 {
            return i;
        }
        t -= d as u64;
    }
    0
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
/// `zoom`: picture pixels a ship's game pixel covers on screen (ships are
/// drawn at their in-game size whatever the hangar's scale).
pub fn spot_at(l: &Layout, p: (i32, i32), zoom: f32) -> Option<usize> {
    l.spots.iter().position(|s| {
        let half = SHIP_PX / 2.0 * s.scale as f32 * zoom;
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
    fn pixel_art_hangar_scales_in_whole_art_pixels() {
        // Hangar 18 is 640x360 art drawn 3 picture pixels to an art pixel
        // (owner: "pixel perfect at 300%"). Every art pixel covers the same
        // whole number of screen pixels; the space around fills the rest.
        let f = |w, h| fit_pixels((w, h), (1920, 1080), 3);
        let third = 1.0 / 3.0;
        assert_eq!(f(1920.0, 1080.0), (1.0, 0.0, 0.0));
        let (s, x, y) = f(1280.0, 720.0);
        assert!((s - 2.0 * third).abs() < 1e-6 && x == 0.0 && y == 0.0);
        let (s, x, y) = f(1366.0, 768.0);
        assert!((s - 2.0 * third).abs() < 1e-6);
        assert_eq!((x, y), (43.0, 24.0));
        let (s, x, y) = f(1600.0, 900.0);
        assert!((s - 2.0 * third).abs() < 1e-6);
        assert_eq!((x, y), (160.0, 90.0));
        assert!((f(2560.0, 1440.0).0 - 4.0 * third).abs() < 1e-6);
        assert!((f(3840.0, 2160.0).0 - 2.0).abs() < 1e-6);
        assert!(
            (f(960.0, 540.0).0 - third).abs() < 1e-6,
            "1 screen px per art px"
        );
        // Smaller than the art itself: shrink smoothly to fit.
        let (s, _, _) = f(500.0, 300.0);
        assert!((s - 500.0 / 1920.0).abs() < 1e-6);
        // Pictures of plain picture pixels keep the plain fit.
        assert_eq!(
            fit_pixels((1366.0, 768.0), (1920, 1080), 1),
            fit((1366.0, 768.0), (1920, 1080))
        );
    }

    #[test]
    fn the_hangar_sits_on_the_bottom_of_the_window() {
        // Owner, 2026-12-15: the picture's bottom always on the window's.
        let f = |w, h| on_bottom(fit_pixels((w, h), (1920, 1080), 3), (w, h), (1920, 1080));
        assert_eq!(f(1920.0, 1080.0), (1.0, 0.0, 0.0));
        let (s, x, y) = f(1600.0, 900.0);
        assert!((s - 2.0 / 3.0).abs() < 1e-6);
        assert_eq!((x, y), (160.0, 180.0), "centred across, down on the bottom");
        let (s, x, y) = f(1280.0, 1024.0);
        assert!(
            (y + 1080.0 * s - 1024.0).abs() < 0.5,
            "bottom edge on the window's"
        );
        assert_eq!(x, 0.0);
    }

    #[test]
    fn hangar_ships_are_their_in_game_size() {
        // Owner, 2026-12-15: as big as in a zone, whatever the hangar's
        // scale: 36 screen pixels at the game's 1x.
        assert_eq!(ship_size(1, 1.0), 36.0);
        assert_eq!(ship_size(1, 2.0), 72.0);
        assert_eq!(ship_size(2, 1.0), 72.0);
    }

    #[test]
    fn a_full_size_ship_is_clicked_on_all_of_it() {
        let l = parse(include_str!("../../../../assets/hangar/layout.txt")).unwrap();
        let s = &l.spots[0];
        // The hangar at 2/3 size: a ship 36 screen pixels across covers 54
        // picture pixels, so 24 off its centre is still on it.
        assert_eq!(spot_at(&l, (s.x + 24, s.y), 1.5), Some(s.ship));
        assert_eq!(spot_at(&l, (s.x + 24, s.y), 1.0), None);
    }

    #[test]
    fn hangar_frames_follow_their_own_durations_and_loop() {
        let d = [70, 80, 70];
        assert_eq!(frame_at(0, &d), 0);
        assert_eq!(frame_at(69, &d), 0);
        assert_eq!(frame_at(70, &d), 1);
        assert_eq!(frame_at(149, &d), 1);
        assert_eq!(frame_at(150, &d), 2);
        assert_eq!(frame_at(220, &d), 0, "loops");
        assert_eq!(frame_at(5, &[]), 0);
        assert_eq!(frame_at(5, &[0, 0]), 0);
    }

    #[test]
    fn mouse_maps_back() {
        let f = fit((960.0, 540.0), (1920, 1080));
        assert_eq!(to_picture((480.0, 270.0), f), (960, 540));
    }

    #[test]
    fn hits() {
        let l = parse(include_str!("../../../../assets/hangar/layout.txt")).unwrap();
        let s = &l.spots[0];
        assert_eq!(spot_at(&l, (s.x, s.y), 1.0), Some(s.ship));
        assert_eq!(spot_at(&l, (960, 600), 1.0), None);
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
