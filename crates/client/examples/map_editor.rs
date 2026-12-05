//! Standalone map-making prototype using the game's own art and fonts.
#[path = "../src/art.rs"]
#[allow(dead_code)]
mod art;
#[path = "map_editor/document.rs"]
mod document;
#[path = "map_editor/generator.rs"]
mod generator;
#[path = "map_editor/tools.rs"]
mod tools;

use document::Document;
use macroquad::prelude::*;
use std::path::PathBuf;

const BUILTIN: &[u8] = include_bytes!("../../../assets/maps/svs.lvl");
const FONT: &[u8] = include_bytes!("../../../assets/fonts/SquarishSansCT-RegularSC.ttf");
const GREEN: Color = Color::new(0.40, 0.93, 0.35, 1.0);
const PANEL: Color = Color::new(0.025, 0.055, 0.045, 1.0);
const TEAL: Color = Color::new(0.0, 1.0, 0.85, 1.0);

fn conf() -> Conf {
    Conf {
        window_title: "Subspace Eternal | Map Engineering".into(),
        window_width: 1280,
        window_height: 800,
        window_resizable: true,
        ..Default::default()
    }
}

fn texture(bytes: &[u8]) -> Texture2D {
    let art = art::tileset_for(bytes);
    let tex = Texture2D::from_rgba8(art.width as u16, art.height as u16, &art.pixels);
    tex.set_filter(FilterMode::Nearest);
    tex
}

fn tile(tex: &Texture2D, id: u8, x: f32, y: f32, size: f32) {
    if let Some((sx, sy, sw, sh)) = art::tile_rect(id) {
        if (sx + sw) as f32 <= tex.width() && (sy + sh) as f32 <= tex.height() {
            draw_texture_ex(
                tex,
                x,
                y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(size, size)),
                    source: Some(Rect::new(sx as f32, sy as f32, sw as f32, sh as f32)),
                    ..Default::default()
                },
            );
            return;
        }
    }
    if id != 0 {
        draw_rectangle(x, y, size, size, Color::new(0.32, 0.22, 0.08, 1.0));
        if size >= 16.0 {
            draw_text(&id.to_string(), x + 1.0, y + size - 3.0, 12.0, WHITE);
        }
    }
}

fn label(font: Option<&Font>, text: &str, x: f32, y: f32, size: u16) {
    draw_text_ex(
        text,
        x,
        y,
        TextParams {
            font,
            font_size: size,
            color: GREEN,
            ..Default::default()
        },
    );
}

