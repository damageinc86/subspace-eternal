//! The hangar ("Hangar 18"): the home screen. The owner's top-down hangar
//! deck over the starfield; the ships parked around it; the picked ship
//! flies inside it with the game's own physics (plan:
//! docs/superpowers/plans/2026-12-01-hangar-v2.md).

pub mod deck;
pub mod layout;
pub mod logic;
pub mod panels;

use crate::art::{self, Art, Rgba};
use crate::ui::{Action, BarState, BitmapFont, Menu, MenuKeys, TextColour};
use macroquad::prelude::*;
use panels::{ListKind, Lists, Panel, PanelResult};
use sim::settings::ShipKind;
use sim::ship::Input;
use sim::world::World;

/// The built-in hangar: the owner's pixel-art "Hangar 18" (2026-12-13),
/// still (`back.png`) and animated (`animation.png`, 60 frames). A
/// `hangar` folder next to the program overrides them (and `layout.txt`).
const BUILT_IN: [(&str, &[u8]); 2] = [
    (
        "back.png",
        include_bytes!("../../../../assets/hangar/back.png"),
    ),
    (
        "animation.png",
        include_bytes!("../../../../assets/hangar/animation.png"),
    ),
];
const BUILT_IN_LAYOUT: &str = include_str!("../../../../assets/hangar/layout.txt");

/// What the hangar asks of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HangarEvent {
    /// Go to the zone at this index in `ui::ZONES` with this ship (straight
    /// to the loading screen).
    Depart(ShipKind, usize),
    OpenSettings,
    /// The arrow keys reached Options along the bar: show Settings, Left/
    /// Right still moving along.
    PeekSettings,
    /// Engineering > Bot editor.
    OpenBotEditor,
    /// Engineering > Ship settings editor.
    OpenShipSettings,
    /// Engineering > Game mode editor.
    OpenModeEditor,
    /// Engineering > Arena builder.
    OpenArenaBuilder,
    OpenModeWorkspace(crate::mode_builder::Workspace),
    OpenShipsetSelector,
    OpenGraphicsPackSelector,
    OpenSoundPackSelector,
    /// Data Terminal > Pilot records.
    OpenRecords,
    /// Storage Depot > Zone crate builder.
    OpenZoneCrateBuilder,
    /// Zones > Add Zone.
    AddZone,
    /// Zones > Remove Zone, answered Yes (zone list index).
    RemoveZone(usize),
    /// A line of a LAN list was chosen (Local VS., Deploy LAN beacon).
    LanPick(ListKind, usize),
    /// A zone of the Zones list's online part.
    EnterOnline(usize),
    /// Shut down this LAN beacon (answered Yes).
    ShutDownBeacon(usize),
    /// Reset the scores of a zone: a deployed beacon's, or one in the list.
    ResetScores(ListKind, usize),
    /// Take a player's copy of a beacon's records (line of the beacons).
    PutBack(usize),
    Quit,
}

/// One frame of input, the mouse already in picture pixels.
#[derive(Clone, Copy, Debug)]
pub struct HangarInput {
    /// Time passed this frame, in hundredths of a second (the game's
    /// 100 Hz clock).
    pub ticks: u32,
    pub keys: MenuKeys,
    /// The mouse in picture pixels (None outside the window).
    pub mouse: Option<(i32, i32)>,
    pub click: bool,
    /// What the menu bar chose this frame by mouse or a ship's number key.
    pub bar_mouse: Option<Action>,
    /// A click on a line of the open panel.
    pub panel_line: Option<usize>,
    /// Mouse wheel lines this frame (down positive).
    pub wheel: i32,
    /// The flying keys (the player's own bindings).
    pub ship: Input,
    /// The mouse in HUD pixels (for the station labels).
    pub ui_mouse: Option<(f32, f32)>,
    /// The window's size and the HUD's scale.
    pub screen: (f32, f32),
    pub ui_scale: f32,
    /// A window (Settings, the bot editor) has the keys.
    pub busy: bool,
    /// Left (false) / Right (true) pressed in Settings opened from the bar:
    /// move on along the bar from Options.
    pub bar_step: Option<bool>,
}

impl Default for HangarInput {
    fn default() -> Self {
        Self {
            ticks: 0,
            keys: MenuKeys::default(),
            mouse: None,
            click: false,
            bar_mouse: None,
            panel_line: None,
            wheel: 0,
            ship: Input::NONE,
            ui_mouse: None,
            screen: (1920.0, 1080.0),
            ui_scale: 1.0,
            busy: false,
            bar_step: None,
        }
    }
}

/// The hangar picture animated: its sheet of frames.
#[derive(Clone)]
struct BackFrames {
    sheet: Texture2D,
    w: f32,
    h: f32,
    columns: u32,
    durations: Vec<u32>,
}

struct Textures {
    back: Texture2D,
    /// The animated hangar (None: the still `back` picture).
    back_frames: Option<BackFrames>,
    ships: Texture2D,
    nightwasp: Texture2D,
    /// The same pictures as white shapes (for the picked ship's outline).
    ships_shape: Texture2D,
    nightwasp_shape: Texture2D,
    ship_frame: u32,
    nightwasp_frame: u32,
    /// The layout's backdrop (with its brightness) and animations (only
    /// those found).
    backdrop: Option<(Texture2D, u32)>,
    anims: Vec<(layout::Anim, Vec<Texture2D>)>,
}

pub struct Hangar {
    pub layout: layout::Layout,
    tex: Option<Textures>,
    hover: Option<usize>,
    pub panel: Option<Panel>,
    /// What the LAN lists show (set every frame by the main loop).
    pub lists: Lists,
    picked: ShipKind,
    tick: u32,
    /// The deck with the picked ship flying in it (player 0).
    world: World,
    /// When the picked ship's outline started (it fades).
    outline_from: Option<u32>,
    /// A hard wall hit since the last `take_bounce_sound` (as in a zone).
    bounce_sound: bool,
    /// The flying keys of the last update (for the engine sound).
    last_ship: Input,
}

fn find_file(name: &str) -> Option<Rgba> {
    let exe = std::env::current_exe().ok()?;
    art::decode_file(&exe.parent()?.join("hangar").join(name))
}

