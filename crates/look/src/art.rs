//! Tile and ship pictures.
//!
//! The original SubSpace/Continuum graphics are built into the program
//! (`assets/graphics`). A `graphics` folder next to the program overrides
//! any of them file by file (ship packs, custom tilesets), and a tileset
//! built into the `.lvl` map overrides the tiles. Simple stand-in pictures
//! remain only as a last resort if a picture cannot be read.
//!
//! Layouts (the original files):
//! - `tiles.bm2`: 19 columns x 10 rows of 16 x 16 tiles; tile id `n` is
//!   picture number `n - 1`, counting left to right, top to bottom.
//! - `ships.bm2`: for each of the 8 ships, 4 rows of 10 frames (40 facing
//!   directions, direction 0 = up, clockwise); frames are square, so the
//!   frame size is the image width / 10. Pure black is see-through.
//!
//! Everything here works on plain RGBA pixel buffers so it can be tested
//! without opening a window.

use std::path::{Path, PathBuf};

/// Tile edge in pixels.
pub const TILE: u32 = 16;
/// Tiles per row in a tileset.
pub const TILESET_COLUMNS: u32 = 19;
/// Number of pictures in a tileset (ids 1..=190).
pub const TILESET_TILES: u32 = 190;
/// Facing directions per ship.
pub const DIRECTIONS: u32 = 40;

/// An RGBA picture in memory (4 bytes per pixel, rows top to bottom).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Rgba {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; (width * height * 4) as usize],
        }
    }

    pub fn put(&mut self, x: u32, y: u32, c: [u8; 4]) {
        if x < self.width && y < self.height {
            let i = ((y * self.width + x) * 4) as usize;
            self.pixels[i..i + 4].copy_from_slice(&c);
        }
    }

    /// The pixel at `(x, y)`; black outside the picture (e.g. a small
    /// replacement gradient in a ship pack).
    pub fn get(&self, x: u32, y: u32) -> [u8; 4] {
        if x >= self.width || y >= self.height {
            return [0, 0, 0, 255];
        }
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }

    /// Make every pure-black pixel see-through (how the original marks
    /// transparency in ship and object pictures).
    pub fn black_to_transparent(&mut self) {
        for px in self.pixels.as_chunks_mut::<4>().0 {
            if px[0] == 0 && px[1] == 0 && px[2] == 0 {
                px[3] = 0;
            }
        }
    }
}

/// Where the pictures came from (shown on screen so the owner can tell).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    StandIn,
    BuiltIn,
    File(PathBuf),
    MapTileset,
}

/// A picture cut into equal frames, `columns` x `rows`.
pub struct Sheet {
    pub image: Rgba,
    pub columns: u32,
    pub rows: u32,
}

impl Sheet {
    pub fn frame_size(&self) -> (u32, u32) {
        (
            self.image.width / self.columns,
            self.image.height / self.rows,
        )
    }

    pub fn frames(&self) -> u32 {
        self.columns * self.rows
    }

    /// Pixel rectangle of frame `i` (counting left to right, top to bottom).
    pub fn frame_rect(&self, i: u32) -> (u32, u32, u32, u32) {
        let (w, h) = self.frame_size();
        let i = i % self.frames();
        ((i % self.columns) * w, (i / self.columns) * h, w, h)
    }
}

/// Animation frame for a looping animation of `frames` frames that takes
/// `duration` ticks per loop (as the reference client computes it).
pub fn animation_frame(tick: u64, frames: u32, duration: u32) -> u32 {
    let per = (duration / frames.max(1)).max(1) as u64;
    ((tick / per) % frames.max(1) as u64) as u32
}

/// Map objects drawn from their own pictures, with their timings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Object {
    SmallAsteroid,
    LargeAsteroid,
    SmallAsteroid2,
    SpaceStation,
    Wormhole,
    Goal,
    Flag,
}

impl Object {
    pub const ALL: [Object; 7] = [
        Object::SmallAsteroid,
        Object::LargeAsteroid,
        Object::SmallAsteroid2,
        Object::SpaceStation,
        Object::Wormhole,
        Object::Goal,
        Object::Flag,
    ];

