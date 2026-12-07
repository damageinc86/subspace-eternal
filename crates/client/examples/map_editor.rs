//! Standalone map-making prototype using the game's own art and fonts.
#[path = "../src/art.rs"]
#[allow(dead_code)]
mod art;
#[path = "map_editor/blueprint.rs"]
mod blueprint;
#[path = "map_editor/collision.rs"]
mod collision;
#[path = "map_editor/document.rs"]
mod document;
#[path = "map_editor/egfx.rs"]
mod egfx;
#[path = "map_editor/generator.rs"]
mod generator;
#[path = "map_editor/graphics_browser.rs"]
mod graphics_browser;
#[path = "map_editor/heading_font.rs"]
mod heading_font;
#[path = "../src/lvz.rs"]
#[allow(dead_code)]
mod lvz;
#[path = "map_editor/material.rs"]
mod material;
#[path = "map_editor/object.rs"]
mod object;
#[path = "map_editor/pixel_editor.rs"]
mod pixel_editor;
#[path = "map_editor/selection.rs"]
mod selection;
#[path = "map_editor/tileset.rs"]
mod tileset;
#[path = "map_editor/tools.rs"]
mod tools;
#[path = "map_editor/validation.rs"]
mod validation;

use document::{Document, SectorKind};
use macroquad::prelude::*;
use std::path::PathBuf;

const FONT: &[u8] = include_bytes!("../../../assets/fonts/SquarishSansCT-RegularSC.ttf");
const GREEN: Color = Color::new(0.40, 0.93, 0.35, 1.0);
const PANEL: Color = Color::new(0.075, 0.086, 0.098, 1.0);
const CHROME: Color = Color::new(0.11, 0.125, 0.14, 1.0);
const EDGE: Color = Color::new(0.25, 0.29, 0.32, 1.0);
const INK: Color = Color::new(0.82, 0.86, 0.88, 1.0);
const TEAL: Color = Color::new(0.0, 1.0, 0.85, 1.0);

// Preferences are separate from arena files and never modify map contents.
// Use the Windows common file dialog without adding a GUI dependency.
#[cfg(target_os = "windows")]
fn browse_map_path(initial: &str, save: bool) -> Result<Option<String>, String> {
    let filter = if save {
        "Eternal arena (*.elvl)|*.elvl"
    } else {
        "Arena maps (*.lvl;*.elvl;*.elv)|*.lvl;*.elvl;*.elv"
    };
    browse_file(initial, save, filter, "elvl", "Arena map")
}

#[cfg(target_os = "windows")]
fn browse_file(
    initial: &str,
    save: bool,
    filter: &str,
    extension: &str,
    title: &str,
) -> Result<Option<String>, String> {
    use std::os::windows::process::CommandExt as _;
    let script = r#"
Add-Type -AssemblyName System.Windows.Forms
if ($env:ETERNAL_DIALOG_SAVE -eq '1') {
    $d = New-Object System.Windows.Forms.SaveFileDialog
    $d.DefaultExt = $env:ETERNAL_DIALOG_EXTENSION
    $d.AddExtension = $true
    $d.OverwritePrompt = $true
} else {
    $d = New-Object System.Windows.Forms.OpenFileDialog
    $d.CheckFileExists = $true
}
$d.Filter = $env:ETERNAL_DIALOG_FILTER
$d.Title = $env:ETERNAL_DIALOG_TITLE
$d.RestoreDirectory = $true
if ([System.IO.Directory]::Exists($env:ETERNAL_INITIAL_FILE)) {
    $d.InitialDirectory = $env:ETERNAL_INITIAL_FILE
} else {
    $d.FileName = $env:ETERNAL_INITIAL_FILE
}
if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
    [Console]::WriteLine($d.FileName)
}
"#;
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", script])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .env("ETERNAL_INITIAL_FILE", initial)
        .env("ETERNAL_DIALOG_FILTER", filter)
        .env("ETERNAL_DIALOG_EXTENSION", extension)
        .env("ETERNAL_DIALOG_TITLE", title)
        .env("ETERNAL_DIALOG_SAVE", if save { "1" } else { "0" })
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let path = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    let path = path.trim_end_matches(['\r', '\n']);
    Ok((!path.is_empty()).then(|| path.to_owned()))
}

fn workspace_preferences_path() -> PathBuf {
    let root = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    root.join("subspace-eternal").join("map-editor-layout.txt")
}

fn parse_workspace_preferences(text: &str) -> Option<[f32; 21]> {
    let mut values: Vec<f32> = text
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    if values.len() == 8 {
        values.extend([0.0, 150.0, 240.0]);
    }
    if values.len() == 11 {
        values.extend([0.0, 150.0, 360.0]);
    }
    if values.len() == 14 {
        values.extend([0.0, 1.0, 2.0]);
    }
    if values.len() == 17 {
        values.push(20.0);
    }
    if values.len() == 18 {
        values.push(402.0);
    }
    if values.len() == 19 {
        values.extend([1.0, 1.0]);
    }
    let values: [f32; 21] = values.try_into().ok()?;
    let mut order = [values[14], values[15], values[16]];
    order.sort_by(f32::total_cmp);
    if order != [0.0, 1.0, 2.0] {
        return None;
    }
    values
        .iter()
        .all(|value| value.is_finite())
        .then_some(values)
}

// Compare the serialized assets, including edits that do not touch map tiles.
#[derive(PartialEq, Eq)]
struct AssetSnapshot {
    tileset: Result<Option<Vec<u8>>, &'static str>,
    graphics: graphics_browser::ArenaPayload,
}

impl AssetSnapshot {
    fn capture(atlas: Option<&tileset::Extension>, graphics: &graphics_browser::Browser) -> Self {
        Self {
            tileset: atlas.map(tileset::Extension::encode).transpose(),
            graphics: graphics.arena_payload(),
        }
    }
}

// Seven desktop menus share a uniform width, with space for six 16-pixel
// bitmap glyphs at normal window sizes. Clamp the dropdown to the viewport.
fn desktop_menu_width(window_width: f32) -> f32 {
    ((window_width - 16.0) / 7.0 - 4.0)
        .floor()
        .clamp(40.0, 108.0)
}

fn desktop_dropdown(window_width: f32, menu_x: f32) -> (f32, f32) {
    let width = (window_width - 16.0).clamp(40.0, 400.0);
    (menu_x.min((window_width - width - 8.0).max(8.0)), width)
}

fn draw_canvas_size(edge: u16) {
    draw_status_text(
        &format!("Canvas size: {edge} x {edge}"),
        Rect::new(12.0, screen_height() - 24.0, 162.0, 20.0),
        GREEN,
    );
}

fn visible_tiles(span: f32, size: f32, edge: u16) -> i32 {
    if span + 0.001 >= size * f32::from(edge) {
        i32::from(edge)
    } else {
        (span / size).floor() as i32
    }
}

fn draw_marquee(
    canvas: Rect,
    origin: (i32, i32),
    size: f32,
    a: document::Position,
    b: document::Position,
) {
    let x = [a.0.min(b.0), a.0.max(b.0) + 1]
        .map(|tile| canvas.x + (i32::from(tile) - origin.0) as f32 * size);
    let y = [a.1.min(b.1), a.1.max(b.1) + 1]
        .map(|tile| canvas.y + (i32::from(tile) - origin.1) as f32 * size);
    let phase = (get_time() * 24.0) as i32;
    for (horizontal, cross, ends, along, across) in [
        (
            true,
            y[0],
            x,
            [canvas.x, canvas.x + canvas.w],
            [canvas.y, canvas.y + canvas.h],
        ),
        (
            true,
            y[1],
            x,
            [canvas.x, canvas.x + canvas.w],
            [canvas.y, canvas.y + canvas.h],
        ),
        (
            false,
            x[0],
            y,
            [canvas.y, canvas.y + canvas.h],
            [canvas.x, canvas.x + canvas.w],
        ),
        (
            false,
            x[1],
            y,
            [canvas.y, canvas.y + canvas.h],
            [canvas.x, canvas.x + canvas.w],
        ),
    ] {
        if cross < across[0] || cross > across[1] {
            continue;
        }
        let mut start = ends[0].max(along[0]).ceil() as i32;
        let stop = ends[1].min(along[1]).floor() as i32;
        while start < stop {
            let offset = (start - ends[0].floor() as i32 + phase).rem_euclid(8);
            let end = (start + 4 - offset % 4).min(stop);
            let color = if offset < 4 { WHITE } else { BLACK };
            if horizontal {
                draw_line(start as f32, cross, end as f32, cross, 2.0, color);
            } else {
                draw_line(cross, start as f32, cross, end as f32, 2.0, color);
            }
            start = end;
        }
    }
}

fn draw_grid_assist(canvas: Rect, origin: (i32, i32), tile_size: f32) {
    let x = [256, 768].map(|tile| canvas.x + (tile - origin.0) as f32 * tile_size);
    let y = [256, 768].map(|tile| canvas.y + (tile - origin.1) as f32 * tile_size);
    let right = canvas.x + canvas.w;
    let bottom = canvas.y + canvas.h;
    for line_x in x {
        let start = y[0].max(canvas.y);
        let end = y[1].min(bottom);
        if line_x >= canvas.x && line_x <= right && start < end {
            draw_line(line_x, start, line_x, end, 3.0, TEAL);
        }
    }
    for line_y in y {
        let start = x[0].max(canvas.x);
        let end = x[1].min(right);
        if line_y >= canvas.y && line_y <= bottom && start < end {
            draw_line(start, line_y, end, line_y, 3.0, TEAL);
        }
    }
}

fn cursor_tile(
    pointer: Vec2,
    canvas: Rect,
    origin: (i32, i32),
    tile_size: f32,
) -> Option<document::Position> {
    let offset = pointer - vec2(canvas.x, canvas.y);
    if offset.x < 0.0 || offset.y < 0.0 || offset.x >= canvas.w || offset.y >= canvas.h {
        return None;
    }
    Some((
        (origin.0 + (offset.x / tile_size) as i32) as u16,
        (origin.1 + (offset.y / tile_size) as i32) as u16,
    ))
}

// Keep status text inside its allocated segment, including non-ASCII paths.
fn fit_status_text(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(text) <= width {
        return text.to_owned();
    }
    if measure("...") > width {
        return String::new();
    }
    let mut end = text.len();
    while end > 0 {
        end = text[..end].char_indices().next_back().map_or(0, |(i, _)| i);
        let shortened = format!("{}...", &text[..end]);
        if measure(&shortened) <= width {
            return shortened;
        }
    }
    "...".into()
}

// Preserve the unsaved-change marker even when a filename is shortened.
fn fit_tab_name(name: &str, dirty: bool, width: f32, measure: impl Fn(&str) -> f32) -> String {
    if !dirty {
        return fit_status_text(name, width, measure);
    }
    if width < measure("*") {
        return String::new();
    }
    let shortened = fit_status_text(name, width, |s| measure(&format!("{s} *")));
    if shortened.is_empty() {
        "*".into()
    } else {
        format!("{shortened} *")
    }
}

// Sparse rendering preserves the old row-major drawing order and includes
// collision-only tiles. Geometry revisions invalidate the cache on edits.
#[derive(Default)]
struct SparseCanvas {
    revision: u64,
    positions: Vec<document::Position>,
}

impl SparseCanvas {
    fn positions(&mut self, doc: &Document) -> &[document::Position] {
        let revision = doc.geometry_revision();
        if self.revision != revision {
            self.positions.clear();
            self.positions.extend(doc.occupied_positions());
            self.positions.sort_unstable_by_key(|&(x, y)| (y, x));
            self.positions.dedup();
            self.revision = revision;
        }
        &self.positions
    }
}

// Emit contiguous solid spans instead of one rectangle per mask pixel.
// A wider integer permits a run of all sixteen bits without overflow.
fn mask_row_spans(row: u16) -> impl Iterator<Item = (u32, u32)> {
    let mut bits = u32::from(row);
    std::iter::from_fn(move || {
        if bits == 0 {
            return None;
        }
        let start = bits.trailing_zeros();
        let length = (bits >> start).trailing_ones();
        bits &= !(((1u32 << length) - 1) << start);
        Some((start, length))
    })
}

fn draw_status_text(text: &str, rect: Rect, color: Color) {
    let text = fit_status_text(text, rect.w.max(0.0), |s| {
        measure_text(s, None, 15, 1.0).width
    });
    draw_text(&text, rect.x, rect.y + 15.0, 15.0, color);
}

// Context controls share the 28-pixel toolbar row with the tool label.
// When the canvas is narrow, preserve the existing sidebar controls.
fn context_control_position(left: f32, top: f32, width: f32, symmetry: bool) -> Vec2 {
    if symmetry {
        if width >= 432.0 {
            vec2(left + 312.0, 120.0)
        } else {
            vec2(8.0, top + 390.0)
        }
    } else if width >= 300.0 {
        vec2(left + 132.0, 120.0)
    } else {
        vec2(8.0, top + 424.0)
    }
}

// All dockable panels use the same silver title treatment and reserve
// space for their existing close and composite controls.
fn draw_panel_header(
    headings: &heading_font::Headings,
    title: &str,
    rect: Rect,
    reserved_right: f32,
) {
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, CHROME);
    draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.0, EDGE);
    let text = Rect::new(
        rect.x + 10.0,
        rect.y,
        (rect.w - reserved_right - 16.0).max(0.0),
        rect.h,
    );
    if !headings.draw(title, text, heading_font::HeadingTone::Silver) {
        draw_status_text(
            title,
            Rect::new(text.x, text.y + (text.h - 20.0) * 0.5, text.w, 20.0),
            INK,
        );
    }
}

fn button(x: f32, y: f32, w: f32, name: &str, active: bool) -> bool {
    panel_button(x, y, w, name, active, true)
}

fn panel_button(x: f32, y: f32, w: f32, name: &str, active: bool, input: bool) -> bool {
    styled_button(x, y, w, name, active, input, None)
}

fn styled_button(
    x: f32,
    y: f32,
    w: f32,
    name: &str,
    active: bool,
    input: bool,
    font: Option<&SubspaceFont>,
) -> bool {
    let r = Rect::new(x, y, w, 28.0);
    let (mx, my) = mouse_position();
    let hover = r.contains(vec2(mx, my));
    let fill = if active {
        Color::new(0.10, 0.21, 0.13, 1.0)
    } else if hover {
        Color::new(0.18, 0.21, 0.23, 1.0)
    } else {
        CHROME
    };
    draw_rectangle(x, y, w, 28.0, fill);
    draw_rectangle_lines(x, y, w, 28.0, 1.0, if active { GREEN } else { EDGE });
    draw_line(x + 2.0, y + 2.0, x + w - 2.0, y + 2.0, 1.0, EDGE);
    let bitmap_drawn = font.is_some_and(|f| {
        f.draw_centered(
            name,
            Rect::new(x + 4.0, y + 4.0, w - 8.0, 20.0),
            u16::from(active),
        )
    });
    if !bitmap_drawn {
        let mut font_size = 16u16;
        while font_size > 10 && measure_text(name, None, font_size, 1.0).width > w - 8.0 {
            font_size -= 1;
        }
        let text_width = measure_text(name, None, font_size, 1.0).width;
        draw_text(
            name,
            x + ((w - text_width) * 0.5).max(4.0),
            y + 14.0 + f32::from(font_size) * 0.32,
            f32::from(font_size),
            if active { GREEN } else { INK },
        );
    }
    input && is_mouse_button_pressed(MouseButton::Left) && hover
}

// Small vector glyphs stay crisp at every window resolution.
const MOVE_TOOL: u8 = 18;
const TOOL_NAMES: [&str; 19] = [
    "Pencil",
    "Line",
    "Rectangle",
    "Fill",
    "Erase",
    "Marquee",
    "Solid rectangle",
    "Ellipse",
    "Solid ellipse",
    "Polygon",
    "Sector",
    "Lasso",
    "Magic wand",
    "Hand",
    "Zoom",
    "Eyedropper",
    "Replace brush",
    "Airbrush",
    "Move",
];
const TOOL_RAIL: [usize; 19] = [
    18, 14, 5, 11, 12, 9, 13, 0, 15, 4, 3, 17, 16, 1, 2, 7, 6, 8, 10,
];

fn tool_button(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    kind: usize,
    active: bool,
    font: Option<&SubspaceFont>,
) -> bool {
    let bounds = Rect::new(x, y, width, height);
    let hovered = bounds.contains(mouse_position().into());
    let fill = if active {
        Color::new(0.10, 0.21, 0.13, 1.0)
    } else if hovered {
        PANEL
    } else {
        CHROME
    };
    draw_rectangle(x, y, width, height, fill);
    draw_rectangle_lines(x, y, width, height, 1.0, if active { GREEN } else { EDGE });
    let clicked = hovered && is_mouse_button_pressed(MouseButton::Left);
    let color = if active { GREEN } else { INK };
    let cx = x + if width > 30.0 { 15.0 } else { width * 0.5 };
    let cy = y + height * 0.5;
    match kind {
        0 => {
            draw_line(cx - 6.0, cy + 6.0, cx + 5.0, cy - 5.0, 3.0, color);
            draw_line(cx - 7.0, cy + 7.0, cx - 3.0, cy + 6.0, 1.0, color);
        }
        1 => draw_line(cx - 7.0, cy + 6.0, cx + 7.0, cy - 6.0, 2.0, color),
        2 => draw_rectangle_lines(cx - 7.0, cy - 6.0, 14.0, 12.0, 1.5, color),
        5 => {
            for offset in [-7.0, -2.0, 3.0] {
                draw_line(
                    cx + offset,
                    cy - 6.0,
                    cx + offset + 3.0,
                    cy - 6.0,
                    1.5,
                    color,
                );
                draw_line(
                    cx + offset,
                    cy + 6.0,
                    cx + offset + 3.0,
                    cy + 6.0,
                    1.5,
                    color,
                );
            }
            for offset in [-6.0, -1.5, 3.0] {
                draw_line(
                    cx - 7.0,
                    cy + offset,
                    cx - 7.0,
                    cy + offset + 3.0,
                    1.5,
                    color,
                );
                draw_line(
                    cx + 6.0,
                    cy + offset,
                    cx + 6.0,
                    cy + offset + 3.0,
                    1.5,
                    color,
                );
            }
        }
        3 => {
            draw_line(cx, cy - 7.0, cx - 7.0, cy, 2.0, color);
            draw_line(cx - 7.0, cy, cx, cy + 6.0, 2.0, color);
            draw_line(cx, cy + 6.0, cx + 7.0, cy, 2.0, color);
            draw_line(cx + 7.0, cy, cx, cy - 7.0, 2.0, color);
            draw_circle(cx + 8.0, cy + 7.0, 2.0, color);
        }
        4 => {
            draw_line(cx - 6.0, cy + 4.0, cx + 3.0, cy - 5.0, 6.0, color);
            draw_line(cx - 7.0, cy + 7.0, cx + 7.0, cy + 7.0, 1.0, color);
        }
        6 => draw_rectangle(cx - 7.0, cy - 6.0, 14.0, 12.0, color),
        7 => draw_ellipse_lines(cx, cy, 8.0, 5.0, 0.0, 1.5, color),
        8 => draw_ellipse(cx, cy, 8.0, 5.0, 0.0, color),
        9 => draw_poly_lines(cx, cy, 5, 8.0, -90.0, 1.5, color),
        11 => {
            draw_ellipse_lines(cx, cy - 1.0, 7.0, 5.0, -0.2, 1.4, color);
            draw_line(cx + 1.0, cy + 4.0, cx + 6.0, cy + 8.0, 1.5, color);
        }
        12 => {
            draw_line(cx - 6.0, cy + 6.0, cx + 4.0, cy - 4.0, 2.0, color);
            draw_line(cx + 1.0, cy - 6.0, cx + 7.0, cy - 6.0, 1.0, color);
            draw_line(cx + 4.0, cy - 9.0, cx + 4.0, cy - 3.0, 1.0, color);
        }
        13 => {
            draw_rectangle_lines(cx - 5.0, cy - 2.0, 10.0, 8.0, 1.5, color);
            for finger in [-4.0, 0.0, 4.0] {
                draw_line(cx + finger, cy - 3.0, cx + finger, cy - 7.0, 1.4, color);
            }
        }
        14 => {
            draw_circle_lines(cx - 2.0, cy - 2.0, 5.0, 1.6, color);
            draw_line(cx + 2.0, cy + 2.0, cx + 7.0, cy + 7.0, 2.0, color);
        }
        15 => {
            draw_line(cx - 6.0, cy + 6.0, cx + 3.0, cy - 3.0, 2.0, color);
            draw_line(cx + 2.0, cy - 2.0, cx + 6.0, cy - 6.0, 5.0, color);
        }
        16 => {
            draw_rectangle_lines(cx - 7.0, cy - 6.0, 8.0, 8.0, 1.3, color);
            draw_rectangle(cx, cy - 1.0, 7.0, 7.0, color);
        }
        17 => {
            for (x, y) in [
                (-6.0, -4.0),
                (0.0, -6.0),
                (5.0, -2.0),
                (-3.0, 0.0),
                (2.0, 3.0),
                (-5.0, 6.0),
                (6.0, 6.0),
            ] {
                draw_circle(cx + x, cy + y, 1.2, color);
            }
        }
        18 => {
            for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let tip = vec2(cx + dx * 8.0, cy + dy * 8.0);
                let base = tip - vec2(dx, dy) * 3.5;
                draw_line(cx, cy, tip.x, tip.y, 1.5, color);
                for side in [-1.0, 1.0] {
                    let end = base + vec2(-dy, dx) * 3.0 * side;
                    draw_line(tip.x, tip.y, end.x, end.y, 1.5, color);
                }
            }
        }
        _ => {
            draw_rectangle_lines(cx - 7.0, cy - 7.0, 14.0, 14.0, 1.5, color);
            draw_line(cx - 7.0, cy, cx + 7.0, cy, 1.0, color);
            draw_line(cx, cy - 7.0, cx, cy + 7.0, 1.0, color);
        }
    }
    let name = TOOL_NAMES[kind];
    if width > 30.0
        && !font.is_some_and(|f| {
            f.draw(
                name,
                Rect::new(x + 30.0, cy - 8.0, width - 34.0, 16.0),
                u16::from(active),
            )
        })
    {
        let font_size = [14u16, 13, 12, 11]
            .into_iter()
            .find(|&size| measure_text(name, None, size, 1.0).width <= width - 34.0)
            .unwrap_or(10);
        draw_text(
            name,
            x + 30.0,
            cy + f32::from(font_size) * 0.32,
            f32::from(font_size),
            color,
        );
    }
    clicked
}

// New-file saves only: never overwrite an existing arena or its artwork.
fn write_new(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(e);
    }
    Ok(())
}

/// Normal legacy Save is allowed to replace its own source, but writes
/// a complete temporary file first so a failed write cannot truncate it.
fn save_legacy(
    doc: &Document,
    graphics: &graphics_browser::Browser,
    atlas: Option<&tileset::Extension>,
    target: &std::path::Path,
) -> Result<(), String> {
    if graphics.has_graphics()
        || atlas
            .is_some_and(|a| a.requires_etz(doc.used_tile_ids()) || !a.collision_masks.is_empty())
    {
        return Err("Legacy Save would discard native features; use Save As .elvl".into());
    }
    let mut bytes = doc.legacy_export().map_err(str::to_owned)?;
    if let Some(a) = atlas.filter(|a| !a.base_bmp.is_empty()) {
        let old_len = if bytes.starts_with(b"BM") {
            u32::from_le_bytes(bytes[2..6].try_into().unwrap()) as usize
        } else {
            0
        };
        let records = bytes.get(old_len..).ok_or("Invalid embedded bitmap")?;
        let mut with_bitmap = a.base_bmp.clone();
        with_bitmap.extend_from_slice(records);
        bytes = with_bitmap;
    }
    let mut temporary = target.as_os_str().to_os_string();
    temporary.push(format!(".saving-{}", std::process::id()));
    let temporary = PathBuf::from(temporary);
    write_new(&temporary, &bytes).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&temporary, target) {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("Legacy Save failed; original retained: {e}"));
    }
    Ok(())
}

/// Both native conversion commands use the same upgrade pipeline.
fn convert_legacy(
    doc: &Document,
    graphics: &mut graphics_browser::Browser,
    atlas: Option<&tileset::Extension>,
    target: &std::path::Path,
    root: &std::path::Path,
) -> Result<(tileset::Extension, usize), String> {
    if atlas.is_none() && !doc.metadata().tileset.is_empty() {
        return Err("Load the associated tileset first".into());
    }
    let mut staged = atlas.cloned().unwrap_or_default();
    if staged.base_bmp.is_empty() {
        staged.base_bmp = library_base_bmp(doc)?;
    }
    let art = art::tileset_for(&staged.base_bmp);
    let palette = image::RgbaImage::from_raw(art.width, art.height, art.pixels)
        .ok_or("Invalid legacy palette pixels")?;
    let masks = staged
        .legacy_collision_candidates(&palette, 1..=161)
        .map_err(str::to_owned)?;
    let mut staged_history = tileset::History::default();
    staged_history
        .collision_upgrade(&mut staged, &masks)
        .map_err(str::to_owned)?;
    let mut map = collision::compile(doc, Some(&staged)).map_err(str::to_owned)?;
    collision::add_graphics(&mut map, doc.edge(), graphics.collision_package()?)
        .map_err(str::to_owned)?;
    save_arena(doc, graphics, Some(&staged), target, root, false)?;
    Ok((staged, masks.len()))
}

// Publish new, immutable sidecars before replacing the map. The old
// map always points at its old sidecars, even if the process stops mid-save.
fn publish_arena(
    target: &std::path::Path,
    sidecars: &[(PathBuf, Vec<u8>)],
    map_bytes: &[u8],
    replace: bool,
) -> Result<(), String> {
    if (replace && !target.is_file()) || (!replace && target.exists()) {
        return Err("Arena output is missing or already exists; use Save As".into());
    }
    if sidecars.iter().any(|(path, _)| path.exists()) {
        return Err("Sidecar output exists; choose an unused filename".into());
    }
    let mut temporary = target.as_os_str().to_os_string();
    temporary.push(format!(".saving-{}", std::process::id()));
    let temporary = PathBuf::from(temporary);
    let map_path = if replace { &temporary } else { target };
    let mut written = Vec::new();
    let result = (|| -> std::io::Result<()> {
        for (path, bytes) in sidecars {
            write_new(path, bytes)?;
            written.push(path.as_path());
        }
        write_new(map_path, map_bytes)?;
        written.push(map_path);
        if replace {
            std::fs::rename(map_path, target)?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        let failures: Vec<_> = written
            .into_iter()
            .filter_map(|p| {
                std::fs::remove_file(p)
                    .err()
                    .map(|e| format!("{}: {e}", p.display()))
            })
            .collect();
        return Err(format!(
            "Save failed: {e}; cleanup errors: {}",
            failures.join("; ")
        ));
    }
    Ok(())
}

/// Allocate a new sidecar revision without overwriting any previous asset.
/// Old revisions may be shared with other arenas and are never deleted.
fn sidecar_path(
    target: &std::path::Path,
    extension: &str,
    replace: bool,
) -> Result<PathBuf, String> {
    if !replace {
        return Ok(target.with_extension(extension));
    }
    let stem = target
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Invalid arena filename")?;
    for revision in 1..=100_000 {
        let path = target.with_file_name(format!("{stem}-r{revision}.{extension}"));
        if !path.exists() {
            return Ok(path);
        }
    }
    Err("No free asset revision; use Save As".into())
}

fn save_arena(
    doc: &Document,
    graphics: &mut graphics_browser::Browser,
    atlas: Option<&tileset::Extension>,
    target: &std::path::Path,
    root: &std::path::Path,
    replace: bool,
) -> Result<(), String> {
    let mut snapshot = doc.clone();
    let mut metadata = doc.metadata().clone();
    if !metadata.objects.is_empty() {
        let source_root = std::fs::canonicalize(if root.as_os_str().is_empty() {
            std::path::Path::new(".")
        } else {
            root
        })
        .map_err(|e| e.to_string())?;
        let dest_root = std::fs::canonicalize(
            target
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| std::path::Path::new(".")),
        )
        .map_err(|e| e.to_string())?;
        if source_root != dest_root {
            return Err("Object dependencies must remain in the same directory until asset packaging is implemented".into());
        }
    }
    let mut sidecars = Vec::new();
    if let Some(bytes) = graphics.arena_payload()? {
        let path = sidecar_path(target, "egfx", replace)?;
        metadata.graphics = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Invalid EGFX filename")?
            .to_owned();
        sidecars.push((path, bytes.to_vec()));
    } else {
        metadata.graphics.clear();
    }
    let has_extended_ids = doc.used_tile_ids().any(|id| id >= tileset::FIRST_NATIVE);
    if let Some(atlas) = atlas {
        if doc
            .used_tile_ids()
            .any(|id| id >= tileset::FIRST_NATIVE && atlas.rect(id).is_none())
        {
            return Err("Map uses extended tile IDs missing from the loaded tileset".into());
        }
        if atlas.requires_etz(doc.used_tile_ids()) || !atlas.collision_masks.is_empty() {
            let path = sidecar_path(target, "etz", replace)?;
            metadata.tileset = path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("Invalid ETZ filename")?
                .to_owned();
            sidecars.push((path, atlas.encode().map_err(str::to_owned)?));
        } else if !atlas.base_bmp.is_empty() {
            let path = sidecar_path(target, "bmp", replace)?;
            metadata.tileset = path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("Invalid BMP filename")?
                .to_owned();
            sidecars.push((path, atlas.base_bmp.clone()));
        } else {
            metadata.tileset.clear();
        }
    } else if has_extended_ids || !metadata.tileset.is_empty() {
        return Err(
            "Required tileset unavailable; load the correct BMP or ETZ before saving".into(),
        );
    }
    snapshot.update_metadata(metadata).map_err(str::to_owned)?;
    publish_arena(target, &sidecars, &snapshot.encode_native(), replace)?;
    graphics.mark_arena_saved();
    Ok(())
}

/// Preserve the original embedded bitmap when possible. Otherwise encode
/// the effective legacy palette from the same artwork loader as the editor.
fn library_base_bmp(doc: &Document) -> Result<Vec<u8>, String> {
    let bytes = doc.encode();
    if bytes.starts_with(b"BM") {
        let length = u32::from_le_bytes(bytes[2..6].try_into().unwrap()) as usize;
        let bmp = bytes.get(..length).ok_or("Invalid embedded BMP")?.to_vec();
        return Ok(tileset::Extension::from_bmp(bmp)
            .map_err(str::to_owned)?
            .base_bmp);
    }
    let art = art::tileset_for(&bytes);
    if (art.width, art.height) != (304, 160) {
        return Err("Effective legacy palette is not 304 x 160 pixels".into());
    }
    let pixels =
        image::RgbaImage::from_raw(304, 160, art.pixels).ok_or("Invalid legacy palette pixels")?;
    let rgb = image::RgbImage::from_fn(304, 160, |x, y| {
        let [r, g, b, a] = pixels.get_pixel(x, y).0;
        image::Rgb(if a == 0 { [0; 3] } else { [r, g, b] })
    });
    let mut cursor = std::io::Cursor::new(Vec::new());
    rgb.write_to(&mut cursor, image::ImageFormat::Bmp)
        .map_err(|e| e.to_string())?;
    Ok(cursor.into_inner())
}

fn current_object_palette(
    doc: &Document,
    atlas: Option<&tileset::Extension>,
) -> Result<u64, String> {
    if atlas.is_none() && !doc.metadata().tileset.is_empty() {
        return Err("Associated tileset is unavailable".into());
    }
    let base = if atlas.is_some_and(|a| !a.base_bmp.is_empty()) {
        Vec::new()
    } else {
        library_base_bmp(doc)?
    };
    object::Object::palette_identity(atlas, &base).map_err(str::to_owned)
}

fn conf() -> Conf {
    Conf {
        window_title: "Subspace Eternal | Map Engineering".into(),
        window_width: 1440,
        window_height: 960,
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
            draw_text(id.to_string(), x + 1.0, y + size - 3.0, 12.0, WHITE);
        }
    }
}