#[macroquad::main(conf)]
async fn main() {
    let source = std::env::args_os().nth(1).map(PathBuf::from);
    let output = std::env::args_os()
        .nth(2)
        .map_or_else(|| PathBuf::from("edited-map.lvl"), PathBuf::from);
    let mut status = String::from("Ready | Ctrl+S exports a new file");
    let bytes = match source {
        Some(ref path) => match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => {
                status = format!("Open failed: {e}");
                Vec::new()
            }
        },
        None => BUILTIN.to_vec(),
    };
    let mut doc = match Document::parse(&bytes) {
        Ok(doc) => doc,
        Err(e) => {
            status = format!("Open failed: {e}");
            Document::default()
        }
    };
    let mut can_save = !status.starts_with("Open failed");
    let mut tex = texture(&bytes);
    let font = load_ttf_font_from_bytes(FONT).ok();
    let mut origin = (480i32, 480i32);
    let mut size = 16.0f32;
    let mut selected = 1u8;
    let mut anchor = None;
    let mut tool = 0u8;
    let mut seed = 1u32;
    let mut preview = false;
    loop {
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        for (key, mode) in [
            (KeyCode::P, 0),
            (KeyCode::L, 1),
            (KeyCode::R, 2),
            (KeyCode::F, 3),
        ] {
            if !ctrl && is_key_pressed(key) {
                tool = mode;
                anchor = None;
                preview = false;
            }
        }
        if !ctrl && is_key_pressed(KeyCode::G) && can_save {
            preview = true;
            anchor = None;
            seed = seed.wrapping_add(1);
        }
        if is_key_pressed(KeyCode::Escape) {
            preview = false;
            anchor = None;
        }
        if ctrl && is_key_pressed(KeyCode::N) {
            preview = false;
            anchor = None;
            doc = Document::default();
            tex = texture(&[]);
            can_save = true;
            status = "New blank map | use a new output filename".into();
        }
        if ctrl && is_key_pressed(KeyCode::Z) {
            doc.undo();
        }
        if ctrl && is_key_pressed(KeyCode::Y) {
            doc.redo();
        }
        if ctrl && is_key_pressed(KeyCode::S) && can_save {
            use std::io::Write;
            let result = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&output)
                .and_then(|mut file| file.write_all(&doc.encode()));
            status = match result {
                Ok(()) => format!("Exported {}", output.display()),
                Err(e) => format!("Export failed: {e} (choose an unused output path)"),
            };
        }
        let left = 208.0;
        let top = 64.0;
        let width = (screen_width() - left - 12.0).max(0.0);
        let height = (screen_height() - top - 50.0).max(0.0);
        let mouse = mouse_position();
        let cols = (width / size).floor() as i32;
        let rows = (height / size).floor() as i32;
        let canvas = Rect::new(left, top, cols as f32 * size, rows as f32 * size);
        let inside = canvas.contains(vec2(mouse.0, mouse.1));
        if inside {
            let wheel = mouse_wheel().1;
            if wheel != 0.0 {
                let next = (size * if wheel > 0.0 { 2.0 } else { 0.5 }).clamp(4.0, 64.0);
                origin.0 += ((mouse.0 - left) / size) as i32 - ((mouse.0 - left) / next) as i32;
                origin.1 += ((mouse.1 - top) / size) as i32 - ((mouse.1 - top) / next) as i32;
                size = next;
            }
        }
        let speed = if is_key_down(KeyCode::LeftShift) {
            8
        } else {
            1
        };
        for (key, dx, dy) in [
            (KeyCode::Left, -speed, 0),
            (KeyCode::Right, speed, 0),
            (KeyCode::Up, 0, -speed),
            (KeyCode::Down, 0, speed),
        ] {
            if is_key_down(key) {
                origin.0 += dx;
                origin.1 += dy;
            }
        }
        let cols = (width / size).floor() as i32;
        let rows = (height / size).floor() as i32;
        origin.0 = origin.0.clamp(0, (1024 - cols).max(0));
        origin.1 = origin.1.clamp(0, (1024 - rows).max(0));
        let canvas = Rect::new(left, top, cols as f32 * size, rows as f32 * size);
        clear_background(Color::new(0.015, 0.023, 0.025, 1.0));
        draw_rectangle(0.0, 0.0, screen_width(), 52.0, PANEL);
        label(
            font.as_ref(),
            "SUBSPACE ETERNAL   /   MAP ENGINEERING",
            16.0,
            32.0,
            24,
        );
        draw_rectangle(8.0, top, 190.0, height, PANEL);
        draw_rectangle_lines(8.0, top, 190.0, height, 2.0, GRAY);
        label(font.as_ref(), "TILE PALETTE", 16.0, top + 20.0, 16);
        for n in 0..=255u16 {
            let x = 16.0 + f32::from(n % 10) * 17.0;
            let y = top + 32.0 + f32::from(n / 10) * 17.0;
            if y + 16.0 > top + height {
                break;
            }
            let r = Rect::new(x, y, 16.0, 16.0);
            tile(&tex, n as u8, x, y, 16.0);
            if selected == n as u8 {
                draw_rectangle_lines(x, y, 16.0, 16.0, 2.0, TEAL);
            }
            if r.contains(vec2(mouse.0, mouse.1)) && is_mouse_button_pressed(MouseButton::Left) {
                selected = n as u8;
            }
        }
        let generation = if preview {
            let layout = generator::Layout::generate(seed, true);
            let start = (
                origin.0.min(1024 - generator::WIDTH as i32) as u16,
                origin.1.min(1024 - generator::HEIGHT as i32) as u16,
            );
            let cells = layout.cells(start, 1);
            if is_key_pressed(KeyCode::Enter) && layout.connected() {
                doc.paint_many(cells.iter().copied());
                preview = false;
                status = format!("Generated seed {seed}; Ctrl+Z reverts");
            }
            Some(
                cells
                    .into_iter()
                    .collect::<std::collections::BTreeMap<_, _>>(),
            )
        } else {
            None
        };
        if canvas.contains(vec2(mouse.0, mouse.1)) && can_save && !preview {
            let p = (
                (origin.0 + ((mouse.0 - left) / size) as i32) as u16,
                (origin.1 + ((mouse.1 - top) / size) as i32) as u16,
            );
            if is_mouse_button_pressed(MouseButton::Middle) {
                selected = doc.get(p);
            } else if is_mouse_button_down(MouseButton::Right) {
                doc.paint(p, 0);
            } else if tool == 0 && is_mouse_button_down(MouseButton::Left) {
                doc.paint(p, selected);
            } else if is_mouse_button_pressed(MouseButton::Left) {
                if tool == 3 {
                    let cells = tools::fill(&doc, p, selected);
                    doc.paint_many(cells.into_iter().map(|p| (p, selected)));
                } else if let Some(a) = anchor.take() {
                    let cells = if tool == 1 {
                        tools::line(a, p)
                    } else {
                        tools::rectangle(a, p, false)
                    };
                    doc.paint_many(cells.into_iter().map(|p| (p, selected)));
                } else {
                    anchor = Some(p);
                }
            }
        }
        for y in 0..rows {
            for x in 0..cols {
                let p = ((origin.0 + x) as u16, (origin.1 + y) as u16);
                let sx = left + x as f32 * size;
                let sy = top + y as f32 * size;
                let generated = generation.as_ref().and_then(|cells| cells.get(&p));
                tile(
                    &tex,
                    generated.copied().unwrap_or_else(|| doc.get(p)),
                    sx,
                    sy,
                    size,
                );
                if generated.is_some() {
                    draw_rectangle(sx, sy, size, size, Color::new(0.0, 0.6, 0.5, 0.14));
                }
                if anchor == Some(p) {
                    draw_rectangle_lines(sx, sy, size, size, 2.0, TEAL);
                }
                if size >= 16.0 {
                    draw_rectangle_lines(sx, sy, size, size, 0.5, PANEL);
                }
            }
        }
        draw_rectangle_lines(canvas.x, canvas.y, canvas.w, canvas.h, 1.0, GRAY);
        let bottom = screen_height() - 28.0;
        let tool_name = ["Pencil", "Line", "Rectangle", "Fill"][usize::from(tool)];
        let hint = if preview {
            format!("PREVIEW seed {seed}: Enter replaces tinted area; Esc cancels; G rerolls")
        } else {
            format!("{tool_name} | {status}")
        };
        label(
            font.as_ref(),
            &format!(
                "TILE {selected:03} | X {} Y {} | {size:.0} PX | {hint}",
                origin.0, origin.1
            ),
            12.0,
            bottom,
            15,
        );
        draw_text(
            "P pencil | L line | R rectangle | F fill | G generate | Arrows pan | Wheel zoom | Ctrl+N/Z/Y/S",
            12.0,
            screen_height() - 9.0,
            16.0,
            GREEN,
        );
        next_frame().await;
    }
}