    /// File name, built-in bytes, frame grid and ticks per animation loop.
    pub fn spec(self) -> (&'static str, &'static [u8], u32, u32, u32) {
        match self {
            Object::SmallAsteroid => (
                "over1.bm2",
                include_bytes!("../../../assets/graphics/over1.bm2"),
                15,
                2,
                150,
            ),
            Object::LargeAsteroid => (
                "over2.bm2",
                include_bytes!("../../../assets/graphics/over2.bm2"),
                10,
                3,
                150,
            ),
            Object::SmallAsteroid2 => (
                "over3.bm2",
                include_bytes!("../../../assets/graphics/over3.bm2"),
                15,
                2,
                150,
            ),
            Object::SpaceStation => (
                "over4.bm2",
                include_bytes!("../../../assets/graphics/over4.bm2"),
                5,
                2,
                100,
            ),
            Object::Wormhole => (
                "over5.bm2",
                include_bytes!("../../../assets/graphics/over5.bm2"),
                4,
                6,
                250,
            ),
            Object::Goal => (
                "goal.bm2",
                include_bytes!("../../../assets/graphics/goal.bm2"),
                9,
                2,
                50,
            ),
            Object::Flag => (
                "flag.bm2",
                include_bytes!("../../../assets/graphics/flag.bm2"),
                10,
                2,
                100,
            ),
        }
    }

    /// Ticks for one loop of the animation.
    pub fn duration(self) -> u32 {
        self.spec().4
    }

    /// Frames in one loop (goals and flags: one row per side).
    pub fn loop_frames(self, sheet: &Sheet) -> u32 {
        match self {
            Object::Goal | Object::Flag => sheet.columns,
            _ => sheet.frames(),
        }
    }
}

/// HUD and effect pictures (layouts from nullspace-rs `game_sprites.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    /// `engyfont.bm2`: digits 0-9, 16 x 24 each.
    EnergyFont,
    /// `hlthbar.bm2`: the energy bar frame (2 pictures; the first is used).
    HealthBar,
    /// `gradient.bm2`: 14 x 8 one-pixel colours for the energy bars.
    Gradient,
    /// `explode1.bm2`: ship explosion, 36 frames over 72 ticks.
    Explosion,
    /// `warp.bm2`: the flash when a ship appears, 18 frames over 54 ticks.
    Flash,
    /// Weapons and their effects (grids from nullspace-rs `game_sprites.rs`).
    Bullets,
    Bombs,
    Mines,
    Shrapnel,
    BulletExplosion,
    BombExplosion,
    EmpExplosion,
    Repel,
    Trail,
    Brick,
    WarpPoint,
    BombFlash,
    /// `Icons.bm2`: weapon and item indicators (9 x 6).
    Icons,
    /// `icondoor.bm2`: the small numbers on item indicators (12 x 2).
    IconFont,
    Super,
    Shield,
    /// `dropflag.bm2`: the spinning flag beside the flag drop timer, 10
    /// frames.
    DropFlag,
    /// `king.bm2`: the crown behind a pilot's name, 10 frames.
    King,
    /// `kingex.bm2`: the crown beside its timer, 10 frames.
    KingTimer,
    /// `disp.bm2`: the display under the energy number, top right.
    Disp,
    /// `led.bm2` (red), `ledblue.bm2`, `ledgreen.bm2`: digits 0-9, 7 x 10.
    LedRed,
    LedBlue,
    LedGreen,
    /// `exhaust.bm2`: engine exhaust puff, 19 frames (row 0 used).
    Exhaust,
    /// `rocket.bm2`: rocket flame, 26 frames.
    Rocket,
    /// `prizes.bm2`: a green on the map, 10 frames over 100 ticks.
    Prizes,
    /// `colors.bm2`: radar colours, one row per kind, cycling across.
    Colors,
    /// `turret.bm2`: a rider's turret on its carrier, 40 x 40 with its
    /// ring, one frame per facing direction (8 x 5); the owner's choice for
    /// the whole game (2026-12-02).
    Turret,
}