fn extension_tile(
    atlas: &tileset::Extension,
    tex: &Texture2D,
    id: u16,
    x: f32,
    y: f32,
    size: f32,
) -> bool {
    let Some((sx, sy)) = atlas.rect(id) else {
        return false;
    };
    draw_texture_ex(
        tex,
        x,
        y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(size, size)),
            source: Some(Rect::new(f32::from(sx), f32::from(sy), 16.0, 16.0)),
            ..Default::default()
        },
    );
    true
}

// Resolve visual frames without changing the stored tile identity.
fn visual_tile(
    base: &Texture2D,
    atlas: Option<&tileset::Extension>,
    extra: Option<&Texture2D>,
    id: u16,
    rect: Rect,
    ticks: Option<u64>,
) -> bool {
    let visual = ticks
        .and_then(|t| atlas.map(|a| a.visual_id(id, t)))
        .unwrap_or(id);
    if visual == 0 {
        return true;
    }
    let alpha = atlas
        .and_then(|a| a.properties.get(&id))
        .map_or(255, |p| p.opacity);
    let tint = Color::from_rgba(255, 255, 255, alpha);
    if visual <= 255 {
        if let Some((sx, sy, sw, sh)) = art::tile_rect(visual as u8) {
            if (sx + sw) as f32 <= base.width() && (sy + sh) as f32 <= base.height() {
                draw_texture_ex(
                    base,
                    rect.x,
                    rect.y,
                    tint,
                    DrawTextureParams {
                        dest_size: Some(vec2(rect.w, rect.h)),
                        source: Some(Rect::new(sx as f32, sy as f32, sw as f32, sh as f32)),
                        ..Default::default()
                    },
                );
                return true;
            }
        }
        tile(base, visual as u8, rect.x, rect.y, rect.w);
        true
    } else if let Some((a, tex)) = atlas.zip(extra) {
        let Some((sx, sy)) = a.rect(visual) else {
            return false;
        };
        draw_texture_ex(
            tex,
            rect.x,
            rect.y,
            tint,
            DrawTextureParams {
                dest_size: Some(vec2(rect.w, rect.h)),
                source: Some(Rect::new(f32::from(sx), f32::from(sy), 16.0, 16.0)),
                ..Default::default()
            },
        );
        true
    } else {
        false
    }
}

// Integer scaling is deliberate: bitmap glyphs must retain their pixel edges.
fn selected_tile_type(id: u16, layer: u8, atlas: Option<&tileset::Extension>) -> String {
    let legacy_type = match id {
        0 => "Empty",
        162..=169 => "Door",
        170 => "Flag",
        171 => "Safe zone",
        172 => "Goal",
        173..=175 => "Fly over",
        176..=190 => "Fly under",
        191 => "Invisible",
        216 | 218 => "Small asteroid",
        217 => "Large asteroid",
        219 => "Space station",
        220 => "Wormhole",
        241 => "Weapon blocker",
        250 => "Brick",
        _ => "",
    };
    if layer == 0 && !legacy_type.is_empty() {
        return legacy_type.into();
    }
    if id >= tileset::FIRST_NATIVE && !atlas.is_some_and(|atlas| atlas.rect(id).is_some()) {
        return "Unassigned tile".into();
    }
    let properties = atlas
        .and_then(|a| a.properties.get(&id))
        .copied()
        .unwrap_or_default();
    let collision = match atlas.and_then(|a| a.collision_masks.get(&id)) {
        Some(mask) if mask.0 == [0; 16] => "Passable",
        Some(mask) if mask.0 == [u16::MAX; 16] => "Solid",
        Some(_) => "Shaped collision",
        None => match properties.collision {
            1 => "Passable",
            2 => "Solid",
            _ if layer == 3 || (layer == 0 && sim::map::tile_is_solid(id as u8)) => "Solid",
            _ => "Passable",
        },
    };
    let order = match properties.order {
        1 => "Fly over",
        2 => "Fly under",
        _ => "",
    };
    if order.is_empty() {
        collision.into()
    } else {
        format!("{order} / {collision}")
    }
}

fn bitmap_fit(text: &str, rect: Rect, cell: (u16, u16), band: u16) -> Option<f32> {
    if text.is_empty() || band >= 8 || !text.bytes().all(|b| (32..=126).contains(&b)) {
        return None;
    }
    let w = f32::from(cell.0);
    let h = f32::from(cell.1);
    let scale = (rect.w / (text.len() as f32 * w)).min(rect.h / h).floor();
    (scale >= 1.0).then_some(scale)
}

// Original Subspace sheets: 48 columns, two rows per color.
struct SubspaceFont {
    texture: Texture2D,
    cell: (u16, u16),
}

impl SubspaceFont {
    fn load(stem: &str, cell: (u16, u16)) -> Option<Self> {
        let dimensions = (u32::from(cell.0) * 48, u32::from(cell.1) * 16);
        let mut image = heading_font::load_sheet(stem, dimensions)?;
        for pixel in image.pixels_mut() {
            if pixel.0[..3] == [0, 0, 0] {
                pixel.0[3] = 0;
            }
        }
        let texture =
            Texture2D::from_rgba8(dimensions.0 as u16, dimensions.1 as u16, image.as_raw());
        texture.set_filter(FilterMode::Nearest);
        Some(Self { texture, cell })
    }

    fn draw_centered(&self, text: &str, rect: Rect, band: u16) -> bool {
        let Some(scale) = bitmap_fit(text, rect, self.cell, band) else {
            return false;
        };
        let width = text.len() as f32 * f32::from(self.cell.0) * scale;
        let centered = Rect::new(rect.x + (rect.w - width) * 0.5, rect.y, width, rect.h);
        self.draw(text, centered, band)
    }

