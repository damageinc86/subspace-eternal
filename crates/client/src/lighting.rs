//! Light effects (Settings > Video > Light effects; owner's request,
//! 2026-11-28). Not in the original game, and purely a picture: nothing in
//! the simulation changes.
//!
//! Bullets, bombs, mines, shrapnel, thors, bursts, repels, engine exhaust,
//! rocket flames and explosions each give off light in the colour of the
//! picture they show at that moment (the average colour of the frame, made
//! bright). Two things show it:
//!
//! - a faint glow around the weapon or effect itself;
//! - map tiles near it are lit in its colour, fading with distance. The
//!   lights are first painted into a "light map" the size of the screen,
//!   then the tiles are drawn once more through it, adding the light on top
//!   of each tile's own colours (empty space stays black).
//!
//! The percentage sets the strength (0% = off, the original look).

use crate::art::{Art, Effect};
use crate::view;
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation, PipelineParams};
use macroquad::prelude::*;
use std::collections::HashMap;

/// A light at a place in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// World pixels (centre).
    pub x: f32,
    pub y: f32,
    /// Colour, each part 0.0-1.0.
    pub colour: [f32; 3],
    /// How far it reaches on the walls, in pixels.
    pub reach: f32,
    /// 0.0-1.0 (e.g. fading explosions).
    pub power: f32,
}

/// How far each kind of light reaches on the walls (pixels), and how much
/// of it shows as a glow around the light itself.
pub fn reach(effect: Effect) -> f32 {
    match effect {
        Effect::Bullets | Effect::Shrapnel => 56.0,
        Effect::Bombs | Effect::Mines => 88.0,
        Effect::Exhaust => 40.0,
        Effect::Rocket => 64.0,
        Effect::Repel => 96.0,
        Effect::Explosion | Effect::BombExplosion | Effect::EmpExplosion => 160.0,
        _ => 64.0,
    }
}

/// The average colour of a picture's visible pixels, brightened so its
/// strongest part is full; `None` if the frame is empty or nearly black.
pub fn frame_colour(art: &Art, effect: Effect, frame: u32) -> Option<[f32; 3]> {
    let sheet = art.effect(effect);
    let (x0, y0, w, h) = sheet.frame_rect(frame);
    let (mut sum, mut n) = ([0u64; 3], 0u64);
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            let p = sheet.image.get(x, y);
            if p[3] > 0 && (p[0] as u32 + p[1] as u32 + p[2] as u32) > 24 {
                for c in 0..3 {
                    sum[c] += p[c] as u64;
                }
                n += 1;
            }
        }
    }
    if n == 0 {
        return None;
    }
    let avg = sum.map(|s| s as f32 / n as f32 / 255.0);
    let top = avg.iter().cloned().fold(0.0f32, f32::max);
    (top > 0.05).then(|| avg.map(|c| c / top))
}

/// The light map's brightness at `distance` from a light reaching `reach`:
/// full at the centre, none at the edge, smooth in between.
pub fn falloff(distance: f32, reach: f32) -> f32 {
    if reach <= 0.0 || distance >= reach {
        return 0.0;
    }
    let t = 1.0 - distance / reach;
    t * t
}

const LIT_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec2 uv;
varying lowp vec4 color;
varying highp vec2 screen;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
    screen = gl_Position.xy * 0.5 + 0.5;
}"#;

const LIT_FRAGMENT: &str = r#"#version 100
precision mediump float;
varying lowp vec2 uv;
varying lowp vec4 color;
varying highp vec2 screen;
uniform sampler2D Texture;
uniform sampler2D Lightmap;
uniform float Strength;
uniform float FlipY;
void main() {
    vec4 tile = texture2D(Texture, uv);
    vec2 at = vec2(screen.x, mix(screen.y, 1.0 - screen.y, FlipY));
    vec3 light = texture2D(Lightmap, at).rgb;
    gl_FragColor = vec4(tile.rgb * light * Strength * 2.0, tile.a);
}"#;

const ADD_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
}"#;

const ADD_FRAGMENT: &str = r#"#version 100
precision mediump float;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
void main() {
    gl_FragColor = texture2D(Texture, uv) * color;
}"#;

/// Additive blending: light adds to what is already there.
fn additive() -> PipelineParams {
    PipelineParams {
        color_blend: Some(BlendState::new(
            Equation::Add,
            BlendFactor::Value(BlendValue::SourceAlpha),
            BlendFactor::One,
        )),
        alpha_blend: Some(BlendState::new(
            Equation::Add,
            BlendFactor::Zero,
            BlendFactor::One,
        )),
        ..Default::default()
    }
}

pub struct Lighting {
    /// A soft round spot (white in the middle, clear at the edge).
    spot: Texture2D,
    add: Option<Material>,
    lit: Option<Material>,
    map: Option<(RenderTarget, u32, u32)>,
    colours: HashMap<(Effect, u32), Option<[f32; 3]>>,
}

/// The light map is drawn at a quarter of the pixels (half each way): light
/// is soft, so this is invisible and much quicker.
const MAP_SCALE: f32 = 0.5;