impl Effect {
    pub const ALL: [Effect; 33] = [
        Effect::EnergyFont,
        Effect::HealthBar,
        Effect::Gradient,
        Effect::Explosion,
        Effect::Flash,
        Effect::Bullets,
        Effect::Bombs,
        Effect::Mines,
        Effect::Shrapnel,
        Effect::BulletExplosion,
        Effect::BombExplosion,
        Effect::EmpExplosion,
        Effect::Repel,
        Effect::Trail,
        Effect::Brick,
        Effect::WarpPoint,
        Effect::BombFlash,
        Effect::Icons,
        Effect::IconFont,
        Effect::Super,
        Effect::Shield,
        Effect::DropFlag,
        Effect::King,
        Effect::KingTimer,
        Effect::Disp,
        Effect::LedRed,
        Effect::LedBlue,
        Effect::LedGreen,
        Effect::Exhaust,
        Effect::Rocket,
        Effect::Prizes,
        Effect::Colors,
        Effect::Turret,
    ];

    /// File name, built-in bytes and frame grid.
    pub fn spec(self) -> (&'static str, &'static [u8], u32, u32) {
        match self {
            Effect::EnergyFont => (
                "engyfont.bm2",
                include_bytes!("../../../assets/graphics/engyfont.bm2"),
                10,
                1,
            ),
            Effect::HealthBar => (
                "hlthbar.bm2",
                include_bytes!("../../../assets/graphics/hlthbar.bm2"),
                2,
                1,
            ),
            Effect::Gradient => (
                "gradient.bm2",
                include_bytes!("../../../assets/graphics/gradient.bm2"),
                14,
                8,
            ),
            Effect::Explosion => (
                "explode1.bm2",
                include_bytes!("../../../assets/graphics/explode1.bm2"),
                6,
                6,
            ),
            Effect::Flash => (
                "warp.bm2",
                include_bytes!("../../../assets/graphics/warp.bm2"),
                6,
                3,
            ),
            Effect::Bullets => (
                "bullets.bm2",
                include_bytes!("../../../assets/graphics/bullets.bm2"),
                4,
                10,
            ),
            Effect::Bombs => (
                "bombs.bm2",
                include_bytes!("../../../assets/graphics/bombs.bm2"),
                10,
                13,
            ),
            Effect::Mines => (
                "mines.bm2",
                include_bytes!("../../../assets/graphics/mines.bm2"),
                10,
                8,
            ),
            Effect::Shrapnel => (
                "shrapnel.bm2",
                include_bytes!("../../../assets/graphics/shrapnel.bm2"),
                10,
                6,
            ),
            Effect::BulletExplosion => (
                "explode0.bm2",
                include_bytes!("../../../assets/graphics/explode0.bm2"),
                7,
                1,
            ),
            Effect::BombExplosion => (
                "explode2.bm2",
                include_bytes!("../../../assets/graphics/explode2.bm2"),
                4,
                11,
            ),
            Effect::EmpExplosion => (
                "empburst.bm2",
                include_bytes!("../../../assets/graphics/empburst.bm2"),
                5,
                2,
            ),
            Effect::Repel => (
                "repel.bm2",
                include_bytes!("../../../assets/graphics/repel.bm2"),
                5,
                2,
            ),
            Effect::Trail => (
                "trail.bm2",
                include_bytes!("../../../assets/graphics/trail.bm2"),
                10,
                5,
            ),
            Effect::Brick => (
                "wall.bm2",
                include_bytes!("../../../assets/graphics/wall.bm2"),
                10,
                2,
            ),
            Effect::WarpPoint => (
                "warppnt.bm2",
                include_bytes!("../../../assets/graphics/warppnt.bm2"),
                10,
                1,
            ),
            Effect::BombFlash => (
                "bombflsh.bm2",
                include_bytes!("../../../assets/graphics/bombflsh.bm2"),
                6,
                1,
            ),
            Effect::Icons => (
                "Icons.bm2",
                include_bytes!("../../../assets/graphics/Icons.bm2"),
                9,
                6,
            ),
            Effect::IconFont => (
                "icondoor.bm2",
                include_bytes!("../../../assets/graphics/icondoor.bm2"),
                12,
                2,
            ),
            Effect::Super => (
                "super.bm2",
                include_bytes!("../../../assets/graphics/super.bm2"),
                10,
                1,
            ),
            Effect::Shield => (
                "shield.bm2",
                include_bytes!("../../../assets/graphics/shield.bm2"),
                10,
                1,
            ),
            Effect::DropFlag => (
                "dropflag.bm2",
                include_bytes!("../../../assets/graphics/dropflag.bm2"),
                10,
                1,
            ),
            Effect::King => (
                "king.bm2",
                include_bytes!("../../../assets/graphics/king.bm2"),
                10,
                1,
            ),
            Effect::KingTimer => (
                "kingex.bm2",
                include_bytes!("../../../assets/graphics/kingex.bm2"),
                10,
                1,
            ),
            Effect::Disp => (
                "disp.bm2",
                include_bytes!("../../../assets/graphics/disp.bm2"),
                1,
                1,
            ),
            Effect::LedRed => (
                "led.bm2",
                include_bytes!("../../../assets/graphics/led.bm2"),
                10,
                1,
            ),
            Effect::LedBlue => (
                "ledblue.bm2",
                include_bytes!("../../../assets/graphics/ledblue.bm2"),
                10,
                1,
            ),
            Effect::LedGreen => (
                "ledgreen.bm2",
                include_bytes!("../../../assets/graphics/ledgreen.bm2"),
                10,
                1,
            ),
            Effect::Exhaust => (
                "exhaust.bm2",
                include_bytes!("../../../assets/graphics/exhaust.bm2"),
                19,
                2,
            ),
            Effect::Rocket => (
                "rocket.bm2",
                include_bytes!("../../../assets/graphics/rocket.bm2"),
                13,
                2,
            ),
            Effect::Prizes => (
                "prizes.bm2",
                include_bytes!("../../../assets/graphics/prizes.bm2"),
                10,
                1,
            ),
            Effect::Colors => (
                "colors.bm2",
                include_bytes!("../../../assets/graphics/colors.bm2"),
                1,
                1,
            ),
            Effect::Turret => (
                "turret.bm2",
                include_bytes!("../../../assets/graphics/turret.bm2"),
                8,
                5,
            ),
        }
    }
}