/// An animation's frames: the PNGs in `hangar/<folder>/`, in name order.
fn load_frames(folder: &str) -> Vec<Texture2D> {
    let baked = || {
        embedded_frames(licensed::FILES, folder)
            .into_iter()
            .filter_map(art::decode)
            .map(|img| tex(&img))
            .collect()
    };
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| Some(e.parent()?.join("hangar").join(folder)))
        .filter(|d| d.is_dir())
    else {
        return baked();
    };
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    files.retain(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")));
    files.sort();
    files
        .iter()
        .filter_map(|p| art::decode_file(p))
        .map(|img| tex(&img))
        .collect()
}

/// Licensed art baked in at build time (see `build.rs`); empty in builds
/// made without the private art repository.
mod licensed {
    include!(concat!(env!("OUT_DIR"), "/licensed_art.rs"));
}

/// A baked-in file by its name under `hangar/`.
fn embedded<'a>(files: &[(&str, &'a [u8])], name: &str) -> Option<&'a [u8]> {
    files.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

/// A baked-in animation's frames: the PNGs in `folder/`, in name order.
fn embedded_frames<'a>(files: &[(&str, &'a [u8])], folder: &str) -> Vec<&'a [u8]> {
    let prefix = format!("{folder}/");
    let mut found: Vec<_> = files
        .iter()
        .filter(|(n, _)| n.starts_with(&prefix) && n.to_ascii_lowercase().ends_with(".png"))
        .collect();
    found.sort_by_key(|(n, _)| *n);
    found.into_iter().map(|(_, b)| *b).collect()
}

fn load_picture(name: &str) -> Option<Rgba> {
    find_file(name).or_else(|| {
        BUILT_IN
            .iter()
            .find(|(n, _)| *n == name)
            .and_then(|(_, b)| art::decode(b))
    })
}

/// A picture's shape in plain white (every visible pixel opaque white),
/// for drawing a ship's outline that follows its contours.
fn silhouette(img: &Rgba) -> Rgba {
    let mut out = Rgba::new(img.width, img.height);
    for (o, i) in out.pixels.chunks_mut(4).zip(img.pixels.chunks(4)) {
        if i[3] > 0 {
            o.copy_from_slice(&[255, 255, 255, 255]);
        }
    }
    out
}

fn tex(img: &Rgba) -> Texture2D {
    let t = Texture2D::from_rgba8(img.width as u16, img.height as u16, &img.pixels);
    t.set_filter(FilterMode::Nearest);
    t
}

/// Only flying keys: no weapons or items in the hangar.
fn flying_only(i: Input) -> Input {
    Input {
        forward: i.forward,
        backward: i.backward,
        left: i.left,
        right: i.right,
        afterburner: i.afterburner,
        ..Input::NONE
    }
}

impl Hangar {
    /// The hangar with its pictures. `landing`: back from a zone (the ship
    /// you flew shows its outline in its spot).
    pub fn new(art: &Art, last_ship: ShipKind, landing: bool) -> Self {
        let own = std::env::current_exe()
            .ok()
            .and_then(|e| std::fs::read_to_string(e.parent()?.join("hangar/layout.txt")).ok());
        let layout = match own.map(|t| layout::parse(&t)) {
            Some(Ok(l)) => l,
            Some(Err(e)) => {
                crate::freeze_log::event(format_args!("ERROR hangar/layout.txt not used: {e}"));
                layout::parse(BUILT_IN_LAYOUT).expect("built-in hangar layout")
            }
            None => layout::parse(BUILT_IN_LAYOUT).expect("built-in hangar layout"),
        };
        let own_back = find_file("back.png");
        // The sheet is big (60 frames): decoded once and kept for every
        // return to the hangar (the same layout entry, the same own files).
        thread_local! {
            static SHEET: std::cell::RefCell<Option<(layout::Frames, bool, Option<BackFrames>)>> =
                const { std::cell::RefCell::new(None) };
        }
        let key = layout.frames.clone().map(|f| (f, own_back.is_some()));
        let cached = SHEET.with(|c| {
            c.borrow().as_ref().and_then(|(f, own, b)| {
                (key.as_ref() == Some(&(f.clone(), *own))).then(|| b.clone())
            })
        });
        let back_frames = cached.unwrap_or_else(|| {
            let loaded = Self::load_back_frames(layout.frames.as_ref(), own_back.is_some());
            if let Some((f, own)) = key {
                SHEET.with(|c| *c.borrow_mut() = Some((f, own, loaded.clone())));
            }
            loaded
        });
        let back = own_back
            .or_else(|| load_picture("back.png"))
            .unwrap_or_else(|| Rgba::new(layout.size.0 as u32, layout.size.1 as u32));
        let textures = Textures {
            back: tex(&back),
            back_frames,
            ships: tex(&art.ships),
            ships_shape: tex(&silhouette(&art.ships)),
            nightwasp_shape: tex(&silhouette(&art.nightwasp)),
            ship_frame: art.ship_frame().max(1),
            nightwasp_frame: (art.nightwasp.width / 10).max(1),
            nightwasp: tex(&art.nightwasp),
            backdrop: layout.backdrop.as_ref().and_then(|b| {
                let img = find_file(&b.file)
                    .or_else(|| art::decode(embedded(licensed::FILES, &b.file)?))?;
                Some((tex(&img), b.brightness))
            }),
            anims: layout
                .anims
                .iter()
                .map(|a| (a.clone(), load_frames(&a.folder)))
                .filter(|(_, f)| !f.is_empty())
                .collect(),
        };
        let mut h = Self::for_test(layout, last_ship, landing);
        h.tex = Some(textures);
        h
    }

    /// The animated hangar's sheet of frames.
    fn load_back_frames(frames: Option<&layout::Frames>, own_back: bool) -> Option<BackFrames> {
        frames.and_then(|f| {
            // An own still `back.png` without its own animation replaces
            // the animated hangar.
            let own_sheet = find_file(&f.file);
            if own_back && own_sheet.is_none() {
                return None;
            }
            let img = own_sheet.or_else(|| load_picture(&f.file))?;
            let columns = img.width / f.w.max(1);
            let rows = img.height / f.h.max(1);
            let frames = (columns * rows) as usize;
            if frames == 0 {
                crate::freeze_log::event(format_args!(
                    "ERROR hangar {} smaller than one frame",
                    f.file
                ));
                return None;
            }
            let mut durations = f.durations.clone();
            durations.resize(frames, durations.last().copied().unwrap_or(100));
            crate::freeze_log::event(format_args!(
                "hangar animation {}: {frames} frames, {} ms loop",
                f.file,
                durations.iter().sum::<u32>()
            ));
            Some(BackFrames {
                sheet: tex(&img),
                w: f.w as f32,
                h: f.h as f32,
                columns,
                durations,
            })
        })
    }