    fn draw(&self, text: &str, rect: Rect, band: u16) -> bool {
        let Some(scale) = bitmap_fit(text, rect, self.cell, band) else {
            return false;
        };
        let w = f32::from(self.cell.0);
        let h = f32::from(self.cell.1);
        let y = (rect.y + (rect.h - h * scale) * 0.5).round();
        for (i, byte) in text.bytes().enumerate() {
            if byte == b' ' {
                continue;
            }
            let index = u16::from(byte - 32);
            draw_texture_ex(
                &self.texture,
                rect.x.round() + i as f32 * w * scale,
                y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(w * scale, h * scale)),
                    source: Some(Rect::new(
                        f32::from(index % 48) * w,
                        f32::from(index / 48 + band * 2) * h,
                        w,
                        h,
                    )),
                    ..Default::default()
                },
            );
        }
        true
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
        .map_or_else(|| PathBuf::from("edited-map.elvl"), PathBuf::from);
    let mut status = String::from("Ready | File > Save / Save As .elvl / Update .lvl to .elvl");
    let bytes = match source {
        Some(ref path) => match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => {
                status = format!("Open failed: {e}");
                Vec::new()
            }
        },
        None => Vec::new(),
    };
    let blueprint_input = source
        .as_ref()
        .is_some_and(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")));
    let blueprint_image = if blueprint_input {
        match blueprint::decode(&bytes) {
            Ok(image) => Some(image),
            Err(e) => {
                status = format!("Open failed: {e}");
                None
            }
        }
    } else {
        None
    };
    let native_input = bytes.starts_with(b"ELV\0")
        || source.as_ref().is_some_and(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("elvl") || e.eq_ignore_ascii_case("elv"))
        });
    let parsed = if blueprint_input {
        Ok(Document::default())
    } else if native_input {
        Document::parse_native(&bytes)
    } else {
        Document::parse(&bytes)
    };
    let mut doc = match parsed {
        Ok(doc) => doc,
        Err(e) => {
            status = format!("Open failed: {e}");
            Document::default()
        }
    };
    let mut can_save = !status.starts_with("Open failed");
    // Track the imported legacy document independently of generated/new tabs.
    let mut legacy_source = source
        .as_ref()
        .filter(|p| {
            can_save
                && !native_input
                && !blueprint_input
                && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lvl"))
        })
        .cloned();
    let mut native_source = source
        .as_ref()
        .filter(|_| can_save && native_input)
        .cloned();
    let mut tex = texture(&doc.encode());
    let font = load_ttf_font_from_bytes(FONT).ok();
    let short_font = SubspaceFont::load("shrtfont", (8, 8));
    let huge_font = SubspaceFont::load("hugefont", (16, 24));
    let headings = heading_font::Headings::load();
    let font_status = format!(
        "Bitmap fonts: Short {} | Huge {} | Raptor {}/6",
        if short_font.is_some() {
            "loaded"
        } else {
            "fallback"
        },
        if huge_font.is_some() {
            "loaded"
        } else {
            "fallback"
        },
        headings.loaded_count()
    );
    eprintln!("{font_status}");
    let workspace_heading = |title: &str| {
        if !headings.draw(
            title,
            Rect::new(24.0, 4.0, (screen_width() - 48.0).max(0.0), 42.0),
            heading_font::HeadingTone::Green,
        ) {
            draw_text(title, 24.0, 40.0, 27.0, GREEN);
        }
    };
    let mut origin = (0i32, 0i32);
    let mut pan_start: Option<((f32, f32), (i32, i32))> = None;
    let mut size = 16.0f32;
    let mut selected = 1u8;
    let mut anchor = None;
    let mut tool = 0u8;
    let mut seed = 1u32;
    let mut preview = blueprint_image.is_some();
    let mut blueprint_mode = blueprint_image.is_some();
    let mut blueprint_threshold = 128u8;
    let mut dark_walls = true;
    let mut blueprint_color: Option<[u8; 3]> = None;
    let mut color_tolerance = 24u8;
    let mut cleanup = blueprint::Cleanup::default();
    let mut show_source = false;
    let blueprint_texture = blueprint_image.as_ref().map(|image| {
        let tex =
            Texture2D::from_rgba8(image.width() as u16, image.height() as u16, image.as_raw());
        tex.set_filter(FilterMode::Nearest);
        tex
    });
    let generation_edge = 1024u16;
    let mut grid_assist = true;
    let mut snap_placements = true;
    let mut last_fit_size = 0.0f32;
    let mut generation = generator::Settings::default();
    let mut seed_locked = false;
    type StoredArena = (
        Document,
        Texture2D,
        bool,
        PathBuf,
        graphics_browser::Browser,
        Option<tileset::Extension>,
        Option<Texture2D>,
        Option<PathBuf>,
        Option<PathBuf>,
        tileset::History,
        Option<PathBuf>,
        Option<PathBuf>,
    );
    type InactiveArena = (StoredArena, Vec<u8>, AssetSnapshot, ((i32, i32), f32), bool);
    let mut previous_doc: Vec<InactiveArena> = Vec::new();
    let mut tab_offset = 0usize;
    let mut active_tab = 0usize;
    let mut tab_drag: Option<(usize, f32)> = None;
    let mut secondary_index = 0usize;
    let mut open_request = false;
    let mut close_secondary = false;
    let mut close_active = false;
    let mut exit_requested = false;
    let mut close_after_save_as = false;
    let mut switch_after_close = false;
    let mut saved_map = doc.encode_native();
    let mut generated = None;
    let mut refinement_original = None;
    let mut clearance_radius = 1usize;
    let mut validation_report: Option<validation::Report> = None;
    let mut navigation_texture: Option<Texture2D> = None;
    let mut show_navigation = false;
    let mut extension_override = std::env::args_os().nth(3).map(PathBuf::from);
    let mut asset_root = source
        .as_ref()
        .and_then(|p| p.parent())
        .unwrap_or_else(|| std::path::Path::new("."))
        .to_path_buf();
    let output_root = output
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .to_path_buf();
    let mut loaded_path: Option<PathBuf> = None;
    let mut extension = None;
    let mut cached_tileset_dirty: Option<bool> = None;
    let mut tileset_history = tileset::History::default();
    let mut extension_tex = None;
    let mut extension_row = 0u16;
    let mut tileset_workspace = false;
    let mut pixel_draft: Option<pixel_editor::Editor> = None;
    let mut tileset_import_path = String::new();
    let mut tileset_load_request: Option<PathBuf> = None;
    let mut tile_properties_open = false;
    let mut file_menu_open = false;
    let mut desktop_menu: Option<usize> = None;
    let mut navigator_open = true;
    let mut navigator_texture: Option<Texture2D> = None;
    let mut navigator_refresh = 0.0f64;
    let mut navigator_revision = 0u64;
    let mut sparse_canvas = SparseCanvas::default();
    let mut navigator_drag = false;
    let mut navigator_width = 200.0f32;
    let mut navigator_resize = false;
    let mut navigator_floating = false;
    let mut navigator_position = vec2(180.0, 230.0);
    let mut navigator_move = None;
    let mut layers_open = true;
    let mut layers_floating = false;
    let mut layers_position = vec2(150.0, 240.0);
    let mut layers_move = None;
    let mut layers_width = 402.0f32;
    let mut layers_resize = false;
    let mut palette_open = true;
    let mut palette_floating = false;
    let mut palette_position = vec2(150.0, 360.0);
    let mut palette_move = None;
    let mut palette_pitch = 20.0f32;
    let mut palette_resize = false;
    // Back to front: Navigator, Tileset, Layers.
    let mut panel_order = [0usize, 1, 2];
    let mut undock_pending: Option<(usize, Vec2)> = None;
    let mut inspector_width = 414.0f32;
    let mut inspector_open = true;
    let mut focus_mode = false;
    let mut inspector_resize = false;
    let preferences_path = workspace_preferences_path();
    if let Some(values) = std::fs::read_to_string(&preferences_path)
        .ok()
        .and_then(|text| parse_workspace_preferences(&text))
    {
        navigator_open = values[0] != 0.0;
        navigator_width = values[1].clamp(120.0, 360.0);
        navigator_floating = values[2] != 0.0;
        navigator_position = vec2(values[3], values[4]);
        inspector_width = values[5].clamp(414.0, 700.0);
        inspector_open = values[6] != 0.0;
        focus_mode = values[7] != 0.0;
        layers_floating = values[8] != 0.0;
        layers_position = vec2(values[9], values[10]);
        palette_floating = values[11] != 0.0;
        palette_position = vec2(values[12], values[13]);
        palette_pitch = values[17].clamp(20.0, 32.0);
        layers_width = values[18].clamp(402.0, 640.0);
        palette_open = values[19] != 0.0;
        layers_open = values[20] != 0.0;
        panel_order = [
            values[14] as usize,
            values[15] as usize,
            values[16] as usize,
        ];
    }
    let mut saved_preferences = String::new();
    let mut save_as_path: Option<String> = None;
    let mut animation_open = false;
    let mut material_open = false;
    let mut collision_open = false;
    let mut behavior_open = false;
    let mut behavior_fields = [String::new(), String::new(), String::new(), String::new()];
    let mut behavior_focus = 0usize;
    let mut collision_draft = tileset::CollisionMask::default();
    let mut material_id = 1u16;
    let mut material_name = String::new();
    let mut material_variants = [1u16; 16];
    let mut material_focus = 0usize;
    let mut material_input = String::new();
    let mut animation_frames = String::new();
    let mut animation_ticks = 10u16;
    let mut animation_loop = true;
    let mut animation_start = get_time();
    let mut tile_properties_id = 1u16;
    let mut tile_properties_draft = tileset::Properties::default();
    let mut grid = true;
    let mut layer = 0u8;
    let mut composite_layers = true;
    let mut visible_layers = [true, true, true, false];
    let mut sector_start: Option<(u16, u16)> = None;
    let mut sector_resize = false;
    let mut environment_view = false;
    let mut sectors_visible = false;
    let mut selected_sector: Option<u32> = None;
    let mut rename_buffer: Option<String> = None;
    let mut native_id = 256u16;
    let mut autotile = false;
    let mut special_palette = false;
    let mut brush_radius = 0u16;
    let mut symmetry = 0u8;
    let mut last_brush = None;
    let mut brush_active = false;
    let mut clipboard: Option<selection::Clipboard> = None;
    let mut selection_start: Option<document::Position> = None;
    let mut polygon: Vec<document::Position> = Vec::new();
    let mut polygon_closed = false;
    let mut lasso_drag = false;
    let mut wand_selection: Option<selection::TileMask> = None;
    let mut replace_source = None;
    let mut prefab_slot = 1u16;
    let prefab_dir = output
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("prefabs");
    let mut selection_grab = None;
    let mut selected_area: Option<(document::Position, document::Position)> = None;
    let mut object_workspace = false;
    let mut object_browser = false;
    let mut object_entries: Vec<object::Entry> = Vec::new();
    let mut object_page = 0usize;
    let mut object_browser_identity = None;
    let mut object_path = String::from("object.eob");
    let mut object_draft: Option<object::Object> = None;
    let mut object_placing = false;
    let mut metadata_draft: Option<document::Metadata> = None;
    let mut metadata_field = 0usize;
    let mut metadata_objects = String::new();
    let mut graphics = graphics_browser::Browser::default();
    if !doc.metadata().graphics.is_empty() {
        let path = asset_root.join(&doc.metadata().graphics);
        status = match graphics.open_associated(&path) {
            Ok(()) => format!("Loaded EGFX {}", path.display()),
            Err(e) => format!("EGFX unavailable: {e}; recover package before saving"),
        };
    }
    let mut saved_assets = AssetSnapshot::capture(extension.as_ref(), &graphics);
    let mut tab_dirty = false;
    let mut map_dirty = false;
    let mut checked_content_revision = 0u64;
    let mut tab_refresh = 0.0f64;
    let mut initial_asset_load = true;
    prevent_quit();
    loop {
        if switch_after_close && previous_doc.is_empty() {
            doc = Document::default();
            tex = texture(&[]);
            graphics = graphics_browser::Browser::default();
            cached_tileset_dirty = None;
            extension = None;
            extension_tex = None;
            loaded_path = None;
            extension_override = None;
            tileset_history = tileset::History::default();
            legacy_source = None;
            native_source = None;
            asset_root = output_root.clone();
            saved_map = doc.encode_native();
            tab_refresh = 0.0;
            saved_assets = AssetSnapshot::capture(None, &graphics);
            can_save = true;
            origin = (0, 0);
            size = 16.0;
            anchor = None;
            pan_start = None;
            navigator_texture = None;
            navigation_texture = None;
            validation_report = None;
            brush_active = false;
            last_brush = None;
            switch_after_close = false;
            status = "Map closed; blank arena ready".into();
        }
        if open_request {
            open_request = false;
            {
                #[cfg(target_os = "windows")]
                match browse_map_path("", false) {
                    Ok(Some(path)) => {
                        let path = PathBuf::from(path);
                        let result =
                            std::fs::read(&path)
                                .map_err(|e| e.to_string())
                                .and_then(|bytes| {
                                    let native = bytes.starts_with(b"ELV\0")
                                        || path.extension().is_some_and(|e| {
                                            e.eq_ignore_ascii_case("elvl")
                                                || e.eq_ignore_ascii_case("elv")
                                        });
                                    let parsed = if native {
                                        Document::parse_native(&bytes)
                                    } else {
                                        Document::parse(&bytes)
                                    };
                                    parsed.map(|map| (map, native)).map_err(|e| e.to_string())
                                });
                        match result {
                            Ok((map, native)) => {
                                doc.end_stroke();
                                let dirty = doc.encode_native() != saved_map
                                    || AssetSnapshot::capture(extension.as_ref(), &graphics)
                                        != saved_assets;
                                previous_doc.insert(
                                    active_tab.min(previous_doc.len()),
                                    (
                                        (
                                            doc,
                                            tex.clone(),
                                            can_save,
                                            asset_root.clone(),
                                            std::mem::take(&mut graphics),
                                            extension.take(),
                                            extension_tex.take(),
                                            loaded_path.take(),
                                            extension_override.take(),
                                            std::mem::take(&mut tileset_history),
                                            legacy_source.take(),
                                            native_source.take(),
                                        ),
                                        std::mem::take(&mut saved_map),
                                        std::mem::replace(
                                            &mut saved_assets,
                                            AssetSnapshot::capture(
                                                None,
                                                &graphics_browser::Browser::default(),
                                            ),
                                        ),
                                        (origin, size),
                                        dirty,
                                    ),
                                );
                                active_tab = previous_doc.len();
                                tab_offset = active_tab;
                                doc = map;
                                asset_root = path
                                    .parent()
                                    .unwrap_or_else(|| std::path::Path::new("."))
                                    .to_path_buf();
                                if native {
                                    native_source = Some(path.clone());
                                } else {
                                    legacy_source = Some(path.clone());
                                }
                                saved_map = doc.encode_native();
                                tab_refresh = 0.0;
                                tex = texture(&doc.encode());
                                can_save = true;
                                origin = (0, 0);
                                size = 16.0;
                                navigator_texture = None;
                                navigation_texture = None;
                                validation_report = None;
                                anchor = None;
                                brush_active = false;
                                last_brush = None;
                                initial_asset_load = true;
                                status = format!("Opened {}", path.display());
                                if !doc.metadata().graphics.is_empty() {
                                    let associated = asset_root.join(&doc.metadata().graphics);
                                    if let Err(e) = graphics.open_associated(&associated) {
                                        status = format!("EGFX unavailable: {e}");
                                    }
                                }
                            }
                            Err(e) => status = format!("Open failed: {e}"),
                        }
                    }
                    Ok(None) => {}
                    Err(e) => status = format!("File dialog failed: {e}"),
                }
                #[cfg(not(target_os = "windows"))]
                {
                    status = "Native Open is currently Windows-only".into();
                }
            }
        }
        if is_quit_requested() {
            exit_requested = true;
        }
        if exit_requested && !file_menu_open && !close_after_save_as && !switch_after_close {
            close_active = true;
        }
        if close_active {
            let dirty = doc.encode_native() != saved_map
                || AssetSnapshot::capture(extension.as_ref(), &graphics) != saved_assets;
            let mut discard = !dirty;
            if dirty {
                clear_background(PANEL);
                draw_text("Current map has unsaved changes", 40.0, 80.0, 24.0, GREEN);
                draw_text(&status, 40.0, 115.0, 16.0, INK);
                if button(40.0, 146.0, 120.0, "Save", false) {
                    doc.end_stroke();
                    let result = if let Some(target) = &legacy_source {
                        save_legacy(&doc, &graphics, extension.as_ref(), target)
                    } else if let Some(target) = &native_source {
                        save_arena(
                            &doc,
                            &mut graphics,
                            extension.as_ref(),
                            target,
                            &asset_root,
                            true,
                        )
                    } else {
                        close_active = false;
                        close_after_save_as = true;
                        file_menu_open = true;
                        save_as_path =
                            Some(output.with_extension("elvl").to_string_lossy().into_owned());
                        next_frame().await;
                        continue;
                    };
                    match result {
                        Ok(()) => discard = true,
                        Err(e) => status = e,
                    }
                }
                if button(170.0, 146.0, 120.0, "Discard", false) {
                    discard = true;
                }
                if button(300.0, 146.0, 120.0, "Cancel", false) || is_key_pressed(KeyCode::Escape) {
                    close_active = false;
                    exit_requested = false;
                }
            }
            if discard {
                close_active = false;
                if exit_requested && previous_doc.is_empty() {
                    break;
                }
                switch_after_close = true;
                preview = false;
                if previous_doc.is_empty() {
                    next_frame().await;
                    continue;
                }
            } else {
                next_frame().await;
                continue;
            }
        }
        if close_secondary {
            if let Some((other, map, assets, _, _)) = previous_doc.get(secondary_index) {
                let dirty = other.0.encode_native() != *map
                    || AssetSnapshot::capture(other.5.as_ref(), &other.4) != *assets;
                if dirty {
                    clear_background(PANEL);
                    draw_rectangle(24.0, 190.0, 460.0, 144.0, PANEL);
                    draw_rectangle_lines(24.0, 190.0, 460.0, 144.0, 1.0, GREEN);
                    draw_text("Other map has unsaved changes", 40.0, 220.0, 20.0, GREEN);
                    draw_text(
                        "Switch to it to save, or discard its changes.",
                        40.0,
                        246.0,
                        16.0,
                        INK,
                    );
                    if button(40.0, 266.0, 130.0, "Discard", false) {
                        previous_doc.remove(secondary_index);
                        if secondary_index < active_tab {
                            active_tab -= 1;
                        }
                        close_secondary = false;
                    } else if button(180.0, 266.0, 130.0, "Cancel", false)
                        || is_key_pressed(KeyCode::Escape)
                    {
                        close_secondary = false;
                    }
                } else {
                    previous_doc.remove(secondary_index);
                    if secondary_index < active_tab {
                        active_tab -= 1;
                    }
                    close_secondary = false;
                    status = "Other map closed".into();
                }
            } else {
                close_secondary = false;
            }
            next_frame().await;
            continue;
        }
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let undo_shortcut = ctrl && is_key_pressed(KeyCode::Z);
        let redo_shortcut = ctrl && is_key_pressed(KeyCode::Y);
        let associated = &doc.metadata().tileset;
        let requested_path = if associated.is_empty() {
            extension_override.clone()
        } else {
            Some(asset_root.join(associated))
        };
        if requested_path != loaded_path {
            tileset_history = tileset::History::default();
            cached_tileset_dirty = None;
            extension = None;
            extension_tex = None;
            loaded_path = requested_path;
            extension_row = 0;
            tex = texture(&doc.encode());
            if let Some(path) = &loaded_path {
                match std::fs::read(path)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| {
                        if path
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("bmp"))
                        {
                            tileset::Extension::from_bmp(bytes).map_err(str::to_owned)
                        } else {
                            tileset::Extension::parse(&bytes).map_err(str::to_owned)
                        }
                    }) {
                    Ok(atlas) => {
                        if !atlas.base_bmp.is_empty() {
                            tex = texture(&atlas.base_bmp);
                        }
                        if atlas.rows > 0 {
                            let texture = Texture2D::from_rgba8(
                                tileset::COLUMNS * tileset::TILE,
                                atlas.rows * tileset::TILE,
                                &atlas.pixels,
                            );
                            texture.set_filter(FilterMode::Nearest);
                            extension_tex = Some(texture);
                        }
                        cached_tileset_dirty = None;
                        extension = Some(atlas);
                        status = format!("Loaded tileset {}", path.display());
                    }
                    Err(e) => status = format!("Tileset {} unavailable: {e}", path.display()),
                }
            }
        }

        if initial_asset_load {
            saved_assets = AssetSnapshot::capture(extension.as_ref(), &graphics);
            initial_asset_load = false;
        }

        if let Some(path) = tileset_load_request.take() {
            let result = (|| -> Result<tileset::Extension, String> {
                if tileset_history.has_edits()
                    && extension
                        .as_ref()
                        .map(tileset::Extension::encode)
                        .transpose()
                        != saved_assets.tileset
                {
                    return Err("Save the current arena before replacing its edited tileset".into());
                }
                let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                let mut atlas = if path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("bmp"))
                {
                    tileset::Extension::from_bmp(bytes).map_err(str::to_owned)?
                } else if path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("etz"))
                {
                    tileset::Extension::parse(&bytes).map_err(str::to_owned)?
                } else {
                    return Err("Select a BMP or ETZ library".into());
                };
                if doc
                    .used_tile_ids()
                    .any(|id| id >= tileset::FIRST_NATIVE && atlas.rect(id).is_none())
                {
                    return Err(
                        "Replacement library does not contain every used extended tile ID".into(),
                    );
                }
                if atlas.base_bmp.is_empty() {
                    atlas.base_bmp = match &extension {
                        Some(current) if !current.base_bmp.is_empty() => current.base_bmp.clone(),
                        _ => library_base_bmp(&doc)?,
                    };
                }
                Ok(atlas)
            })();
            match result {
                Ok(atlas) => {
                    tex = texture(&atlas.base_bmp);
                    extension_tex = if atlas.rows > 0 {
                        let texture = Texture2D::from_rgba8(
                            tileset::COLUMNS * tileset::TILE,
                            atlas.rows * tileset::TILE,
                            &atlas.pixels,
                        );
                        texture.set_filter(FilterMode::Nearest);
                        Some(texture)
                    } else {
                        None
                    };
                    cached_tileset_dirty = None;
                    extension = Some(atlas);
                    tileset_history = tileset::History::default();
                    extension_row = 0;
                    native_id = tileset::FIRST_NATIVE;
                    layer = 0;
                    special_palette = false;
                    status =
                        "Loaded reusable tileset; native save will associate its artwork".into();
                }
                Err(e) => status = format!("Library load failed: {e}"),
            }
        }

        if let Some(draft) = &mut pixel_draft {
            match draft.frame() {
                pixel_editor::Action::Continue => {}
                pixel_editor::Action::Cancel => {
                    pixel_draft = None;
                    status = "Pixel edits cancelled".into();
                }
                pixel_editor::Action::Apply => {
                    cached_tileset_dirty = None;
                    let result = extension
                        .as_mut()
                        .ok_or("Extended tileset unavailable")
                        .and_then(|atlas| {
                            tileset_history.replace(atlas, draft.id, &draft.image)?;
                            let texture = Texture2D::from_rgba8(
                                tileset::COLUMNS * tileset::TILE,
                                atlas.rows * tileset::TILE,
                                &atlas.pixels,
                            );
                            texture.set_filter(FilterMode::Nearest);
                            extension_tex = Some(texture);
                            Ok(())
                        });
                    match result {
                        Ok(()) => {
                            pixel_draft = None;
                            status = "Pixel edits applied to extended tile".into();
                        }
                        Err(e) => status = e.into(),
                    }
                }
            }
            next_frame().await;
            continue;
        }
        if tileset_workspace {
            clear_background(PANEL);
            workspace_heading("EXTENDED TILESET / ARTWORK WORKSPACE");
            if button(24.0, 54.0, 126.0, "Back to map", false) || is_key_pressed(KeyCode::Escape) {
                tileset_workspace = false;
                next_frame().await;
                continue;
            }
            draw_text(
                "File path: PNG artwork, BMP / ETZ library, or new export filename",
                24.0,
                110.0,
                18.0,
                GREEN,
            );
            while let Some(ch) = get_char_pressed() {
                if !ch.is_control() && !ctrl && tileset_import_path.len() + ch.len_utf8() <= 4096 {
                    tileset_import_path.push(ch);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                tileset_import_path.pop();
            }
            if is_key_pressed(KeyCode::Delete) {
                tileset_import_path.clear();
            }
            draw_rectangle_lines(
                24.0,
                120.0,
                (screen_width() - 48.0).max(80.0),
                32.0,
                1.0,
                TEAL,
            );
            let tail: String = tileset_import_path
                .chars()
                .rev()
                .take(100)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            draw_text(tail, 32.0, 142.0, 17.0, WHITE);
            let undo = button(160.0, 54.0, 80.0, "Undo", false) || undo_shortcut;
            let redo = button(250.0, 54.0, 80.0, "Redo", false) || redo_shortcut;
            if undo || redo {
                cached_tileset_dirty = None;
                if let Some(atlas) = &mut extension {
                    let result = if undo {
                        tileset_history.undo(atlas, doc.used_tile_ids())
                    } else {
                        tileset_history.redo(atlas)
                    };
                    match result {
                        Ok(true) => {
                            extension_tex = if atlas.rows > 0 {
                                let texture = Texture2D::from_rgba8(
                                    tileset::COLUMNS * tileset::TILE,
                                    atlas.rows * tileset::TILE,
                                    &atlas.pixels,
                                );
                                texture.set_filter(FilterMode::Nearest);
                                Some(texture)
                            } else {
                                None
                            };
                            extension_row = extension_row.min(atlas.rows.saturating_sub(1));
                            if atlas.rect(native_id).is_none() {
                                native_id = tileset::FIRST_NATIVE;
                                layer = 0;
                            }
                            status = if undo {
                                "Tileset edit undone".into()
                            } else {
                                "Tileset edit restored".into()
                            };
                        }
                        Ok(false) => status = "No tileset history in that direction".into(),
                        Err(e) => status = e.into(),
                    }
                }
            }
            if button(340.0, 54.0, 150.0, "Save library", false) {
                let result = (|| -> Result<PathBuf, String> {
                    if tileset_import_path.trim().is_empty() {
                        return Err("Enter a new library filename".into());
                    }
                    if extension.is_none() && !doc.metadata().tileset.is_empty() {
                        return Err("Associated tileset is unavailable".into());
                    }
                    let empty = tileset::Extension::default();
                    let atlas = extension.as_ref().unwrap_or(&empty);
                    let fallback = if atlas.base_bmp.is_empty() {
                        library_base_bmp(&doc)?
                    } else {
                        Vec::new()
                    };
                    let (format, bytes) = atlas.library_bytes(&fallback).map_err(str::to_owned)?;
                    let target = PathBuf::from(tileset_import_path.trim()).with_extension(format);
                    write_new(&target, &bytes).map_err(|e| e.to_string())?;
                    Ok(target)
                })();
                status = match result {
                    Ok(path) => format!("Saved reusable tileset {}", path.display()),
                    Err(e) => format!("Library save failed: {e}"),
                };
            }
            if button(500.0, 54.0, 150.0, "Load library", false) {
                tileset_load_request = Some(PathBuf::from(tileset_import_path.trim()));
            }
            if button(660.0, 54.0, 145.0, "Materials", false) {
                material_id = extension
                    .as_ref()
                    .and_then(|a| a.materials.keys().next().copied())
                    .unwrap_or(1);
                let existing = extension
                    .as_ref()
                    .and_then(|a| a.materials.get(&material_id));
                material_name =
                    existing.map_or_else(|| format!("Material {material_id}"), |m| m.name.clone());
                material_variants = existing.map_or([native_id; 16], |m| m.variants);
                material_focus = 0;
                material_input = material_name.clone();
                material_open = true;
                next_frame().await;
                continue;
            }
            let append = button(24.0, 170.0, 150.0, "Append PNG sheet", false);
            let replace = button(184.0, 170.0, 170.0, "Replace selected tile", false);
            if button(364.0, 170.0, 150.0, "Edit tile pixels", false) {
                match extension
                    .as_ref()
                    .ok_or("Select an extended tile")
                    .and_then(|atlas| atlas.tile_image(native_id))
                {
                    Ok(image) => {
                        pixel_draft = Some(pixel_editor::Editor::new(native_id, image));
                        next_frame().await;
                        continue;
                    }
                    Err(e) => status = e.into(),
                }
            }
            if append || replace {
                let result = if extension.is_none() && !doc.metadata().tileset.is_empty() {
                    Err("Associated tileset is missing; load it before importing".into())
                } else {
                    std::fs::read(tileset_import_path.trim())
                        .map_err(|e| e.to_string())
                        .and_then(|bytes| blueprint::decode(&bytes))
                        .and_then(|image| {
                            cached_tileset_dirty = None;
                            let atlas = extension.get_or_insert_with(tileset::Extension::default);
                            if append {
                                let (first, count) = tileset_history
                                    .append(atlas, &image)
                                    .map_err(str::to_owned)?;
                                native_id = first;
                                layer = 1;
                                extension_row = (first - tileset::FIRST_NATIVE) / tileset::COLUMNS;
                                Ok(format!("Appended {count} tiles starting at ID {first}"))
                            } else {
                                tileset_history
                                    .replace(atlas, native_id, &image)
                                    .map_err(str::to_owned)?;
                                Ok(format!("Replaced artwork for tile {native_id}"))
                            }
                        })
                };
                match result {
                    Ok(message) => {
                        if let Some(atlas) = &extension {
                            let texture = Texture2D::from_rgba8(
                                tileset::COLUMNS * tileset::TILE,
                                atlas.rows * tileset::TILE,
                                &atlas.pixels,
                            );
                            texture.set_filter(FilterMode::Nearest);
                            extension_tex = Some(texture);
                        }
                        special_palette = false;
                        status = message;
                    }
                    Err(e) => status = e,
                }
            }
            draw_text(
                "Original BMP palette remains unchanged",
                24.0,
                235.0,
                19.0,
                GREEN,
            );
            for id in 1..=190u16 {
                let i = id - 1;
                tile(
                    &tex,
                    id as u8,
                    24.0 + f32::from(i % 19) * 16.0,
                    245.0 + f32::from(i / 19) * 16.0,
                    16.0,
                );
            }
            if let Some((atlas, atlas_tex)) = extension.as_ref().zip(extension_tex.as_ref()) {
                let x0 = 350.0;
                draw_text(
                    format!("Extended palette: {} rows", atlas.rows),
                    x0,
                    235.0,
                    18.0,
                    GREEN,
                );
                if button(x0, 245.0, 60.0, "Up", false) {
                    extension_row = extension_row.saturating_sub(1);
                }
                if button(x0 + 70.0, 245.0, 60.0, "Down", false) {
                    extension_row = (extension_row + 1).min(atlas.rows.saturating_sub(1));
                }
                let visible_rows =
                    ((screen_height() - 350.0) / 20.0).floor().clamp(1.0, 16.0) as u16;
                let (mx, my) = mouse_position();
                for row in extension_row..(extension_row + visible_rows).min(atlas.rows) {
                    for col in 0..tileset::COLUMNS {
                        let id = tileset::FIRST_NATIVE + row * tileset::COLUMNS + col;
                        let x = x0 + f32::from(col) * 20.0;
                        let y = 282.0 + f32::from(row - extension_row) * 20.0;
                        extension_tile(atlas, atlas_tex, id, x, y, 19.0);
                        if native_id == id {
                            draw_rectangle_lines(x, y, 19.0, 19.0, 2.0, GREEN);
                        }
                        if is_mouse_button_pressed(MouseButton::Left)
                            && Rect::new(x, y, 19.0, 19.0).contains(vec2(mx, my))
                        {
                            native_id = id;
                            layer = 1;
                        }
                    }
                }
            }
            draw_text(
                format!("Selected extended ID: {native_id}"),
                24.0,
                screen_height() - 65.0,
                17.0,
                WHITE,
            );
            draw_text(status.as_str(), 24.0, screen_height() - 34.0, 17.0, GREEN);
            next_frame().await;
            continue;
        }
        if behavior_open {
            clear_background(PANEL);
            workspace_heading("EXTENDED TILESET / ADVANCED BEHAVIOR");
            draw_text(
                format!("Tile {} | future game-mode properties", tile_properties_id),
                24.0,
                75.0,
                20.0,
                WHITE,
            );
            let names = [
                "Damage (energy points/second)",
                "Velocity retention (0-1000; 1000 = unchanged)",
                "Team restriction (blank = none; 0-9999)",
                "Destructible HP (0 = indestructible)",
            ];
            if is_key_pressed(KeyCode::Tab) {
                behavior_focus = (behavior_focus + 1) % behavior_fields.len();
            }
            let (mx, my) = mouse_position();
            for (i, value) in behavior_fields.iter_mut().enumerate() {
                let y = 102.0 + i as f32 * 60.0;
                let rect = Rect::new(24.0, y + 21.0, 300.0, 28.0);
                if is_mouse_button_pressed(MouseButton::Left) && rect.contains(vec2(mx, my)) {
                    behavior_focus = i;
                }
                if behavior_focus == i {
                    while let Some(ch) = get_char_pressed() {
                        if ch.is_ascii_digit() && value.len() < 5 {
                            value.push(ch);
                        }
                    }
                    if is_key_pressed(KeyCode::Backspace) {
                        value.pop();
                    }
                }
                draw_text(names[i], 24.0, y + 15.0, 18.0, GREEN);
                draw_rectangle_lines(
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    if behavior_focus == i { 2.0 } else { 1.0 },
                    GRAY,
                );
                draw_text(value, rect.x + 5.0, rect.y + 20.0, 20.0, WHITE);
            }
            if button(24.0, 352.0, 110.0, "Reset", false) {
                behavior_fields = ["0".into(), "1000".into(), String::new(), "0".into()];
            }
            if button(144.0, 352.0, 100.0, "Cancel", false) || is_key_pressed(KeyCode::Escape) {
                behavior_open = false;
            } else if button(254.0, 352.0, 100.0, "Apply", false) || is_key_pressed(KeyCode::Enter)
            {
                let parsed = (|| -> Result<tileset::Behavior, &'static str> {
                    let number = |i: usize| {
                        behavior_fields[i]
                            .parse::<u16>()
                            .map_err(|_| "Enter whole numbers from 0 to 65535")
                    };
                    Ok(tileset::Behavior {
                        damage_per_second: number(0)?,
                        drag_per_mille: number(1)?,
                        team: if behavior_fields[2].is_empty() {
                            None
                        } else {
                            Some(number(2)?)
                        },
                        destructible_hp: number(3)?,
                    })
                })();
                let result = parsed.and_then(|draft| {
                    if extension.is_none() && !doc.metadata().tileset.is_empty() {
                        return Err("Load associated tileset first");
                    }
                    cached_tileset_dirty = None;
                    tileset_history.behavior(
                        extension.get_or_insert_with(tileset::Extension::default),
                        tile_properties_id,
                        draft,
                    )
                });
                match result {
                    Ok(()) => {
                        status = "Advanced behavior saved; runtime support pending".into();
                        behavior_open = false;
                    }
                    Err(e) => status = e.into(),
                }
            }
            draw_text(
                "Authoring only. Arenas using these overrides cannot enter gameplay yet.",
                24.0,
                408.0,
                17.0,
                LIGHTGRAY,
            );
            draw_text(&status, 24.0, 435.0, 17.0, GREEN);
            next_frame().await;
            continue;
        }
        if collision_open {
            clear_background(PANEL);
            workspace_heading("EXTENDED TILESET / COLLISION GEOMETRY");
            draw_text(
                format!(
                    "Tile {} | red = solid, clear = passable",
                    tile_properties_id
                ),
                24.0,
                76.0,
                19.0,
                WHITE,
            );
            let pixel = ((screen_height() - 170.0) / 16.0).floor().clamp(8.0, 27.0);
            let bounds = Rect::new(24.0, 100.0, pixel * 16.0, pixel * 16.0);
            draw_rectangle(bounds.x, bounds.y, bounds.w, bounds.h, DARKGRAY);
            visual_tile(
                &tex,
                extension.as_ref(),
                extension_tex.as_ref(),
                tile_properties_id,
                bounds,
                None,
            );
            let (mx, my) = mouse_position();
            if bounds.contains(vec2(mx, my)) {
                let x = ((mx - bounds.x) / pixel) as usize;
                let y = ((my - bounds.y) / pixel) as usize;
                if is_mouse_button_down(MouseButton::Left) {
                    collision_draft.set(x, y, true);
                }
                if is_mouse_button_down(MouseButton::Right) {
                    collision_draft.set(x, y, false);
                }
            }
            for y in 0..16 {
                for x in 0..16 {
                    let px = bounds.x + x as f32 * pixel;
                    let py = bounds.y + y as f32 * pixel;
                    if collision_draft.solid(x, y) {
                        draw_rectangle(px, py, pixel, pixel, Color::new(1.0, 0.12, 0.05, 0.65));
                    }
                    draw_rectangle_lines(px, py, pixel, pixel, 1.0, Color::new(0.8, 0.8, 0.8, 0.3));
                }
            }
            let x = bounds.x + bounds.w + 18.0;
            if button(x, 100.0, 160.0, "Fill solid", false) {
                collision_draft = tileset::CollisionMask([u16::MAX; 16]);
            }
            if button(x, 140.0, 160.0, "Clear mask", false) {
                collision_draft = tileset::CollisionMask::default();
            }
            if button(x, 180.0, 160.0, "Mirror horizontal", false) {
                for row in &mut collision_draft.0 {
                    *row = row.reverse_bits();
                }
            }
            if button(x, 220.0, 160.0, "Mirror vertical", false) {
                collision_draft.0.reverse();
            }
            if button(x, 260.0, 160.0, "Rotate clockwise", false) {
                let before = collision_draft;
                collision_draft = tileset::CollisionMask::default();
                for y in 0..16 {
                    for x in 0..16 {
                        collision_draft.set(15 - y, x, before.solid(x, y));
                    }
                }
            }
            if button(x, 300.0, 160.0, "Cancel", false) || is_key_pressed(KeyCode::Escape) {
                collision_open = false;
            } else {
                let remove = button(x, 340.0, 160.0, "Inherit collision", false);
                let apply =
                    button(x, 380.0, 160.0, "Apply mask", false) || is_key_pressed(KeyCode::Enter);
                if remove || apply {
                    let result = if extension.is_none() && !doc.metadata().tileset.is_empty() {
                        Err("Associated tileset is missing")
                    } else {
                        cached_tileset_dirty = None;
                        let atlas = extension.get_or_insert_with(tileset::Extension::default);
                        tileset_history.collision_mask(
                            atlas,
                            tile_properties_id,
                            if remove { None } else { Some(collision_draft) },
                        )
                    };
                    match result {
                        Ok(()) => {
                            collision_open = false;
                            status = if remove {
                                "Custom collision removed".into()
                            } else {
                                "Custom collision mask applied".into()
                            };
                        }
                        Err(e) => status = e.into(),
                    }
                }
            }
            draw_text(
                "Left: solid / right: passable. Mask overrides ordinary tile collision.",
                24.0,
                screen_height() - 48.0,
                17.0,
                GREEN,
            );
            draw_text(
                "Editor authoring only; simulation support pending.",
                24.0,
                screen_height() - 23.0,
                17.0,
                WHITE,
            );
            next_frame().await;
            continue;
        }
        if material_open {
            clear_background(PANEL);
            workspace_heading("EXTENDED TILESET / MATERIAL DESIGNER");
            let mut next_id = material_id;
            if button(24.0, 56.0, 42.0, "-", false) {
                next_id = material_id.saturating_sub(1).max(1);
            }
            if button(72.0, 56.0, 42.0, "+", false) {
                next_id = material_id.saturating_add(1);
            }
            if next_id != material_id {
                material_id = next_id;
                let existing = extension
                    .as_ref()
                    .and_then(|a| a.materials.get(&material_id));
                material_name =
                    existing.map_or_else(|| format!("Material {material_id}"), |m| m.name.clone());
                material_variants = existing.map_or([1; 16], |m| m.variants);
                material_focus = 0;
                material_input = material_name.clone();
            }
            draw_text(
                format!("Material ID {material_id}"),
                128.0,
                77.0,
                19.0,
                WHITE,
            );
            draw_text(
                "Select a name or variant, type its value, then press Enter",
                24.0,
                112.0,
                18.0,
                GREEN,
            );
            let name_rect = Rect::new(24.0, 124.0, 340.0, 32.0);
            draw_rectangle_lines(
                name_rect.x,
                name_rect.y,
                name_rect.w,
                name_rect.h,
                1.0,
                if material_focus == 0 { TEAL } else { GRAY },
            );
            draw_text(
                if material_focus == 0 {
                    &material_input
                } else {
                    &material_name
                },
                30.0,
                146.0,
                18.0,
                WHITE,
            );
            let (mx, my) = mouse_position();
            let click = is_mouse_button_pressed(MouseButton::Left);
            if click && name_rect.contains(vec2(mx, my)) {
                material_focus = 0;
                material_input = material_name.clone();
            }
            let labels = [
                "None", "N", "E", "N E", "S", "N S", "E S", "N E S", "W", "N W", "E W", "N E W",
                "S W", "N S W", "E S W", "N E S W",
            ];
            for (mask, label) in labels.iter().enumerate() {
                let x = 24.0 + (mask % 4) as f32 * 170.0;
                let y = 176.0 + (mask / 4) as f32 * 98.0;
                let r = Rect::new(x, y, 160.0, 88.0);
                draw_rectangle_lines(
                    x,
                    y,
                    r.w,
                    r.h,
                    1.0,
                    if material_focus == mask + 1 {
                        TEAL
                    } else {
                        GRAY
                    },
                );
                draw_text(label, x + 5.0, y + 18.0, 16.0, GREEN);
                let cx = x + 26.0;
                let cy = y + 54.0;
                draw_rectangle(cx - 8.0, cy - 8.0, 16.0, 16.0, GREEN);
                for (bit, (dx, dy)) in [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)]
                    .into_iter()
                    .enumerate()
                {
                    if mask & (1 << bit) != 0 {
                        draw_line(cx, cy, cx + dx * 21.0, cy + dy * 21.0, 9.0, GREEN);
                    }
                }
                let id = material_variants[mask];
                visual_tile(
                    &tex,
                    extension.as_ref(),
                    extension_tex.as_ref(),
                    id,
                    Rect::new(x + 57.0, y + 28.0, 48.0, 48.0),
                    None,
                );
                let value = if material_focus == mask + 1 {
                    material_input.clone()
                } else {
                    id.to_string()
                };
                draw_text(value, x + 108.0, y + 55.0, 15.0, WHITE);
                if click && r.contains(vec2(mx, my)) {
                    material_focus = mask + 1;
                    material_input = id.to_string();
                }
            }
            while let Some(ch) = get_char_pressed() {
                if !ctrl
                    && !ch.is_control()
                    && (material_focus == 0 || ch.is_ascii_digit())
                    && material_input.len() + ch.len_utf8()
                        <= if material_focus == 0 { 255 } else { 5 }
                {
                    material_input.push(ch);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                material_input.pop();
            }
            if is_key_pressed(KeyCode::Delete) {
                material_input.clear();
            }
            let commit_field = |focus: usize,
                                input: &str,
                                name: &mut String,
                                variants: &mut [u16; 16]|
             -> Result<(), &'static str> {
                if focus == 0 {
                    *name = input.to_owned();
                } else {
                    variants[focus - 1] =
                        input.parse::<u16>().map_err(|_| "Enter a valid tile ID")?;
                }
                Ok(())
            };
            if is_key_pressed(KeyCode::Enter) {
                status = match commit_field(
                    material_focus,
                    &material_input,
                    &mut material_name,
                    &mut material_variants,
                ) {
                    Ok(()) => "Material draft field updated".into(),
                    Err(e) => e.into(),
                };
            }
            if button(24.0, 576.0, 165.0, "Use sequential IDs", false) {
                if let Some(last) = material_variants[0].checked_add(15) {
                    if last > 0 {
                        material_variants = std::array::from_fn(|i| last - 15 + i as u16);
                        material_focus = 0;
                        material_input = material_name.clone();
                    }
                }
            }
            if button(199.0, 576.0, 100.0, "Cancel", false) || is_key_pressed(KeyCode::Escape) {
                material_open = false;
            } else {
                let remove = button(309.0, 576.0, 100.0, "Remove", false);
                let apply = button(419.0, 576.0, 100.0, "Apply", false);
                if remove || apply {
                    let result = if extension.is_none() && !doc.metadata().tileset.is_empty() {
                        Err("Associated tileset is missing")
                    } else if apply
                        && commit_field(
                            material_focus,
                            &material_input,
                            &mut material_name,
                            &mut material_variants,
                        )
                        .is_err()
                    {
                        Err("Invalid active field")
                    } else {
                        cached_tileset_dirty = None;
                        let atlas = extension.get_or_insert_with(tileset::Extension::default);
                        tileset_history.material(
                            atlas,
                            material_id,
                            if remove {
                                None
                            } else {
                                Some(tileset::Material {
                                    name: material_name.clone(),
                                    variants: material_variants,
                                })
                            },
                        )
                    };
                    match result {
                        Ok(()) => {
                            material_open = false;
                            status = "Material definition updated".into();
                        }
                        Err(e) => status = e.into(),
                    }
                }
            }
            draw_text(status.as_str(), 24.0, 642.0, 17.0, GREEN);
            next_frame().await;
            continue;
        }
        if animation_open {
            clear_background(PANEL);
            workspace_heading("EXTENDED TILESET / TILE ANIMATION");
            draw_text(
                format!("Owner tile {}", tile_properties_id),
                24.0,
                75.0,
                20.0,
                WHITE,
            );
            draw_text(
                "Frame IDs, comma separated, in playback order",
                24.0,
                114.0,
                19.0,
                GREEN,
            );
            while let Some(ch) = get_char_pressed() {
                if (ch.is_ascii_digit() || ch == ',' || ch == ' ')
                    && !ctrl
                    && animation_frames.len() < 2048
                {
                    animation_frames.push(ch);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                animation_frames.pop();
            }
            if is_key_pressed(KeyCode::Delete) {
                animation_frames.clear();
            }
            draw_rectangle_lines(
                24.0,
                126.0,
                (screen_width() - 48.0).max(80.0),
                36.0,
                1.0,
                TEAL,
            );
            let tail: String = animation_frames
                .chars()
                .rev()
                .take(90)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            draw_text(tail, 32.0, 150.0, 18.0, WHITE);
            let frames: Result<Vec<u16>, _> = animation_frames
                .split(',')
                .map(|v| v.trim().parse())
                .collect();
            if button(24.0, 177.0, 145.0, "Sequential + 1", false) {
                if let Ok(mut ids) = frames.clone() {
                    if ids.len() < 256 {
                        if let Some(next) = ids.last().and_then(|v| v.checked_add(1)) {
                            ids.push(next);
                            animation_frames = ids
                                .iter()
                                .map(u16::to_string)
                                .collect::<Vec<_>>()
                                .join(", ");
                        }
                    }
                }
            }
            if button(24.0, 220.0, 42.0, "-", false) {
                animation_ticks = animation_ticks.saturating_sub(1).max(1);
            }
            if button(72.0, 220.0, 42.0, "+", false) {
                animation_ticks = animation_ticks.saturating_add(1);
            }
            draw_text(
                format!("{} ms per frame", u32::from(animation_ticks) * 10),
                128.0,
                241.0,
                19.0,
                WHITE,
            );
            if button(
                24.0,
                260.0,
                150.0,
                if animation_loop {
                    "Looping"
                } else {
                    "Play once"
                },
                animation_loop,
            ) {
                animation_loop = !animation_loop;
                animation_start = get_time();
            }
            if button(184.0, 260.0, 145.0, "Restart preview", false) {
                animation_start = get_time();
            }
            let draft = frames
                .ok()
                .filter(|ids| {
                    (2..=256).contains(&ids.len())
                        && ids.iter().all(|&id| {
                            (1..=190).contains(&id)
                                || extension.as_ref().is_some_and(|a| a.rect(id).is_some())
                        })
                })
                .map(|frames| tileset::Animation {
                    frames,
                    frame_ticks: animation_ticks,
                    looping: animation_loop,
                });
            if let Some(a) = &draft {
                let id = a.frame_at(((get_time() - animation_start) * 100.0) as u64);
                visual_tile(
                    &tex,
                    extension.as_ref(),
                    extension_tex.as_ref(),
                    id,
                    Rect::new(24.0, 310.0, 112.0, 112.0),
                    None,
                );
                draw_text(format!("Preview frame ID {id}"), 150.0, 350.0, 19.0, WHITE);
            } else {
                draw_text(
                    "Enter 2-256 valid artwork tile IDs",
                    24.0,
                    350.0,
                    19.0,
                    ORANGE,
                );
            }
            if button(24.0, 450.0, 100.0, "Cancel", false) || is_key_pressed(KeyCode::Escape) {
                animation_open = false;
            } else {
                let remove = button(134.0, 450.0, 145.0, "Remove animation", false);
                let apply =
                    button(289.0, 450.0, 100.0, "Apply", false) || is_key_pressed(KeyCode::Enter);
                if remove || apply {
                    if extension.is_none() && !doc.metadata().tileset.is_empty() {
                        status = "Associated tileset is missing".into();
                    } else if apply && draft.is_none() && !remove {
                        status = "Invalid animation frame sequence".into();
                    } else {
                        cached_tileset_dirty = None;
                        let atlas = extension.get_or_insert_with(tileset::Extension::default);
                        match tileset_history.animation(
                            atlas,
                            tile_properties_id,
                            if remove { None } else { draft },
                        ) {
                            Ok(()) => {
                                animation_open = false;
                                status = "Tile animation updated".into();
                            }
                            Err(e) => status = e.into(),
                        }
                    }
                }
            }
            draw_text(status.as_str(), 24.0, 512.0, 17.0, GREEN);
            next_frame().await;
            continue;
        }
        if tile_properties_open {
            clear_background(PANEL);
            workspace_heading("EXTENDED TILESET / TILE PROPERTIES");
            draw_text(
                format!("Tile ID {}", tile_properties_id),
                24.0,
                75.0,
                22.0,
                WHITE,
            );
            if tile_properties_id < tileset::FIRST_NATIVE {
                tile(&tex, tile_properties_id as u8, 24.0, 92.0, 96.0);
            } else if let Some((atlas, atlas_tex)) = extension.as_ref().zip(extension_tex.as_ref())
            {
                extension_tile(atlas, atlas_tex, tile_properties_id, 24.0, 92.0, 96.0);
            }
            let p = &mut tile_properties_draft;
            draw_text(
                "Collision (independent of rendering)",
                150.0,
                108.0,
                19.0,
                GREEN,
            );
            for (i, name) in ["Inherit", "Passable", "Solid"].iter().enumerate() {
                if button(
                    150.0 + i as f32 * 115.0,
                    120.0,
                    110.0,
                    name,
                    p.collision == i as u8,
                ) {
                    p.collision = i as u8;
                }
            }
            draw_text("Rendering order", 150.0, 181.0, 19.0, GREEN);
            for (i, name) in ["Normal", "Below ships", "Above ships"].iter().enumerate() {
                if button(
                    150.0 + i as f32 * 115.0,
                    193.0,
                    110.0,
                    name,
                    p.order == i as u8,
                ) {
                    p.order = i as u8;
                }
            }
            let fine = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
            let step = if fine { 1 } else { 16 };
            if button(24.0, 246.0, 42.0, "-", false) {
                p.opacity = p.opacity.saturating_sub(step);
            }
            if button(72.0, 246.0, 42.0, "+", false) {
                p.opacity = p.opacity.saturating_add(step);
            }
            draw_text(
                format!("Opacity {}%", u16::from(p.opacity) * 100 / 255),
                128.0,
                267.0,
                19.0,
                WHITE,
            );
            if button(24.0, 284.0, 42.0, "-", false) {
                p.material = p.material.saturating_sub(1);
            }
            if button(72.0, 284.0, 42.0, "+", false) {
                p.material = p.material.saturating_add(1);
            }
            draw_text(
                format!("Material group {}", p.material),
                128.0,
                305.0,
                19.0,
                WHITE,
            );
            if button(24.0, 370.0, 210.0, "Advanced behavior", false) {
                let b = extension
                    .as_ref()
                    .and_then(|a| a.behaviors.get(&tile_properties_id))
                    .copied()
                    .unwrap_or_default();
                behavior_fields = [
                    b.damage_per_second.to_string(),
                    b.drag_per_mille.to_string(),
                    b.team.map_or_else(String::new, |t| t.to_string()),
                    b.destructible_hp.to_string(),
                ];
                behavior_focus = 0;
                behavior_open = true;
                next_frame().await;
                continue;
            }
            if button(565.0, 336.0, 156.0, "Collision shape", false) {
                collision_draft = extension
                    .as_ref()
                    .and_then(|a| a.collision_masks.get(&tile_properties_id))
                    .copied()
                    .unwrap_or_else(|| {
                        let solid = p.collision == 2
                            || (p.collision == 0 && (1..=161).contains(&tile_properties_id));
                        tileset::CollisionMask([if solid { u16::MAX } else { 0 }; 16])
                    });
                collision_open = true;
                next_frame().await;
                continue;
            }
            if button(399.0, 336.0, 156.0, "Edit animation", false) {
                if let Some(a) = extension
                    .as_ref()
                    .and_then(|a| a.animations.get(&tile_properties_id))
                {
                    animation_frames = a
                        .frames
                        .iter()
                        .map(u16::to_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    animation_ticks = a.frame_ticks;
                    animation_loop = a.looping;
                } else {
                    animation_frames = format!("{}, {}", tile_properties_id, tile_properties_id);
                    animation_ticks = 10;
                    animation_loop = true;
                }
                animation_start = get_time();
                animation_open = true;
                next_frame().await;
                continue;
            }
            if button(24.0, 336.0, 150.0, "Reset to default", false) {
                *p = tileset::Properties::default();
            }
            if button(184.0, 336.0, 95.0, "Cancel", false) || is_key_pressed(KeyCode::Escape) {
                tile_properties_open = false;
            } else if button(289.0, 336.0, 100.0, "Apply", false) || is_key_pressed(KeyCode::Enter)
            {
                if extension.is_none() && !doc.metadata().tileset.is_empty() {
                    status =
                        "Associated tileset is missing; load it before editing properties".into();
                } else {
                    cached_tileset_dirty = None;
                    let atlas = extension.get_or_insert_with(tileset::Extension::default);
                    match tileset_history.properties(atlas, tile_properties_id, *p) {
                        Ok(()) => {
                            tile_properties_open = false;
                            status = format!("Tile {} properties applied; ETZ required when this override is used", tile_properties_id);
                        }
                        Err(e) => status = e.into(),
                    }
                }
            }
            draw_text(
                "Properties apply to every instance of the tile ID in this arena.",
                24.0,
                425.0,
                17.0,
                LIGHTGRAY,
            );
            draw_text(
                "Advanced behaviors are authoring data until game-mode integration.",
                24.0,
                450.0,
                17.0,
                LIGHTGRAY,
            );
            draw_text(status.as_str(), 24.0, 480.0, 17.0, GREEN);
            next_frame().await;
            continue;
        }
        if graphics.modal_open() {
            tileset_load_request = graphics.modal_frame(doc.content_revision(), &mut status);
            next_frame().await;
            continue;
        }
        if let Some(draft) = &mut metadata_draft {
            clear_background(PANEL);
            workspace_heading("MAP PROPERTIES");
            draw_text(
                "Tab: next field | Enter: apply | Escape: cancel | Backspace: erase",
                24.0,
                65.0,
                18.0,
                LIGHTGRAY,
            );
            let fields = [
                ("Title", &mut draft.title, 255),
                ("Author", &mut draft.author, 255),
                ("Description", &mut draft.description, 4096),
                ("Revision", &mut draft.revision, 255),
                ("Tileset (.bmp / .etz)", &mut draft.tileset, 255),
                (
                    "Objects (.eob; comma separated)",
                    &mut metadata_objects,
                    65535,
                ),
            ];
            if is_key_pressed(KeyCode::Tab) {
                metadata_field = (metadata_field + 1) % fields.len();
            }
            let click = is_mouse_button_pressed(MouseButton::Left);
            let (mx, my) = mouse_position();
            for (i, (name, value, limit)) in fields.into_iter().enumerate() {
                let y = 90.0 + i as f32 * 64.0;
                let r = Rect::new(24.0, y + 20.0, (screen_width() - 48.0).max(80.0), 34.0);
                if click && r.contains(vec2(mx, my)) {
                    metadata_field = i;
                }
                if metadata_field == i {
                    while let Some(ch) = get_char_pressed() {
                        if !ch.is_control() && !ctrl && value.len() + ch.len_utf8() <= limit {
                            value.push(ch);
                        }
                    }
                    if is_key_pressed(KeyCode::Backspace) {
                        value.pop();
                    }
                }
                draw_text(name, 24.0, y + 15.0, 18.0, GREEN);
                draw_rectangle_lines(
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    if metadata_field == i { 2.0 } else { 1.0 },
                    if metadata_field == i { TEAL } else { GRAY },
                );
                let mut visible = String::new();
                for ch in value.chars().rev() {
                    if visible.len() >= 1024
                        || measure_text(&visible, None, 18, 1.0).width >= r.w - 32.0
                    {
                        break;
                    }
                    visible.insert(0, ch);
                }
                draw_text(visible, r.x + 8.0, r.y + 23.0, 18.0, WHITE);
            }
            draw_text(status.as_str(), 24.0, 520.0, 18.0, GREEN);
            if is_key_pressed(KeyCode::Escape) {
                metadata_draft = None;
                status = "Map properties cancelled".into();
            } else if is_key_pressed(KeyCode::Enter) {
                draft.objects = metadata_objects
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
                match doc.update_metadata(draft.clone()) {
                    Ok(()) => {
                        metadata_draft = None;
                        status = "Map properties applied".into();
                    }
                    Err(e) => status = e.into(),
                }
            }
            next_frame().await;
            continue;
        }
        if brush_active
            && (ctrl
                || (!is_mouse_button_down(MouseButton::Left)
                    && !is_mouse_button_down(MouseButton::Right)))
        {
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
        }
        for (key, mode) in [
            (KeyCode::P, 0),
            (KeyCode::L, 1),
            (KeyCode::R, 2),
            (KeyCode::F, 3),
            (KeyCode::M, 5),
            (KeyCode::T, 6),
            (KeyCode::E, 7),
            (KeyCode::Q, 8),
            (KeyCode::K, 9),
            (KeyCode::U, 10),
        ] {
            if !graphics.editing
                && !graphics.placing
                && rename_buffer.is_none()
                && !ctrl
                && is_key_pressed(key)
            {
                tool = mode;
                sector_resize = false;
                sector_start = None;
                anchor = None;
                selection_start = None;
            }
        }
        if rename_buffer.is_none()
            && !ctrl
            && is_key_pressed(KeyCode::G)
            && can_save
            && previous_doc.is_empty()
        {
            preview = true;
            blueprint_mode = false;
            anchor = None;
            if !seed_locked {
                seed = seed.wrapping_add(1);
            }
            generated = None;
            refinement_original = None;
        }
        if rename_buffer.is_none()
            && !ctrl
            && is_key_pressed(KeyCode::I)
            && blueprint_image.is_some()
            && previous_doc.is_empty()
        {
            preview = true;
            blueprint_mode = true;
            generated = None;
            refinement_original = None;
        }
        if is_key_pressed(KeyCode::Escape) {
            graphics.cancel_tools();
            preview = false;
            anchor = None;
            sector_start = None;
            sector_resize = false;
            selected_sector = None;
            rename_buffer = None;
            selection_start = None;
            selected_area = None;
            selection_grab = None;
            polygon.clear();
            polygon_closed = false;
            lasso_drag = false;
            wand_selection = None;
        }
        if ctrl && is_key_pressed(KeyCode::N) && !preview {
            preview = false;
            anchor = None;
            let dirty = doc.encode_native() != saved_map
                || AssetSnapshot::capture(extension.as_ref(), &graphics) != saved_assets;
            previous_doc.insert(
                active_tab.min(previous_doc.len()),
                (
                    (
                        doc,
                        tex.clone(),
                        can_save,
                        asset_root.clone(),
                        std::mem::take(&mut graphics),
                        extension.take(),
                        extension_tex.take(),
                        loaded_path.take(),
                        extension_override.take(),
                        std::mem::take(&mut tileset_history),
                        legacy_source.take(),
                        native_source.take(),
                    ),
                    std::mem::take(&mut saved_map),
                    std::mem::replace(
                        &mut saved_assets,
                        AssetSnapshot::capture(None, &graphics_browser::Browser::default()),
                    ),
                    (origin, size),
                    dirty,
                ),
            );
            active_tab = previous_doc.len();
            tab_offset = active_tab;
            asset_root = output_root.clone();
            doc = Document::default();
            saved_map = doc.encode_native();
            tab_refresh = 0.0;
            origin = (0, 0);
            size = 16.0;
            tex = texture(&[]);
            can_save = true;
            status = "New blank map | use a new output filename".into();
        }
        if !preview && undo_shortcut {
            if (tool == MOVE_TOOL
                && selected_area.is_none()
                && wand_selection.is_none()
                && !polygon_closed)
                || graphics.history_active(doc.content_revision())
            {
                graphics.undo();
            } else {
                doc.undo();
            }
        }
        if !preview && redo_shortcut {
            if (tool == MOVE_TOOL
                && selected_area.is_none()
                && wand_selection.is_none()
                && !polygon_closed)
                || graphics.history_active(doc.content_revision())
            {
                graphics.redo();
            } else {
                doc.redo();
            }
        }
        if ctrl && is_key_pressed(KeyCode::O) && !preview && !file_menu_open {
            open_request = true;
            next_frame().await;
            continue;
        }
        if ctrl && is_key_pressed(KeyCode::S) && can_save && !preview && !file_menu_open {
            if is_key_down(KeyCode::LeftShift)
                || is_key_down(KeyCode::RightShift)
                || (legacy_source.is_none() && native_source.is_none())
            {
                save_as_path = Some(output.with_extension("elvl").to_string_lossy().into_owned());
                file_menu_open = true;
            } else if let Some(target) = legacy_source.as_ref() {
                doc.end_stroke();
                status = match save_legacy(&doc, &graphics, extension.as_ref(), target) {
                    Ok(()) => {
                        saved_map = doc.encode_native();
                        tab_refresh = 0.0;
                        saved_assets = AssetSnapshot::capture(extension.as_ref(), &graphics);
                        format!("Saved legacy {}", target.display())
                    }
                    Err(e) => e,
                };
            } else if let Some(target) = native_source.as_ref() {
                doc.end_stroke();
                status = match save_arena(
                    &doc,
                    &mut graphics,
                    extension.as_ref(),
                    target,
                    &asset_root,
                    true,
                ) {
                    Ok(()) => {
                        saved_map = doc.encode_native();
                        tab_refresh = 0.0;
                        saved_assets = AssetSnapshot::capture(extension.as_ref(), &graphics);
                        format!("Saved {}", target.display())
                    }
                    Err(e) => e,
                };
            }
        }
        if object_browser {
            clear_background(PANEL);
            workspace_heading("ETERNAL OBJECTS / BROWSE LIBRARY");
            draw_text(
                "Structural thumbnails: green geometry, blue artwork, gold overlay, red collision.",
                24.0,
                70.0,
                18.0,
                WHITE,
            );
            let columns = ((screen_width() - 48.0) / 148.0).floor().clamp(1.0, 8.0) as usize;
            let rows = ((screen_height() - 170.0) / 132.0).floor().clamp(1.0, 4.0) as usize;
            let page_size = columns * rows;
            let pages = object_entries.len().div_ceil(page_size).max(1);
            object_page = object_page.min(pages - 1);
            if button(24.0, 84.0, 80.0, "Prev", false) {
                object_page = object_page.saturating_sub(1);
            }
            if button(114.0, 84.0, 80.0, "Next", false) {
                object_page = (object_page + 1).min(pages - 1);
            }
            if button(204.0, 84.0, 100.0, "Back", false) || is_key_pressed(KeyCode::Escape) {
                object_browser = false;
            }
            draw_text(
                format!(
                    "Page {}/{} | {} objects",
                    object_page + 1,
                    pages,
                    object_entries.len()
                ),
                320.0,
                105.0,
                18.0,
                WHITE,
            );
            let (mx, my) = mouse_position();
            for (i, entry) in object_entries
                .iter()
                .skip(object_page * page_size)
                .take(page_size)
                .enumerate()
            {
                let x = 24.0 + (i % columns) as f32 * 148.0;
                let y = 126.0 + (i / columns) as f32 * 132.0;
                draw_rectangle(x, y, 136.0, 122.0, DARKGRAY);
                for (n, &mask) in entry.thumbnail.iter().enumerate() {
                    if mask == 0 {
                        continue;
                    }
                    let colour = if mask & 8 != 0 {
                        RED
                    } else if mask & 4 != 0 {
                        GOLD
                    } else if mask & 2 != 0 {
                        SKYBLUE
                    } else {
                        GREEN
                    };
                    draw_rectangle(
                        x + 20.0 + (n % 32) as f32 * 3.0,
                        y + (n / 32) as f32 * 2.5,
                        3.0,
                        2.5,
                        colour,
                    );
                }
                let name: String = entry
                    .path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .chars()
                    .take(19)
                    .collect();
                draw_text(name, x + 4.0, y + 94.0, 15.0, WHITE);
                let compatibility = match (entry.palette, object_browser_identity) {
                    (Some(a), Some(b)) if a == b => "Match",
                    (None, _) => "Unbound",
                    _ => "Check palette",
                };
                draw_text(
                    format!("{}x{} {compatibility}", entry.width, entry.height),
                    x + 4.0,
                    y + 112.0,
                    14.0,
                    WHITE,
                );
                if is_mouse_button_pressed(MouseButton::Left)
                    && Rect::new(x, y, 136.0, 122.0).contains(vec2(mx, my))
                {
                    match object::load(&entry.path) {
                        Ok(value) => {
                            object_path = entry.path.to_string_lossy().into_owned();
                            object_draft = Some(value);
                            object_browser = false;
                            status =
                                "Loaded selected object; verify palette before placement".into();
                        }
                        Err(e) => status = e,
                    }
                }
            }
            draw_text(&status, 24.0, screen_height() - 12.0, 16.0, WHITE);
            next_frame().await;
            continue;
        }
        if object_workspace {
            clear_background(PANEL);
            workspace_heading("ETERNAL OBJECTS / CONSTRUCTION LIBRARY");
            draw_text(
                "Capture all four tile layers, load a reusable EOB, or place it on the map.",
                24.0,
                72.0,
                18.0,
                WHITE,
            );
            while let Some(ch) = get_char_pressed() {
                if !ch.is_control() && !ctrl && object_path.len() + ch.len_utf8() <= 4096 {
                    object_path.push(ch);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                object_path.pop();
            }
            if is_key_pressed(KeyCode::Delete) {
                object_path.clear();
            }
            draw_rectangle_lines(
                24.0,
                90.0,
                (screen_width() - 48.0).max(80.0),
                32.0,
                1.0,
                TEAL,
            );
            draw_text(&object_path, 30.0, 112.0, 18.0, WHITE);
            if button(520.0, 134.0, 130.0, "Browse folder", false) {
                let path = PathBuf::from(object_path.trim());
                let folder = if path.is_dir() {
                    path.as_path()
                } else {
                    path.parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or_else(|| std::path::Path::new("."))
                };
                match object::browse(folder) {
                    Ok((entries, skipped)) => {
                        object_entries = entries;
                        object_page = 0;
                        object_browser_identity =
                            current_object_palette(&doc, extension.as_ref()).ok();
                        object_browser = true;
                        status = format!(
                            "{} objects | {skipped} skipped (invalid or over scan limit)",
                            object_entries.len()
                        );
                        next_frame().await;
                        continue;
                    }
                    Err(e) => status = e,
                }
            }
            if button(24.0, 134.0, 156.0, "Capture selection", false) {
                match selected_area
                    .ok_or("Select a rectangle on the map first")
                    .and_then(|(a, b)| object::Object::capture(&doc, a, b))
                {
                    Ok(mut value) if !value.cells.is_empty() => {
                        match value
                            .check_atlas(extension.as_ref())
                            .map_err(str::to_owned)
                            .and_then(|()| current_object_palette(&doc, extension.as_ref()))
                        {
                            Ok(identity) => {
                                value.palette = Some(identity);
                                object_draft = Some(value);
                                status =
                                    "Captured all four tile layers and palette identity".into();
                            }
                            Err(e) => status = e,
                        }
                    }
                    Ok(_) => status = "Selection contains no tiles".into(),
                    Err(e) => status = e.into(),
                }
            }
            if button(190.0, 134.0, 100.0, "Load EOB", false) {
                let result = object::load(&PathBuf::from(object_path.trim()));
                match result {
                    Ok(value) => {
                        object_draft = Some(value);
                        status = "Loaded object".into();
                    }
                    Err(e) => status = format!("Load failed: {e}"),
                }
            }
            if let Some(obj) = &mut object_draft {
                if button(300.0, 134.0, 100.0, "Save EOB", false) {
                    status = match obj.encode().map_err(str::to_owned).and_then(|bytes| {
                        if object_path.trim().is_empty() {
                            return Err("Enter an object filename".into());
                        }
                        write_new(
                            &PathBuf::from(object_path.trim()).with_extension("eob"),
                            &bytes,
                        )
                        .map_err(|e| e.to_string())
                    }) {
                        Ok(()) => "Object saved; original files preserved".into(),
                        Err(e) => format!("Save failed: {e}"),
                    };
                }
                if button(24.0, 174.0, 100.0, "Rotate", false) {
                    obj.rotate();
                }
                if button(134.0, 174.0, 100.0, "Mirror X", false) {
                    obj.mirror(true);
                }
                if button(244.0, 174.0, 100.0, "Mirror Y", false) {
                    obj.mirror(false);
                }
                if button(354.0, 174.0, 130.0, "Center anchor", false) {
                    obj.anchor = (obj.width / 2, obj.height / 2);
                }
                if button(494.0, 174.0, 130.0, "Corner anchor", false) {
                    obj.anchor = (0, 0);
                }
                let scale = (360.0 / f32::from(obj.width.max(obj.height))).min(24.0);
                let bounds = Rect::new(
                    24.0,
                    250.0,
                    f32::from(obj.width) * scale,
                    f32::from(obj.height) * scale,
                );
                draw_text(
                    format!(
                        "{} x {} tiles | {} layer records | click preview to set anchor",
                        obj.width,
                        obj.height,
                        obj.cells.len()
                    ),
                    24.0,
                    231.0,
                    18.0,
                    WHITE,
                );
                draw_rectangle(bounds.x, bounds.y, bounds.w, bounds.h, DARKGRAY);
                for (&(layer, (x, y)), &id) in &obj.cells {
                    let rect = Rect::new(
                        bounds.x + f32::from(x) * scale,
                        bounds.y + f32::from(y) * scale,
                        scale,
                        scale,
                    );
                    if layer == 3 {
                        draw_rectangle(
                            rect.x,
                            rect.y,
                            scale,
                            scale,
                            Color::new(1.0, 0.2, 0.1, 0.5),
                        );
                    } else {
                        visual_tile(
                            &tex,
                            extension.as_ref(),
                            extension_tex.as_ref(),
                            id,
                            rect,
                            None,
                        );
                    }
                }
                let (mx, my) = mouse_position();
                if is_mouse_button_pressed(MouseButton::Left) && bounds.contains(vec2(mx, my)) {
                    obj.anchor = (
                        ((mx - bounds.x) / scale) as u16,
                        ((my - bounds.y) / scale) as u16,
                    );
                    obj.anchor.0 = obj.anchor.0.min(obj.width - 1);
                    obj.anchor.1 = obj.anchor.1.min(obj.height - 1);
                }
                draw_rectangle_lines(
                    bounds.x + f32::from(obj.anchor.0) * scale,
                    bounds.y + f32::from(obj.anchor.1) * scale,
                    scale,
                    scale,
                    2.0,
                    YELLOW,
                );
                if obj.palette.is_none()
                    && button(660.0, 134.0, 220.0, "Bind unverified v1 palette", false)
                {
                    match obj
                        .check_atlas(extension.as_ref())
                        .map_err(str::to_owned)
                        .and_then(|()| current_object_palette(&doc, extension.as_ref()))
                    {
                        Ok(identity) => {
                            obj.palette = Some(identity);
                            status =
                                "Bound old object to current palette by designer choice".into();
                        }
                        Err(e) => status = e,
                    }
                }
                if button(634.0, 174.0, 130.0, "Place object", false) {
                    match obj
                        .check_atlas(extension.as_ref())
                        .map_err(str::to_owned)
                        .and_then(|()| current_object_palette(&doc, extension.as_ref()))
                        .and_then(|id| obj.check_palette(id).map_err(str::to_owned))
                    {
                        Ok(()) => {
                            object_placing = true;
                            object_workspace = false;
                            graphics.cancel_tools();
                            status = "Click canvas to stamp; Escape stops placement".into();
                        }
                        Err(e) => status = e,
                    }
                }
            }
            if button(410.0, 134.0, 100.0, "Close", false) || is_key_pressed(KeyCode::Escape) {
                object_workspace = false;
            }
            draw_text(
                &status,
                24.0,
                (screen_height() - 24.0).max(630.0),
                18.0,
                GREEN,
            );
            next_frame().await;
            continue;
        }
        if file_menu_open {
            clear_background(PANEL);
            workspace_heading("FILE");
            if let Some(path) = &mut save_as_path {
                draw_text(
                    "Save As .elvl — new arena filename",
                    24.0,
                    82.0,
                    20.0,
                    GREEN,
                );
                while let Some(ch) = get_char_pressed() {
                    if !ch.is_control() && !ctrl && path.len() + ch.len_utf8() <= 4096 {
                        path.push(ch);
                    }
                }
                if is_key_pressed(KeyCode::Backspace) {
                    path.pop();
                }
                if is_key_pressed(KeyCode::Delete) {
                    path.clear();
                }
                draw_rectangle_lines(
                    24.0,
                    96.0,
                    (screen_width() - 48.0).max(80.0),
                    34.0,
                    1.0,
                    TEAL,
                );
                draw_text(path.as_str(), 30.0, 119.0, 18.0, WHITE);
                #[cfg(target_os = "windows")]
                if button(274.0, 146.0, 120.0, "Browse...", false) {
                    match browse_map_path(path, true) {
                        Ok(Some(chosen)) => *path = chosen,
                        Ok(None) => {}
                        Err(e) => status = format!("File dialog failed: {e}"),
                    }
                }
                if button(24.0, 146.0, 130.0, "Save As .elvl", false)
                    || is_key_pressed(KeyCode::Enter)
                {
                    if path.trim().is_empty() {
                        status = "Enter a new filename".into();
                    } else {
                        let target = PathBuf::from(path.trim()).with_extension("elvl");
                        doc.end_stroke();
                        let result = if legacy_source.is_some() {
                            convert_legacy(
                                &doc,
                                &mut graphics,
                                extension.as_ref(),
                                &target,
                                &asset_root,
                            )
                            .map(|(staged, count)| {
                                cached_tileset_dirty = None;
                                extension = Some(staged);
                                legacy_source = None;
                                tileset_history = tileset::History::default();
                                format!(
                                    "Saved {} with {count} upgraded tile shapes",
                                    target.display()
                                )
                            })
                        } else {
                            save_arena(
                                &doc,
                                &mut graphics,
                                extension.as_ref(),
                                &target,
                                &asset_root,
                                false,
                            )
                            .map(|()| format!("Saved {}", target.display()))
                        };
                        match result {
                            Ok(message) => {
                                status = message;
                                saved_map = doc.encode_native();
                                tab_refresh = 0.0;
                                saved_assets =
                                    AssetSnapshot::capture(extension.as_ref(), &graphics);
                                native_source = Some(target);
                                save_as_path = None;
                                file_menu_open = false;
                                if close_after_save_as {
                                    close_after_save_as = false;
                                    if exit_requested && previous_doc.is_empty() {
                                        break;
                                    }
                                    switch_after_close = true;
                                }
                            }
                            Err(e) => status = format!("Save As failed: {e}"),
                        }
                    }
                } else if button(164.0, 146.0, 100.0, "Cancel", false)
                    || is_key_pressed(KeyCode::Escape)
                {
                    save_as_path = None;
                    if close_after_save_as {
                        close_after_save_as = false;
                        file_menu_open = false;
                        close_active = true;
                    }
                }
            } else {
                if button(24.0, 66.0, 230.0, "Save", false) {
                    if let Some(target) = legacy_source.as_ref() {
                        doc.end_stroke();
                        status = match save_legacy(&doc, &graphics, extension.as_ref(), target) {
                            Ok(()) => {
                                saved_map = doc.encode_native();
                                tab_refresh = 0.0;
                                saved_assets =
                                    AssetSnapshot::capture(extension.as_ref(), &graphics);
                                format!("Saved legacy {}", target.display())
                            }
                            Err(e) => e,
                        };
                        file_menu_open = false;
                    } else if let Some(target) = native_source.as_ref() {
                        doc.end_stroke();
                        status = match save_arena(
                            &doc,
                            &mut graphics,
                            extension.as_ref(),
                            target,
                            &asset_root,
                            true,
                        ) {
                            Ok(()) => {
                                saved_map = doc.encode_native();
                                tab_refresh = 0.0;
                                saved_assets =
                                    AssetSnapshot::capture(extension.as_ref(), &graphics);
                                format!("Saved {}", target.display())
                            }
                            Err(e) => e,
                        };
                        file_menu_open = false;
                    } else {
                        save_as_path =
                            Some(output.with_extension("elvl").to_string_lossy().into_owned());
                    }
                }
                if button(24.0, 104.0, 230.0, "Save As .elvl", false) {
                    let target = legacy_source.as_ref().map_or_else(
                        || output.with_extension("elvl"),
                        |p| p.with_extension("elvl"),
                    );
                    save_as_path = Some(target.to_string_lossy().into_owned());
                }
                if let Some(source_path) = legacy_source.as_ref() {
                    if button(24.0, 142.0, 230.0, "Update .lvl to .elvl", false) {
                        let target = if std::env::args_os().nth(2).is_some() {
                            output.with_extension("elvl")
                        } else {
                            source_path.with_extension("elvl")
                        };
                        doc.end_stroke();
                        match convert_legacy(
                            &doc,
                            &mut graphics,
                            extension.as_ref(),
                            &target,
                            &asset_root,
                        ) {
                            Ok((staged, count)) => {
                                cached_tileset_dirty = None;
                                extension = Some(staged);
                                legacy_source = None;
                                tileset_history = tileset::History::default();
                                status = format!(
                                    "Updated {}: {count} upgraded tile shapes",
                                    target.display()
                                );
                                saved_map = doc.encode_native();
                                tab_refresh = 0.0;
                                saved_assets =
                                    AssetSnapshot::capture(extension.as_ref(), &graphics);
                                native_source = Some(target);
                                file_menu_open = false;
                            }
                            Err(e) => status = format!("Update failed: {e}; source unchanged"),
                        }
                    }
                }
                if button(24.0, 190.0, 100.0, "Close", false) || is_key_pressed(KeyCode::Escape) {
                    file_menu_open = false;
                }
            }
            draw_text(&status, 24.0, 250.0, 18.0, WHITE);
            next_frame().await;
            continue;
        }
        if !navigator_resize
            && !inspector_resize
            && navigator_move.is_none()
            && layers_move.is_none()
            && palette_move.is_none()
            && !palette_resize
            && !layers_resize
        {
            let preferences = format!(
                "{} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
                u8::from(navigator_open),
                navigator_width,
                u8::from(navigator_floating),
                navigator_position.x,
                navigator_position.y,
                inspector_width,
                u8::from(inspector_open),
                u8::from(focus_mode),
                u8::from(layers_floating),
                layers_position.x,
                layers_position.y,
                u8::from(palette_floating),
                palette_position.x,
                palette_position.y,
                panel_order[0],
                panel_order[1],
                panel_order[2],
                palette_pitch,
                layers_width,
                u8::from(palette_open),
                u8::from(layers_open),
            );
            if preferences != saved_preferences {
                if let Some(parent) = preferences_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                match std::fs::write(&preferences_path, &preferences) {
                    Ok(()) => saved_preferences = preferences,
                    Err(_) => {
                        status = "Unable to save workspace preferences".into();
                        saved_preferences = preferences;
                    }
                }
            }
        }
        let left = 132.0;
        let top = 180.0;
        let tool_width = 116.0;
        let tool_x = 5.0;
        let context_width = screen_width() - left;
        let show_inspector = preview || (inspector_open && !focus_mode);
        let show_navigator = navigator_open && !focus_mode && !preview;
        let mouse = mouse_position();
        let max_inspector = (screen_width() - left - 160.0).clamp(414.0, 700.0);
        let panel_x = if show_inspector {
            (screen_width() - inspector_width.min(max_inspector)).max(left)
        } else {
            screen_width()
        };
        let inspector_hover = show_inspector
            && !preview
            && desktop_menu.is_none()
            && (mouse.0 - panel_x + 4.0).abs() <= 4.0
            && mouse.1 >= top
            && mouse.1 < screen_height() - 50.0;
        if !is_mouse_button_down(MouseButton::Left) || preview || desktop_menu.is_some() {
            inspector_resize = false;
        }
        if inspector_hover && is_mouse_button_pressed(MouseButton::Left) {
            inspector_resize = true;
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
        }
        if inspector_resize {
            inspector_width = (screen_width() - mouse.0 - 4.0).clamp(414.0, max_inspector);
        }
        let panel_x = if show_inspector {
            (screen_width() - inspector_width.min(max_inspector)).max(left)
        } else {
            screen_width()
        };
        let panel_width = (screen_width() - panel_x - 8.0).max(0.0);
        let graphics_dock_top = top + 474.0;
        let inspector_bottom = screen_height() - 50.0;
        let graphics_preview_height = inspector_bottom - graphics_dock_top - 56.0;
        let show_graphics_dock = show_inspector
            && !preview
            && !graphics.editing
            && tool != 10
            && graphics_preview_height >= 58.0;
        let graphics_toolbar_space = if show_graphics_dock { 153.0 } else { 0.0 };
        let divider_x = panel_x - navigator_width.min((panel_x - left - 120.0).max(0.0));
        let divider_hover = show_navigator
            && !navigator_floating
            && !inspector_resize
            && !preview
            && desktop_menu.is_none()
            && (mouse.0 - divider_x).abs() <= 5.0
            && mouse.1 >= top
            && mouse.1 < screen_height() - 50.0;
        if !is_mouse_button_down(MouseButton::Left) || preview || desktop_menu.is_some() {
            navigator_resize = false;
        }
        if divider_hover && is_mouse_button_pressed(MouseButton::Left) {
            navigator_resize = true;
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
        }
        if navigator_resize && !navigator_floating {
            navigator_width = (panel_x - mouse.0).clamp(120.0, 360.0);
        }
        let pointer = vec2(mouse.0, mouse.1);
        // Docked title bars become floating panels only after a deliberate drag.
        let obscured = (show_navigator
            && navigator_floating
            && Rect::new(
                navigator_position.x - 5.0,
                navigator_position.y - 24.0,
                navigator_width - 10.0,
                navigator_width + 22.0,
            )
            .contains(pointer))
            || (palette_open
                && palette_floating
                && !focus_mode
                && Rect::new(
                    palette_position.x,
                    palette_position.y,
                    20.0 + 19.0 * palette_pitch,
                    94.0 + 14.0 * palette_pitch,
                )
                .contains(pointer))
            || (layers_open
                && layers_floating
                && !focus_mode
                && Rect::new(layers_position.x, layers_position.y, layers_width, 114.0)
                    .contains(pointer));
        if preview
            || focus_mode
            || desktop_menu.is_some()
            || !is_mouse_button_down(MouseButton::Left)
        {
            undock_pending = None;
        }
        if !preview
            && !focus_mode
            && desktop_menu.is_none()
            && !obscured
            && !navigator_resize
            && !inspector_resize
            && is_mouse_button_pressed(MouseButton::Left)
        {
            let docked_headers = [
                (show_navigator && !navigator_floating).then(|| {
                    Rect::new(
                        divider_x + 5.0,
                        top + 4.0,
                        (panel_x - divider_x - 10.0).max(0.0),
                        24.0,
                    )
                }),
                (show_inspector && palette_open && !palette_floating)
                    .then(|| Rect::new(panel_x + 4.0, top - 28.0, 266.0, 26.0)),
                (show_inspector && layers_open && !layers_floating)
                    .then(|| Rect::new(panel_x + 4.0, top + 346.0, 260.0, 28.0)),
            ];
            if let Some(id) = docked_headers
                .iter()
                .position(|rect| rect.is_some_and(|header| header.contains(pointer)))
            {
                undock_pending = Some((id, pointer));
                doc.end_stroke();
                brush_active = false;
                last_brush = None;
            }
        }
        if let Some((id, _)) = undock_pending.filter(|(_, start)| pointer.distance(*start) >= 8.0) {
            match id {
                0 => {
                    navigator_floating = true;
                    navigator_position = pointer + vec2(-35.0, 12.0);
                    navigator_move = Some(vec2(-35.0, 12.0));
                }
                1 => {
                    palette_floating = true;
                    palette_position = pointer + vec2(-60.0, -12.0);
                    palette_move = Some(vec2(-60.0, -12.0));
                }
                2 => {
                    layers_floating = true;
                    layers_position = pointer + vec2(-60.0, -12.0);
                    layers_move = Some(vec2(-60.0, -12.0));
                }
                _ => {}
            }
            let index = panel_order.iter().position(|&entry| entry == id).unwrap();
            panel_order[index..].rotate_left(1);
            undock_pending = None;
            status = "Panel undocked".into();
        }
        let reserved = if show_navigator && !navigator_floating {
            navigator_width.min((panel_x - left - 120.0).max(0.0))
        } else {
            0.0
        };
        let width = (panel_x - left - 8.0 - reserved).max(0.0);
        // Floating Navigator uses a bottom-right resize handle.
        let floating_extent = (navigator_width - 20.0)
            .min((panel_x - left - 20.0).max(0.0))
            .min((screen_height() - top - 90.0).max(0.0));
        let palette_width = 20.0 + 19.0 * palette_pitch;
        let palette_height = 94.0 + 14.0 * palette_pitch;
        let floating_resize_handle = Rect::new(
            navigator_position.x + floating_extent - 15.0,
            navigator_position.y + floating_extent - 2.0,
            20.0,
            20.0,
        );
        let floating_resize_hover = show_navigator
            && navigator_floating
            && desktop_menu.is_none()
            && floating_resize_handle.contains(vec2(mouse.0, mouse.1))
            && !panel_order
                .iter()
                .rev()
                .take_while(|&&id| id != 0)
                .any(|&id| match id {
                    1 if palette_open && palette_floating && !focus_mode => Rect::new(
                        palette_position.x,
                        palette_position.y,
                        palette_width,
                        palette_height,
                    )
                    .contains(vec2(mouse.0, mouse.1)),
                    2 if layers_open && layers_floating && !focus_mode => {
                        Rect::new(layers_position.x, layers_position.y, layers_width, 114.0)
                            .contains(vec2(mouse.0, mouse.1))
                    }
                    _ => false,
                });
        if floating_resize_hover && is_mouse_button_pressed(MouseButton::Left) {
            navigator_resize = true;
            navigator_drag = false;
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
        }
        if navigator_resize && navigator_floating {
            navigator_width = (mouse.0 - navigator_position.x + 25.0).clamp(120.0, 360.0);
        }
        let nav_size = if show_navigator && navigator_floating {
            (navigator_width - 20.0)
                .min((panel_x - left - 20.0).max(0.0))
                .min((screen_height() - top - 90.0).max(0.0))
        } else {
            (reserved - 20.0).max(0.0)
        };
        // Capture the drag owner before release clears the panel's move state.
        let docking_panel = if navigator_move.is_some() {
            Some(0)
        } else if palette_move.is_some() {
            Some(1)
        } else if layers_move.is_some() {
            Some(2)
        } else {
            None
        };
        let dock_target = Rect::new(
            (panel_x - 32.0).max(left),
            top,
            64.0,
            (screen_height() - top - 50.0).max(0.0),
        );
        let dock_hover = docking_panel.is_some()
            && !preview
            && !focus_mode
            && desktop_menu.is_none()
            && dock_target.contains(vec2(mouse.0, mouse.1));
        if dock_hover && is_mouse_button_released(MouseButton::Left) {
            match docking_panel {
                Some(0) => navigator_floating = false,
                Some(1) => palette_floating = false,
                Some(2) => layers_floating = false,
                _ => {}
            }
            inspector_open = true;
            status = "Panel docked".into();
        }
        let floating_rects = [
            (show_navigator && navigator_floating).then(|| {
                Rect::new(
                    navigator_position.x - 5.0,
                    navigator_position.y - 24.0,
                    nav_size + 10.0,
                    nav_size + 42.0,
                )
            }),
            (palette_open && palette_floating && !preview && !focus_mode).then(|| {
                Rect::new(
                    palette_position.x,
                    palette_position.y,
                    palette_width,
                    palette_height,
                )
            }),
            (layers_open && layers_floating && !preview && !focus_mode)
                .then(|| Rect::new(layers_position.x, layers_position.y, layers_width, 114.0)),
        ];
        let panel_owner = panel_order.iter().rev().copied().find(|&id| {
            floating_rects[id].is_some_and(|rect| rect.contains(vec2(mouse.0, mouse.1)))
        });
        if let Some(id) = panel_owner
            .filter(|_| desktop_menu.is_none() && is_mouse_button_pressed(MouseButton::Left))
        {
            let index = panel_order.iter().position(|&entry| entry == id).unwrap();
            panel_order[index..].rotate_left(1);
        }
        if !is_mouse_button_down(MouseButton::Left) || !show_navigator || desktop_menu.is_some() {
            navigator_move = None;
        }
        if navigator_floating && show_navigator {
            navigator_position.x = navigator_position
                .x
                .clamp(left + 5.0, (panel_x - nav_size - 5.0).max(left + 5.0));
            navigator_position.y = navigator_position.y.clamp(
                top + 24.0,
                (screen_height() - nav_size - 70.0).max(top + 24.0),
            );
            let header = Rect::new(
                navigator_position.x - 5.0,
                navigator_position.y - 24.0,
                (nav_size - 18.0).max(0.0),
                24.0,
            );
            if desktop_menu.is_none()
                && panel_owner == Some(0)
                && header.contains(vec2(mouse.0, mouse.1))
                && is_mouse_button_pressed(MouseButton::Left)
            {
                navigator_move = Some(navigator_position - vec2(mouse.0, mouse.1));
                doc.end_stroke();
                brush_active = false;
                last_brush = None;
            }
            if let Some(offset) = navigator_move {
                navigator_position = vec2(mouse.0, mouse.1) + offset;
                navigator_position.x = navigator_position
                    .x
                    .clamp(left + 5.0, (panel_x - nav_size - 5.0).max(left + 5.0));
                navigator_position.y = navigator_position.y.clamp(
                    top + 24.0,
                    (screen_height() - nav_size - 70.0).max(top + 24.0),
                );
            }
        }
        let nav = if navigator_floating {
            Rect::new(
                navigator_position.x,
                navigator_position.y,
                nav_size,
                nav_size,
            )
        } else {
            Rect::new(panel_x - reserved + 10.0, top + 28.0, nav_size, nav_size)
        };
        let show_floating_palette = palette_open && palette_floating && !preview && !focus_mode;
        if !is_mouse_button_down(MouseButton::Left)
            || !show_floating_palette
            || desktop_menu.is_some()
        {
            palette_move = None;
        }
        if !is_mouse_button_down(MouseButton::Left)
            || !show_floating_palette
            || desktop_menu.is_some()
        {
            palette_resize = false;
        }
        let palette_handle = Rect::new(
            palette_position.x + palette_width - 18.0,
            palette_position.y + palette_height - 18.0,
            18.0,
            18.0,
        );
        if show_floating_palette
            && panel_owner == Some(1)
            && desktop_menu.is_none()
            && palette_handle.contains(vec2(mouse.0, mouse.1))
            && is_mouse_button_pressed(MouseButton::Left)
        {
            palette_resize = true;
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
        }
        if palette_resize {
            palette_pitch = ((mouse.0 - palette_position.x - 20.0) / 19.0)
                .round()
                .clamp(20.0, 32.0);
        }
        if show_floating_palette {
            let header = Rect::new(
                palette_position.x,
                palette_position.y,
                palette_width - 30.0,
                26.0,
            );
            if desktop_menu.is_none()
                && panel_owner == Some(1)
                && header.contains(vec2(mouse.0, mouse.1))
                && is_mouse_button_pressed(MouseButton::Left)
            {
                palette_move = Some(palette_position - vec2(mouse.0, mouse.1));
                doc.end_stroke();
                brush_active = false;
                last_brush = None;
            }
            if let Some(offset) = palette_move {
                palette_position = vec2(mouse.0, mouse.1) + offset;
            }
            palette_position.x = palette_position
                .x
                .clamp(left, (panel_x - palette_width).max(left));
            palette_position.y = palette_position
                .y
                .clamp(top, (screen_height() - palette_height - 52.0).max(top));
        }
        let palette_blocks_canvas = show_floating_palette
            && (palette_move.is_some()
                || Rect::new(
                    palette_position.x,
                    palette_position.y,
                    palette_width,
                    palette_height,
                )
                .contains(vec2(mouse.0, mouse.1)));
        let show_floating_layers = layers_open && layers_floating && !preview && !focus_mode;
        if !is_mouse_button_down(MouseButton::Left)
            || !show_floating_layers
            || desktop_menu.is_some()
        {
            layers_move = None;
        }
        if !is_mouse_button_down(MouseButton::Left)
            || !show_floating_layers
            || desktop_menu.is_some()
        {
            layers_resize = false;
        }
        let layers_handle = Rect::new(
            layers_position.x + layers_width - 16.0,
            layers_position.y + 98.0,
            16.0,
            16.0,
        );
        if show_floating_layers
            && panel_owner == Some(2)
            && desktop_menu.is_none()
            && layers_handle.contains(vec2(mouse.0, mouse.1))
            && is_mouse_button_pressed(MouseButton::Left)
        {
            layers_resize = true;
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
        }
        if layers_resize {
            let max_width = (panel_x - layers_position.x).clamp(402.0, 640.0);
            layers_width = (mouse.0 - layers_position.x).clamp(402.0, max_width);
        }
        if show_floating_layers {
            let header = Rect::new(
                layers_position.x,
                layers_position.y,
                layers_width - 172.0,
                28.0,
            );
            if desktop_menu.is_none()
                && panel_owner == Some(2)
                && header.contains(vec2(mouse.0, mouse.1))
                && is_mouse_button_pressed(MouseButton::Left)
            {
                layers_move = Some(layers_position - vec2(mouse.0, mouse.1));
                doc.end_stroke();
                brush_active = false;
                last_brush = None;
            }
            if let Some(offset) = layers_move {
                layers_position = vec2(mouse.0, mouse.1) + offset;
            }
            layers_position.x = layers_position
                .x
                .clamp(left, (panel_x - layers_width).max(left));
            layers_position.y = layers_position
                .y
                .clamp(top, (screen_height() - 164.0).max(top));
        }
        let layers_blocks_canvas = show_floating_layers
            && (layers_move.is_some()
                || Rect::new(layers_position.x, layers_position.y, layers_width, 114.0)
                    .contains(vec2(mouse.0, mouse.1)));
        let navigator_blocks_canvas = undock_pending.is_some()
            || layers_resize
            || palette_resize
            || navigator_resize
            || docking_panel.is_some()
            || palette_blocks_canvas
            || layers_blocks_canvas
            || show_navigator
                && navigator_floating
                && (navigator_move.is_some()
                    || Rect::new(nav.x - 5.0, nav.y - 24.0, nav.w + 10.0, nav.h + 42.0)
                        .contains(vec2(mouse.0, mouse.1)));
        let height = (screen_height() - top - 50.0).max(0.0);
        let fit_size = (width.min(height) / f32::from(doc.edge())).max(0.001);
        if (size - last_fit_size).abs() < 0.00001 {
            size = fit_size;
        } else {
            size = size.max(fit_size);
        }
        last_fit_size = fit_size;
        let cols = visible_tiles(width, size, doc.edge());
        let rows = visible_tiles(height, size, doc.edge());
        let canvas = Rect::new(left, top, cols as f32 * size, rows as f32 * size);
        let inside = canvas.contains(vec2(mouse.0, mouse.1)) && !navigator_blocks_canvas;
        let pan_button = if tool == 13 && !is_mouse_button_down(MouseButton::Middle) {
            MouseButton::Left
        } else {
            MouseButton::Middle
        };
        if !is_mouse_button_down(pan_button) || preview || desktop_menu.is_some() {
            pan_start = None;
        }
        if inside
            && !preview
            && !ctrl
            && desktop_menu.is_none()
            && is_mouse_button_pressed(pan_button)
        {
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
            pan_start = Some((mouse, origin));
        }
        if let Some((start, initial)) = pan_start {
            origin.0 = initial.0 - ((mouse.0 - start.0) / size).round() as i32;
            origin.1 = initial.1 - ((mouse.1 - start.1) / size).round() as i32;
        }
        if inside && pan_start.is_none() {
            let wheel = mouse_wheel().1;
            let wheel = if !preview
                && tool == 14
                && desktop_menu.is_none()
                && !graphics.placing
                && !graphics.editing
            {
                if is_mouse_button_pressed(MouseButton::Left) {
                    1.0
                } else if is_mouse_button_pressed(MouseButton::Right) {
                    -1.0
                } else {
                    wheel
                }
            } else {
                wheel
            };
            if wheel != 0.0 {
                let next = (size * if wheel > 0.0 { 2.0 } else { 0.5 }).clamp(fit_size, 64.0);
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
        let cols = visible_tiles(width, size, doc.edge());
        let rows = visible_tiles(height, size, doc.edge());
        if show_navigator
            && desktop_menu.is_none()
            && nav.w > 0.0
            && !navigator_resize
            && !inspector_resize
        {
            if is_mouse_button_pressed(MouseButton::Left) {
                navigator_drag = nav.contains(vec2(mouse.0, mouse.1))
                    && if navigator_floating {
                        panel_owner == Some(0)
                    } else {
                        panel_owner.is_none()
                    };
            }
            if navigator_drag && is_mouse_button_down(MouseButton::Left) {
                let edge = f32::from(doc.edge());
                origin.0 = (((mouse.0 - nav.x) / nav.w) * edge) as i32 - cols / 2;
                origin.1 = (((mouse.1 - nav.y) / nav.h) * edge) as i32 - rows / 2;
            } else {
                navigator_drag = false;
            }
        } else {
            navigator_drag = false;
        }
        origin.0 = origin.0.clamp(0, (i32::from(doc.edge()) - cols).max(0));
        origin.1 = origin.1.clamp(0, (i32::from(doc.edge()) - rows).max(0));
        let canvas = Rect::new(left, top, cols as f32 * size, rows as f32 * size);
        clear_background(Color::new(0.015, 0.023, 0.025, 1.0));
        draw_rectangle(0.0, 0.0, screen_width(), 46.0, PANEL);
        draw_rectangle(0.0, 46.0, screen_width(), 30.0, PANEL);
        draw_rectangle(0.0, 78.0, screen_width(), 40.0, CHROME);
        draw_line(0.0, 118.0, screen_width(), 118.0, 1.0, EDGE);
        draw_rectangle(0.0, 120.0, left - 6.0, screen_height() - 170.0, PANEL);
        draw_rectangle_lines(0.0, 120.0, left - 6.0, screen_height() - 170.0, 1.0, EDGE);
        draw_panel_header(
            &headings,
            "TOOLS",
            Rect::new(0.0, 120.0, left - 6.0, 28.0),
            0.0,
        );
        draw_rectangle(left, 150.0, width, 28.0, CHROME);
        draw_line(left, 178.0, left + width, 178.0, 1.0, EDGE);
        let tab_name = native_source
            .as_ref()
            .or(legacy_source.as_ref())
            .and_then(|p| p.file_name())
            .map_or_else(|| "Untitled arena".into(), |n| n.to_string_lossy());
        if get_time() >= tab_refresh {
            let revision = doc.content_revision();
            if tab_refresh == 0.0 || checked_content_revision != revision {
                map_dirty = doc.encode_native() != saved_map;
                checked_content_revision = revision;
            }
            if tab_refresh == 0.0 {
                cached_tileset_dirty = None;
            }
            let tileset_dirty = *cached_tileset_dirty.get_or_insert_with(|| {
                extension
                    .as_ref()
                    .map(tileset::Extension::encode)
                    .transpose()
                    != saved_assets.tileset
            });
            tab_dirty =
                map_dirty || tileset_dirty || graphics.arena_payload() != saved_assets.graphics;
            tab_refresh = get_time() + 0.25;
        }
        let tab_name = tab_name.into_owned();
        let tab_width = (width / 2.0 - 4.0).clamp(70.0, 160.0).min(width);
        let can_close_tab = !preview && width >= 148.0;
        let name_width = if can_close_tab {
            tab_width - 28.0
        } else {
            tab_width
        };
        let total_tabs = previous_doc.len() + 1;
        active_tab = active_tab.min(total_tabs - 1);
        let slots = if width < 32.0 {
            0
        } else {
            (((width - 64.0) / (tab_width + 4.0)).floor() as usize).max(1)
        };
        tab_offset = tab_offset.min(total_tabs.saturating_sub(slots));
        let mut active_close_clicked = false;
        let mut other_tab_clicked = None;
        let mut secondary_close_clicked = None;
        let mut reorder_target = None;
        for slot in tab_offset..(tab_offset + slots).min(total_tabs) {
            let active = slot == active_tab;
            let index = if slot > active_tab { slot - 1 } else { slot };
            let (name, dirty) = if active {
                (tab_name.clone(), tab_dirty)
            } else {
                let (other, _, _, _, dirty) = &previous_doc[index];
                let name = other
                    .11
                    .as_ref()
                    .or(other.10.as_ref())
                    .and_then(|p| p.file_name())
                    .map_or_else(|| "Untitled arena".into(), |n| n.to_string_lossy());
                (name.into_owned(), *dirty)
            };
            let name = fit_tab_name(&name, dirty, (name_width - 8.0).max(0.0), |s| {
                measure_text(s, None, 14, 1.0).width
            });
            let x = left + (slot - tab_offset) as f32 * (tab_width + 4.0);
            if panel_button(
                x,
                150.0,
                name_width,
                &name,
                active,
                !preview && desktop_menu.is_none(),
            ) {
                tab_drag = Some((slot, mouse.0));
            }
            if can_close_tab
                && panel_button(
                    x + name_width,
                    150.0,
                    28.0,
                    "X",
                    false,
                    desktop_menu.is_none(),
                )
            {
                if active {
                    active_close_clicked = true;
                } else {
                    secondary_close_clicked = Some(index);
                }
            }
            if Rect::new(x, 150.0, tab_width, 28.0).contains(vec2(mouse.0, mouse.1)) {
                reorder_target = Some(slot);
            }
        }
        if is_mouse_button_released(MouseButton::Left) {
            if let Some((from, start)) = tab_drag.take() {
                if let Some(to) = reorder_target {
                    if from < total_tabs && (mouse.0 - start).abs() >= 8.0 && from != to {
                        if from == active_tab {
                            active_tab = to;
                        } else {
                            let index = if from > active_tab { from - 1 } else { from };
                            let entry = previous_doc.remove(index);
                            if from < active_tab {
                                active_tab -= 1;
                            }
                            if to <= active_tab {
                                previous_doc.insert(to, entry);
                                active_tab += 1;
                            } else {
                                previous_doc.insert(to - 1, entry);
                            }
                        }
                    } else if from == to && from != active_tab && from < total_tabs {
                        other_tab_clicked = Some(if from > active_tab { from - 1 } else { from });
                    }
                }
            }
        }
        if total_tabs > slots && width >= tab_width + 64.0 {
            if panel_button(
                left + width - 60.0,
                150.0,
                28.0,
                "<",
                false,
                desktop_menu.is_none(),
            ) {
                tab_offset = tab_offset.saturating_sub(1);
            }
            if panel_button(
                left + width - 30.0,
                150.0,
                28.0,
                ">",
                false,
                desktop_menu.is_none(),
            ) {
                tab_offset = (tab_offset + 1).min(total_tabs.saturating_sub(slots));
            }
        }
        let title = "SUBSPACE ETERNAL   /   MAP ENGINEERING";
        if !headings.draw(
            title,
            Rect::new(16.0, 0.0, (screen_width() - 282.0).max(0.0), 46.0),
            heading_font::HeadingTone::Green,
        ) {
            label(font.as_ref(), title, 16.0, 30.0, 22);
        }
        let mut selection_offset: Option<(i32, i32)> = None;
        macro_rules! draw_map_tiles {
            () => {{
                let tile_ticks = extension
                    .as_ref()
                    .filter(|atlas| !atlas.animations.is_empty())
                    .map(|_| ((get_time() - animation_start) * 100.0) as u64);
                // Empty cells still need drawing when an editing overlay is active.
                // Only choose sparse iteration when it visits substantially fewer
                // cells than the viewport, even before clipping to the view.
                let sparse = size < 16.0
                    && selection_offset.is_none()
                    && wand_selection.is_none()
                    && !polygon_closed
                    && anchor.is_none()
                    && selection_start.is_none()
                    && doc.occupied_positions().size_hint().0 < (rows * cols) as usize / 2
                    && extension
                        .as_ref()
                        .is_none_or(|atlas| !atlas.collision_masks.contains_key(&0));
                let occupied = if sparse {
                    sparse_canvas.positions(&doc)
                } else {
                    &[]
                };
                let visible = occupied.iter().copied().filter(|&(x, y)| {
                    let x = i32::from(x) - origin.0;
                    let y = i32::from(y) - origin.1;
                    x >= 0 && x < cols && y >= 0 && y < rows
                });
                let dense_rows = if sparse { 0 } else { rows };
                let dense = (0..dense_rows).flat_map(|y| {
                    (0..cols).map(move |x| ((origin.0 + x) as u16, (origin.1 + y) as u16))
                });
                let mask = selection::geometry(
                    selected_area,
                    if polygon_closed { &polygon } else { &[] },
                    wand_selection.as_ref(),
                );
                for p in visible.chain(dense) {
                    let sx = left + (i32::from(p.0) - origin.0) as f32 * size;
                    let sy = top + (i32::from(p.1) - origin.1) as f32 * size;

                    let rect = Rect::new(sx, sy, size, size);
                    // The editable layer is independent of visibility. Collision
                    // is a diagnostic overlay, not an extra artwork layer.
                    let tile_id = |tile_layer| {
                        if tile_layer == layer {
                            if let (Some(mask), Some((dx, dy))) = (&mask, selection_offset) {
                                if let Some(source) = selection::translate(p, (-dx, -dy))
                                    .filter(|&source| mask.contains(source))
                                {
                                    let moved = tools::layer_value(&doc, tile_layer, source);
                                    if moved != 0 {
                                        return moved;
                                    }
                                }
                                if mask.contains(p) {
                                    return 0;
                                }
                            }
                        }
                        tools::layer_value(&doc, tile_layer, p)
                    };
                    let ids = [tile_id(0), tile_id(1), tile_id(2)];
                    let mut draw_ids = [(0, 0, 0u16); 3];
                    let mut draw_count = 0;
                    for (i, id) in ids.into_iter().enumerate() {
                        if id != 0
                            && if composite_layers {
                                visible_layers[i]
                            } else {
                                i == 0 || i == usize::from(layer)
                            }
                        {
                            let order = extension
                                .as_ref()
                                .and_then(|a| a.properties.get(&id))
                                .map_or(0, |p| p.order);
                            let priority = match order {
                                1 => 0,
                                2 => 2,
                                _ => 1,
                            };
                            draw_ids[draw_count] = (priority, i, id);
                            draw_count += 1;
                        }
                    }
                    draw_ids[..draw_count].sort_unstable();
                    for &(_, _, id) in &draw_ids[..draw_count] {
                        if !visual_tile(
                            &tex,
                            extension.as_ref(),
                            extension_tex.as_ref(),
                            id,
                            rect,
                            tile_ticks,
                        ) {
                            draw_rectangle(sx, sy, size, size, Color::new(0.1, 0.5, 0.5, 0.75));
                            if size >= 16.0 {
                                draw_text(id.to_string(), sx, sy + size - 2.0, 10.0, WHITE);
                            }
                        }
                    }
                    if visible_layers[3] || layer == 3 {
                        let collision_id = tile_id(3);
                        if collision_id != 0 {
                            draw_rectangle(sx, sy, size, size, Color::new(1.0, 0.2, 0.1, 0.35));
                        }
                        if let Some(atlas) = &extension {
                            for id in ids {
                                if let Some(mask) = atlas.collision_masks.get(&id) {
                                    let step = size / 16.0;
                                    for (yy, &row) in mask.0.iter().enumerate() {
                                        for (xx, length) in mask_row_spans(row) {
                                            draw_rectangle(
                                                sx + xx as f32 * step,
                                                sy + yy as f32 * step,
                                                length as f32 * step,
                                                step,
                                                Color::new(1.0, 0.1, 0.05, 0.35),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if polygon_closed || wand_selection.is_some() {
                        let (dx, dy) = selection_offset.unwrap_or_default();
                        if selection::translate(p, (-dx, -dy)).is_some_and(|source| {
                            mask.as_ref().is_some_and(|mask| mask.contains(source))
                        }) {
                            draw_rectangle(sx, sy, size, size, Color::new(0.0, 1.0, 0.85, 0.18));
                        }
                    }
                    if anchor == Some(p) || selection_start == Some(p) {
                        draw_rectangle_lines(sx, sy, size, size, 2.0, TEAL);
                    }
                    if grid && size >= 16.0 {
                        draw_rectangle_lines(sx, sy, size, size, 0.5, PANEL);
                    }
                }
            }};
        }
        // Modal command menus consume the entire frame, so a menu click
        // cannot also paint the canvas or activate a panel underneath.
        let menu_names = ["File", "Edit", "View", "Layer", "Tools", "Window", "Help"];
        let menu_width = desktop_menu_width(screen_width());
        let menu_font = short_font.as_ref().filter(|_| menu_width >= 104.0);
        let mut menu_clicked = false;
        for (i, name) in menu_names.iter().enumerate() {
            let bounds = Rect::new(8.0 + i as f32 * (menu_width + 4.0), 47.0, menu_width, 28.0);
            let hover = bounds.contains(pointer);
            let active = desktop_menu == Some(i);
            if active || hover {
                let fill = if active {
                    Color::new(0.10, 0.21, 0.13, 1.0)
                } else {
                    CHROME
                };
                draw_rectangle(bounds.x, bounds.y, bounds.w, bounds.h, fill);
                draw_rectangle_lines(bounds.x, bounds.y, bounds.w, bounds.h, 1.0, EDGE);
            }
            let ink = if active { GREEN } else { INK };
            if !menu_font.is_some_and(|f| f.draw_centered(name, bounds, u16::from(active))) {
                let font_size = 16;
                let text_width = measure_text(name, None, font_size, 1.0).width;
                draw_text(
                    name,
                    bounds.x + (bounds.w - text_width) * 0.5,
                    bounds.y + 19.0,
                    f32::from(font_size),
                    ink,
                );
            }
            if hover && is_mouse_button_pressed(MouseButton::Left) {
                desktop_menu = if active { None } else { Some(i) };
                tab_drag = None;
                menu_clicked = true;
                doc.end_stroke();
                brush_active = false;
                last_brush = None;
            }
        }
        let toolbar_scale =
            ((screen_width() - 8.0) / (1274.0 - graphics_toolbar_space)).clamp(0.3, 1.0);
        let toolbar_button =
            |x, w, label, active| button(x * toolbar_scale, 86.0, w * toolbar_scale, label, active);
        const CANVAS_SIZE_MENU: usize = 7;
        let canvas_size_x = 78.0 * toolbar_scale;
        if toolbar_button(
            78.0,
            110.0,
            "Canvas",
            desktop_menu == Some(CANVAS_SIZE_MENU),
        ) && !preview
        {
            desktop_menu = if desktop_menu == Some(CANVAS_SIZE_MENU) {
                None
            } else {
                Some(CANVAS_SIZE_MENU)
            };
            tab_drag = None;
            menu_clicked = true;
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
        }
        if let Some(menu) = desktop_menu {
            // Draw the map and palette without running any underlying input handlers.
            draw_map_tiles!();
            if grid_assist && !preview && doc.edge() == 1024 {
                draw_grid_assist(canvas, origin, size);
            }
            draw_rectangle_lines(canvas.x, canvas.y, canvas.w, canvas.h, 1.0, EDGE);
            draw_rectangle(panel_x, top, panel_width, height, PANEL);
            if show_inspector && (preview || (palette_open && !palette_floating)) {
                draw_panel_header(
                    &headings,
                    "TILESET / PALETTE",
                    Rect::new(panel_x, top - 28.0, panel_width, 28.0),
                    0.0,
                );
                for n in 1..=190u16 {
                    let i = n - 1;
                    let x = panel_x + 8.0 + f32::from(i % 19) * 18.0;
                    let y = top + 32.0 + f32::from(i / 19) * 18.0;
                    tile(&tex, n as u8, x, y, 17.0);
                    if selected == n as u8 {
                        draw_rectangle_lines(x, y, 17.0, 17.0, 2.0, GREEN);
                    }
                }
            }
            let entries: &[&str] = match menu {
                0 => &[
                    "Save / Save As / Convert",
                    "Close other map",
                    "Close current map",
                    "Exit editor",
                    "Open map...",
                ],
                1 => &["Undo", "Redo"],
                2 => &[
                    "Toggle grid",
                    "Zoom in",
                    "Zoom out",
                    "Navigator",
                    "Larger Navigator",
                    "Smaller Navigator",
                    "Toggle inspector",
                    "Toggle focus mode",
                    "Float / dock Navigator",
                    "Reset workspace layout",
                    "Float / dock Layers",
                    "Float / dock Tileset",
                    "Show sectors",
                ],
                3 => &[
                    "Legacy",
                    "Art",
                    "Sectors",
                    "Collision",
                    "Secondary artwork",
                    "Show secondary artwork",
                ],
                4 => &TOOL_NAMES,
                5 => &[
                    "Navigator",
                    "Tileset palette",
                    "Layers",
                    "Inspector",
                    "Import extended graphics...",
                    "Tileset art",
                    "Eternal Objects",
                    "Graphics preview",
                    "Place selected graphic",
                    "Edit graphic placements",
                    "Save EGFX...",
                ],
                CANVAS_SIZE_MENU => &["1024 x 1024", "512x512 grid assist", "Snap to grid"],
                _ => &["Keyboard shortcuts", "Font status"],
            };
            let menu_x = 8.0 + menu as f32 * (menu_width + 4.0);
            let (mx, dropdown_width, menu_y) = if menu == CANVAS_SIZE_MENU {
                (canvas_size_x, 430.0, 115.0)
            } else {
                let (x, width) = desktop_dropdown(screen_width(), menu_x);
                (x, width, 77.0)
            };
            let dropdown_font = short_font.as_ref().filter(|_| dropdown_width >= 400.0);
            let canvas_menu = menu == CANVAS_SIZE_MENU;
            let menu_height = if canvas_menu {
                40.0
            } else {
                entries.len() as f32 * 32.0 + 8.0
            };
            draw_rectangle(mx, menu_y, dropdown_width, menu_height, PANEL);
            for (i, entry) in entries.iter().enumerate() {
                let checked = match (menu, i) {
                    (CANVAS_SIZE_MENU, 0) => doc.edge() == 1024,
                    (CANVAS_SIZE_MENU, 1) => grid_assist,
                    (CANVAS_SIZE_MENU, 2) => snap_placements,
                    (2, 12) => sectors_visible,
                    (3, 2) => tool == 10,
                    (3, 5) => visible_layers[2],
                    (5, 0) => navigator_open,
                    (5, 1) => palette_open,
                    (5, 2) => layers_open,
                    (5, 3) => inspector_open,
                    _ => false,
                };
                let (x, y, w) = if canvas_menu {
                    let (offset, width) = [(4.0, 166.0), (170.0, 144.0), (314.0, 112.0)][i];
                    (mx + offset, menu_y + 4.0, width)
                } else {
                    (
                        mx + 4.0,
                        menu_y + 4.0 + i as f32 * 32.0,
                        dropdown_width - 8.0,
                    )
                };
                if styled_button(x, y, w, entry, checked, true, dropdown_font) {
                    match (menu, i) {
                        (0, 0) if can_save && !preview => {
                            graphics.cancel_tools();
                            file_menu_open = true;
                        }
                        (0, 1) if !preview && !previous_doc.is_empty() => {
                            secondary_index = 0;
                            close_secondary = true;
                        }
                        (0, 2) if !preview => {
                            close_active = true;
                        }
                        (0, 3) => {
                            exit_requested = true;
                        }
                        (0, 4) if !preview => {
                            open_request = true;
                        }
                        (1, 0) if !preview => {
                            if (tool == MOVE_TOOL
                                && selected_area.is_none()
                                && wand_selection.is_none()
                                && !polygon_closed)
                                || graphics.history_active(doc.content_revision())
                            {
                                graphics.undo();
                            } else {
                                doc.undo();
                            }
                        }
                        (1, 1) if !preview => {
                            if (tool == MOVE_TOOL
                                && selected_area.is_none()
                                && wand_selection.is_none()
                                && !polygon_closed)
                                || graphics.history_active(doc.content_revision())
                            {
                                graphics.redo();
                            } else {
                                doc.redo();
                            }
                        }
                        (2, 0) => grid = !grid,
                        (2, 1) => size = (size * 2.0).min(64.0),
                        (2, 2) => size = (size * 0.5).max(fit_size),
                        (2, 3) => {
                            navigator_open = !navigator_open;
                            navigator_texture = None;
                        }
                        (2, 4) => navigator_width = (navigator_width + 40.0).min(360.0),
                        (2, 5) => navigator_width = (navigator_width - 40.0).max(120.0),
                        (2, 6) => inspector_open = !inspector_open,
                        (2, 7) => focus_mode = !focus_mode,
                        (2, 8) => {
                            navigator_floating = !navigator_floating;
                            navigator_open = true;
                            focus_mode = false;
                        }
                        (2, 9) => {
                            navigator_open = true;
                            navigator_width = 200.0;
                            navigator_floating = false;
                            layers_floating = false;
                            palette_floating = false;
                            palette_pitch = 20.0;
                            palette_open = true;
                            layers_open = true;
                            layers_width = 402.0;
                            panel_order = [0, 1, 2];
                            palette_position = vec2(150.0, 360.0);
                            layers_position = vec2(150.0, 240.0);
                            navigator_position = vec2(180.0, 230.0);
                            inspector_width = 414.0;
                            inspector_open = true;
                            focus_mode = false;
                        }
                        (2, 10) => {
                            layers_floating = !layers_floating;
                            layers_open = true;
                            focus_mode = false;
                            inspector_open = true;
                        }
                        (2, 11) => {
                            palette_floating = !palette_floating;
                            palette_open = true;
                            inspector_open = true;
                            focus_mode = false;
                        }
                        (2, 12) => sectors_visible = !sectors_visible,
                        (3, 2) if !preview => {
                            tool = 10;
                            anchor = None;
                            selection_start = None;
                        }
                        (3, 5) if !preview => visible_layers[2] = !visible_layers[2],
                        (3, n) if !preview => {
                            layer = if n == 4 { 2 } else { n as u8 };
                            if tool == 10 {
                                tool = 0;
                            }
                            anchor = None;
                        }
                        (4, n) if !preview => {
                            tool = n as u8;
                            anchor = None;
                            selection_start = None;
                        }
                        (5, 0) => {
                            navigator_open = !navigator_open;
                            focus_mode = false;
                        }
                        (5, 1) => {
                            palette_open = !palette_open;
                            focus_mode = false;
                            if palette_open && !palette_floating {
                                inspector_open = true;
                            }
                        }
                        (5, 2) => {
                            layers_open = !layers_open;
                            focus_mode = false;
                            if layers_open && !layers_floating {
                                inspector_open = true;
                            }
                        }
                        (5, 3) => {
                            inspector_open = !inspector_open;
                            focus_mode = false;
                        }
                        (5, 4) if !preview => {
                            graphics.browse(&asset_root, false, !show_graphics_dock, &mut status);
                        }
                        (5, 5) if !preview && can_save => {
                            graphics.cancel_tools();
                            tileset_workspace = true;
                        }
                        (5, 6) if !preview && can_save => {
                            graphics.cancel_tools();
                            object_placing = false;
                            object_workspace = true;
                        }
                        (5, 7) if !preview => graphics.open_preview(),
                        (5, 8) if !preview && can_save => graphics.start_placement(&mut status),
                        (5, 9) if !preview => graphics.start_editing(),
                        (5, 10) if !preview => {
                            graphics.browse(&asset_root, true, false, &mut status)
                        }
                        (6, 0) => {
                            status =
                                "Ctrl+S save | Ctrl+Z undo | Ctrl+Y redo | Ctrl+R rotate clipboard"
                                    .into();
                        }
                        (6, 1) => status.clone_from(&font_status),
                        (CANVAS_SIZE_MENU, 1) => grid_assist = !grid_assist,
                        (CANVAS_SIZE_MENU, 2) => {
                            snap_placements = !snap_placements;
                            status = if snap_placements {
                                "Graphics snap to tile grid"
                            } else {
                                "Graphics use pixel positioning"
                            }
                            .into();
                        }
                        (CANVAS_SIZE_MENU, 0) if !preview => {
                            let edge = 1024;
                            if edge != doc.edge() {
                                let result = if graphics.has_placements() {
                                    Err("Resize would affect extended graphics placements")
                                } else {
                                    doc.resize(edge)
                                };
                                status = match result {
                                    Ok(()) => {
                                        anchor = None;
                                        pan_start = None;
                                        navigator_texture = None;
                                        selection_start = None;
                                        selected_area = None;
                                        selection_grab = None;
                                        polygon.clear();
                                        polygon_closed = false;
                                        lasso_drag = false;
                                        wand_selection = None;
                                        object_placing = false;
                                        graphics.cancel_tools();
                                        tab_refresh = 0.0;
                                        format!("Canvas resized to {edge} x {edge}; resize clears history")
                                    }
                                    Err(error) => error.into(),
                                };
                            }
                        }
                        _ => {}
                    }
                    desktop_menu = None;
                }
            }
            let menu_rect = Rect::new(mx, menu_y, dropdown_width, menu_height);
            draw_canvas_size(doc.edge());
            if is_key_pressed(KeyCode::Escape)
                || (!menu_clicked
                    && is_mouse_button_pressed(MouseButton::Left)
                    && !menu_rect.contains(vec2(mouse.0, mouse.1)))
            {
                desktop_menu = None;
            }
            next_frame().await;
            continue;
        }
        if menu_clicked {
            next_frame().await;
            continue;
        }
        if !switch_after_close && (active_close_clicked || secondary_close_clicked.is_some()) {
            close_active = active_close_clicked;
            close_secondary = secondary_close_clicked.is_some();
            if let Some(index) = secondary_close_clicked {
                secondary_index = index;
            }
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
            next_frame().await;
            continue;
        }
        if !preview
            && can_save
            && button(
                (screen_width() - 250.0).max(500.0),
                12.0,
                150.0,
                "Eternal Objects",
                object_placing,
            )
        {
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
            graphics.cancel_tools();
            object_placing = false;
            object_workspace = true;
            next_frame().await;
            continue;
        }
        if object_placing && is_key_pressed(KeyCode::Escape) {
            object_placing = false;
            status = "Object placement stopped".into();
        }
        let clicked = is_mouse_button_pressed(MouseButton::Left) && !inspector_resize;
        let mut workspace_changed = false;
        if toolbar_button(8.0, 65.0, "New", false) && !preview {
            workspace_changed = true;
            let dirty = doc.encode_native() != saved_map
                || AssetSnapshot::capture(extension.as_ref(), &graphics) != saved_assets;
            previous_doc.insert(
                active_tab.min(previous_doc.len()),
                (
                    (
                        doc,
                        tex.clone(),
                        can_save,
                        asset_root.clone(),
                        std::mem::take(&mut graphics),
                        extension.take(),
                        extension_tex.take(),
                        loaded_path.take(),
                        extension_override.take(),
                        std::mem::take(&mut tileset_history),
                        legacy_source.take(),
                        native_source.take(),
                    ),
                    std::mem::take(&mut saved_map),
                    std::mem::replace(
                        &mut saved_assets,
                        AssetSnapshot::capture(None, &graphics_browser::Browser::default()),
                    ),
                    (origin, size),
                    dirty,
                ),
            );
            active_tab = previous_doc.len();
            tab_offset = active_tab;
            asset_root = output_root.clone();
            doc = Document::default();
            saved_map = doc.encode_native();
            tab_refresh = 0.0;
            tex = texture(&[]);
            can_save = true;
            origin = (0, 0);
            size = 16.0;
            anchor = None;
        }
        if (toolbar_button(193.0, 100.0, "Other map", false)
            || other_tab_clicked.is_some()
            || switch_after_close)
            && !preview
            && !previous_doc.is_empty()
        {
            let index = other_tab_clicked.unwrap_or(0).min(previous_doc.len() - 1);
            let next_tab = if index < active_tab { index } else { index + 1 };
            let dirty = doc.encode_native() != saved_map
                || AssetSnapshot::capture(extension.as_ref(), &graphics) != saved_assets;
            let (other, map, assets, view, _) = previous_doc.remove(index);
            workspace_changed = true;
            let (
                other_doc,
                other_tex,
                other_save,
                other_root,
                other_graphics,
                other_extension,
                other_extension_tex,
                other_loaded_path,
                other_override,
                other_tileset_history,
                other_legacy_source,
                other_native_source,
            ) = other;
            let old = (
                (
                    std::mem::replace(&mut doc, other_doc),
                    std::mem::replace(&mut tex, other_tex),
                    std::mem::replace(&mut can_save, other_save),
                    std::mem::replace(&mut asset_root, other_root),
                    std::mem::replace(&mut graphics, other_graphics),
                    std::mem::replace(&mut extension, other_extension),
                    std::mem::replace(&mut extension_tex, other_extension_tex),
                    std::mem::replace(&mut loaded_path, other_loaded_path),
                    std::mem::replace(&mut extension_override, other_override),
                    std::mem::replace(&mut tileset_history, other_tileset_history),
                    std::mem::replace(&mut legacy_source, other_legacy_source),
                    std::mem::replace(&mut native_source, other_native_source),
                ),
                std::mem::replace(&mut saved_map, map),
                std::mem::replace(&mut saved_assets, assets),
                (
                    std::mem::replace(&mut origin, view.0),
                    std::mem::replace(&mut size, view.1),
                ),
                dirty,
            );
            anchor = None;
            tab_refresh = 0.0;
            if switch_after_close {
                active_tab = if next_tab > active_tab {
                    next_tab - 1
                } else {
                    next_tab
                };
                switch_after_close = false;
                status = "Map closed".into();
            } else {
                let old_index = if active_tab > next_tab {
                    active_tab - 1
                } else {
                    active_tab
                };
                previous_doc.insert(old_index, old);
                active_tab = next_tab;
            }
        }
        if toolbar_button(298.0, 100.0, "Generate", preview) && can_save {
            preview = true;
            generated = None;
            refinement_original = None;
            anchor = None;
        }
        if toolbar_button(403.0, 65.0, "Grid", grid) {
            grid = !grid;
        }
        if toolbar_button(473.0, 65.0, "Undo", false) && !preview {
            if (tool == MOVE_TOOL
                && selected_area.is_none()
                && wand_selection.is_none()
                && !polygon_closed)
                || graphics.history_active(doc.content_revision())
            {
                graphics.undo();
            } else {
                doc.undo();
            }
        }
        if toolbar_button(543.0, 65.0, "Redo", false) && !preview {
            if (tool == MOVE_TOOL
                && selected_area.is_none()
                && wand_selection.is_none()
                && !polygon_closed)
                || graphics.history_active(doc.content_revision())
            {
                graphics.redo();
            } else {
                doc.redo();
            }
        }
        if toolbar_button(613.0, 115.0, "Properties", false) && !preview && can_save {
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
            metadata_objects = doc.metadata().objects.join(", ");
            metadata_draft = Some(doc.metadata().clone());
            metadata_field = 0;
            status = "Edit map properties; Enter applies".into();
            next_frame().await;
            continue;
        }
        if toolbar_button(1029.0 - graphics_toolbar_space, 110.0, "Tileset art", false)
            && !preview
            && can_save
        {
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
            graphics.cancel_tools();
            tileset_workspace = true;
            next_frame().await;
            continue;
        }
        if toolbar_button(
            886.0 - graphics_toolbar_space,
            138.0,
            "Tile properties",
            false,
        ) && !preview
            && can_save
        {
            let id = if layer == 0 {
                u16::from(selected)
            } else {
                native_id
            };
            if (1..=190).contains(&id)
                || extension
                    .as_ref()
                    .is_some_and(|atlas| atlas.rect(id).is_some())
            {
                doc.end_stroke();
                brush_active = false;
                last_brush = None;
                graphics.cancel_tools();
                tile_properties_id = id;
                tile_properties_draft = extension
                    .as_ref()
                    .and_then(|atlas| atlas.properties.get(&id))
                    .copied()
                    .unwrap_or_default();
                tile_properties_open = true;
                next_frame().await;
                continue;
            } else {
                status = "Select an ordinary or extended artwork tile first".into();
            }
        }
        let mut hovered_tool = None;
        let pitch = ((screen_height() - top - 60.0) / TOOL_RAIL.len() as f32).clamp(20.0, 32.0);
        for (row, i) in TOOL_RAIL.into_iter().enumerate() {
            let y = top + row as f32 * pitch + if row >= 5 { 6.0 } else { 0.0 };
            if row == 5 {
                draw_line(tool_x, y - 3.0, tool_x + tool_width, y - 3.0, 1.0, EDGE);
            }
            let height = pitch.min(28.0) - 1.0;
            if Rect::new(tool_x, y, tool_width, height).contains(pointer) {
                hovered_tool = Some(TOOL_NAMES[i]);
            }
            if tool_button(
                tool_x,
                y,
                tool_width,
                height,
                i,
                tool == i as u8,
                short_font.as_ref(),
            ) && !preview
            {
                tool = i as u8;
                anchor = None;
                selection_start = None;
                lasso_drag = false;
            }
        }
        if !preview {
            draw_rectangle(left, 120.0, context_width, 28.0, CHROME);
            draw_line(left, 148.0, screen_width(), 148.0, 1.0, EDGE);
            let name = TOOL_NAMES[usize::from(tool)];
            if !short_font.as_ref().is_some_and(|f| {
                f.draw(
                    name,
                    Rect::new(left + 8.0, 126.0, (context_width - 16.0).min(116.0), 16.0),
                    0,
                )
            }) {
                draw_status_text(
                    name,
                    Rect::new(left + 8.0, 125.0, (context_width - 16.0).min(116.0), 20.0),
                    INK,
                );
            }
            if matches!(tool, 0 | 4 | 16 | 17) {
                let pos = context_control_position(left, top, context_width, false);
                let (bx, by) = (pos.x, pos.y);
                if styled_button(bx, by, 28.0, "-", false, true, short_font.as_ref()) {
                    brush_radius = brush_radius.saturating_sub(1);
                }
                if styled_button(bx + 32.0, by, 28.0, "+", false, true, short_font.as_ref()) {
                    brush_radius = (brush_radius + 1).min(7);
                }
                let brush_label = format!("Brush: {}", brush_radius * 2 + 1);
                let rect = if context_width >= 300.0 {
                    Rect::new(bx + 68.0, by + 4.0, 92.0, 20.0)
                } else {
                    Rect::new(bx, by + 30.0, 108.0, 20.0)
                };
                if !short_font
                    .as_ref()
                    .is_some_and(|f| f.draw(&brush_label, rect, 0))
                {
                    draw_status_text(&brush_label, rect, INK);
                }
            }
            if tool <= 8 && tool != 5 {
                let name = ["Sym: off", "Sym: H", "Sym: V", "Sym: HV"][usize::from(symmetry)];
                let pos = context_control_position(left, top, context_width, true);
                if styled_button(
                    pos.x,
                    pos.y,
                    108.0,
                    name,
                    symmetry != 0,
                    true,
                    short_font.as_ref(),
                ) {
                    symmetry = (symmetry + 1) % 4;
                }
            }
        }
        draw_rectangle(panel_x, top, panel_width, height, PANEL);
        draw_rectangle_lines(panel_x, top, panel_width, height, 1.0, EDGE);
        macro_rules! draw_tileset_palette {
            ($x:expr, $y:expr, $floating:expr, $input:expr) => {{
                let panel_x = $x;
                let top = $y;
                let pitch = if $floating { palette_pitch } else { 18.0 };
                let extra = if $floating {
                    10.0 * (pitch - 20.0)
                } else {
                    0.0
                };
                let extent = 20.0 + 19.0 * pitch;
                let tall = 94.0 + 14.0 * pitch;
                let button = |x, y, w, name, active| {
                    styled_button(x, y, w, name, active, $input, short_font.as_ref())
                };
                if $floating {
                    draw_rectangle(panel_x, top - 28.0, extent, tall, PANEL);
                    draw_rectangle_lines(panel_x, top - 28.0, extent, tall, 1.0, EDGE);
                }
                draw_panel_header(
                    &headings,
                    "TILESET / PALETTE",
                    Rect::new(panel_x, top - 28.0, extent, 28.0),
                    if $floating { 122.0 } else { 90.0 },
                );
                let import_x = panel_x + extent - if $floating { 122.0 } else { 90.0 };
                if !preview && button(import_x, top - 28.0, 86.0, "Import...", false) {
                    tileset_load_request = graphics.browse_tileset(&asset_root, &mut status);
                }
                for n in 1..=190u16 {
                    let i = n - 1;
                    let x = panel_x + 8.0 + f32::from(i % 19) * pitch;
                    let y = top + 32.0 + f32::from(i / 19) * pitch;
                    let r = Rect::new(x, y, pitch - 1.0, pitch - 1.0);
                    tile(&tex, n as u8, x, y, pitch - 1.0);
                    if selected == n as u8 {
                        draw_rectangle_lines(x, y, pitch - 1.0, pitch - 1.0, 2.0, GREEN);
                    }
                    if r.contains(vec2(mouse.0, mouse.1)) && clicked && !preview && $input {
                        selected = n as u8;
                        layer = 0;
                    }
                }
                if !$floating && !preview {
                    let tile_id = if layer == 0 {
                        u16::from(selected)
                    } else {
                        native_id
                    };
                    let swatch = Rect::new(panel_x + 8.0, top + 213.0, 20.0, 20.0);
                    draw_rectangle(swatch.x, swatch.y, swatch.w, swatch.h, BLACK);
                    visual_tile(
                        &tex,
                        extension.as_ref(),
                        extension_tex.as_ref(),
                        tile_id,
                        swatch,
                        None,
                    );
                    draw_rectangle_lines(swatch.x, swatch.y, swatch.w, swatch.h, 1.0, EDGE);
                    let caption = format!("Selected tile {tile_id:03}");
                    let bounds = Rect::new(panel_x + 34.0, top + 215.0, 143.0, 18.0);
                    if !short_font
                        .as_ref()
                        .is_some_and(|font| font.draw(&caption, bounds, 0))
                    {
                        draw_status_text(&caption, bounds, INK);
                    }
                    let x = panel_x + 182.0;
                    draw_line(x - 5.0, top + 216.0, x - 5.0, top + 231.0, 1.0, EDGE);
                    draw_status_text(
                        &format!(
                            "Properties: {}",
                            selected_tile_type(tile_id, layer, extension.as_ref())
                        ),
                        Rect::new(x, top + 215.0, 212.0, 18.0),
                        INK,
                    );
                }
                if extension.is_some()
                    && button(
                        panel_x + 220.0,
                        top + 234.0 + extra,
                        76.0,
                        "Special",
                        special_palette,
                    )
                {
                    special_palette = !special_palette;
                }
                if let (Some(atlas), Some(atlas_tex), false) =
                    (&extension, &extension_tex, special_palette)
                {
                    if !headings.draw(
                        "EXTENDED TILESET",
                        Rect::new(panel_x + 8.0, top + 234.0 + extra, 204.0, 28.0),
                        heading_font::HeadingTone::Silver,
                    ) {
                        draw_status_text(
                            "EXTENDED TILESET",
                            Rect::new(panel_x + 8.0, top + 238.0 + extra, 204.0, 20.0),
                            INK,
                        );
                    }
                    if button(panel_x + 300.0, top + 234.0 + extra, 42.0, "Up", false) {
                        extension_row = extension_row.saturating_sub(1);
                    }
                    if button(panel_x + 346.0, top + 234.0 + extra, 50.0, "Dn", false) {
                        extension_row = (extension_row + 1).min(atlas.rows.saturating_sub(4));
                    }
                    for row in extension_row..(extension_row + 4).min(atlas.rows) {
                        for col in 0..tileset::COLUMNS {
                            let id = tileset::FIRST_NATIVE + row * tileset::COLUMNS + col;
                            let x = panel_x + 8.0 + f32::from(col) * pitch;
                            let y = top + 266.0 + extra + f32::from(row - extension_row) * pitch;
                            extension_tile(atlas, atlas_tex, id, x, y, pitch - 1.0);
                            if layer != 0 && native_id == id {
                                draw_rectangle_lines(x, y, pitch - 1.0, pitch - 1.0, 2.0, GREEN);
                            }
                            if clicked
                                && $input
                                && !preview
                                && Rect::new(x, y, pitch - 1.0, pitch - 1.0)
                                    .contains(vec2(mouse.0, mouse.1))
                            {
                                native_id = id;
                                layer = 1;
                                anchor = None;
                            }
                        }
                    }
                } else {
                    if !headings.draw(
                        "LEGACY SPECIAL IDS",
                        Rect::new(panel_x + 8.0, top + 234.0 + extra, 204.0, 26.0),
                        heading_font::HeadingTone::Silver,
                    ) {
                        draw_status_text(
                            "LEGACY SPECIAL IDS",
                            Rect::new(panel_x + 8.0, top + 238.0 + extra, 204.0, 20.0),
                            INK,
                        );
                    }
                    for n in 191..=255u16 {
                        let i = n - 191;
                        let x = panel_x + 8.0 + f32::from(i % 19) * pitch;
                        let y = top + 260.0 + extra + f32::from(i / 19) * pitch;
                        tile(&tex, n as u8, x, y, pitch - 1.0);
                        if selected == n as u8 {
                            draw_rectangle_lines(x, y, pitch - 1.0, pitch - 1.0, 2.0, GREEN);
                        }
                        if Rect::new(x, y, pitch - 1.0, pitch - 1.0)
                            .contains(vec2(mouse.0, mouse.1))
                            && clicked
                            && $input
                            && !preview
                        {
                            selected = n as u8;
                            layer = 0;
                        }
                    }
                }
                if $floating {
                    draw_line(
                        panel_x + extent - 16.0,
                        top - 28.0 + tall - 2.0,
                        panel_x + extent - 2.0,
                        top - 28.0 + tall - 16.0,
                        2.0,
                        if palette_resize { GREEN } else { EDGE },
                    );
                }
            }};
        }
        if show_inspector && (preview || (palette_open && !palette_floating)) {
            draw_tileset_palette!(panel_x, top, false, panel_owner.is_none());
        }
        macro_rules! draw_layers_panel {
            ($panel_x:expr, $top:expr, $floating:expr, $input:expr) => {{
                let panel_x = $panel_x;
                let top = $top;
                let extent = if $floating { layers_width } else { 402.0 };
                let extra = extent - 402.0;
                let stride = 96.0 + extra / 4.0;
                let button = |x, y, w, name, active| {
                    styled_button(x, y, w, name, active, $input, short_font.as_ref())
                };
                if $floating {
                    draw_rectangle(panel_x, top + 306.0, extent, 114.0, PANEL);
                    draw_rectangle_lines(panel_x, top + 306.0, extent, 114.0, 1.0, EDGE);
                }
                let rows_y = top + if $floating { 346.0 } else { 374.0 };
                let rows_h = if $floating { 72.0 } else { 60.0 };
                draw_rectangle(panel_x + 4.0, rows_y, extent - 4.0, rows_h, CHROME);
                draw_rectangle_lines(panel_x + 4.0, rows_y, extent - 4.0, rows_h, 1.0, EDGE);
                let header_y = top + if $floating { 306.0 } else { 346.0 };
                draw_panel_header(
                    &headings,
                    "LAYERS",
                    Rect::new(panel_x, header_y, extent, 28.0),
                    if $floating { 172.0 } else { 130.0 },
                );
                if button(
                    panel_x + 274.0 + extra,
                    header_y,
                    122.0,
                    "Composite",
                    composite_layers,
                ) {
                    composite_layers = !composite_layers;
                }
                for (i, name) in ["Legacy", "Artwork", "Sectors", "Collision"]
                    .iter()
                    .enumerate()
                {
                    let x = panel_x + 8.0 + i as f32 * stride;
                    let y = rows_y + if $floating { 6.0 } else { 2.0 };
                    let visible = if i == 2 {
                        &mut sectors_visible
                    } else {
                        &mut visible_layers[i]
                    };
                    if button(x, y, 26.0, "", *visible) {
                        *visible = !*visible;
                    }
                    let ink = if *visible { GREEN } else { INK };
                    draw_ellipse_lines(x + 13.0, y + 14.0, 8.0, 4.5, 0.0, 1.0, ink);
                    if *visible {
                        draw_circle(x + 13.0, y + 14.0, 2.0, ink);
                    } else {
                        draw_line(x + 6.0, y + 21.0, x + 20.0, y + 7.0, 1.5, ink);
                    }
                    let active = if i == 2 {
                        tool == 10
                    } else {
                        tool != 10 && layer == i as u8
                    };
                    if button(x + 28.0, y, stride - 32.0, name, active) {
                        if i == 2 {
                            tool = 10;
                            selection_start = None;
                        } else {
                            layer = i as u8;
                            if tool == 10 {
                                tool = 0;
                            }
                        }
                        anchor = None;
                    }
                }
                if layer != 0 {
                    let y = rows_y + if $floating { 40.0 } else { 32.0 };
                    if button(panel_x + 8.0, y, 50.0, "-", false) {
                        native_id = native_id.saturating_sub(1).max(1);
                    }
                    if button(panel_x + 62.0, y, 50.0, "+", false) {
                        native_id = native_id.saturating_add(1);
                    }
                    if button(panel_x + 275.0 + extra, y, 110.0, "Auto NESW", autotile) {
                        autotile = !autotile;
                    }
                    draw_text(
                        if autotile {
                            extension
                                .as_ref()
                                .and_then(|a| a.material_for_tile(native_id))
                                .map_or_else(
                                    || format!("Native ID {native_id}"),
                                    |m| m.name.clone(),
                                )
                        } else {
                            format!("Native ID {native_id}")
                        },
                        panel_x + 120.0,
                        y + 19.0,
                        18.0,
                        GREEN,
                    );
                }
                if $floating {
                    draw_line(
                        panel_x + extent - 14.0,
                        top + 418.0,
                        panel_x + extent - 2.0,
                        top + 406.0,
                        2.0,
                        if layers_resize { GREEN } else { EDGE },
                    );
                }
            }};
        }
        if !preview && layers_open && !layers_floating && show_inspector {
            draw_layers_panel!(panel_x, top, false, panel_owner.is_none());
        }
        if preview {
            if blueprint_mode {
                if button(panel_x + 8.0, top + 422.0, 70.0, "Threshold -", false) {
                    blueprint_threshold = blueprint_threshold.saturating_sub(8);
                    generated = None;
                }
                if button(panel_x + 86.0, top + 422.0, 70.0, "Threshold +", false) {
                    blueprint_threshold = blueprint_threshold.saturating_add(8);
                    generated = None;
                }
                draw_text(
                    format!("Threshold {}", blueprint_threshold),
                    panel_x + 166.0,
                    top + 441.0,
                    16.0,
                    GREEN,
                );
                if button(
                    panel_x + 8.0,
                    top + 458.0,
                    180.0,
                    if dark_walls {
                        "Dark walls"
                    } else {
                        "Light walls"
                    },
                    false,
                ) {
                    dark_walls = !dark_walls;
                    generated = None;
                }
                if button(
                    panel_x + 194.0,
                    top + 458.0,
                    200.0,
                    "Source image",
                    show_source,
                ) {
                    show_source = !show_source;
                }
                if button(
                    panel_x + 8.0,
                    top + 494.0,
                    125.0,
                    &format!("Noise < {}", cleanup.min_component),
                    false,
                ) {
                    cleanup.min_component = match cleanup.min_component {
                        0 => 4,
                        4 => 16,
                        16 => 64,
                        _ => 0,
                    };
                    generated = None;
                }
                if button(
                    panel_x + 139.0,
                    top + 494.0,
                    126.0,
                    &format!("Gap {}", cleanup.close_gap),
                    false,
                ) {
                    cleanup.close_gap = match cleanup.close_gap {
                        0 => 1,
                        1 => 2,
                        2 => 4,
                        4 => 8,
                        _ => 0,
                    };
                    generated = None;
                }
                if button(
                    panel_x + 271.0,
                    top + 494.0,
                    125.0,
                    "Thicken",
                    cleanup.thicken,
                ) {
                    cleanup.thicken = !cleanup.thicken;
                    generated = None;
                }
                if button(
                    panel_x + 8.0,
                    top + 530.0,
                    180.0,
                    &format!("Color tolerance {}", color_tolerance),
                    false,
                ) {
                    color_tolerance = match color_tolerance {
                        24 => 48,
                        48 => 96,
                        96 => 8,
                        _ => 24,
                    };
                    generated = None;
                }
                if button(
                    panel_x + 8.0,
                    top + 386.0,
                    120.0,
                    "Clear color",
                    blueprint_color.is_some(),
                ) {
                    blueprint_color = None;
                    generated = None;
                }
                if show_source {
                    if let Some(image) = &blueprint_image {
                        let side = canvas.w.min(canvas.h);
                        let ratio = side / image.width().max(image.height()) as f32;
                        let w = image.width() as f32 * ratio;
                        let h = image.height() as f32 * ratio;
                        let source_rect = Rect::new(
                            canvas.x + (side - w) / 2.0,
                            canvas.y + (side - h) / 2.0,
                            w,
                            h,
                        );
                        if ratio > 0.0
                            && source_rect.contains(vec2(mouse.0, mouse.1))
                            && is_mouse_button_pressed(MouseButton::Middle)
                        {
                            let x =
                                (((mouse.0 - source_rect.x) / ratio) as u32).min(image.width() - 1);
                            let y = (((mouse.1 - source_rect.y) / ratio) as u32)
                                .min(image.height() - 1);
                            let [r, g, b, a] = image.get_pixel(x, y).0;
                            if a >= 128 {
                                blueprint_color = Some([r, g, b]);
                                generated = None;
                                status = format!("Sampled RGB {r}, {g}, {b}; turn off Source image to review conversion");
                            }
                        }
                    }
                }
            } else {
                let style = [
                    "Classic",
                    "Industrial",
                    "Station",
                    "Arena",
                    "Open space",
                    "Modular",
                    "Urban",
                    "Fortress",
                    "Maze",
                    "Sports",
                    "Tournament",
                    "Planetary",
                    "Sectors",
                    "Infiltration",
                    "Hybrid",
                ][usize::from(generation.style)];
                if button(panel_x + 8.0, top + 422.0, 125.0, style, false) {
                    generation.style = (generation.style + 1) % 15;
                    generated = None;
                    refinement_original = None;
                }
                let sym = [
                    "No symmetry",
                    "Horizontal",
                    "Vertical",
                    "Four-way",
                    "Rotate 180",
                ][usize::from(generation.symmetry)];
                if button(panel_x + 139.0, top + 422.0, 126.0, sym, false) {
                    generation.symmetry = (generation.symmetry + 1) % 5;
                    generated = None;
                    refinement_original = None;
                }
                if button(
                    panel_x + 271.0,
                    top + 422.0,
                    125.0,
                    "Extra routes",
                    generation.extra_routes,
                ) {
                    generation.extra_routes = !generation.extra_routes;
                    generated = None;
                    refinement_original = None;
                }
                for (offset, delta, name) in [(8.0, -1i32, "-"), (160.0, 1i32, "+")] {
                    if button(panel_x + offset, top + 458.0, 34.0, name, false) {
                        generation.rooms =
                            (generation.rooms as i32 + delta * 4).clamp(4, 64) as usize;
                        generated = None;
                        refinement_original = None;
                    }
                    if button(panel_x + offset + 200.0, top + 458.0, 34.0, name, false) {
                        generation.corridor =
                            (generation.corridor as i32 + delta * 2).clamp(3, 31) as usize;
                        generated = None;
                        refinement_original = None;
                    }
                }
                draw_text(
                    format!("Rooms {}", generation.rooms),
                    panel_x + 48.0,
                    top + 477.0,
                    17.0,
                    GREEN,
                );
                draw_text(
                    format!("Width {}", generation.corridor),
                    panel_x + 248.0,
                    top + 477.0,
                    17.0,
                    GREEN,
                );
                if button(panel_x + 8.0, top + 494.0, 90.0, "Seed -", false) {
                    seed = seed.wrapping_sub(1);
                    generated = None;
                    refinement_original = None;
                }
                if button(panel_x + 104.0, top + 494.0, 90.0, "Seed +", false) {
                    seed = seed.wrapping_add(1);
                    generated = None;
                    refinement_original = None;
                }
                if button(panel_x + 200.0, top + 494.0, 90.0, "Lock seed", seed_locked) {
                    seed_locked = !seed_locked;
                }
                draw_text(seed.to_string(), panel_x + 296.0, top + 513.0, 16.0, GREEN);
                if button(
                    panel_x + 8.0,
                    top + 530.0,
                    180.0,
                    &format!(
                        "Density: {}",
                        if generation.density == 0 {
                            "Default".to_owned()
                        } else {
                            generation.density.to_string()
                        }
                    ),
                    false,
                ) {
                    generation.density = match generation.density {
                        0 => 100,
                        100 => 250,
                        250 => 500,
                        500 => 750,
                        750 => 1000,
                        _ => 0,
                    };
                    generated = None;
                    refinement_original = None;
                }
            }
            if button(
                panel_x + 194.0,
                top + 530.0,
                200.0,
                &format!("Clearance radius: {}", clearance_radius),
                false,
            ) {
                clearance_radius = (clearance_radius + 1) % 5;
                validation_report = None;
                if let Some(original) = refinement_original.take() {
                    generated = Some(original);
                }
            }
            if generated.is_none() {
                validation_report = None;
                if blueprint_mode {
                    if let Some(image) = &blueprint_image {
                        let raw = blueprint::rasterize(
                            image,
                            generation_edge,
                            blueprint_threshold,
                            dark_walls,
                            blueprint_color.map(|rgb| (rgb, color_tolerance)),
                        );
                        let cleaned = blueprint::cleanup(generation_edge, &raw, cleanup);
                        status = format!(
                            "Blueprint: {} raw tiles -> {} cleaned tiles",
                            raw.len(),
                            cleaned.len()
                        );
                        generated = Some(cleaned);
                    }
                } else {
                    let layout =
                        generator::Layout::generate(seed, usize::from(generation_edge), generation);
                    if layout.connected() || generation.style >= 4 {
                        status = format!(
                            "Structural coverage: {:.2}%",
                            layout.coverage() as f32 / 100.0
                        );
                        generated = Some(layout.cells((0, 0), 1));
                    }
                }
            }
            if refinement_original.is_some() {
                if button(panel_x + 200.0, top + 557.0, 92.0, "Keep", false) {
                    refinement_original = None;
                    status = "Refinement accepted".into();
                }
                if button(panel_x + 298.0, top + 557.0, 96.0, "Reject", false) {
                    generated = refinement_original.take();
                    validation_report = None;
                    status = "Original geometry restored".into();
                }
            } else if !blueprint_mode
                && generation.style != 10
                && generation.style != 14
                && button(
                    panel_x + 200.0,
                    top + 557.0,
                    194.0,
                    "Suggest opening",
                    false,
                )
            {
                if let Some(cells) = &generated {
                    let before =
                        validation::analyze(usize::from(generation_edge), cells, clearance_radius);
                    if let Some(proposal) = validation::refine(
                        usize::from(generation_edge),
                        cells,
                        clearance_radius,
                        generation.symmetry,
                    ) {
                        let after = validation::analyze(
                            usize::from(generation_edge),
                            &proposal,
                            clearance_radius,
                        );
                        status = format!(
                            "Regions {} -> {}; critical {} -> {}; walls removed {}",
                            before.regions,
                            after.regions,
                            before.critical_tiles,
                            after.critical_tiles,
                            cells.len().saturating_sub(proposal.len())
                        );
                        refinement_original = generated.replace(proposal);
                        validation_report = None;
                    } else {
                        status = "No improving opening found in sampled candidates".into();
                    }
                }
            }
            if validation_report.is_none() {
                navigation_texture = None;
                if let Some(cells) = &generated {
                    let report =
                        validation::analyze(usize::from(generation_edge), cells, clearance_radius);
                    let overlay =
                        Texture2D::from_rgba8(generation_edge, generation_edge, &report.pixels);
                    overlay.set_filter(FilterMode::Nearest);
                    navigation_texture = Some(overlay);
                    validation_report = Some(report);
                }
            }
            if button(
                panel_x + 8.0,
                top + 557.0,
                180.0,
                "Navigation overlay",
                show_navigation,
            ) {
                show_navigation = !show_navigation;
            }
            if let Some(report) = &validation_report {
                let accessible = 100.0 * report.navigable as f32 / report.free.max(1) as f32;
                let largest = 100.0 * report.largest as f32 / report.navigable.max(1) as f32;
                draw_text(
                    format!("Walls: {} | Free: {}", report.walls, report.free),
                    panel_x + 8.0,
                    top + 584.0,
                    16.0,
                    GREEN,
                );
                draw_text(
                    format!(
                        "Clearance: {:.1}% | Regions: {}",
                        accessible, report.regions
                    ),
                    panel_x + 8.0,
                    top + 604.0,
                    16.0,
                    GREEN,
                );
                draw_text(
                    format!(
                        "Largest region: {:.1}% | Narrow: {}",
                        largest, report.narrow
                    ),
                    panel_x + 8.0,
                    top + 624.0,
                    16.0,
                    GREEN,
                );
                draw_text(
                    format!(
                        "Pinch: {} | Critical: {}",
                        report.pinch_candidates, report.critical_tiles
                    ),
                    panel_x + 8.0,
                    top + 644.0,
                    16.0,
                    GREEN,
                );
                if show_navigation {
                    draw_text(
                        "Gray: wall | Red: blocked | Gold: pinch",
                        panel_x + 8.0,
                        top + 664.0,
                        14.0,
                        LIGHTGRAY,
                    );
                    draw_text(
                        "Pink: critical | Other: flight regions",
                        panel_x + 8.0,
                        top + 682.0,
                        14.0,
                        LIGHTGRAY,
                    );
                }
            }
            if !blueprint_mode
                && button(panel_x + 8.0, top + 386.0, 120.0, "Reroll", false)
                && !seed_locked
            {
                seed = seed.wrapping_add(1);
                generated = None;
                refinement_original = None;
            }
            let accept = button(panel_x + 134.0, top + 386.0, 140.0, "Create map", false)
                || is_key_pressed(KeyCode::Enter);
            if accept && refinement_original.is_none() {
                if let Some(cells) = generated.take() {
                    workspace_changed = true;
                    let dirty = doc.encode_native() != saved_map
                        || AssetSnapshot::capture(extension.as_ref(), &graphics) != saved_assets;
                    previous_doc.insert(
                        active_tab.min(previous_doc.len()),
                        (
                            (
                                doc,
                                tex.clone(),
                                can_save,
                                asset_root.clone(),
                                std::mem::take(&mut graphics),
                                extension.take(),
                                extension_tex.take(),
                                loaded_path.take(),
                                extension_override.take(),
                                std::mem::take(&mut tileset_history),
                                legacy_source.take(),
                                native_source.take(),
                            ),
                            std::mem::take(&mut saved_map),
                            std::mem::replace(
                                &mut saved_assets,
                                AssetSnapshot::capture(None, &graphics_browser::Browser::default()),
                            ),
                            (origin, size),
                            dirty,
                        ),
                    );
                    active_tab = previous_doc.len();
                    tab_offset = active_tab;
                    asset_root = output_root.clone();
                    doc = Document::blank(generation_edge);
                    tex = texture(&[]);
                    can_save = true;
                    doc.paint_many(cells);
                    preview = false;
                    origin = (0, 0);
                    size = 16.0;
                    status = format!("Generated seed {seed}; Other map returns to prior document");
                }
            }
        }
        if workspace_changed {
            tab_refresh = 0.0;
            pan_start = None;
            navigator_texture = None;
            object_placing = false;
            graphics.cancel_tools();
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
            selected_sector = None;
            rename_buffer = None;
            sector_start = None;
            sector_resize = false;
            selection_start = None;
            selected_area = None;
            polygon.clear();
            polygon_closed = false;
            lasso_drag = false;
            wand_selection = None;
            replace_source = None;
            next_frame().await;
            continue;
        }
        if !preview && can_save && !graphics.editing {
            if button(panel_x + 8.0, top + 438.0, 42.0, "-", false) {
                prefab_slot = prefab_slot.saturating_sub(1).max(1);
            }
            if button(panel_x + 54.0, top + 438.0, 42.0, "+", false) {
                prefab_slot = prefab_slot.saturating_add(1).min(999);
            }
            let prefab_path = prefab_dir.join(format!("prefab-{prefab_slot:03}.epf"));
            draw_text(
                format!(
                    "EPF {prefab_slot:03} {}",
                    if prefab_path.is_file() {
                        "saved"
                    } else {
                        "empty"
                    }
                ),
                panel_x + 102.0,
                top + 457.0,
                16.0,
                GREEN,
            );
            let load_prefab = button(panel_x + 240.0, top + 438.0, 70.0, "Load", false);
            let save_prefab = button(panel_x + 316.0, top + 438.0, 78.0, "Save", false);
            let delete_selection = tool != MOVE_TOOL
                && !ctrl
                && rename_buffer.is_none()
                && is_key_pressed(KeyCode::Delete);
            let cut_selection = ctrl && is_key_pressed(KeyCode::X);
            if delete_selection || cut_selection || (ctrl && is_key_pressed(KeyCode::C)) {
                let selection = if let Some(mask) = &wand_selection {
                    mask.copy(&doc, layer).map(|clip| (mask.origin, clip))
                } else if polygon_closed {
                    let min_x = polygon.iter().map(|p| p.0).min().unwrap_or(0);
                    let min_y = polygon.iter().map(|p| p.1).min().unwrap_or(0);
                    selection::Clipboard::copy_polygon(&doc, layer, &polygon)
                        .map(|clip| ((min_x, min_y), clip))
                } else if let Some((a, b)) = selected_area {
                    selection::Clipboard::copy(&doc, layer, a, b)
                        .map(|clip| ((a.0.min(b.0), a.1.min(b.1)), clip))
                } else {
                    None
                };
                if let Some(((min_x, min_y), clip)) = selection {
                    if delete_selection || cut_selection {
                        doc.end_stroke();
                        let selection = &clip;
                        doc.paint_layer_many(
                            layer,
                            (0..selection.height).flat_map(|y| {
                                (0..selection.width).filter_map(move |x| {
                                    selection
                                        .selected(x, y)
                                        .then_some(((min_x + x, min_y + y), 0))
                                })
                            }),
                        );
                    }
                    if !delete_selection {
                        clipboard = Some(clip);
                    }
                    status = if delete_selection {
                        "Selection deleted"
                    } else if cut_selection {
                        "Selection cut"
                    } else {
                        "Selection copied"
                    }
                    .into();
                }
            }
            if load_prefab || (ctrl && is_key_pressed(KeyCode::O)) {
                let target = &prefab_path;
                match std::fs::read(target) {
                    Ok(bytes) => match selection::Clipboard::parse(&bytes) {
                        Ok(clip) => {
                            clipboard = Some(clip);
                            status = format!("Prefab loaded: {}", target.display());
                        }
                        Err(e) => status = e.into(),
                    },
                    Err(e) => status = format!("Prefab load failed: {e}"),
                }
            }
            if let Some(clip) = clipboard.as_mut() {
                if ctrl && is_key_pressed(KeyCode::R) {
                    clip.rotate();
                    status = "Clipboard rotated".into();
                }
                if ctrl && is_key_pressed(KeyCode::H) {
                    clip.mirror();
                    status = "Clipboard mirrored".into();
                }
                if ctrl && is_key_pressed(KeyCode::J) {
                    clip.mirror_vertical();
                    status = "Clipboard mirrored vertically".into();
                }
                if save_prefab || (ctrl && is_key_pressed(KeyCode::B)) {
                    use std::io::Write;
                    let target = &prefab_path;
                    let result = std::fs::create_dir_all(&prefab_dir).and_then(|()| {
                        std::fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(target)
                            .and_then(|mut file| file.write_all(&clip.encode()))
                    });
                    status = match result {
                        Ok(()) => format!("Prefab saved: {}", target.display()),
                        Err(e) => format!("Prefab save failed: {e}"),
                    };
                }
            }
        }
        let graphics_open_clicked = if show_graphics_dock {
            let header = Rect::new(panel_x + 4.0, graphics_dock_top, panel_width - 8.0, 28.0);
            draw_panel_header(&headings, "EXTENDED GRAPHICS", header, 242.0);
            let preview_bounds = Rect::new(
                header.x,
                header.y + header.h,
                header.w,
                graphics_preview_height,
            );
            if graphics.draw_preview(preview_bounds, panel_owner.is_none() && can_save) {
                doc.end_stroke();
                brush_active = false;
                last_brush = None;
                object_placing = false;
                graphics.start_imprint(&mut status);
            }
            graphics.draw_properties(
                Rect::new(
                    header.x,
                    preview_bounds.y + preview_bounds.h,
                    header.w,
                    28.0,
                ),
                panel_owner.is_none(),
                &mut status,
            );
            graphics.draw_clear(header.x + header.w - 238.0, header.y, panel_owner.is_none());
            graphics.draw_remove(
                header.x + header.w - 162.0,
                header.y,
                panel_owner.is_none(),
                &mut status,
            );
            styled_button(
                header.x + header.w - 86.0,
                header.y,
                86.0,
                "Import...",
                false,
                panel_owner.is_none(),
                short_font.as_ref(),
            )
        } else {
            toolbar_button(733.0, 148.0, "Extended Graphics", false)
        };
        if graphics_open_clicked && !preview {
            doc.end_stroke();
            brush_active = false;
            last_brush = None;
            graphics.browse(&asset_root, false, !show_graphics_dock, &mut status);
            next_frame().await;
            continue;
        }
        if !preview {
            graphics.inspector(panel_x + 4.0, top + 438.0, doc.edge(), &mut status);
        }
        if object_placing
            && !preview
            && can_save
            && !navigator_drag
            && !navigator_blocks_canvas
            && !navigator_resize
            && !inspector_resize
            && pan_start.is_none()
            && canvas.contains(vec2(mouse.0, mouse.1))
        {
            if let Some(obj) = &object_draft {
                let target = (
                    (origin.0 + ((mouse.0 - left) / size) as i32) as u16,
                    (origin.1 + ((mouse.1 - top) / size) as i32) as u16,
                );
                if clicked && !ctrl {
                    status = match obj
                        .check_atlas(extension.as_ref())
                        .map_err(str::to_owned)
                        .and_then(|()| current_object_palette(&doc, extension.as_ref()))
                        .and_then(|identity| obj.check_palette(identity).map_err(str::to_owned))
                        .and_then(|()| obj.stamp(&mut doc, target).map_err(str::to_owned))
                    {
                        Ok(()) => "Object stamped on all layers; Ctrl+Z undoes the stamp".into(),
                        Err(e) => e,
                    };
                }
            }
        }
        if !preview
            && can_save
            && !graphics.editing
            && !graphics.placing
            && !object_placing
            && !ctrl
            && matches!(tool, 5 | 11)
            && canvas.w > 0.0
            && canvas.h > 0.0
        {
            let point = cursor_tile(
                vec2(
                    pointer.x.clamp(canvas.x, canvas.x + canvas.w - 0.01),
                    pointer.y.clamp(canvas.y, canvas.y + canvas.h - 0.01),
                ),
                canvas,
                origin,
                size,
            );
            if let Some(point) = point {
                if clicked
                    && canvas.contains(pointer)
                    && !navigator_blocks_canvas
                    && pan_start.is_none()
                {
                    selected_area = None;
                    wand_selection = None;
                    polygon.clear();
                    polygon_closed = false;
                    if tool == 5 {
                        selection_start = Some(point);
                    } else {
                        lasso_drag = true;
                        polygon.push(point);
                    }
                }
                if let Some(start) = selection_start.filter(|_| tool == 5) {
                    selected_area = Some((start, point));
                    if !is_mouse_button_down(MouseButton::Left) {
                        selection_start = None;
                        status = "Marquee selected | Ctrl+C/X/V".into();
                    }
                }
                if lasso_drag && tool == 11 {
                    if polygon.last() != Some(&point) {
                        if polygon.len() == 256 {
                            polygon = polygon.into_iter().step_by(2).collect();
                        }
                        polygon.push(point);
                    }
                    if !is_mouse_button_down(MouseButton::Left) {
                        lasso_drag = false;
                        polygon_closed = polygon.len() >= 3;
                        status = if polygon_closed {
                            "Lasso selected | Ctrl+C/X/V"
                        } else {
                            "Drag a loop to select tiles"
                        }
                        .into();
                    }
                }
            }
        }
        if pan_start.is_none()
            && !navigator_drag
            && !navigator_blocks_canvas
            && !navigator_resize
            && !inspector_resize
            && !object_placing
            && !graphics.editing
            && !graphics.placing
            && canvas.contains(vec2(mouse.0, mouse.1))
            && can_save
            && !preview
        {
            let p = (
                (origin.0 + ((mouse.0 - left) / size) as i32) as u16,
                (origin.1 + ((mouse.1 - top) / size) as i32) as u16,
            );
            if ctrl && is_key_pressed(KeyCode::U) {
                if let Some(mask) = &mut wand_selection {
                    status = mask
                        .move_to(&mut doc, layer, p, false)
                        .map_or_else(|error| error.into(), |_| "Selection moved".into());
                } else if polygon_closed {
                    status = match selection::Clipboard::move_polygon(
                        &mut doc,
                        layer,
                        &mut polygon,
                        p,
                        false,
                    ) {
                        Ok(()) => "Polygon moved".into(),
                        Err(e) => e.into(),
                    };
                } else if let Some((a, b)) = selected_area {
                    status = match selection::Clipboard::move_area(&mut doc, layer, a, b, p) {
                        Ok(()) => {
                            selected_area =
                                Some((p, (p.0 + a.0.abs_diff(b.0), p.1 + a.1.abs_diff(b.1))));
                            "Selection moved".into()
                        }
                        Err(e) => e.into(),
                    };
                }
            } else if ctrl && is_key_pressed(KeyCode::V) {
                if let Some(clip) = &clipboard {
                    status = match clip.paste(&mut doc, layer, p) {
                        Ok(()) => "Clipboard pasted".into(),
                        Err(e) => e.into(),
                    };
                }
            } else if tool == 10 && !ctrl {
                if clicked {
                    if rename_buffer.is_some() {
                        // Finish or cancel the name edit before modifying geometry.
                    } else if let Some(a) = sector_start.take() {
                        if sector_resize {
                            let current = doc
                                .sectors()
                                .find(|s| Some(s.id) == selected_sector)
                                .cloned();
                            if let Some(mut sector) = current {
                                sector.min = (a.0.min(p.0), a.1.min(p.1));
                                sector.max = (a.0.max(p.0), a.1.max(p.1));
                                status = doc.update_sector(sector).map_or_else(
                                    |e| e.into(),
                                    |_| "Sector boundaries updated".into(),
                                );
                            }
                            sector_resize = false;
                        } else {
                            status = match doc.create_sector(a, p) {
                                Ok(id) => {
                                    selected_sector = Some(id);
                                    sectors_visible = true;
                                    format!("Sector {id} created")
                                }
                                Err(e) => e.into(),
                            };
                        }
                    } else if sector_resize {
                        sector_start = Some(p);
                        status = "Select opposite corner for sector resize".into();
                    } else {
                        let existing = doc
                            .sectors()
                            .filter(|s| {
                                p.0 >= s.min.0 && p.0 <= s.max.0 && p.1 >= s.min.1 && p.1 <= s.max.1
                            })
                            .min_by_key(|s| {
                                u32::from(s.max.0 - s.min.0 + 1) * u32::from(s.max.1 - s.min.1 + 1)
                            })
                            .map(|s| s.id);
                        if let Some(id) = existing {
                            selected_sector = Some(id);
                            status = format!("Sector {id} selected; Shift-click starts new sector");
                            if is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift) {
                                sector_start = Some(p);
                            }
                        } else {
                            sector_start = Some(p);
                            status = "Select opposite sector corner".into();
                        }
                    }
                }
            } else if tool == 9 && !ctrl {
                if clicked {
                    if polygon_closed {
                        polygon.clear();
                        polygon_closed = false;
                    }
                    selected_area = None;
                    wand_selection = None;
                    if polygon.len() < 256 && polygon.last() != Some(&p) {
                        polygon.push(p);
                    }
                    status = "Polygon: click vertices; Enter closes".into();
                }
                if is_key_pressed(KeyCode::Enter) && polygon.len() >= 3 {
                    polygon_closed = true;
                    status = "Polygon selected | Ctrl+C/X/V".into();
                }
            } else if !ctrl && tool == 12 {
                if clicked {
                    let connected = tools::matching_region(&doc, layer, p);
                    wand_selection = selection::TileMask::from_positions(&connected);
                    selected_area = None;
                    polygon.clear();
                    polygon_closed = false;
                    status = format!("Magic wand selected {} connected tiles", connected.len());
                }
            } else if (tool == 15 && clicked)
                || (ctrl && is_mouse_button_pressed(MouseButton::Middle))
            {
                if layer == 0 {
                    selected = doc.get(p);
                } else {
                    native_id = doc.layer_tile(layer, p).max(1);
                }
            } else if !ctrl && tool == 16 {
                if is_mouse_button_pressed(MouseButton::Right) {
                    replace_source = Some(tools::layer_value(&doc, layer, p));
                    status = "Source tile sampled; drag to replace matching tiles".into();
                }
                if clicked && replace_source.is_none() {
                    replace_source = Some(tools::layer_value(&doc, layer, p));
                }
                if let Some(source) =
                    replace_source.filter(|_| is_mouse_button_down(MouseButton::Left))
                {
                    let target = if layer == 0 {
                        u16::from(selected)
                    } else {
                        native_id
                    };
                    doc.begin_stroke();
                    brush_active = true;
                    let cells = tools::rectangle(
                        (
                            p.0.saturating_sub(brush_radius),
                            p.1.saturating_sub(brush_radius),
                        ),
                        (
                            (p.0 + brush_radius).min(doc.edge() - 1),
                            (p.1 + brush_radius).min(doc.edge() - 1),
                        ),
                        true,
                    )
                    .into_iter()
                    .filter(|&cell| tools::layer_value(&doc, layer, cell) == source)
                    .collect::<Vec<_>>();
                    doc.paint_layer_many(layer, cells.into_iter().map(|cell| (cell, target)));
                }
            } else if !ctrl && tool == 17 {
                if is_mouse_button_down(MouseButton::Left) {
                    doc.begin_stroke();
                    brush_active = true;
                    let radius = i32::from(brush_radius.max(2));
                    let x = i32::from(p.0) + rand::gen_range(-radius, radius + 1);
                    let y = i32::from(p.1) + rand::gen_range(-radius, radius + 1);
                    if x >= 0 && y >= 0 && x < i32::from(doc.edge()) && y < i32::from(doc.edge()) {
                        let id = if layer == 0 {
                            u16::from(selected)
                        } else {
                            native_id
                        };
                        doc.paint_layer_many(layer, [((x as u16, y as u16), id)]);
                    }
                }
            } else if !ctrl && !matches!(tool, 5 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | MOVE_TOOL) {
                let erase = is_mouse_button_down(MouseButton::Right)
                    || (tool == 4 && is_mouse_button_down(MouseButton::Left));
                let paint = tool == 0 && is_mouse_button_down(MouseButton::Left);
                let id = if layer == 0 {
                    u16::from(selected)
                } else {
                    native_id
                };
                if erase || paint {
                    if !brush_active {
                        doc.begin_stroke();
                        brush_active = true;
                    }
                    let cells = tools::stroke(
                        last_brush.unwrap_or(p),
                        p,
                        brush_radius,
                        doc.edge(),
                        symmetry,
                    );
                    last_brush = Some(p);
                    let auto_base = native_id.checked_sub(256).map(|id| 256 + id / 16 * 16);
                    let auto_base = auto_base.filter(|&base| {
                        autotile
                            && (1..=2).contains(&layer)
                            && extension
                                .as_ref()
                                .is_some_and(|atlas| atlas.rect(base + 15).is_some())
                    });
                    let explicit = if autotile && (1..=2).contains(&layer) {
                        extension
                            .as_ref()
                            .and_then(|atlas| atlas.material_for_tile(native_id))
                    } else {
                        None
                    };
                    if let Some(group) = explicit {
                        for cell in cells {
                            material::brush_variants(&mut doc, layer, cell, &group.variants, erase);
                        }
                    } else if let Some(base) = auto_base {
                        for cell in cells {
                            material::brush(&mut doc, layer, cell, base, erase);
                        }
                    } else {
                        doc.paint_layer_many(
                            layer,
                            cells.into_iter().map(|p| (p, if erase { 0 } else { id })),
                        );
                    }
                } else if clicked {
                    if tool == 3 {
                        let cells = if layer == 0 {
                            tools::fill(&doc, p, selected)
                        } else {
                            tools::fill_layer(&doc, layer, p, id)
                        };
                        doc.paint_layer_many(layer, cells.into_iter().map(|p| (p, id)));
                    } else if let Some(a) = anchor.take() {
                        let cells = tools::shape(tool, a, p, doc.edge(), symmetry);
                        doc.paint_layer_many(layer, cells.into_iter().map(|p| (p, id)));
                    } else {
                        anchor = Some(p);
                    }
                }
            }
        } else {
            last_brush = None;
        }
        if !preview
            && toolbar_button(
                1144.0 - graphics_toolbar_space,
                130.0,
                "Check collision",
                false,
            )
        {
            status = if extension.is_none() && !doc.metadata().tileset.is_empty() {
                "Collision check requires the associated tileset".into()
            } else {
                match collision::compile(&doc, extension.as_ref()).and_then(|mut map| {
                    collision::add_graphics(&mut map, doc.edge(), graphics.collision_package()?)?;
                    Ok(map)
                }) {
                    Ok(map) => {
                        let edge = i64::from(doc.edge());
                        let blocked = (0..edge)
                            .map(|y| (0..edge).filter(|&x| map.is_solid(x, y)).count())
                            .sum::<usize>();
                        format!("Collision check: {blocked} potentially blocked cells; conservative tile-level count")
                    }
                    Err(e) => format!("Collision check failed: {e}"),
                }
            };
        }
        let selection_move_input = !preview
            && can_save
            && tool == MOVE_TOOL
            && !ctrl
            && !graphics.placing
            && !graphics.editing
            && !object_placing
            && pan_start.is_none()
            && !navigator_blocks_canvas
            && !inspector_resize;
        let point = cursor_tile(pointer, canvas, origin, size).filter(|_| selection_move_input);
        if !selection_move_input || is_key_pressed(KeyCode::Escape) {
            selection_grab = None;
        }
        let mut selection_claims_pointer = selection_grab.is_some();
        let geometry = selection::geometry(
            selected_area,
            if polygon_closed { &polygon } else { &[] },
            wand_selection.as_ref(),
        );
        if let (Some(geometry), Some(p)) = (geometry, point) {
            let ((min_x, min_y), (max_x, max_y)) = geometry.bounds();
            if clicked && geometry.contains(p) {
                selection_grab = Some(p);
                selection_claims_pointer = true;
            }
            if let Some(grab) = selection_grab {
                let limit = i32::from(doc.edge()) - 1;
                let dx = (i32::from(p.0) - i32::from(grab.0))
                    .clamp(-i32::from(min_x), limit - i32::from(max_x));
                let dy = (i32::from(p.1) - i32::from(grab.1))
                    .clamp(-i32::from(min_y), limit - i32::from(max_y));
                if is_mouse_button_released(MouseButton::Left) && (dx != 0 || dy != 0) {
                    let shift = |p| selection::translate(p, (dx, dy)).expect("clamped selection");
                    let target = shift((min_x, min_y));
                    let result = if let Some(mask) = &mut wand_selection {
                        mask.move_to(&mut doc, layer, target, true)
                    } else if polygon_closed {
                        selection::Clipboard::move_polygon(
                            &mut doc,
                            layer,
                            &mut polygon,
                            target,
                            true,
                        )
                    } else if let Some((a, b)) = selected_area {
                        selection::Clipboard::move_marquee(&mut doc, layer, a, b, target).map(
                            |()| {
                                selected_area = Some((shift(a), shift(b)));
                            },
                        )
                    } else {
                        Ok(())
                    };
                    status =
                        result.map_or_else(|error| error.into(), |()| "Selection moved".into());
                } else if is_mouse_button_down(MouseButton::Left) && (dx != 0 || dy != 0) {
                    selection_offset = Some((dx, dy));
                }
            }
        }
        if !is_mouse_button_down(MouseButton::Left) {
            selection_grab = None;
        }
        draw_map_tiles!();
        if object_placing && !preview && canvas.contains(vec2(mouse.0, mouse.1)) {
            if let Some(obj) = &object_draft {
                let target = (
                    (origin.0 + ((mouse.0 - left) / size) as i32) as u16,
                    (origin.1 + ((mouse.1 - top) / size) as i32) as u16,
                );
                if let Some((ox, oy)) = obj.origin(target, doc.edge()) {
                    for (&(layer, (x, y)), &id) in &obj.cells {
                        let rect = Rect::new(
                            left + (i32::from(ox + x) - origin.0) as f32 * size,
                            top + (i32::from(oy + y) - origin.1) as f32 * size,
                            size,
                            size,
                        );
                        if rect.x >= canvas.x
                            && rect.y >= canvas.y
                            && rect.x + size <= canvas.x + canvas.w
                            && rect.y + size <= canvas.y + canvas.h
                        {
                            if layer == 3 {
                                draw_rectangle(
                                    rect.x,
                                    rect.y,
                                    size,
                                    size,
                                    Color::new(1.0, 0.2, 0.1, 0.5),
                                );
                            } else {
                                visual_tile(
                                    &tex,
                                    extension.as_ref(),
                                    extension_tex.as_ref(),
                                    id,
                                    rect,
                                    None,
                                );
                            }
                            draw_rectangle_lines(rect.x, rect.y, size, size, 1.0, TEAL);
                        }
                    }
                } else {
                    draw_text("Object exceeds canvas", mouse.0 + 12.0, mouse.1, 18.0, RED);
                }
            }
        }
        if lasso_drag && tool == 11 {
            for pair in polygon.windows(2) {
                let screen = |p: document::Position| {
                    vec2(
                        canvas.x + (i32::from(p.0) - origin.0) as f32 * size + size * 0.5,
                        canvas.y + (i32::from(p.1) - origin.1) as f32 * size + size * 0.5,
                    )
                };
                let a = screen(pair[0]);
                let b = screen(pair[1]);
                if canvas.contains(a) && canvas.contains(b) {
                    draw_line(a.x, a.y, b.x, b.y, 1.5, TEAL);
                }
            }
        }
        if !preview {
            graphics.snap_to_grid = snap_placements;
            let graphic_input = (can_save
                && !selection_claims_pointer
                && !ctrl
                && !object_placing
                && pan_start.is_none()
                && !navigator_blocks_canvas
                && !inspector_resize)
                .then_some(tool == MOVE_TOOL);
            if graphics.render_canvas(canvas, origin, size, doc.edge(), graphic_input, &mut status)
            {
                graphics.retain_history_at(doc.content_revision());
            }
            if can_save && graphics.placing {
                let input = pan_start.is_none() && !navigator_resize && !navigator_blocks_canvas;
                if graphics.canvas_frame(canvas, origin, size, doc.edge(), input, &mut status) {
                    graphics.retain_history_at(doc.content_revision());
                    tool = 5;
                    anchor = None;
                    selection_start = None;
                    lasso_drag = false;
                }
            }
        }
        if grid_assist && !preview && doc.edge() == 1024 {
            draw_grid_assist(canvas, origin, size);
        }
        if !preview {
            if let Some((a, b)) = selected_area {
                let (dx, dy) = selection_offset.unwrap_or_default();
                let shift = |p: document::Position| {
                    ((i32::from(p.0) + dx) as u16, (i32::from(p.1) + dy) as u16)
                };
                draw_marquee(canvas, origin, size, shift(a), shift(b));
            }
        }
        if !preview && tool == 10 {
            let sector = doc
                .sectors()
                .find(|s| Some(s.id) == selected_sector)
                .cloned();
            if let Some(mut sector) = sector {
                if button(
                    panel_x + 8.0,
                    top + 482.0,
                    180.0,
                    &format!("Type: {}", sector.kind.label()),
                    false,
                ) {
                    sector.kind = sector.kind.next();
                    status = doc.update_sector(sector.clone()).map_or_else(
                        |error| error.into(),
                        |_| format!("Sector type: {}", sector.kind.label()),
                    );
                }
                draw_text(
                    format!(
                        "#{} {}",
                        sector.id,
                        rename_buffer.as_deref().unwrap_or(&sector.name)
                    ),
                    panel_x + 8.0,
                    top + 520.0,
                    17.0,
                    GREEN,
                );
                if button(
                    panel_x + 8.0,
                    top + 530.0,
                    180.0,
                    "Rename",
                    rename_buffer.is_some(),
                ) {
                    sector_resize = false;
                    sector_start = None;
                    rename_buffer = Some(sector.name.clone());
                }
                if button(
                    panel_x + 8.0,
                    top + 566.0,
                    180.0,
                    "Redraw bounds",
                    sector_resize,
                ) {
                    sector_resize = !sector_resize;
                    sector_start = None;
                    rename_buffer = None;
                    status = if sector_resize {
                        "Select two new corners; Escape cancels".into()
                    } else {
                        "Boundary editing cancelled".into()
                    };
                }
                if button(panel_x + 194.0, top + 530.0, 180.0, "Delete", false) {
                    sector_resize = false;
                    sector_start = None;
                    doc.remove_sector(sector.id);
                    selected_sector = None;
                    rename_buffer = None;
                }
                if button(
                    panel_x + 194.0,
                    top + 566.0,
                    180.0,
                    "Environment view",
                    environment_view,
                ) {
                    environment_view = !environment_view;
                }
                let mut environment = sector.environment;
                if button(
                    panel_x + 8.0,
                    top + 602.0,
                    180.0,
                    &format!("Ambient {}", environment.ambient),
                    false,
                ) {
                    environment.ambient = match environment.ambient {
                        0 => 25,
                        25 => 50,
                        50 => 75,
                        75 => 100,
                        _ => 0,
                    };
                }
                if button(
                    panel_x + 194.0,
                    top + 602.0,
                    180.0,
                    &format!("Hazard {}", environment.hazard),
                    false,
                ) {
                    environment.hazard = match environment.hazard {
                        0..=2 => environment.hazard + 1,
                        _ => 0,
                    };
                }
                for bit in 0..4 {
                    let flag = 1u16 << bit;
                    if button(
                        panel_x + 8.0 + bit as f32 * 94.0,
                        top + 638.0,
                        88.0,
                        &format!("Flag {}", bit + 1),
                        environment.flags & flag != 0,
                    ) {
                        environment.flags ^= flag;
                    }
                }
                if environment != sector.environment && selected_sector == Some(sector.id) {
                    sector.environment = environment;
                    status = doc.update_sector(sector.clone()).map_or_else(
                        |e| e.into(),
                        |_| "Environment authoring properties updated".into(),
                    );
                }
                if let Some(name) = &mut rename_buffer {
                    while let Some(ch) = get_char_pressed() {
                        if !ch.is_control() && name.len() + ch.len_utf8() <= 255 {
                            name.push(ch);
                        }
                    }
                    if is_key_pressed(KeyCode::Backspace) {
                        name.pop();
                    }
                    if is_key_pressed(KeyCode::Enter) && !name.is_empty() {
                        sector.name = name.clone();
                        status = doc
                            .update_sector(sector)
                            .map_or_else(|e| e.into(), |_| "Sector renamed".into());
                        rename_buffer = None;
                    }
                }
            }
        }
        if !preview && sectors_visible {
            for sector in doc.sectors() {
                let x0 = (i32::from(sector.min.0) - origin.0).max(0);
                let y0 = (i32::from(sector.min.1) - origin.1).max(0);
                let x1 = (i32::from(sector.max.0) + 1 - origin.0).min(cols);
                let y1 = (i32::from(sector.max.1) + 1 - origin.1).min(rows);
                if x1 > x0 && y1 > y0 {
                    let x = left + x0 as f32 * size;
                    let y = top + y0 as f32 * size;
                    let w = (x1 - x0) as f32 * size;
                    let h = (y1 - y0) as f32 * size;
                    let tint = if environment_view {
                        let ambient = f32::from(sector.environment.ambient.min(100)) / 100.0;
                        match sector.environment.hazard {
                            0 => Color::new(0.15 + ambient * 0.4, 0.5, 0.9, 0.16),
                            1 => Color::new(0.8, 0.7, 0.1, 0.22),
                            2 => Color::new(0.95, 0.4, 0.1, 0.25),
                            _ => Color::new(0.9, 0.1, 0.1, 0.28),
                        }
                    } else {
                        Color::new(0.15, 0.5, 0.9, 0.13)
                    };
                    let accent = match sector.kind {
                        SectorKind::General => SKYBLUE,
                        SectorKind::SpawnArea => GREEN,
                        SectorKind::Base => GOLD,
                        SectorKind::Objective => ORANGE,
                        SectorKind::Checkpoint => VIOLET,
                    };
                    draw_rectangle(x, y, w, h, tint);
                    draw_rectangle_lines(
                        x,
                        y,
                        w,
                        h,
                        if selected_sector == Some(sector.id) {
                            3.0
                        } else {
                            1.0
                        },
                        accent,
                    );
                    let label_rect = Rect::new(x + 3.0, y + 1.0, (w - 6.0).max(0.0), h);
                    if h >= 16.0 {
                        let name = if sector.kind == SectorKind::General {
                            sector.name.clone()
                        } else {
                            format!("{} | {}", sector.name, sector.kind.label())
                        };
                        draw_status_text(&name, label_rect, accent);
                    }
                    if environment_view && h >= 34.0 && w >= 90.0 {
                        draw_text(
                            format!(
                                "A:{} H:{}",
                                sector.environment.ambient, sector.environment.hazard
                            ),
                            x + 3.0,
                            y + 30.0,
                            13.0,
                            WHITE,
                        );
                    }
                }
            }
        }
        if !preview && tool == 10 {
            if let Some(a) = sector_start {
                let x = i32::from(a.0) - origin.0;
                let y = i32::from(a.1) - origin.1;
                if x >= 0 && y >= 0 && x < cols && y < rows {
                    draw_rectangle_lines(
                        left + x as f32 * size,
                        top + y as f32 * size,
                        size,
                        size,
                        2.0,
                        SKYBLUE,
                    );
                }
            }
        }
        if !preview
            && !ctrl
            && matches!(tool, 1 | 2 | 6 | 7 | 8)
            && canvas.contains(vec2(mouse.0, mouse.1))
        {
            if let Some(a) = anchor {
                let p = (
                    (origin.0 + ((mouse.0 - left) / size) as i32) as u16,
                    (origin.1 + ((mouse.1 - top) / size) as i32) as u16,
                );
                for (x, y) in tools::shape(tool, a, p, doc.edge(), symmetry) {
                    let x = i32::from(x) - origin.0;
                    let y = i32::from(y) - origin.1;
                    if x >= 0 && x < cols && y >= 0 && y < rows {
                        draw_rectangle(
                            left + x as f32 * size,
                            top + y as f32 * size,
                            size,
                            size,
                            Color::new(0.0, 1.0, 0.85, 0.35),
                        );
                    }
                }
            }
        }
        if !graphics.editing
            && !graphics.placing
            && !preview
            && matches!(tool, 5 | 9)
            && ctrl
            && canvas.contains(vec2(mouse.0, mouse.1))
        {
            if let Some(clip) = &clipboard {
                let x = ((mouse.0 - left) / size) as u16;
                let y = ((mouse.1 - top) / size) as u16;
                let p = (origin.0 as u16 + x, origin.1 as u16 + y);
                let w = f32::from(clip.width).min((cols as f32 - f32::from(x)).max(0.0));
                let h = f32::from(clip.height).min((rows as f32 - f32::from(y)).max(0.0));
                for yy in 0..clip.height.min((rows - i32::from(y)).max(0) as u16) {
                    for xx in 0..clip.width.min((cols - i32::from(x)).max(0) as u16) {
                        if !clip.selected(xx, yy) {
                            continue;
                        }
                        let id = clip.cell(xx, yy);
                        let sx = left + f32::from(x + xx) * size;
                        let sy = top + f32::from(y + yy) * size;
                        if id == 0 {
                            draw_rectangle(sx, sy, size, size, BLACK);
                        } else if layer == 0 && id <= 255 {
                            tile(&tex, id as u8, sx, sy, size);
                        } else if !extension.as_ref().zip(extension_tex.as_ref()).is_some_and(
                            |(atlas, tex)| extension_tile(atlas, tex, id, sx, sy, size),
                        ) {
                            draw_rectangle(sx, sy, size, size, DARKGRAY);
                        }
                        draw_rectangle(sx, sy, size, size, Color::new(0.0, 1.0, 0.85, 0.16));
                    }
                }
                draw_rectangle_lines(
                    left + f32::from(x) * size,
                    top + f32::from(y) * size,
                    w * size,
                    h * size,
                    2.0,
                    if clip.fits(doc.edge(), p) { TEAL } else { RED },
                );
            }
        }
        if preview {
            draw_rectangle(canvas.x, canvas.y, canvas.w, canvas.h, BLACK);
            let scale = canvas.w.min(canvas.h) / f32::from(generation_edge);
            if blueprint_mode && show_source {
                if let Some(source) = &blueprint_texture {
                    let side = f32::from(generation_edge) * scale;
                    let ratio = side / source.width().max(source.height());
                    let w = source.width() * ratio;
                    let h = source.height() * ratio;
                    draw_texture_ex(
                        source,
                        canvas.x + (side - w) / 2.0,
                        canvas.y + (side - h) / 2.0,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(vec2(w, h)),
                            ..Default::default()
                        },
                    );
                }
            } else if show_navigation && generated.is_some() && navigation_texture.is_some() {
                if let Some(overlay) = &navigation_texture {
                    draw_texture_ex(
                        overlay,
                        canvas.x,
                        canvas.y,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(vec2(
                                f32::from(generation_edge) * scale,
                                f32::from(generation_edge) * scale,
                            )),
                            ..Default::default()
                        },
                    );
                }
            } else if let Some(cells) = &generated {
                for &((x, y), _) in cells {
                    draw_rectangle(
                        canvas.x + f32::from(x) * scale,
                        canvas.y + f32::from(y) * scale,
                        scale.max(1.0),
                        scale.max(1.0),
                        GREEN,
                    );
                }
            }
        }
        draw_rectangle_lines(canvas.x, canvas.y, canvas.w, canvas.h, 1.0, GRAY);
        draw_rectangle(0.0, screen_height() - 46.0, screen_width(), 46.0, CHROME);
        draw_line(
            0.0,
            screen_height() - 46.0,
            screen_width(),
            screen_height() - 46.0,
            1.0,
            EDGE,
        );
        macro_rules! draw_navigator_panel {
            () => {{
                // Rebuild only for changed geometry, throttled during active edits.
                // Unique document revisions also invalidate the cache on tab swaps.
                let revision = doc.geometry_revision();
                if navigator_texture.is_none()
                    || (navigator_revision != revision && get_time() >= navigator_refresh)
                {
                    navigator_refresh = get_time() + 0.35;
                    navigator_revision = revision;
                    let mut pixels = vec![0u8; 128 * 128 * 4];
                    for pixel in pixels.as_chunks_mut::<4>().0 {
                        pixel.copy_from_slice(&[12, 17, 21, 255]);
                    }
                    let edge = usize::from(doc.edge());
                    for (x, y) in doc.occupied_positions() {
                        let at =
                            (usize::from(y) * 128 / edge * 128 + usize::from(x) * 128 / edge) * 4;
                        pixels[at..at + 4].copy_from_slice(&[112, 170, 125, 255]);
                    }
                    let texture = Texture2D::from_rgba8(128, 128, &pixels);
                    texture.set_filter(FilterMode::Nearest);
                    navigator_texture = Some(texture);
                }
                let frame = Rect::new(nav.x - 5.0, nav.y - 24.0, nav.w + 10.0, nav.h + 42.0);
                draw_rectangle(frame.x, frame.y, frame.w, frame.h, PANEL);
                draw_rectangle_lines(frame.x, frame.y, frame.w, frame.h, 1.0, EDGE);
                draw_panel_header(
                    &headings,
                    "NAVIGATOR",
                    Rect::new(frame.x, frame.y, frame.w, 24.0),
                    if navigator_floating { 30.0 } else { 0.0 },
                );
                draw_status_text(
                    "Drag to pan",
                    Rect::new(nav.x, nav.y + nav.h + 2.0, nav.w, 16.0),
                    INK,
                );
                if let Some(texture) = &navigator_texture {
                    draw_texture_ex(
                        texture,
                        nav.x,
                        nav.y,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(vec2(nav.w, nav.h)),
                            ..Default::default()
                        },
                    );
                }
                let scale = nav.w / f32::from(doc.edge());
                if grid_assist && doc.edge() == 1024 {
                    let inset = 256.0 * scale;
                    draw_rectangle_lines(
                        nav.x + inset,
                        nav.y + inset,
                        inset * 2.0,
                        inset * 2.0,
                        1.5,
                        TEAL,
                    );
                }
                draw_rectangle_lines(
                    nav.x + origin.0 as f32 * scale,
                    nav.y + origin.1 as f32 * scale,
                    cols as f32 * scale,
                    rows as f32 * scale,
                    1.5,
                    GREEN,
                );
            }};
        }
        if show_navigator && !navigator_floating && nav.w > 0.0 {
            draw_navigator_panel!();
        }
        for id in panel_order {
            match id {
                0 if show_navigator && navigator_floating && nav.w > 0.0 => {
                    draw_navigator_panel!();
                    if panel_button(
                        nav.x + nav.w - 24.0,
                        nav.y - 24.0,
                        28.0,
                        "X",
                        false,
                        panel_owner == Some(0),
                    ) {
                        navigator_open = false;
                    }
                    let color = if floating_resize_hover || navigator_resize {
                        GREEN
                    } else {
                        EDGE
                    };
                    for offset in [0.0, 5.0, 10.0] {
                        draw_line(
                            nav.x + nav.w - 14.0 + offset,
                            nav.y + nav.h + 14.0,
                            nav.x + nav.w,
                            nav.y + nav.h + offset,
                            1.0,
                            color,
                        );
                    }
                }
                1 if show_floating_palette => {
                    draw_tileset_palette!(
                        palette_position.x,
                        palette_position.y + 28.0,
                        true,
                        panel_owner == Some(1) && !palette_resize
                    );
                    if panel_button(
                        palette_position.x + palette_width - 30.0,
                        palette_position.y,
                        28.0,
                        "X",
                        false,
                        panel_owner == Some(1),
                    ) {
                        palette_open = false;
                    }
                }
                2 if show_floating_layers => {
                    draw_layers_panel!(
                        layers_position.x,
                        layers_position.y - 306.0,
                        true,
                        panel_owner == Some(2) && !layers_resize
                    );
                    if panel_button(
                        layers_position.x + layers_width - 168.0,
                        layers_position.y,
                        28.0,
                        "X",
                        false,
                        panel_owner == Some(2),
                    ) {
                        layers_open = false;
                    }
                }
                _ => {}
            }
        }
        if show_inspector && !preview {
            let color = if inspector_resize || inspector_hover {
                GREEN
            } else {
                EDGE
            };
            draw_line(panel_x - 4.0, top, panel_x - 4.0, top + height, 2.0, color);
        }
        if reserved > 0.0 {
            let x = panel_x - reserved;
            let color = if navigator_resize || divider_hover {
                GREEN
            } else {
                EDGE
            };
            draw_line(x, top, x, top + height, 2.0, color);
        }
        if dock_hover && is_mouse_button_down(MouseButton::Left) {
            draw_rectangle(
                dock_target.x,
                dock_target.y,
                dock_target.w,
                dock_target.h,
                Color::new(0.25, 0.75, 0.40, 0.20),
            );
            draw_rectangle_lines(
                dock_target.x,
                dock_target.y,
                dock_target.w,
                dock_target.h,
                2.0,
                GREEN,
            );
            draw_text(
                "DOCK",
                dock_target.x + 8.0,
                dock_target.y + 20.0,
                16.0,
                GREEN,
            );
        }
        let bottom = screen_height() - 28.0;
        let tool_name = TOOL_NAMES[usize::from(tool)];
        let hint = if let Some(name) = hovered_tool.filter(|_| !preview) {
            name.to_owned()
        } else if preview {
            format!("GENERATOR seed {seed}: Enter creates second map; Esc cancels")
        } else {
            format!("{tool_name} | layer {layer} | {status}")
        };
        let coordinates = (!navigator_blocks_canvas)
            .then(|| cursor_tile(pointer, canvas, origin, size))
            .flatten()
            .map_or_else(
                || "X:---- Y:----".into(),
                |(x, y)| format!("X:{x:04} Y:{y:04}"),
            );
        let zoom = (size / 16.0 * 100.0) as u32;
        let readout = format!("{coordinates} {zoom:03}%");
        let readout_width = (screen_width() * 0.42).clamp(0.0, 320.0);
        let readout_rect = Rect::new(12.0, bottom - 18.0, readout_width, 24.0);
        if !huge_font
            .as_ref()
            .is_some_and(|f| f.draw(&readout, readout_rect, 1))
            && !short_font
                .as_ref()
                .is_some_and(|f| f.draw(&readout, readout_rect, 1))
        {
            draw_status_text(&readout, readout_rect, GREEN);
        }
        let tile_id = if layer == 0 {
            u16::from(selected)
        } else {
            native_id
        };
        let status_x = 24.0 + readout_width;
        draw_line(
            status_x - 6.0,
            bottom - 16.0,
            status_x - 6.0,
            bottom + 4.0,
            1.0,
            EDGE,
        );
        draw_status_text(
            &format!("Tile {tile_id:03} | {hint}"),
            Rect::new(
                status_x,
                bottom - 15.0,
                screen_width() - status_x - 12.0,
                20.0,
            ),
            INK,
        );
        draw_canvas_size(if preview { generation_edge } else { doc.edge() });
        let shortcuts =
            "Middle drag: pan | Ctrl+Middle: pick tile | Wheel: zoom | View: panels / focus";
        draw_status_text(
            shortcuts,
            Rect::new(184.0, screen_height() - 24.0, screen_width() - 196.0, 20.0),
            GREEN,
        );
        next_frame().await;
    }
}

#[cfg(test)]
mod save_tests {
    use super::*;

    // Diagnostic only: no timing threshold, GPU context, or private artwork.
    // Run in release mode for meaningful comparisons on the same machine.
    #[test]
    #[ignore = "opt-in CPU performance diagnostic"]
    fn benchmark_editor_cpu_paths() {
        use std::{hint::black_box, time::Instant};

        const REPEATS: usize = 40;
        let mut doc = Document::default();
        doc.paint_many(
            (0..1024u16)
                .step_by(16)
                .flat_map(|y| (0..1024u16).step_by(16).map(move |x| ((x, y), 1))),
        );
        let mut sparse = SparseCanvas::default();
        let occupied = sparse.positions(&doc).len();
        assert_eq!(occupied, 4096);

        let start = Instant::now();
        let mut dense_count = 0;
        for _ in 0..REPEATS {
            dense_count = 0;
            for y in 0..256u16 {
                for x in 0..320u16 {
                    if black_box(&doc).get((x, y)) != 0 {
                        dense_count += 1;
                    }
                }
            }
            black_box(dense_count);
        }
        let dense_time = start.elapsed();
        let start = Instant::now();
        let mut sparse_count = 0;
        for _ in 0..REPEATS {
            sparse_count = black_box(sparse.positions(&doc))
                .iter()
                .filter(|&&(x, y)| x < 320 && y < 256)
                .count();
            black_box(sparse_count);
        }
        let sparse_time = start.elapsed();
        assert_eq!(dense_count, sparse_count);
        assert_eq!(dense_count, 320);

        let saved = doc.encode_native();
        let revision = doc.content_revision();
        let start = Instant::now();
        for _ in 0..REPEATS {
            assert_eq!(black_box(&doc).encode_native(), saved);
        }
        let serialize_time = start.elapsed();
        let start = Instant::now();
        for _ in 0..REPEATS {
            assert_eq!(black_box(&doc).content_revision(), revision);
        }
        let cached_time = start.elapsed();

        eprintln!("CPU diagnostic: {REPEATS} iterations, {occupied} occupied cells");
        eprintln!("Viewport occupancy: dense {dense_time:?}; sparse {sparse_time:?}");
        eprintln!("Unchanged map: serialize {serialize_time:?}; revision {cached_time:?}");
        eprintln!("GPU frame rate is not measured by this diagnostic.");
    }

    #[test]
    fn sparse_canvas_preserves_layer_coverage_order_and_revision_changes() {
        let mut doc = Document::default();
        let mut cache = SparseCanvas::default();
        assert!(cache.positions(&doc).is_empty());
        doc.paint((5, 2), 1);
        doc.paint((1, 4), 2);
        doc.set_layer_tile(1, (5, 2), 256);
        doc.set_layer_tile(3, (2, 2), 1);
        assert_eq!(cache.positions(&doc), &[(2, 2), (5, 2), (1, 4)]);
        doc.undo();
        assert_eq!(cache.positions(&doc), &[(5, 2), (1, 4)]);
        doc.redo();
        assert_eq!(cache.positions(&doc), &[(2, 2), (5, 2), (1, 4)]);
        assert!(cache.positions(&Document::default()).is_empty());
    }

    #[test]
    fn collision_row_spans_preserve_every_mask_pattern() {
        assert_eq!(mask_row_spans(0).count(), 0);
        assert_eq!(mask_row_spans(u16::MAX).collect::<Vec<_>>(), [(0, 16)]);
        for row in 0..=u16::MAX {
            let mut reconstructed = 0u32;
            for (start, length) in mask_row_spans(row) {
                assert!(length > 0 && start + length <= 16);
                let span = ((1u32 << length) - 1) << start;
                assert_eq!(reconstructed & span, 0);
                reconstructed |= span;
            }
            assert_eq!(reconstructed, u32::from(row));
        }
    }

    #[test]
    fn shortened_tabs_preserve_unsaved_marker_and_unicode() {
        let measure = |s: &str| s.chars().count() as f32;
        assert_eq!(fit_tab_name("map", true, 5.0, measure), "map *");
        assert_eq!(fit_tab_name("éabcdef", true, 7.0, measure), "éa... *");
        assert_eq!(fit_tab_name("long filename", true, 2.0, measure), "*");
        assert_eq!(fit_tab_name("long filename", false, 5.0, measure), "lo...");
        assert_eq!(fit_tab_name("map", true, 0.0, measure), "");
    }

    #[test]
    fn contextual_controls_fit_toolbar_or_fall_back_to_sidebar() {
        let left = 130.0;
        let top = 180.0;
        for width in [120.0, 299.0, 300.0, 431.0, 432.0, 800.0] {
            let brush = context_control_position(left, top, width, false);
            let symmetry = context_control_position(left, top, width, true);
            if brush.y == 120.0 {
                assert!(brush.x + 160.0 <= left + width);
            } else {
                assert_eq!(brush, vec2(8.0, top + 424.0));
            }
            if symmetry.y == 120.0 {
                assert!(symmetry.x + 108.0 <= left + width);
                assert!(brush.x + 160.0 <= symmetry.x);
            } else {
                assert_eq!(symmetry, vec2(8.0, top + 390.0));
            }
        }
    }

    #[test]
    fn status_text_stays_inside_its_segment() {
        let measure = |s: &str| s.chars().count() as f32;
        assert_eq!(fit_status_text("Ready", 5.0, measure), "Ready");
        assert_eq!(fit_status_text("éabcde", 5.0, measure), "éa...");
        assert_eq!(fit_status_text("Ready", 3.0, measure), "...");
        assert_eq!(fit_status_text("Ready", 2.0, measure), "");
    }

    #[test]
    fn cursor_coordinates_follow_pan_zoom_and_canvas_bounds() {
        let canvas = Rect::new(38.0, 180.0, 80.0, 64.0);
        assert_eq!(
            cursor_tile(vec2(38.0, 180.0), canvas, (35, 4), 8.0),
            Some((35, 4))
        );
        assert_eq!(
            cursor_tile(vec2(55.0, 205.0), canvas, (35, 4), 8.0),
            Some((37, 7))
        );
        assert_eq!(
            cursor_tile(vec2(55.0, 205.0), canvas, (35, 4), 16.0),
            Some((36, 5))
        );
        assert_eq!(cursor_tile(vec2(37.0, 180.0), canvas, (35, 4), 8.0), None);
        assert_eq!(cursor_tile(vec2(118.0, 244.0), canvas, (35, 4), 8.0), None);
    }

    #[test]
    fn selected_tile_type_respects_legacy_ids_and_native_collision() {
        assert_eq!(selected_tile_type(164, 0, None), "Door");
        assert_eq!(selected_tile_type(175, 0, None), "Fly over");
        assert_eq!(selected_tile_type(177, 0, None), "Fly under");
        assert_eq!(selected_tile_type(220, 0, None), "Wormhole");
        assert_eq!(selected_tile_type(1, 0, None), "Solid");
        assert_eq!(selected_tile_type(1, 1, None), "Passable");
        assert_eq!(selected_tile_type(1, 3, None), "Solid");
        let mut atlas = tileset::Extension::default();
        atlas.properties.insert(
            1,
            tileset::Properties {
                collision: 1,
                order: 1,
                ..Default::default()
            },
        );
        assert_eq!(
            selected_tile_type(1, 0, Some(&atlas)),
            "Fly over / Passable"
        );
        atlas
            .collision_masks
            .insert(1, tileset::CollisionMask([0x00ff; 16]));
        assert_eq!(
            selected_tile_type(1, 0, Some(&atlas)),
            "Fly over / Shaped collision"
        );
    }

    #[test]
    fn desktop_menus_fit_normal_and_narrow_windows() {
        for window in [640.0, 800.0, 1440.0, 1920.0] {
            let width = desktop_menu_width(window);
            let last = 8.0 + 6.0 * (width + 4.0);
            assert!(last + width <= window - 8.0);
            let (x, dropdown_width) = desktop_dropdown(window, last);
            assert!(x >= 8.0);
            assert!(x + dropdown_width <= window - 8.0);
        }
        assert_eq!(desktop_menu_width(1440.0), 108.0);
    }

    #[test]
    fn bitmap_text_fits_only_at_whole_pixel_scales() {
        let rect = Rect::new(0.0, 0.0, 72.0, 20.0);
        assert_eq!(bitmap_fit("File", rect, (8, 8), 0), Some(2.0));
        assert_eq!(bitmap_fit("Window", rect, (8, 8), 1), Some(1.0));
        assert_eq!(bitmap_fit("Window", rect, (16, 24), 1), None);
        assert_eq!(bitmap_fit("too much text", rect, (8, 8), 0), None);
        assert_eq!(bitmap_fit("non-ASCII: é", rect, (8, 8), 0), None);
        assert_eq!(bitmap_fit("File", rect, (8, 8), 8), None);
    }

    #[test]
    fn workspace_preferences_reject_invalid_values() {
        let old = parse_workspace_preferences("1 200 0 180 230 414 1 0").unwrap();
        assert_eq!(&old[8..14], &[0.0, 150.0, 240.0, 0.0, 150.0, 360.0]);
        let new = parse_workspace_preferences("1 200 0 180 230 414 1 0 1 300 400").unwrap();
        assert_eq!(&new[8..14], &[1.0, 300.0, 400.0, 0.0, 150.0, 360.0]);
        let full =
            parse_workspace_preferences("1 200 0 180 230 414 1 0 1 300 400 1 200 260").unwrap();
        assert_eq!(&full[11..14], &[1.0, 200.0, 260.0]);
        assert_eq!(&full[14..17], &[0.0, 1.0, 2.0]);
        assert_eq!(full[17], 20.0);
        assert_eq!(full[18], 402.0);
        assert_eq!(&full[19..], &[1.0, 1.0]);
        let stacked =
            parse_workspace_preferences("1 200 0 180 230 414 1 0 1 300 400 1 200 260 2 0 1")
                .unwrap();
        assert_eq!(&stacked[14..17], &[2.0, 0.0, 1.0]);
        assert!(
            parse_workspace_preferences("1 200 0 180 230 414 1 0 1 300 400 1 200 260 2 2 1")
                .is_none()
        );
        assert!(parse_workspace_preferences("1 200 0 180 230 414 1 0 1 NaN 400").is_none());
        assert!(parse_workspace_preferences("1 200").is_none());
        assert!(parse_workspace_preferences("1 NaN 0 180 230 414 1 0").is_none());
        assert!(parse_workspace_preferences("1 inf 0 180 230 414 1 0").is_none());
    }

    #[test]
    fn legacy_conversion_preserves_source_and_upgrades_unused_wall_art() {
        let root = std::env::temp_dir().join(format!("eternal-conversion-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut palette = image::RgbImage::new(304, 160);
        for y in 0..16 {
            for x in 0..=y {
                palette.put_pixel(x, y, image::Rgb([255, 255, 255]));
                palette.put_pixel(16 + x, y, image::Rgb([255, 255, 255]));
            }
        }
        let mut bmp = std::io::Cursor::new(Vec::new());
        palette.write_to(&mut bmp, image::ImageFormat::Bmp).unwrap();
        let mut doc = Document::parse(&bmp.into_inner()).unwrap();
        doc.paint((10, 20), 1);
        let legacy = doc.encode();
        let source = root.join("arena.lvl");
        let target = root.join("arena.elvl");
        write_new(&source, &legacy).unwrap();
        let doc = Document::parse(&legacy).unwrap();
        let mut graphics = graphics_browser::Browser::default();
        let (_, count) = convert_legacy(&doc, &mut graphics, None, &target, &root).unwrap();
        assert_eq!(count, 2);
        assert_eq!(std::fs::read(&source).unwrap(), legacy);
        let reopened = Document::parse_native(&std::fs::read(&target).unwrap()).unwrap();
        assert_eq!(reopened.local_legacy_bytes(), legacy);
        assert_eq!(reopened.metadata().tileset, "arena.etz");
        let atlas =
            tileset::Extension::parse(&std::fs::read(root.join("arena.etz")).unwrap()).unwrap();
        for id in [1, 2] {
            assert!(atlas.collision_masks[&id].solid(0, 15));
            assert!(!atlas.collision_masks[&id].solid(15, 0));
        }
        assert!(convert_legacy(&doc, &mut graphics, None, &target, &root).is_err());
        assert_eq!(std::fs::read(&source).unwrap(), legacy);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn native_save_replaces_map_without_overwriting_existing_assets() {
        let root = std::env::temp_dir().join(format!("eternal-native-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let map = root.join("arena.elvl");
        let old = root.join("arena.etz");
        write_new(&old, b"old atlas").unwrap();
        write_new(&map, b"old map").unwrap();
        let next = sidecar_path(&map, "etz", true).unwrap();
        assert_ne!(next, old);
        publish_arena(
            &map,
            &[(next.clone(), b"new atlas".to_vec())],
            b"new map",
            true,
        )
        .unwrap();
        assert_eq!(std::fs::read(&map).unwrap(), b"new map");
        assert_eq!(std::fs::read(&old).unwrap(), b"old atlas");
        assert_eq!(std::fs::read(&next).unwrap(), b"new atlas");
        assert!(publish_arena(&map, &[(next, b"bad".to_vec())], b"bad map", true).is_err());
        assert_eq!(std::fs::read(&map).unwrap(), b"new map");
        let fresh = sidecar_path(&map, "etz", true).unwrap();
        let missing = root.join("missing").join("asset.egfx");
        assert!(publish_arena(
            &map,
            &[(fresh.clone(), vec![1]), (missing, vec![2])],
            b"bad map",
            true
        )
        .is_err());
        assert!(!fresh.exists());
        assert_eq!(std::fs::read(&map).unwrap(), b"new map");
        std::fs::remove_dir_all(root).unwrap();
    }
}