const BUILT_IN_TILES: &[u8] = include_bytes!("../../../assets/graphics/tiles.bm2");
const BUILT_IN_SHIPS: &[u8] = include_bytes!("../../../assets/graphics/ships.bm2");
const BUILT_IN_NIGHTWASP: &[u8] = include_bytes!("../../../assets/graphics/nightwasp.png");
/// The pictures the game draws with.
pub struct Art {
    pub tiles: Rgba,
    pub tiles_source: Source,
    pub ships: Rgba,
    pub ships_source: Source,
    /// The 9th ship (not in `ships.bm2`): 10 x 4 frames like one ship's rows.
    pub nightwasp: Rgba,
    /// One sheet per [`Object`], in `Object::ALL` order.
    pub objects: Vec<Sheet>,
    /// One sheet per [`Effect`], in `Effect::ALL` order.
    pub effects: Vec<Sheet>,
}

/// The tile pictures for a map (see [`Art::tileset_for_map`]).
pub fn tileset_for(map_bytes: &[u8]) -> Rgba {
    Art::tileset_for_map(map_bytes)
}

impl Art {
    /// `map_bytes` is the `.lvl` file, which may carry its own tileset.
    /// The tile pictures for a map: its own tileset, else Continuum's.
    pub fn tileset_for_map(map_bytes: &[u8]) -> Rgba {
        let mut t = tileset_from_lvl(map_bytes)
            .or_else(|| pick(&graphics_folders(), "tiles.bm2", BUILT_IN_TILES).map(|(t, _)| t))
            .unwrap_or_else(stand_in_tileset);
        t.black_to_transparent();
        t
    }

    pub fn load(map_bytes: &[u8]) -> Self {
        Self::load_from(map_bytes, &graphics_folders())
    }