    /// Replace only ship pictures, preserving the hangar's layout, state and animations.
    pub fn refresh_shipset(&mut self, art: &Art) {
        if let Some(t) = &mut self.tex {
            t.ships = tex(&art.ships);
            t.nightwasp = tex(&art.nightwasp);
            t.ships_shape = tex(&silhouette(&art.ships));
            t.nightwasp_shape = tex(&silhouette(&art.nightwasp));
            t.ship_frame = art.ship_frame().max(1);
            t.nightwasp_frame = (art.nightwasp.width / 10).max(1);
        }
    }

    /// Without pictures (tests).
    pub fn for_test(layout: layout::Layout, last_ship: ShipKind, landing: bool) -> Self {
        let world = World::new(deck::tile_map(&layout.deck, &layout.blocks));
        let mut h = Self {
            layout,
            tex: None,
            hover: None,
            panel: None,
            lists: Lists::default(),
            picked: last_ship,
            tick: 0,
            world,
            outline_from: None,
            bounce_sound: false,
            last_ship: Input::NONE,
        };
        h.place(last_ship);
        // The ship you fly always shows its outline (full when back from a
        // zone, then settling faint).
        // Not landing: start with the outline already settled (the clock
        // starts past the fade, so nothing counts below zero).
        if !landing {
            h.tick = logic::OUTLINE_TICKS;
        }
        h.outline_from = Some(0);
        h
    }

    /// How the hangar picture fills a window: (scale, left, top), in
    /// whole art pixels for pixel art.
    pub fn fit(&self, window: (f32, f32)) -> (f32, f32, f32) {
        let f = logic::fit_pixels(window, self.layout.size, self.layout.pixel);
        logic::on_bottom(f, window, self.layout.size)
    }

    /// Picture pixels a ship's game pixel covers on screen: ships are
    /// drawn at their in-game size (owner, 2026-12-15).
    fn ship_zoom(&self, window: (f32, f32)) -> f32 {
        crate::view::world_scale() / self.fit(window).0.max(0.01)
    }

    /// How bright the flown ship's outline is now.
    fn outline_alpha(&self) -> f32 {
        self.outline_from
            .map_or(0.0, |t0| logic::outline_alpha(self.tick.saturating_sub(t0)))
    }

    /// The ship being flown.
    pub fn picked(&self) -> ShipKind {
        self.picked
    }

    /// The flying ship's centre and facing (0-39), in picture pixels.
    pub fn flyer(&self) -> ((f32, f32), u32) {
        let s = &self.world.players[0].ship;
        ((s.x as f32 / 1000.0, s.y as f32 / 1000.0), s.direction())
    }

    fn spot_of(&self, kind: ShipKind) -> Option<&layout::Spot> {
        let i = ShipKind::ALL.iter().position(|k| *k == kind)?;
        self.layout.spots.iter().find(|s| s.ship == i)
    }

    /// `kind` becomes the flying ship, starting still in its own spot.
    fn place(&mut self, kind: ShipKind) {
        self.picked = kind;
        let mut w = World::new(deck::tile_map(&self.layout.deck, &self.layout.blocks));
        w.arena.ship_count = ShipKind::ALL.len();
        w.add_player(kind, 0);
        w.step(&[Input::NONE]);
        let (x, y, frame) = self
            .spot_of(kind)
            .map_or((930, 700, 0), |s| (s.x, s.y, s.frame));
        let s = &mut w.players[0].ship;
        s.x = x as i64 * 1000;
        s.y = y as i64 * 1000;
        s.vx = 0;
        s.vy = 0;
        s.rotation = frame as i64 * 1000;
        self.world = w;
    }

    /// Pick `kind`: it lights up and can fly; the one flown before goes
    /// back to its spot.
    pub fn pick(&mut self, kind: ShipKind) {
        self.place(kind);
        self.outline_from = Some(self.tick);
    }

    /// The engine loop to play, by the zone's own rule (the engine while
    /// thrusting, the thrust loop while the afterburner key is down).
    pub fn engine(&self) -> Option<crate::sound::Sfx> {
        let i = self.last_ship;
        crate::sound::engine_loop(true, i.forward || i.backward, i.afterburner, false)
    }

    /// Station label boxes in HUD pixels, in station order.
    fn label_rects(&self, screen: (f32, f32), ui_scale: f32) -> Vec<(f32, f32, f32, f32)> {
        let f = self.fit(screen);
        let ui_w = screen.0 / ui_scale.max(0.01);
        self.layout
            .stations
            .iter()
            .map(|st| logic::label_rect(st.sign, st.name.len(), f, ui_scale, ui_w))
            .collect()
    }

    pub fn update(&mut self, input: &HangarInput, bar: &mut BarState) -> Option<HangarEvent> {
        self.tick += input.ticks;
        let event = self.handle(input, bar);
        // The ship flies while nothing else has the keys; otherwise its
        // engines cut and it coasts to a stop (owner, 2026-12-01).
        let flying = !input.busy && self.panel.is_none() && bar.open.is_none() && event.is_none();
        self.last_ship = if flying {
            flying_only(input.ship)
        } else {
            Input::NONE
        };
        for _ in 0..input.ticks {
            self.world.step(&[self.last_ship]);
            // Continuum's wall bounce sound, on hard hits only (the zone's
            // rule, owner 2026-12-01).
            let ship = &self.world.players[0].ship;
            if ship.bounced
                && ship.vx * ship.vx + ship.vy * ship.vy
                    >= crate::game::BOUNCE_SOUND_SPEED * crate::game::BOUNCE_SOUND_SPEED
            {
                self.bounce_sound = true;
            }
            if !flying {
                let s = &mut self.world.players[0].ship;
                for v in [&mut s.vx, &mut s.vy] {
                    *v = *v * 94 / 100;
                    if v.abs() < 50 {
                        *v = 0;
                    }
                }
            }
        }
        // Local VS. stays lit on the bar while its note shows.
        bar.held = self.local_vs_open().then_some(Menu::LocalVs);
        event
    }