impl Lighting {
    pub fn new() -> Self {
        const N: u16 = 64;
        let mut img = Image::gen_image_color(N, N, Color::new(0.0, 0.0, 0.0, 0.0));
        let c = (N as f32 - 1.0) / 2.0;
        for y in 0..N {
            for x in 0..N {
                let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
                let a = falloff(d, N as f32 / 2.0);
                img.set_pixel(x as u32, y as u32, Color::new(1.0, 1.0, 1.0, a));
            }
        }
        let spot = Texture2D::from_image(&img);
        spot.set_filter(FilterMode::Linear);
        // If the graphics card can't run the shaders, there is simply no
        // lighting.
        let add = load_material(
            ShaderSource::Glsl {
                vertex: ADD_VERTEX,
                fragment: ADD_FRAGMENT,
            },
            MaterialParams {
                pipeline_params: additive(),
                ..Default::default()
            },
        )
        .map_err(|e| {
            crate::freeze_log::event(format_args!("ERROR light effects off (glow shader): {e:?}"))
        })
        .ok();
        let lit = load_material(
            ShaderSource::Glsl {
                vertex: LIT_VERTEX,
                fragment: LIT_FRAGMENT,
            },
            MaterialParams {
                pipeline_params: additive(),
                uniforms: vec![
                    UniformDesc::new("Strength", UniformType::Float1),
                    UniformDesc::new("FlipY", UniformType::Float1),
                ],
                textures: vec!["Lightmap".to_owned()],
            },
        )
        .map_err(|e| {
            crate::freeze_log::event(format_args!("ERROR light effects off (wall shader): {e:?}"))
        })
        .ok();
        Self {
            spot,
            add,
            lit,
            map: None,
            colours: HashMap::new(),
        }
    }

    /// The light colour of a picture frame (worked out once, then kept).
    pub fn colour(&mut self, art: &Art, effect: Effect, frame: u32) -> Option<[f32; 3]> {
        *self
            .colours
            .entry((effect, frame))
            .or_insert_with(|| frame_colour(art, effect, frame))
    }

    /// Light the walls: paint the lights into the light map, then draw the
    /// tiles again through it with `draw_tiles` (world layer). `strength`
    /// is the setting, 0.0-1.0. `to_screen` places a world pixel.
    pub fn light_tiles(
        &mut self,
        lights: &[Light],
        strength: f32,
        to_screen: impl Fn(f32, f32) -> (f32, f32),
        draw_tiles: impl FnOnce(),
    ) {
        let (Some(add), Some(lit)) = (&self.add, &self.lit) else {
            return;
        };
        if strength <= 0.0 || lights.is_empty() {
            return;
        }
        let (w, h) = (view::world_w(), view::world_h());
        let (mw, mh) = (
            ((w * MAP_SCALE).ceil() as u32).max(1),
            ((h * MAP_SCALE).ceil() as u32).max(1),
        );
        if self.map.as_ref().is_none_or(|m| (m.1, m.2) != (mw, mh)) {
            let rt = render_target(mw, mh);
            rt.texture.set_filter(FilterMode::Linear);
            self.map = Some((rt, mw, mh));
        }
        let rt = self.map.as_ref().unwrap().0.clone();
        let mut camera = Camera2D::from_display_rect(Rect::new(0.0, 0.0, w, h));
        camera.render_target = Some(rt.clone());
        set_camera(&camera);
        clear_background(BLACK);
        gl_use_material(add);
        for l in lights {
            let (sx, sy) = to_screen(l.x, l.y);
            let r = l.reach;
            if sx + r < 0.0 || sy + r < 0.0 || sx - r > w || sy - r > h {
                continue;
            }
            let [cr, cg, cb] = l.colour;
            draw_texture_ex(
                &self.spot,
                sx - r,
                sy - r,
                Color::new(cr, cg, cb, l.power),
                DrawTextureParams {
                    dest_size: Some(vec2(r * 2.0, r * 2.0)),
                    ..Default::default()
                },
            );
        }
        gl_use_default_material();
        view::world_layer();
        lit.set_texture("Lightmap", rt.texture.clone());
        lit.set_uniform("Strength", strength);
        lit.set_uniform("FlipY", 0.0f32);
        gl_use_material(lit);
        draw_tiles();
        gl_use_default_material();
    }

    /// The faint glow around each light itself (world layer).
    pub fn glow(
        &self,
        lights: &[Light],
        strength: f32,
        to_screen: impl Fn(f32, f32) -> (f32, f32),
    ) {
        let Some(add) = &self.add else { return };
        if strength <= 0.0 {
            return;
        }
        gl_use_material(add);
        for l in lights {
            let (sx, sy) = to_screen(l.x, l.y);
            let r = (l.reach * 0.3).max(8.0);
            let [cr, cg, cb] = l.colour;
            draw_texture_ex(
                &self.spot,
                sx - r,
                sy - r,
                Color::new(cr, cg, cb, l.power * strength * 0.45),
                DrawTextureParams {
                    dest_size: Some(vec2(r * 2.0, r * 2.0)),
                    ..Default::default()
                },
            );
        }
        gl_use_default_material();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_fades_to_nothing_at_its_reach() {
        assert_eq!(falloff(0.0, 80.0), 1.0);
        assert_eq!(falloff(40.0, 80.0), 0.25);
        assert_eq!(falloff(80.0, 80.0), 0.0);
        assert_eq!(falloff(100.0, 80.0), 0.0);
        assert_eq!(falloff(5.0, 0.0), 0.0);
    }

    #[test]
    fn weapons_take_their_pictures_colours() {
        let art = Art::load(include_bytes!("../../../testdata/svs/svs.lvl"));
        // Every built-in bullet and bomb frame has a light colour, bright
        // at its strongest part.
        for (effect, frames) in [(Effect::Bullets, 40), (Effect::Bombs, 40)] {
            for f in 0..frames {
                let c = frame_colour(&art, effect, f).expect("a colour");
                let top = c.iter().cloned().fold(0.0f32, f32::max);
                assert!((top - 1.0).abs() < 1e-4, "{effect:?} {f}: {c:?}");
            }
        }
        // Level 1 bullets are red: red is their strongest part.
        let red = frame_colour(&art, Effect::Bullets, 0).unwrap();
        assert!(red[0] >= red[1] && red[0] >= red[2], "{red:?}");
    }
}