    pub fn load_from(map_bytes: &[u8], folders: &[PathBuf]) -> Self {
        let (mut tiles, tiles_source) = match tileset_from_lvl(map_bytes) {
            Some(t) => (t, Source::MapTileset),
            None => pick(folders, "tiles.bm2", BUILT_IN_TILES)
                .unwrap_or((stand_in_tileset(), Source::StandIn)),
        };
        tiles.black_to_transparent();
        let (mut ships, ships_source) = pick(folders, "ships.bm2", BUILT_IN_SHIPS)
            .unwrap_or((stand_in_ships(), Source::StandIn));
        ships.black_to_transparent();
        let mut nightwasp = pick(folders, "nightwasp.png", BUILT_IN_NIGHTWASP)
            .map(|(img, _)| img)
            .unwrap_or_else(|| Rgba::new(360, 144));
        nightwasp.black_to_transparent();
        let objects = Object::ALL
            .iter()
            .map(|o| {
                let (name, bytes, columns, rows, _) = o.spec();
                let mut image = pick(folders, name, bytes)
                    .map(|(img, _)| img)
                    .unwrap_or_else(|| Rgba::new(columns * 16, rows * 16));
                image.black_to_transparent();
                Sheet {
                    image,
                    columns,
                    rows,
                }
            })
            .collect();
        let effects = Effect::ALL
            .iter()
            .map(|e| {
                let (name, bytes, columns, rows) = e.spec();
                let mut image = pick(folders, name, bytes)
                    .map(|(img, _)| img)
                    .unwrap_or_else(|| Rgba::new(columns, rows));
                // The gradient and colours are tables, not pictures.
                if *e != Effect::Gradient && *e != Effect::Colors {
                    image.black_to_transparent();
                }
                Sheet {
                    image,
                    columns,
                    rows,
                }
            })
            .collect();
        Self {
            tiles,
            tiles_source,
            ships,
            ships_source,
            nightwasp,
            objects,
            effects,
        }
    }

    pub fn object(&self, o: Object) -> &Sheet {
        &self.objects[Object::ALL.iter().position(|x| *x == o).unwrap()]
    }

    pub fn effect(&self, e: Effect) -> &Sheet {
        &self.effects[Effect::ALL.iter().position(|x| *x == e).unwrap()]
    }

    /// Frame size of one ship picture.
    pub fn ship_frame(&self) -> u32 {
        self.ships.width / 10
    }
}

/// A picture from a `graphics` folder (also accepting `.bmp` and any
/// capitalisation), else the built-in one.
fn pick(folders: &[PathBuf], name: &str, built_in: &[u8]) -> Option<(Rgba, Source)> {
    let stem = name.trim_end_matches(".bm2");
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().to_lowercase();
            if file.eq_ignore_ascii_case(name) || file.eq_ignore_ascii_case(&format!("{stem}.bmp"))
            {
                if let Some(img) = decode_file(&entry.path()) {
                    return Some((img, Source::File(entry.path())));
                }
            }
        }
    }
    decode(built_in).map(|img| (img, Source::BuiltIn))
}

/// Folders searched for original graphics: `graphics` next to the program,
/// then `graphics` in the current folder.
fn graphics_folders() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            v.push(dir.join("graphics"));
        }
    }
    v.push(PathBuf::from("graphics"));
    v
}

/// Original Sniper resource 142 is ten 16x16 frames in a horizontal strip.
pub fn sniper_bonus_sheet(path: &Path) -> Option<Rgba> {
    let mut image = decode_file(path)?;
    if (image.width, image.height) != (160, 16) {
        return None;
    }
    image.black_to_transparent();
    Some(image)
}

pub fn decode_file(path: &Path) -> Option<Rgba> {
    decode(&std::fs::read(path).ok()?)
}

/// Decode a BMP (the `.bm2` files are BMPs) or PNG.
pub fn decode(bytes: &[u8]) -> Option<Rgba> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(Rgba {
        width: img.width(),
        height: img.height(),
        pixels: img.into_raw(),
    })
}

/// The tileset bitmap built into a `.lvl` file, if it has one.
pub fn tileset_from_lvl(bytes: &[u8]) -> Option<Rgba> {
    if !bytes.starts_with(b"BM") || bytes.len() < 6 {
        return None;
    }
    let len = u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
    decode(bytes.get(..len)?)
}

/// Pixel rectangle `(x, y, w, h)` of tile id `id` in a tileset.
pub fn tile_rect(id: u8) -> Option<(u32, u32, u32, u32)> {
    let n = id as u32;
    if n == 0 || n > TILESET_TILES {
        return None;
    }
    let i = n - 1;
    Some((
        (i % TILESET_COLUMNS) * TILE,
        (i / TILESET_COLUMNS) * TILE,
        TILE,
        TILE,
    ))
}