    /// Whether to play the wall bounce sound (once per hit).
    pub fn take_bounce_sound(&mut self) -> bool {
        std::mem::take(&mut self.bounce_sound)
    }

    fn handle(&mut self, input: &HangarInput, bar: &mut BarState) -> Option<HangarEvent> {
        // A station's label glows under the mouse (ships are in front).
        self.hover = match (self.ship_under(input), input.ui_mouse) {
            (None, Some(m)) => self
                .label_rects(input.screen, input.ui_scale)
                .iter()
                .position(|r| logic::label_hit(*r, m)),
            _ => None,
        };
        let k = &input.keys;
        // Left/Right in Settings opened from the bar: on along the bar
        // from Options, as in a zone.
        if let Some(right) = input.bar_step {
            bar.open = Some(Menu::Options);
            let step = MenuKeys {
                left: !right,
                right,
                ..Default::default()
            };
            let a = bar.keys(step);
            if bar.open == Some(Menu::Options) {
                bar.open = None;
            }
            return a.and_then(|a| self.bar_action(a));
        }
        // A choice on the menu bar (mouse or a ship's number key) always
        // counts (it closes any window).
        if let Some(a) = input.bar_mouse {
            self.panel = None;
            bar.open = None;
            return self.bar_action(a);
        }
        // Local VS. is a stop on the bar: Left/Right carry on along it
        // (owner, 2026-12-01).
        if self.local_vs_open() && (k.left || k.right) {
            self.panel = None;
            bar.open = Some(Menu::LocalVs);
            let step = MenuKeys {
                left: k.left,
                right: k.right,
                ..Default::default()
            };
            return bar.keys(step).and_then(|a| {
                bar.open = None;
                self.bar_action(a)
            });
        }
        let clicked_outside_menu = input.click
            && matches!(self.panel, Some(Panel::Station { .. } | Panel::List { .. }))
            && input.ui_mouse.is_some_and(|(x, y)| {
                let hud_size = (
                    input.screen.0 / input.ui_scale,
                    input.screen.1 / input.ui_scale,
                );
                !self.panel_area_in(hud_size).contains(vec2(x, y))
            });
        if clicked_outside_menu {
            let current = match self.panel {
                Some(Panel::Station { index, .. }) => Some(index),
                _ => None,
            };
            // A station label opens its own menu. A backdrop click just closes
            // this one, even when it happens to land on a parked ship.
            self.panel = self
                .hover
                .filter(|&index| Some(index) != current && bar.open.is_none())
                .map(Panel::station);
            return None;
        }
        // An open window takes the keys.
        if let Some(panel) = &mut self.panel {
            panel.settle(&self.lists);
            if input.wheel != 0 {
                panel.wheel(input.wheel, &self.lists);
            }
            let result = match input.panel_line {
                Some(line) => panel.click_line(line, &self.lists),
                None => panel.update(k, &self.lists),
            };
            return match result {
                PanelResult::Stay => None,
                PanelResult::Close => {
                    self.panel = None;
                    None
                }
                PanelResult::QuitGame => {
                    self.panel = None;
                    Some(HangarEvent::Quit)
                }
                PanelResult::Show(other) => {
                    self.panel = Some(other);
                    None
                }
                PanelResult::Pick(kind, line) => Some(HangarEvent::LanPick(kind, line)),
                PanelResult::ResetScores(kind, i) => {
                    self.panel = Some(Panel::list(kind));
                    Some(HangarEvent::ResetScores(kind, i))
                }
                PanelResult::PutBack(line) => Some(HangarEvent::PutBack(line)),
                PanelResult::ShutDown(i) => {
                    self.panel = Some(Panel::list(ListKind::Beacons));
                    Some(HangarEvent::ShutDownBeacon(i))
                }
                PanelResult::OpenBotEditor => {
                    self.panel = None;
                    Some(HangarEvent::OpenBotEditor)
                }
                PanelResult::OpenShipSettings => {
                    self.panel = None;
                    Some(HangarEvent::OpenShipSettings)
                }
                PanelResult::OpenModeEditor => {
                    self.panel = None;
                    Some(HangarEvent::OpenModeEditor)
                }
                PanelResult::OpenModeWorkspace(workspace) => {
                    self.panel = None;
                    Some(HangarEvent::OpenModeWorkspace(workspace))
                }
                PanelResult::OpenShipsetSelector => {
                    self.panel = None;
                    Some(HangarEvent::OpenShipsetSelector)
                }
                PanelResult::OpenGraphicsPackSelector => {
                    self.panel = None;
                    Some(HangarEvent::OpenGraphicsPackSelector)
                }
                PanelResult::OpenSoundPackSelector => {
                    self.panel = None;
                    Some(HangarEvent::OpenSoundPackSelector)
                }
                PanelResult::OpenRecords => {
                    self.panel = None;
                    Some(HangarEvent::OpenRecords)
                }
                PanelResult::OpenZoneCrateBuilder => {
                    self.panel = None;
                    Some(HangarEvent::OpenZoneCrateBuilder)
                }
                PanelResult::OpenArenaBuilder => {
                    self.panel = None;
                    Some(HangarEvent::OpenArenaBuilder)
                }
            };
        }
        // The menu bar, as in a zone: Esc opens Ships, arrows move along.
        if k.menu || bar.open.is_some() {
            if let Some(a) = bar.keys(*k) {
                bar.open = None;
                return self.bar_action(a);
            }
            return None;
        }
        if input.click {
            if let Some(spot) = self.ship_under(input) {
                if let Some(kind) = ShipKind::ALL.get(self.layout.spots[spot].ship) {
                    self.pick(*kind);
                }
            } else if let Some(i) = self.hover {
                self.panel = Some(Panel::station(i));
            }
        }
        None
    }

    /// The parked ship (spot index) under the mouse; the flying ship has
    /// left its spot.
    fn ship_under(&self, input: &HangarInput) -> Option<usize> {
        let picked = ShipKind::ALL.iter().position(|k| *k == self.picked);
        input
            .mouse
            .and_then(|p| logic::spot_at(&self.layout, p, self.ship_zoom(input.screen)))
            .filter(|&i| Some(self.layout.spots[i].ship) != picked)
    }