/// Pixel rectangle of ship `ship` (0..8) facing `direction` (0..40).
pub fn ship_rect(frame: u32, ship: u32, direction: u32) -> (u32, u32, u32, u32) {
    let row = ship * 4 + direction / 10;
    ((direction % 10) * frame, row * frame, frame, frame)
}

/// Stand-in colour for a tile id, roughly like the original look.
fn tile_colour(id: u32) -> [u8; 4] {
    match id {
        162..=169 => [120, 70, 150, 255], // doors
        170 => [230, 200, 40, 255],       // flag
        171 => [20, 70, 30, 255],         // safe zone
        172 => [140, 40, 40, 255],        // goal
        173..=190 => [70, 70, 90, 255],   // fly-over / fly-under
        _ => {
            // Regular walls: blue-grey, varied a little by id.
            let v = (id * 37 % 40) as u8;
            [80 + v, 90 + v, 130 + v, 255]
        }
    }
}

/// A tileset of plain bevelled squares in the original layout.
pub fn stand_in_tileset() -> Rgba {
    let rows = TILESET_TILES.div_ceil(TILESET_COLUMNS);
    let mut img = Rgba::new(TILESET_COLUMNS * TILE, rows * TILE);
    for id in 1..=TILESET_TILES {
        let (x0, y0, _, _) = tile_rect(id as u8).unwrap();
        let c = tile_colour(id);
        for y in 0..TILE {
            for x in 0..TILE {
                let edge = x == 0 || y == 0 || x == TILE - 1 || y == TILE - 1;
                let light = x == 0 || y == 0;
                let px = if !edge {
                    c
                } else if light {
                    [
                        c[0].saturating_add(50),
                        c[1].saturating_add(50),
                        c[2].saturating_add(50),
                        255,
                    ]
                } else {
                    [c[0] / 2, c[1] / 2, c[2] / 2, 255]
                };
                img.put(x0 + x, y0 + y, px);
            }
        }
    }
    img
}

/// Ship colours for the stand-in pictures (Warbird ... Shark).
const SHIP_COLOURS: [[u8; 4]; 8] = [
    [90, 220, 90, 255],
    [230, 90, 70, 255],
    [90, 160, 240, 255],
    [220, 200, 80, 255],
    [200, 120, 230, 255],
    [150, 150, 150, 255],
    [240, 150, 60, 255],
    [80, 220, 210, 255],
];

/// Simple arrow-head ships in the original sheet layout (36 x 36 frames).
pub fn stand_in_ships() -> Rgba {
    const F: u32 = 36;
    let mut img = Rgba::new(10 * F, 8 * 4 * F);
    for ship in 0..8 {
        for d in 0..DIRECTIONS {
            let (fx, fy, _, _) = ship_rect(F, ship, d);
            let a = (d as f32) * std::f32::consts::TAU / DIRECTIONS as f32;
            let (s, c) = a.sin_cos();
            // Points in a frame centred on (0, 0), "up" = (0, -1).
            let rot = |x: f32, y: f32| (x * c - y * s, x * s + y * c);
            let nose = rot(0.0, -14.0);
            let left = rot(-10.0, 11.0);
            let right = rot(10.0, 11.0);
            let notch = rot(0.0, 5.0);
            for py in 0..F {
                for px in 0..F {
                    let p = (px as f32 - 17.5, py as f32 - 17.5);
                    let inside =
                        in_triangle(p, nose, left, notch) || in_triangle(p, nose, notch, right);
                    if inside {
                        let col = SHIP_COLOURS[ship as usize];
                        img.put(fx + px, fy + py, col);
                    }
                }
            }
        }
    }
    img
}

fn in_triangle(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let cross = |o: (f32, f32), u: (f32, f32), v: (f32, f32)| {
        (u.0 - o.0) * (v.1 - o.1) - (u.1 - o.1) * (v.0 - o.0)
    };
    let (d1, d2, d3) = (cross(a, b, p), cross(b, c, p), cross(c, a, p));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every built-in HUD/weapon picture is a real bitmap that splits into
    /// its frame grid, and weapon pictures have a see-through (black)
    /// background in every frame: a stray picture (as a PNG of another
    /// size once was for `bullets.bm2`) fails here.
    #[test]
    fn built_in_effect_sheets_are_sound() {
        for e in Effect::ALL {
            let (name, bytes, cols, rows) = e.spec();
            if e != Effect::Gradient && e != Effect::HealthBar && e != Effect::EnergyFont {
                // (These three are also bitmaps; checked for all below.)
                assert_eq!(&bytes[..2], b"BM", "{name} is not a bitmap");
            }
            let img = decode(bytes).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(img.width % cols, 0, "{name} width");
            assert_eq!(img.height % rows, 0, "{name} height");
            let weapon = matches!(
                e,
                Effect::Bullets | Effect::Bombs | Effect::Mines | Effect::Shrapnel
            );
            if weapon {
                let sheet = Sheet {
                    image: img,
                    columns: cols,
                    rows,
                };
                for f in 0..sheet.frames() {
                    let (x, y, w, h) = sheet.frame_rect(f);
                    let black = (0..h).any(|dy| {
                        (0..w).any(|dx| sheet.image.get(x + dx, y + dy)[..3] == [0, 0, 0])
                    });
                    assert!(black, "{name} frame {f} has no background");
                }
            }
        }
        // The Continuum bullet sheet: 5 x 5 px bullets.
        let b = decode(Effect::Bullets.spec().1).unwrap();
        assert_eq!((b.width, b.height), (20, 50));
    }

    #[test]
    fn tile_rects_follow_original_layout() {
        assert_eq!(tile_rect(0), None);
        assert_eq!(tile_rect(1), Some((0, 0, 16, 16)));
        assert_eq!(tile_rect(19), Some((18 * 16, 0, 16, 16)));
        assert_eq!(tile_rect(20), Some((0, 16, 16, 16)));
        assert_eq!(tile_rect(190), Some((18 * 16, 9 * 16, 16, 16)));
        assert_eq!(tile_rect(191), None);
    }

    #[test]
    fn ship_rects_follow_original_layout() {
        assert_eq!(ship_rect(36, 0, 0), (0, 0, 36, 36));
        assert_eq!(ship_rect(36, 0, 13), (3 * 36, 36, 36, 36));
        assert_eq!(ship_rect(36, 7, 39), (9 * 36, 31 * 36, 36, 36));
    }

    #[test]
    fn stand_ins_have_original_sizes() {
        let t = stand_in_tileset();
        assert_eq!((t.width, t.height), (304, 160));
        let s = stand_in_ships();
        assert_eq!((s.width, s.height), (360, 1152));
        // Warbird facing up: the nose (top middle) is painted, corners are empty.
        assert_eq!(s.get(18, 6)[3], 255);
        assert_eq!(s.get(1, 1)[3], 0);
    }

    /// A tiny 24-bit BMP (2 x 1: black, white) written by hand.
    fn tiny_bmp() -> Vec<u8> {
        let mut b = Vec::new();
        let row = [0u8, 0, 0, 255, 255, 255, 0, 0]; // 2 pixels BGR + padding
        let size = 14 + 40 + row.len() as u32;
        b.extend_from_slice(b"BM");
        b.extend_from_slice(&size.to_le_bytes());
        b.extend_from_slice(&[0; 4]);
        b.extend_from_slice(&54u32.to_le_bytes());
        b.extend_from_slice(&40u32.to_le_bytes());
        b.extend_from_slice(&2i32.to_le_bytes());
        b.extend_from_slice(&1i32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&24u16.to_le_bytes());
        b.extend_from_slice(&[0; 24]);
        b.extend_from_slice(&row);
        b
    }

    #[test]
    fn decodes_bmp_and_keys_out_black() {
        let mut img = decode(&tiny_bmp()).unwrap();
        assert_eq!((img.width, img.height), (2, 1));
        img.black_to_transparent();
        assert_eq!(img.get(0, 0), [0, 0, 0, 0]);
        assert_eq!(img.get(1, 0), [255, 255, 255, 255]);
    }

    #[test]
    fn built_in_graphics_have_the_documented_layouts() {
        let art = Art::load_from(&[], &[]);
        assert_eq!(art.tiles_source, Source::BuiltIn);
        assert_eq!(art.ships_source, Source::BuiltIn);
        assert_eq!((art.tiles.width, art.tiles.height), (304, 160));
        assert_eq!(
            (art.ships.width, art.ships.height, art.ship_frame()),
            (360, 1152, 36)
        );
        let sizes: Vec<_> = Object::ALL
            .iter()
            .map(|o| art.object(*o).frame_size())
            .collect();
        assert_eq!(
            sizes,
            [
                (16, 16),
                (32, 32),
                (16, 16),
                (96, 96),
                (80, 80),
                (16, 16),
                (16, 16)
            ]
        );
        // Black is see-through: the top-left corner of the Warbird facing up.
        assert_eq!(art.ships.get(0, 0)[3], 0);
    }

    #[test]
    fn turret_picture_has_a_frame_per_direction() {
        let art = Art::load_from(&[], &[]);
        let t = art.effect(Effect::Turret);
        // turret.bm2 (owner, 2026-12-02: the turret picture game-wide).
        assert_eq!(t.frame_size(), (40, 40));
        assert_eq!(t.frames(), DIRECTIONS);
        // Frame 10 (facing right) is not empty.
        let (x, y, w, h) = t.frame_rect(10);
        let lit = (x..x + w)
            .flat_map(|px| (y..y + h).map(move |py| (px, py)))
            .filter(|&(px, py)| t.image.get(px, py)[3] > 0)
            .count();
        assert!(lit > 10, "{lit}");
    }

    #[test]
    fn graphics_folder_overrides_built_in() {
        let dir = std::env::temp_dir().join(format!("ssr-art-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("SHIPS.BMP"), tiny_bmp()).unwrap();
        let art = Art::load_from(&[], std::slice::from_ref(&dir));
        assert_eq!(art.ships_source, Source::File(dir.join("SHIPS.BMP")));
        assert_eq!(art.tiles_source, Source::BuiltIn);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn animation_frames_follow_reference_timing() {
        // Wormhole: 24 frames per 250 ticks -> 10 ticks per frame.
        assert_eq!(animation_frame(0, 24, 250), 0);
        assert_eq!(animation_frame(9, 24, 250), 0);
        assert_eq!(animation_frame(10, 24, 250), 1);
        assert_eq!(animation_frame(240, 24, 250), 0);
    }

    /// The rules read the tileset for themselves (`sim::bmp`): they must see
    /// the same black pixels as the player. `WALL_MAPS=<folder>` checks all
    /// maps in a folder as well.
    #[test]
    fn walls_are_read_from_the_same_picture_as_drawn() {
        let mut files = vec![
            BUILT_IN_TILES.to_vec(),
            include_bytes!("../../../assets/maps/trench.lvl").to_vec(),
            include_bytes!("../../../assets/maps/editor-preview.lvl").to_vec(),
            include_bytes!("../../../testdata/bdeg/bdeg.lvl").to_vec(),
        ];
        if let Some(dir) = std::env::var_os("WALL_MAPS") {
            let maps = std::fs::read_dir(dir).unwrap().flatten();
            files.extend(maps.map(|f| std::fs::read(f.path()).unwrap()));
        }
        for (n, bytes) in files.iter().enumerate() {
            let Some(mut drawn) = tileset_from_lvl(bytes) else {
                continue;
            };
            drawn.black_to_transparent();
            let read = sim::bmp::wall_tiles(bytes).expect("readable");
            for id in 1..=161u8 {
                let (x0, y0, ..) = tile_rect(id).unwrap();
                for (y, row) in (0..).zip(read[id as usize - 1]) {
                    for x in 0..16 {
                        let at = ((y0 + y) * drawn.width + x0 + x) as usize * 4;
                        let seen = drawn.pixels[at + 3] != 0;
                        assert_eq!(row >> x & 1 == 1, seen, "file {n}, tile {id}");
                    }
                }
            }
        }
    }

    #[test]
    fn finds_tileset_inside_lvl() {
        let mut lvl = tiny_bmp();
        lvl.extend_from_slice(&(3u32 | (4 << 12) | (5 << 24)).to_le_bytes());
        let t = tileset_from_lvl(&lvl).unwrap();
        assert_eq!((t.width, t.height), (2, 1));
        assert!(tileset_from_lvl(include_bytes!("../../../assets/maps/svs.lvl")).is_none());
    }
}