    /// What a menu bar choice does in the hangar.
    fn bar_action(&mut self, a: Action) -> Option<HangarEvent> {
        match a {
            Action::ChangeShip(kind) => {
                self.pick(kind);
                None
            }
            Action::EnterZone(zone) => Some(HangarEvent::Depart(self.picked, zone)),
            Action::OpenSettings => Some(HangarEvent::OpenSettings),
            Action::AddZone => Some(HangarEvent::AddZone),
            Action::RemoveZone(i) => Some(HangarEvent::RemoveZone(i)),
            Action::PeekSettings => Some(HangarEvent::PeekSettings),
            Action::EnterOnline(i) => Some(HangarEvent::EnterOnline(i)),
            Action::OpenOnline => {
                self.panel = Some(Panel::list(ListKind::Online));
                None
            }
            Action::OpenLocalVs => {
                self.panel = Some(Panel::LOCAL_VS);
                None
            }
            Action::Quit => {
                self.panel = Some(Panel::Quit { yes: false });
                None
            }
            _ => None,
        }
    }

    pub fn draw_scene(&self) {
        let Some(t) = &self.tex else { return };
        let (s, ox, oy) = self.fit((screen_width(), screen_height()));
        clear_background(BLACK);
        let ((fx, fy), dir) = self.flyer();
        // The backdrop under the stars, filling the window (owner,
        // 2026-12-01).
        // Solid, darkened to its brightness (owner).
        if let Some((b, brightness)) = &t.backdrop {
            let (bs, bx, by) = logic::cover(
                (screen_width(), screen_height()),
                (b.width() as i32, b.height() as i32),
            );
            draw_texture_ex(
                b,
                bx,
                by,
                {
                    let v = *brightness as f32 / 100.0;
                    Color::new(v, v, v, 1.0)
                },
                DrawTextureParams {
                    dest_size: Some(vec2(b.width() * bs, b.height() * bs)),
                    ..Default::default()
                },
            );
        }
        // The hangar floats: the stars drift a few pixels, slowly.
        crate::stars::draw(
            logic::float_offset(self.tick),
            (screen_width(), screen_height()),
        );
        // Animations over the stars, behind the hangar (owner, 2026-12-01).
        for (a, frames) in &t.anims {
            let f = &frames[logic::anim_frame(self.tick, a.fps_milli, frames.len())];
            let (w, h) = (
                f.width() * a.scale as f32 * s,
                f.height() * a.scale as f32 * s,
            );
            draw_texture_ex(
                f,
                ox + a.x as f32 * s - w / 2.0,
                oy + a.y as f32 * s - h / 2.0,
                Color::new(1.0, 1.0, 1.0, a.opacity as f32 / 100.0),
                DrawTextureParams {
                    dest_size: Some(vec2(w, h)),
                    ..Default::default()
                },
            );
        }
        // The hangar itself: its animation's current frame (each frame for
        // its own time; 1 tick = 10 ms), or the still picture.
        let (texture, source) = match &t.back_frames {
            Some(f) => {
                let i = logic::frame_at(self.tick as u64 * 10, &f.durations) as u32;
                let (c, r) = (i % f.columns.max(1), i / f.columns.max(1));
                (
                    &f.sheet,
                    Some(Rect::new(c as f32 * f.w, r as f32 * f.h, f.w, f.h)),
                )
            }
            None => (&t.back, None),
        };
        draw_texture_ex(
            texture,
            ox,
            oy,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(
                    self.layout.size.0 as f32 * s,
                    self.layout.size.1 as f32 * s,
                )),
                source,
                ..Default::default()
            },
        );
        let picked = ShipKind::ALL.iter().position(|k| *k == self.picked);
        for sp in &self.layout.spots {
            if Some(sp.ship) != picked {
                self.draw_ship(
                    t,
                    sp.ship,
                    sp.frame,
                    (sp.x as f32, sp.y as f32),
                    sp.scale as f32,
                    0.0,
                    s,
                    (ox, oy),
                );
            }
        }
        if let Some(i) = picked {
            let outline = self.outline_alpha();
            self.draw_ship(t, i, dir, (fx, fy), 1.0, outline, s, (ox, oy));
        }
    }

    /// A ship seen from above at `centre` (picture pixels), turned to
    /// `direction` (0-39), its in-game size on the deck.
    #[allow(clippy::too_many_arguments)]
    fn draw_ship(
        &self,
        t: &Textures,
        ship: usize,
        direction: u32,
        centre: (f32, f32),
        scale: f32,
        outline: f32,
        s: f32,
        (ox, oy): (f32, f32),
    ) {
        let (tex, shape, frame, index) = if ship < 8 {
            (&t.ships, &t.ships_shape, t.ship_frame, ship as u32)
        } else {
            (&t.nightwasp, &t.nightwasp_shape, t.nightwasp_frame, 0)
        };
        let (sx, sy, sw, sh) = art::ship_rect(frame, index, direction);
        let src = Rect::new(sx as f32, sy as f32, sw as f32, sh as f32);
        // In-game size, whatever the hangar's scale (owner, 2026-12-15).
        let world = crate::view::world_scale();
        let size = logic::ship_size(scale.max(1.0) as u32, world);
        let (x, y) = (
            (ox + centre.0 * s - size / 2.0).round(),
            (oy + centre.1 * s - size / 2.0).round(),
        );
        let draw = |t: &Texture2D, x: f32, y: f32, c: Color| {
            draw_texture_ex(
                t,
                x,
                y,
                c,
                DrawTextureParams {
                    source: Some(src),
                    dest_size: Some(vec2(size, size)),
                    ..Default::default()
                },
            );
        };
        // A shadow on the deck, down and to the right (owner: easier to
        // see the ship).
        let off = (4.0 * world).max(2.0).round();
        draw(shape, x + off, y + off, Color::new(0.0, 0.0, 0.0, 0.45));
        // The highlight: the ship's own shape in neon green, one pixel
        // bigger all round, under the ship (it follows the contours).
        if outline > 0.0 {
            let c = Color::new(0.4, 1.0, 0.45, 0.9 * outline);
            let d = world.max(1.0).round();
            for (dx, dy) in [
                (-d, 0.0),
                (d, 0.0),
                (0.0, -d),
                (0.0, d),
                (-d, -d),
                (d, -d),
                (-d, d),
                (d, d),
            ] {
                draw(shape, x + dx, y + dy, c);
            }
        }
        draw(tex, x, y, WHITE);
    }

    /// Station labels (always shown; the one under the mouse glows neon
    /// green) and open windows (HUD pixels; call after `view::ui_layer()`).
    pub fn draw_ui(&self, font: &BitmapFont) {
        let ui = crate::view::ui_scale();
        let rects = self.label_rects((screen_width(), screen_height()), ui);
        for (i, (st, r)) in self.layout.stations.iter().zip(rects).enumerate() {
            let lit = self.hover == Some(i);
            let (x, y, w, h) = r;
            if lit {
                // A soft neon-green glow behind the label.
                for (grow, a) in [(6.0, 0.10), (4.0, 0.16), (2.0, 0.24)] {
                    draw_rectangle(
                        x - grow,
                        y - grow,
                        w + 2.0 * grow,
                        h + 2.0 * grow,
                        Color::new(0.25, 1.0, 0.35, a),
                    );
                }
            }
            draw_rectangle(x, y, w, h, Color::new(0.0, 0.05, 0.0, 0.75));
            font.draw(
                &st.name,
                x + 4.0,
                y + 3.0,
                if lit {
                    TextColour::Green
                } else {
                    TextColour::White
                },
            );
        }
        if let Some(p) = &self.panel {
            let area = self.panel_area();
            p.draw(font, area, &self.panel_title(), &self.lists);
        }
    }

    /// Whether the Local VS. window is open.
    pub fn online_open(&self) -> bool {
        matches!(
            self.panel,
            Some(Panel::List {
                kind: ListKind::Online,
                ..
            })
        )
    }

    pub fn local_vs_open(&self) -> bool {
        self.panel.is_some_and(|p| p.is_local_vs())
    }

    fn panel_title(&self) -> String {
        match self.panel {
            Some(Panel::Station { index, .. }) => self
                .layout
                .stations
                .get(index)
                .map(|s| s.name.clone())
                .unwrap_or_default(),
            Some(Panel::List { kind, .. }) => match kind {
                ListKind::LocalVs => "Local VS.",
                ListKind::Online => "Online Zones",
                ListKind::Deploy => "Deploy LAN beacon",
                ListKind::Beacons => "Currently deployed LAN beacons",
                ListKind::Scores => "Reset zone scores",
                ListKind::Export => "Export beacon: which zone?",
                ListKind::ExportSets => "Which of your own bot sets go along?",
            }
            .to_owned(),
            Some(Panel::Reset { .. }) => crate::lan::dialog::RESET_QUESTION.to_owned(),
            Some(Panel::Shutdown { .. }) => crate::lan::dialog::SHUTDOWN_QUESTION.to_owned(),
            Some(Panel::Quit { .. }) => "Quit game?".to_owned(),
            None => String::new(),
        }
    }

    /// Where the open window sits (HUD pixels): centred, a little high.
    pub fn panel_area(&self) -> Rect {
        self.panel_area_in((crate::view::ui_w(), crate::view::ui_h()))
    }

    fn panel_area_in(&self, hud_size: (f32, f32)) -> Rect {
        let Some(p) = &self.panel else {
            return Rect::default();
        };
        let (w, h) = p.size(&self.panel_title(), &self.lists);
        let x = ((hud_size.0 - w) / 2.0).round();
        let y = ((hud_size.1 - h) / 2.0 - 40.0).round();
        Rect::new(x, y, w, h)
    }

    /// Which panel line a HUD-pixel point is on ("Quit game?": 0 = Yes,
    /// 1 = No).
    pub fn panel_line_at(&self, p: (f32, f32)) -> Option<usize> {
        let area = self.panel_area();
        let p = vec2(p.0, p.1);
        self.panel?.line_at(area, p, &self.lists)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::BarMode;

    fn hangar() -> (Hangar, BarState) {
        let l = layout::parse(BUILT_IN_LAYOUT).unwrap();
        (
            Hangar::for_test(l, ShipKind::Warbird, false),
            BarState::new(BarMode::Hangar),
        )
    }

    fn keys(f: fn(&mut MenuKeys)) -> HangarInput {
        let mut k = MenuKeys::default();
        f(&mut k);
        HangarInput {
            keys: k,
            ..Default::default()
        }
    }

    fn fly(i: Input, ticks: u32) -> HangarInput {
        HangarInput {
            ticks,
            ship: i,
            ..Default::default()
        }
    }

    #[test]
    fn starts_in_its_spot() {
        let (h, _) = hangar();
        let ((x, y), dir) = h.flyer();
        assert_eq!((x as i32, y as i32), (570, 420));
        assert_eq!(dir, 10);
    }

    #[test]
    fn esc_opens_ships_as_in_a_zone() {
        let (mut h, mut bar) = hangar();
        h.update(&keys(|k| k.menu = true), &mut bar);
        assert_eq!(bar.open, Some(Menu::Ships));
        h.update(&keys(|k| k.menu = true), &mut bar);
        assert_eq!(bar.open, None);
    }

    #[test]
    fn number_key_picks_and_lights_the_ship() {
        let (mut h, mut bar) = hangar();
        let pick = HangarInput {
            bar_mouse: Some(Action::ChangeShip(ShipKind::Javelin)),
            ..Default::default()
        };
        h.update(&pick, &mut bar);
        assert_eq!(h.picked(), ShipKind::Javelin);
        let ((x, y), _) = h.flyer();
        assert_eq!((x as i32, y as i32), (1350, 420), "in its own spot");
        assert!(h.outline_from.is_some());
    }

    #[test]
    fn click_on_parked_ship_picks_it() {
        let (mut h, mut bar) = hangar();
        let click = HangarInput {
            mouse: Some((570, 540)),
            click: true,
            ..Default::default()
        };
        h.update(&click, &mut bar);
        assert_eq!(h.picked(), ShipKind::Spider);
    }

    #[test]
    fn the_hangar_fit_keeps_its_bottom_on_the_window_bottom() {
        let (h, _) = hangar();
        let (s, x, y) = h.fit((1600.0, 900.0));
        assert_eq!((x, y), (160.0, 180.0));
        assert!((y + 1080.0 * s - 900.0).abs() < 0.5);
    }

    #[test]
    fn click_on_station_opens_its_menu() {
        let (mut h, mut bar) = hangar();
        h.update(&at_label(498.0, 225.0, true), &mut bar);
        assert!(matches!(h.panel, Some(Panel::Station { index: 0, .. })));
        h.panel = None;
        h.update(&at_label(1422.0, 1002.0, false), &mut bar);
        assert_eq!(h.hover, Some(3), "Deployment glows under the mouse");
    }

    #[test]
    fn enter_zone_goes_at_once() {
        let (mut h, mut bar) = hangar();
        let go = HangarInput {
            bar_mouse: Some(Action::EnterZone(0)),
            ..Default::default()
        };
        assert_eq!(
            h.update(&go, &mut bar),
            Some(HangarEvent::Depart(ShipKind::Warbird, 0))
        );
    }

    #[test]
    fn quit_from_the_ships_menu_asks() {
        let (mut h, mut bar) = hangar();
        let quit = HangarInput {
            bar_mouse: Some(Action::Quit),
            ..Default::default()
        };
        h.update(&quit, &mut bar);
        assert!(matches!(h.panel, Some(Panel::Quit { yes: false })));
        h.update(&keys(|k| k.left = true), &mut bar);
        assert_eq!(
            h.update(&keys(|k| k.enter = true), &mut bar),
            Some(HangarEvent::Quit)
        );
    }

    #[test]
    fn thrust_flies_the_ship() {
        let (mut h, mut bar) = hangar();
        let before = h.flyer().0;
        h.update(
            &fly(
                Input {
                    forward: true,
                    ..Input::NONE
                },
                50,
            ),
            &mut bar,
        );
        assert!(h.flyer().0 .0 > before.0 + 5.0, "flew right (facing right)");
        assert!(h.engine().is_some());
    }

    #[test]
    fn engine_sound_matches_the_zone() {
        let (mut h, mut bar) = hangar();
        assert_eq!(h.engine(), None);
        h.update(
            &fly(
                Input {
                    forward: true,
                    ..Input::NONE
                },
                1,
            ),
            &mut bar,
        );
        assert_eq!(
            h.engine(),
            Some(crate::sound::Sfx::Reverse),
            "plain thrust: the engine loop"
        );
        h.update(
            &fly(
                Input {
                    forward: true,
                    afterburner: true,
                    ..Input::NONE
                },
                1,
            ),
            &mut bar,
        );
        assert_eq!(
            h.engine(),
            Some(crate::sound::Sfx::Thrust),
            "afterburner key: the thrust loop"
        );
        // A frame with no game tick keeps the sound going (no restarts).
        h.update(
            &fly(
                Input {
                    forward: true,
                    afterburner: true,
                    ..Input::NONE
                },
                0,
            ),
            &mut bar,
        );
        assert_eq!(h.engine(), Some(crate::sound::Sfx::Thrust));
    }

    fn at_label(x: f32, y: f32, click: bool) -> HangarInput {
        HangarInput {
            ui_mouse: Some((x, y)),
            screen: (1920.0, 1080.0),
            ui_scale: 1.0,
            click,
            ..Default::default()
        }
    }

    #[test]
    fn station_glows_only_near_its_label() {
        let (mut h, mut bar) = hangar();
        h.update(&at_label(498.0, 225.0, false), &mut bar);
        assert_eq!(h.hover, Some(0));
        h.update(&at_label(450.0, 420.0, false), &mut bar);
        assert_eq!(h.hover, None, "the old big corner area no longer counts");
    }

    #[test]
    fn station_menus_and_local_vs_close_only_on_an_outside_click() {
        let (mut h, mut bar) = hangar();
        for panel in (0..h.layout.stations.len())
            .map(Panel::station)
            .chain([Panel::LOCAL_VS])
        {
            h.panel = Some(panel);
            let area = h.panel_area_in((1280.0, 720.0));
            let click = |point| HangarInput {
                ui_mouse: Some(point),
                ui_scale: 1.5,
                click: true,
                ..Default::default()
            };
            // A click on the heading is inside the visible frame.
            h.update(&click((area.x + 5.0, area.y + 5.0)), &mut bar);
            assert_eq!(h.panel, Some(panel));
            h.update(&click((0.0, 0.0)), &mut bar);
            assert_eq!(h.panel, None);

            h.panel = Some(panel);
            h.update(&keys(|k| k.menu = true), &mut bar);
            assert_eq!(h.panel, None);
        }
    }

    #[test]
    fn clicking_another_station_switches_menus_in_one_click() {
        let (mut h, mut bar) = hangar();
        let labels = h.label_rects((1920.0, 1080.0), 1.0);
        let click = |index: usize| {
            let (x, y, w, height) = labels[index];
            at_label(x + w / 2.0, y + height / 2.0, true)
        };
        h.update(&click(0), &mut bar);
        assert_eq!(h.panel, Some(Panel::station(0)));
        h.update(&click(1), &mut bar);
        assert_eq!(h.panel, Some(Panel::station(1)));
        h.update(&click(1), &mut bar);
        assert_eq!(h.panel, None);
    }

    #[test]
    fn no_flying_while_the_bar_is_open() {
        let (mut h, mut bar) = hangar();
        h.update(&keys(|k| k.menu = true), &mut bar);
        let before = h.flyer().0;
        h.update(
            &fly(
                Input {
                    forward: true,
                    ..Input::NONE
                },
                50,
            ),
            &mut bar,
        );
        assert_eq!(h.flyer().0, before);
    }

    fn speed(h: &Hangar) -> i64 {
        let s = &h.world.players[0].ship;
        s.vx.abs() + s.vy.abs()
    }

    #[test]
    fn ship_coasts_to_a_stop_while_the_bar_is_open() {
        let (mut h, mut bar) = hangar();
        h.update(
            &fly(
                Input {
                    forward: true,
                    ..Input::NONE
                },
                40,
            ),
            &mut bar,
        );
        assert!(speed(&h) > 0);
        h.update(&keys(|k| k.menu = true), &mut bar); // Esc: the bar opens
        let mut last = speed(&h);
        for _ in 0..30 {
            h.update(
                &fly(
                    Input {
                        forward: true,
                        ..Input::NONE
                    },
                    10,
                ),
                &mut bar,
            );
            assert!(speed(&h) <= last, "slowing down");
            last = speed(&h);
        }
        assert_eq!(speed(&h), 0, "stopped");
        assert!(h.outline_from.is_some(), "still the highlighted ship");
        // Esc again: flying again.
        h.update(&keys(|k| k.menu = true), &mut bar);
        h.update(
            &fly(
                Input {
                    forward: true,
                    ..Input::NONE
                },
                20,
            ),
            &mut bar,
        );
        assert!(speed(&h) > 0);
    }

    #[test]
    fn ship_stops_while_a_window_has_the_keys() {
        let (mut h, mut bar) = hangar();
        h.update(
            &fly(
                Input {
                    forward: true,
                    ..Input::NONE
                },
                40,
            ),
            &mut bar,
        );
        for _ in 0..30 {
            h.update(
                &HangarInput {
                    ticks: 10,
                    busy: true,
                    ..Default::default()
                },
                &mut bar,
            );
        }
        assert_eq!(speed(&h), 0);
    }

    #[test]
    fn arrows_from_peeked_settings_move_back_along_the_bar() {
        let (mut h, mut bar) = hangar();
        let back = HangarInput {
            bar_step: Some(false),
            busy: true,
            ..Default::default()
        };
        h.update(&back, &mut bar);
        assert!(
            matches!(h.panel, Some(Panel::LOCAL_VS)),
            "Left from Options reaches Local VS."
        );
    }

    #[test]
    fn arrows_carry_on_past_local_vs() {
        let (mut h, mut bar) = hangar();
        h.update(&keys(|k| k.menu = true), &mut bar); // Ships
        h.update(&keys(|k| k.right = true), &mut bar); // Zones
        h.update(&keys(|k| k.right = true), &mut bar); // Local VS.
        assert!(matches!(h.panel, Some(Panel::LOCAL_VS)));
        let ev = h.update(&keys(|k| k.right = true), &mut bar);
        assert_eq!(h.panel, None, "Local VS. closes");
        assert!(
            matches!(ev, Some(HangarEvent::PeekSettings)),
            "Right reaches Options"
        );
        // And back the other way: Left from Local VS. reaches Zones.
        h.update(&keys(|k| k.menu = true), &mut bar);
        h.update(&keys(|k| k.right = true), &mut bar);
        h.update(&keys(|k| k.right = true), &mut bar);
        h.update(&keys(|k| k.left = true), &mut bar);
        assert_eq!(h.panel, None);
        assert_eq!(bar.open, Some(Menu::Zones));
    }

    #[test]
    fn outline_at_the_start_does_not_underflow() {
        let (h, _) = hangar();
        assert_eq!(h.outline_alpha(), 0.25, "settled when not landing");
        let l = layout::parse(BUILT_IN_LAYOUT).unwrap();
        let landed = Hangar::for_test(l, ShipKind::Warbird, true);
        assert_eq!(landed.outline_alpha(), 1.0, "full when back from a zone");
    }

    #[test]
    fn baked_in_art_is_found_by_name_and_folder() {
        let files: &[(&str, &[u8])] = &[
            ("backdrop.png", b"b"),
            ("neptune/n_01.png", b"1"),
            ("neptune/n_00.png", b"0"),
            ("nebula/x_00.png", b"x"),
            ("neptune/readme.txt", b"t"),
        ];
        assert_eq!(embedded(files, "backdrop.png"), Some(&b"b"[..]));
        assert_eq!(embedded(files, "missing.png"), None);
        let frames = embedded_frames(files, "neptune");
        assert_eq!(
            frames,
            vec![&b"0"[..], &b"1"[..]],
            "PNGs only, in name order"
        );
        assert!(
            embedded_frames(files, "nep").is_empty(),
            "whole folder names only"
        );
    }

    #[test]
    fn no_weapons_in_the_hangar() {
        let (mut h, mut bar) = hangar();
        h.update(
            &fly(
                Input {
                    bullet: true,
                    bomb: true,
                    ..Input::NONE
                },
                20,
            ),
            &mut bar,
        );
        assert!(h.world.weapons.list.is_empty());
    }

    #[test]
    fn the_blue_barrier_stops_the_ship() {
        let (mut h, mut bar) = hangar();
        // Face up and fly at the barrier for 10 seconds.
        h.world.players[0].ship.rotation = 0;
        h.world.players[0].ship.x = 930_000;
        h.world.players[0].ship.y = 600_000;
        for _ in 0..100 {
            h.update(
                &fly(
                    Input {
                        forward: true,
                        afterburner: true,
                        ..Input::NONE
                    },
                    10,
                ),
                &mut bar,
            );
            let ((_, y), _) = h.flyer();
            // The barrier's foot is at y 267 (picture pixels).
            assert!(y > 250.0, "got through the barrier: y = {y}");
        }
    }

    #[test]
    fn hard_wall_hits_ask_for_the_bounce_sound() {
        let (mut h, mut bar) = hangar();
        h.world.players[0].ship.rotation = 0;
        h.world.players[0].ship.x = 930_000;
        h.world.players[0].ship.y = 600_000;
        let full = fly(
            Input {
                forward: true,
                afterburner: true,
                ..Input::NONE
            },
            1,
        );
        let mut ticks = 0;
        while !h.take_bounce_sound() && ticks < 2000 {
            h.update(&full, &mut bar);
            ticks += 1;
        }
        assert!(ticks < 2000, "hitting the barrier at speed makes the sound");
        assert!(!h.take_bounce_sound(), "once per hit");
        // Sitting still makes none.
        let (mut h, mut bar) = hangar();
        for _ in 0..200 {
            h.update(&fly(Input::NONE, 1), &mut bar);
            assert!(!h.take_bounce_sound());
        }
    }

    #[test]
    fn local_vs_stays_lit_while_its_note_shows() {
        let (mut h, mut bar) = hangar();
        h.update(&keys(|k| k.menu = true), &mut bar);
        h.update(&keys(|k| k.right = true), &mut bar);
        h.update(&keys(|k| k.right = true), &mut bar);
        assert!(matches!(h.panel, Some(Panel::LOCAL_VS)));
        assert_eq!(bar.held, Some(Menu::LocalVs));
        h.update(&keys(|k| k.left = true), &mut bar);
        assert_eq!(bar.held, None, "moved on: no longer lit");
    }

    #[test]
    fn landing_shows_the_outline() {
        let l = layout::parse(BUILT_IN_LAYOUT).unwrap();
        let h = Hangar::for_test(l, ShipKind::Shark, true);
        assert_eq!(h.picked(), ShipKind::Shark);
        assert!(h.outline_from.is_some());
    }
}
