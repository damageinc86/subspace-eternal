//! Subspace Eternal game client.
//!
//! Fly one ship on the SVS map, locally. Arrow keys fly, Shift is the
//! afterburner; Esc then 1-9 (or click -= Ships =-) changes ship; type to
//! chat, Enter sends. The original graphics are built in; a
//! `graphics` folder next to the program overrides them (ship packs).

// No extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod add_zone;
mod arena_builder;
mod banner;
#[cfg(test)]
mod baseduel_bots_match;
mod bot_editor;
mod chat;
mod chats;
mod combat;
mod commands;
mod controls;
mod counter_digits;
mod dev_script;
mod display;
mod extended;
mod fullscreen;
mod graphics_pack;
mod hangar;
mod help;
mod hud_graphics;
mod join;
mod lan;
mod lighting;
mod message_words;
mod mode_builder;
mod mode_details;
mod mode_editor;
mod notes;
mod options;
mod radar;
mod raptor_sheet;
mod records_window;
mod settings_panel;
mod settings_screen;
mod ship_editor;
mod shipset;
mod sound;
mod sound_pack;
mod statbox;
mod stats_window;
mod ui;
mod wasp;
mod world_records;
mod zone_admin;

pub(crate) use look::{art, stars, view};
pub(crate) use zones::{bot_files, freeze_log, game, library, zonecrate};

use art::{animation_frame, Art, Effect, Object, Source};
use game::Game;
use macroquad::prelude::*;
use sim::map::TileMap;
use sim::settings::ShipKind;
use sim::ship::Input;

const MAP_BYTES: &[u8] = include_bytes!("../../../assets/maps/svs.lvl");
const MENU_FONT: &[u8] = include_bytes!("../../../assets/fonts/SquarishSansCT-RegularSC.ttf");
/// The project's own Raptor Hangar font (owner, 2026-12-10): Base Duel's
/// winner announcements.
/// The thin font for the big radar's sector names.
const THIN_FONT: &[u8] = include_bytes!("../../../assets/fonts/JuliusSansOne-Regular.ttf");

/// Colours from the owner's menu mockup.
const MENU_TEXT: Color = Color::new(103.0 / 255.0, 238.0 / 255.0, 88.0 / 255.0, 1.0);

fn window_conf() -> Conf {
    // Window sizes are real screen pixels, whatever Windows' display
    // scaling (Settings > Video > Resolution).
    look::window::dpi_aware();
    let saved = options::Options::load();
    // Developer option SSR_WINDOW=1920x1080 (for screenshots).
    let (w, h) = std::env::var("SSR_WINDOW")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((saved.resolution.0 as i32, saved.resolution.1 as i32));
    let mut conf = Conf {
        window_title: "Subspace Eternal".to_owned(),
        window_width: w,
        window_height: h,
        window_resizable: true,
        // (On Windows the game makes its own fullscreen once running: see
        // `fullscreen.rs`.)
        fullscreen: saved.fullscreen && !cfg!(windows) && std::env::var("SSR_WINDOW").is_err(),
        ..Default::default()
    };
    conf.platform.swap_interval = Some(if saved.vsync { 1 } else { 0 });
    conf
}

fn texture(img: &art::Rgba) -> Texture2D {
    let t = Texture2D::from_rgba8(img.width as u16, img.height as u16, &img.pixels);
    t.set_filter(FilterMode::Nearest);
    t
}

/// The stat box's roster: everyone in the arena (you and the bots).
fn roster(game: &Game) -> Vec<statbox::RosterPlayer> {
    let me = game.player().id;
    game.world
        .players
        .iter()
        .filter(|p| !p.left)
        .map(|p| statbox::RosterPlayer {
            id: p.id,
            name: game.player_name(p.id),
            squad: (game.squads.iter().find(|s| s.0 == p.id))
                .map_or(String::new(), |s| s.1.clone()),
            freq: p.frequency,
            points: p.points,
            kill_points: p.kill_points,
            wins: p.wins,
            losses: p.losses,
            flags: p.ship.flags as u32,
            me: p.id == me,
            spectating: p.spectating,
            rider: p.attached_to == Some(me),
            crown: game.mode.has_crown(p.id),
        })
        .collect()
}

/// Where the spectator's lines about the watched player start: below the
/// top-centre pictures (nullspace draws them from the very top).
const SPECTATE_INFO_Y: f32 = 72.0;

/// A new local game (the local test zone) in this ship.
/// The zone crates for the zone list: file name and the crate, or why it
/// can't be entered. The SVS, Trench Wars, King of the Hill, Killer Wasp and
/// Team versus crates first.
fn zone_crates(lib: &library::Library) -> Vec<(String, Result<zonecrate::ZoneCrate, String>)> {
    // Old text crates and zones of several arenas (Add Zone) together.
    let mut files: Vec<(&String, bool)> = lib
        .crates
        .keys()
        .map(|f| (f, false))
        .chain(
            lib.zone_files
                .keys()
                .filter(|f| !lib.crates.contains_key(*f))
                .map(|f| (f, true)),
        )
        // "Remove Zone" took these off the list (their files stay).
        .filter(|(f, _)| {
            !lib.removed.contains(*f)
                && (matches!(
                    f.as_str(),
                    "svs" | "trench" | "king" | "killer-wasp" | "versus"
                ) || lib
                    .deployed
                    .as_ref()
                    .is_none_or(|deployed| deployed.contains(*f)))
        })
        .collect();
    let rank = |f: &str| match f {
        "svs" => 0,
        "trench" => 1,
        "king" => 2,
        "killer-wasp" => 3,
        "versus" => 4,
        _ => 5,
    };
    files.sort_by_key(|(f, _)| (rank(f), f.to_string()));
    files
        .into_iter()
        .map(|(f, zip)| {
            let c = if zip {
                zonecrate::read_zone(&lib.zone_files[f])
            } else {
                zonecrate::parse(&lib.crates[f])
            }
            .and_then(|c| zonecrate::check(&c, lib).map(|()| c));
            (f.clone(), c)
        })
        .collect()
}

/// The player's own zone crates, by file name (for Deploy LAN beacon).
fn own_crates(lib: &library::Library) -> Vec<String> {
    let built_in = library::Library::builtin_crates();
    lib.crates
        .keys()
        .chain(lib.zone_files.keys())
        .filter(|f| !built_in.contains(&f.as_str()))
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// The zone list's lines for the menu bar.
fn zone_entries(zones: &[(String, Result<zonecrate::ZoneCrate, String>)]) -> Vec<ui::ZoneEntry> {
    zones
        .iter()
        .map(|(file, c)| {
            let mut e = match c {
                Ok(c) => ui::ZoneEntry::ok(&c.name),
                Err(e) => ui::ZoneEntry {
                    name: file.clone(),
                    problem: Some(e.clone()),
                    removable: false,
                },
            };
            e.removable = !zonecrate::BUILTIN_ARENAS.iter().any(|(k, _)| k == file);
            e
        })
        .collect()
}

/// Developer option SSR_SEED=n: one fixed greens seed (screenshots).
fn dev_seed() -> Option<i32> {
    std::env::var("SSR_SEED").ok().and_then(|v| v.parse().ok())
}

/// A new game in zone `zone` of the list, in this ship.
fn new_game(
    zones: &[(String, Result<zonecrate::ZoneCrate, String>)],
    zone: usize,
    arena: usize,
    lib: &library::Library,
    kind: ShipKind,
    start: Option<(i64, i64)>,
) -> Game {
    let built = zones.get(zone).and_then(|(file, c)| {
        let c = c.as_ref().ok()?;
        Some(if c.arenas.is_empty() {
            Game::from_crate(file, c, lib, kind, start)
        } else {
            Game::from_zone_arena(file, c, arena, lib, kind)
        })
    });
    let mut game = match built {
        Some(Ok(g)) => g,
        other => {
            // A broken crate can't be chosen; this is only a safety net.
            let mut g = Game::with(
                TileMap::from_lvl(MAP_BYTES).expect("built-in map is valid"),
                kind,
                start,
            );
            if let Some(Err(e)) = other {
                g.bot_notices.push(format!("Zone crate: {e}"));
            }
            g
        }
    };
    game.bot_notices.extend(
        bot_files::library()
            .1
            .into_iter()
            .map(|p| format!("Bot sets: {p}")),
    );
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_millis() as i32);
    let lineup = std::mem::take(&mut game.bots.lineup);
    game.bots = bots::runner::Runner::new(seed);
    game.bots.lineup = lineup;
    // Developer option SSR_BOTS=<set name>: start with that set, all in
    // at once (screenshots and testing).
    if let Ok(name) = std::env::var("SSR_BOTS") {
        let (library, _) = bot_files::library();
        if let Some(set) = library.iter().find(|s| s.name.eq_ignore_ascii_case(&name)) {
            game.bots.lineup.load(set);
            game.bots.lineup.dispersal.bring_in = bots::lineup::BringIn::AllAtOnce;
            game.bots.lineup.deploy_all = true;
        }
    }
    // Greens: the server will send the seeds. Until then a local stand-in
    // starts from the clock and changes the seed every minute, as a server
    // does. Developer option SSR_SEED=n: one fixed seed (screenshots).
    game.start_greens(dev_seed());
    freeze_log::event(format_args!(
        "game started zone={} arena={} ship={:?} bots_in_lineup={} players={}",
        zones.get(zone).map_or("built-in", |z| z.0.as_str()),
        game.zone_arenas
            .as_ref()
            .map_or("-", |z| z.zone.arenas[z.current].name.as_str()),
        kind,
        game.bots.lineup.bots.len(),
        game.world.players.len(),
    ));
    game
}

/// Kills this frame into the session log.
fn log_kills(game: &Game) {
    let name = |id: u16| game.player_name(id);
    for e in &game.events {
        if let sim::world::Event::Killed { player, killer } = e {
            freeze_log::event(format_args!(
                "kill {} killed {}",
                name(*killer),
                name(*player)
            ));
        }
    }
}

/// Which screen is showing: the hangar, the join screen, or the game.
enum Screen {
    Hangar(Box<hangar::Hangar>),
    /// The join screen, fading in over the hangar it left from.
    Joining(join::Join, Option<Box<hangar::Hangar>>),
    Playing,
}

impl Screen {
    fn can_set_banner(&self, spectating: bool) -> bool {
        match self {
            Self::Hangar(_) => true,
            Self::Playing => spectating,
            Self::Joining(..) => false,
        }
    }
}

/// Developer options read from environment variables (used for automated
/// screenshots; players never need them).
struct DevOptions {
    autopilot: bool,
    menu: Option<ui::Menu>,
    screenshot: Option<(String, u32)>,
    start: Option<(i64, i64)>,
}

impl DevOptions {
    fn from_env() -> Self {
        let screenshot = std::env::var("SSR_SCREENSHOT").ok().and_then(|v| {
            let (path, frames) = v.rsplit_once(',')?;
            Some((path.to_owned(), frames.parse().ok()?))
        });
        let start = std::env::var("SSR_START").ok().and_then(|v| {
            let (x, y) = v.split_once(',')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        });
        let menu = match std::env::var("SSR_MENU").as_deref() {
            Ok("ships") => Some(ui::Menu::Ships),
            Ok("arenas") => Some(ui::Menu::Arenas),
            Ok("zones") => Some(ui::Menu::Zones),
            Ok("hangar") => Some(ui::Menu::Hangar),
            _ => None,
        };
        Self {
            autopilot: std::env::var("SSR_AUTOPILOT").is_ok(),
            menu,
            screenshot,
            start,
        }
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    // The session log, first: a crash while loading is recorded too.
    let mut freeze_log = freeze_log::Log::new("session");
    let dev = DevOptions::from_env();
    let map = TileMap::from_lvl(MAP_BYTES).expect("built-in map is valid");
    let mut art = Art::load(MAP_BYTES);
    let default_nightwasp = art.nightwasp.clone();
    let graphics_base = Art::load_from(MAP_BYTES, &[]);
    graphics_pack::Picker::restore(&mut art, &graphics_base);
    shipset::Picker::restore(&mut art, &default_nightwasp, &graphics_base);
    let mut tiles_tex = texture(&art.tiles);
    let mut ships_tex = texture(&art.ships);
    let mut nightwasp_tex = texture(&art.nightwasp);
    let mut object_tex: Vec<Texture2D> = art.objects.iter().map(|s| texture(&s.image)).collect();
    let mut effect_tex: Vec<Texture2D> = art.effects.iter().map(|s| texture(&s.image)).collect();
    let mut radar = radar::Radar::new();
    let thin_font = ttf_font(THIN_FONT, &[13]);
    // The player's settings (Options > Settings), saved next to the program.
    let mut options = options::Options::load();
    freeze_log::settings(&options.to_text());
    freeze_log::event(format_args!(
        "screen {}x{} dpi_scale={}",
        screen_width(),
        screen_height(),
        screen_dpi_scale()
    ));
    let mut settings = settings_screen::SettingsScreen::default();
    // Options > Settings > Zone Admin (bots), and the Workshop's bot sets.
    let mut zone_admin = zone_admin::ZoneAdmin::default();
    let mut backspace_repeat = controls::KeyRepeat::default();
    let mut roster_up = controls::KeyRepeat::default();
    let mut roster_down = controls::KeyRepeat::default();
    // Developer option SSR_ADMIN_PAGE=bots|solo|turret: Zone Admin's page
    // (screenshots).
    let admin_page = std::env::var("SSR_ADMIN_PAGE").ok().map(|v| {
        zone_admin::Page::ALL
            .into_iter()
            .find(|p| p.name().eq_ignore_ascii_case(&v))
            .unwrap_or(zone_admin::Page::Bots)
    });
    let mut bot_library = bot_files::library().0;
    let mut bot_editor: Option<bot_editor::BotEditor> = None;
    // Engineering > Ship settings editor's set picker (in the hangar), and
    // the editor itself while its preview arena is the game.
    let mut ship_picker: Option<ship_editor::picker::Picker> = None;
    // Engineering > Game mode editor (in the hangar). SSR_MODE_EDITOR=1
    // opens it at start (screenshots).
    let mut mode_editor: Option<mode_editor::ModeEditor> = std::env::var("SSR_MODE_EDITOR")
        .ok()
        .map(|_| mode_editor::ModeEditor::new(&bot_files::program_dir()));
    let mut ship_editor: Option<Editor> = None;
    // SSR_ADD_ZONE=1 opens Add Zone at start; demo opens the Depot builder
    // with a zone half made (screenshots).
    let mut add_zone: Option<add_zone::AddZone> = std::env::var("SSR_ADD_ZONE").ok().map(|v| {
        let base = bot_files::program_dir();
        if v == "demo" {
            let mut builder = add_zone::AddZone::crate_builder(&base);
            builder.demo();
            builder
        } else {
            add_zone::AddZone::new(&base)
        }
    });
    // Engineering > Arena builder's first window (in the hangar).
    // SSR_ARENA_PICKER=1 opens it at start (screenshots).
    // Engineering > Game mode builder: its window, over its own game.
    let mut mode_builder: Option<mode_builder::ModeBuilder> = None;
    // The arena's extended graphics, ready to draw.
    let mut arena_gfx = extended::ArenaGraphics::none();
    let mut arena_picker: Option<arena_builder::picker::Picker> =
        std::env::var("SSR_ARENA_PICKER").ok().map(|_| {
            arena_builder::picker::Picker::new(
                &bot_files::program_dir(),
                &ship_editor::sets::conf_dir(),
            )
        });
    // What to do once the editor may close (asked about unsaved changes).
    let mut editor_leave: Option<ui::Action> = None;
    // Developer option SSR_BOT_EDITOR=1: start in the Workshop's Bot editor.
    if std::env::var("SSR_BOT_EDITOR").is_ok() {
        let mut ed = bot_editor::BotEditor::new(bot_library.clone());
        ed.handle(bot_editor::EditorKey::Enter);
        ed.handle(bot_editor::EditorKey::Down);
        bot_editor = Some(ed);
    }
    let mut pads = controls::Gamepads::new();
    let mut fullscreen = options.fullscreen && !cfg!(windows);
    let mut fill_screen = false;
    let mut window_resolution = options.resolution;
    // At the start too: the saved size, centred, shrunk if the screen is
    // smaller (not for SSR_WINDOW screenshots).
    let mut pending_window_resize = std::env::var("SSR_WINDOW").is_err();
    // Developer option SSR_SETTINGS=section[,line]: open Settings there.
    if let Ok(v) = std::env::var("SSR_SETTINGS") {
        let (name, line) = v.split_once(',').unwrap_or((&v, "0"));
        settings.show_at(name, line.parse().unwrap_or(0));
    }
    // Developer option SSR_ADMIN_PAGE=<a Zone Admin line's name>.
    if let Some(p) = admin_page {
        settings.choose_admin(Some(p));
    }
    let mut sounds = sound::Sounds::load(options.mute).await;
    let mut effects = combat::Effects::default();
    let mut lighting = lighting::Lighting::new();
    let font = ttf_font(MENU_FONT, &[14, 16, 22]);
    // Developer options SSR_SHIP=1..9 (start as that ship) and
    // SSR_START=x,y (start near that tile), for screenshots.
    let kind = std::env::var("SSR_SHIP")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|i| (1..=ShipKind::ALL.len()).contains(i))
        .map_or(ShipKind::Warbird, |i| ShipKind::ALL[i - 1]);
    // The library of maps, ship settings, modes and zone crates.
    let (mut library, library_notes) = library::Library::load();
    let mut zones = zone_crates(&library);
    // SSR_ZONE=n: start in zone n of the list (screenshots).
    let mut zone_index = std::env::var("SSR_ZONE")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&i| i < zones.len())
        .unwrap_or(0);
    let _ = map;
    let mut game = new_game(&zones, zone_index, 0, &library, kind, dev.start);
    // Where a region's auto-warp puts us in the arena it sends us to.
    let mut arena_warp_spot: Option<(i16, i16)> = None;
    // Developer option: draw the map's regions.
    let show_regions = std::env::var_os("SSR_SHOW_REGIONS").is_some();
    let show_walls = std::env::var_os("SSR_SHOW_WALLS").is_some();
    // The zone's tileset (a pack arena carries its own map).
    if let Some(start) = &game.carried {
        tiles_tex = texture(&art::tileset_for(&start.map));
    } else if let Some((_, c)) = &game.zone {
        tiles_tex = texture(&art::tileset_for(&library.maps[&c.map]));
    }
    game.bot_notices
        .extend(library_notes.into_iter().map(|n| format!("Library: {n}")));
    let mut menu = ui::MenuBar::new(
        ui::BitmapFont::new(&ui::tallfont()),
        ttf_font(MENU_FONT, &[14]),
        &ui::zones_frame(),
        &ui::ticks(),
    );
    menu.state.zones = zone_entries(&zones);
    let mut chat = chat::Chat::default();

    // Developer options for screenshots: SSR_CHAT="line|line" sends lines,
    // SSR_TYPING="text" leaves text on the input line.
    for line in std::env::var("SSR_CHAT")
        .unwrap_or_default()
        .split('|')
        .filter(|l| !l.is_empty())
    {
        chat.input = line.to_owned();
        chat.send("You");
    }
    chat.input = std::env::var("SSR_TYPING").unwrap_or_default();
    // The program opens in the hangar. Developer option SSR_SCREEN=game
    // (or any of SSR_START, SSR_SHIP, SSR_CHAT, SSR_AUTOPILOT, SSR_MENU)
    // starts in the game; SSR_SCREEN=join on the join screen;
    // SSR_HANGAR_FOCUS=n arrows onto station n; SSR_HANGAR_LANDING=1 shows
    // a landing.
    // Developer option SSR_SHIP_EDITOR=<set name>: start in the editor with
    // that set (made from the built-in SVS settings if missing).
    if let Ok(name) = std::env::var("SSR_SHIP_EDITOR") {
        let dir = ship_editor::sets::conf_dir();
        let file = ship_editor::sets::list(&dir)
            .into_iter()
            .find(|e| e.name.eq_ignore_ascii_case(&name))
            .and_then(|e| e.file)
            .map_or_else(
                || ship_editor::sets::create(&dir, &name, ship_editor::sets::templates()[0].1),
                Ok,
            );
        match file.and_then(|f| ship_editor::sets::read(&f).map(|d| (f, d))) {
            Ok((file, doc)) => {
                game = Game::preview(&doc.text(), game.kind());
                ship_editor = Some(Editor::Ship(Box::new(ship_editor::ShipEditor::open(
                    name, file, doc, &mut game,
                ))));
                tiles_tex = texture(&art::tileset_for(ship_editor::arena_map::BYTES));
                menu.set_mode(ui::BarMode::Editor);
            }
            Err(e) => freeze_log::event(format_args!("ERROR SSR_SHIP_EDITOR: {e}")),
        }
    }
    // Developer option SSR_ARENA_BUILDER=<mode>,<settings>,<folder>/<map>:
    // start inside the arena builder (screenshots).
    let dev_arena = std::env::var("SSR_ARENA_BUILDER").ok().and_then(|spec| {
        let mut p = arena_builder::picker::Picker::new(
            &bot_files::program_dir(),
            &ship_editor::sets::conf_dir(),
        );
        p.dev_start(&spec)
            .map_err(|e| freeze_log::event(format_args!("ERROR SSR_ARENA_BUILDER: {e}")))
            .ok()
    });
    let screen_var = std::env::var("SSR_SCREEN").unwrap_or_default();
    let dev_game = [
        "SSR_START",
        "SSR_SHIP",
        "SSR_CHAT",
        "SSR_AUTOPILOT",
        "SSR_MENU",
    ]
    .iter()
    .any(|v| std::env::var(v).is_ok());
    // Developer option SSR_MODE_BUILDER=1 (or =[<conf folder>/<set>,]<maps
    // folder>/<map>: also pick them and scan): start in the Game mode
    // builder.
    let mut dev_builder = std::env::var("SSR_MODE_BUILDER").ok();
    // SSR_GRAPHICS_EDITOR=1 opens the Arena Extended graphics editor's pack
    // list; =<pack name> also chooses that pack and presses [Edit Extended
    // Graphics] (screenshots).
    let mut dev_graphics = std::env::var("SSR_GRAPHICS_EDITOR").ok();
    let mut screen = match screen_var.as_str() {
        _ if ship_editor.is_some() => Screen::Playing,
        _ if dev_builder.is_some() || dev_graphics.is_some() => Screen::Joining(
            join::Join::mode_workspace(
                kind,
                if dev_graphics.is_some() {
                    mode_builder::Workspace::ArenaGraphicsEditor
                } else {
                    mode_builder::Workspace::GameModeBuilder
                },
            ),
            None,
        ),
        _ if dev_arena.is_some() => Screen::Joining(
            join::Join::arena(kind, dev_arena.clone().expect("checked")),
            None,
        ),
        "game" => Screen::Playing,
        "join" => Screen::Joining(join::Join::local(kind, 0), None),
        _ if dev_game => Screen::Playing,
        _ => {
            let mut h =
                hangar::Hangar::new(&art, kind, std::env::var("SSR_HANGAR_LANDING").is_ok());
            menu.set_mode(ui::BarMode::Hangar);
            // SSR_HANGAR_PICK=n: click ship n (index in ShipKind::ALL).
            if let Some(n) = std::env::var("SSR_HANGAR_PICK")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
            {
                if let Some(sp) = h.layout.spots.iter().find(|s| s.ship == n) {
                    let click = hangar::HangarInput {
                        mouse: Some((sp.x, sp.y)),
                        click: true,
                        ..Default::default()
                    };
                    h.update(&click, &mut menu.state);
                }
            }
            Screen::Hangar(Box::new(h))
        }
    };
    // Starting straight in a zone (developer options): its greeting.
    // Otherwise each zone greets when it's entered.
    if matches!(screen, Screen::Playing) && ship_editor.is_none() {
        if let Some(w) = welcome_for(&zones, zone_index) {
            chat.add(chat::Kind::Arena, "", w);
        }
    }
    menu.open = dev.menu;
    // SSR_HANGAR_BAR=1 opens the hangar bar's Zones menu (screenshots).
    if std::env::var("SSR_HANGAR_BAR").is_ok() {
        menu.open = Some(ui::Menu::Zones);
    }
    let mut banner = banner::Picker::load();
    let mut shipset = shipset::Picker::default();
    // Keep the player's normal shipset outside the Sniper arena.
    let mut sniper_art_backup: Option<(art::Rgba, art::Rgba, art::Source)> = None;
    let mut sniper_art_checked = false;
    let mut sniper_bonus_tex: Option<Texture2D> = None;
    let mut graphics_pack = graphics_pack::Picker::default();
    let mut sound_pack = sound_pack::Picker::default();
    let mut wasp = wasp::Screen::default();
    let mut script = dev_script::Script::load();
    let mut notes = notes::Notes::default();
    let mut frame = 0u32;
    let perf_trace = std::env::var_os("SSR_PERF_TRACE").is_some();
    // Seconds not yet counted by the hangar's 100 Hz clock.
    let mut menu_clock = 0.0f64;
    // SSR_HELP=n: show help page n (from 0) in the game.
    let mut statbox = statbox::Statbox::default();
    // Choices made with ? commands this session (?kill, ?away, ...).
    let mut session = commands::Session::default();
    // The "Game mode details" button and window, and the game mode's
    // countdown number (shown until the time given).
    let mut details = mode_details::ModeDetails::default();
    let mut records = records_window::RecordsWindow::default();
    let mut bots_window = lan::bots_window::BotsWindow::default();
    let mut last_kills = message_words::Last::default();
    let mut chats = chats::Chats::default();
    // `?zone NAME`: where to, once back in the hangar.
    let mut zone_wish: Option<String> = None;
    let mut zone_asked: Option<(String, std::time::Instant)> = None;
    // In the hangar: the zones listed, and the one looked at.
    let mut record_books: Vec<(std::path::PathBuf, String)> = Vec::new();
    let mut record_book: Option<std::path::PathBuf> = None;
    let mut records_asked = 0.0;
    // A whole record being checked.
    // Records being read, and copies as last read.
    let mut record_load: Option<std::thread::JoinHandle<lan::Loaded>> = None;
    let mut record_match: Option<(u32, std::thread::JoinHandle<Option<server::records::Match>>)> =
        None;
    // Records of all zones: a pilot's, one match, and for the chat.
    let mut world_pilot: Option<world_records::Asked<_>> = None;
    let mut world_game: Option<world_records::Asked<_>> = None;
    let mut world_said: Option<world_records::Asked<_>> = None;
    let mut record_copies: Option<lan::Copied> = None;
    let mut record_check: Option<std::thread::JoinHandle<lan::witness::Checked>> = None;
    // Base Duel's "Stats for last round" (SSR_STATS_OPEN=1 opens it,
    // =match on the This match tab; screenshots).
    let stats_open = std::env::var("SSR_STATS_OPEN").ok();
    let mut stats_window = stats_window::StatsWindow {
        open: stats_open.is_some(),
        tab: usize::from(stats_open.as_deref() == Some("match")),
        auto_until: None,
        ..Default::default()
    };
    let mut countdown: Option<(u32, f64, Option<modes::baseduel::GraphicSlot>)> = None;
    // The Trench Wars counter digits (Base Duel's countdowns and round
    // clock, owner 2026-12-10).
    let counter = counter_digits::CounterDigits::load();
    let raptor = raptor_sheet::RaptorSheet::load();
    // A game mode's big announcement (Base Duel results) and until when.
    let mut announce: Option<(String, f64, modes::baseduel::GraphicSlot)> = None;
    let mut graphic_cue = None;
    const ROUND_STARTED_GRAPHIC_SECONDS: f64 = 1.5;
    // The game mode's screen pictures (round timer, chevrons, ...).
    let mut hud_pictures = hud_graphics::HudGraphics::none();
    // The Graphics key (F8) hides the starfield and light effects.
    let mut show_graphics = true;
    let mut help = help::Help {
        page: std::env::var("SSR_HELP").ok().and_then(|v| v.parse().ok()),
    };

    // LAN play: deployed beacons, Local VS., and the beacon we're in.
    let mut lan = lan::Lan::new(&bot_files::program_dir());
    // Developer option SSR_LAN=deploy|beacons|shutdown|local|records|<dialog>, with
    // SSR_LAN_NAME, SSR_LAN_DEPLOY=<zone key> and SSR_LAN_JOIN=<address>
    // (screenshots, and two games on one computer).
    let mut lan_next = lan.dev_start(kind);
    if let (Screen::Hangar(h), Ok(v)) = (&mut screen, std::env::var("SSR_LAN")) {
        h.panel = hangar::panels::Panel::dev(&v);
        if v == "records" {
            record_books = lan.record_books();
            records.open_hangar(record_books.iter().map(|b| b.1.clone()).collect());
            records.pilots = lan.own_pilots();
        }
    }
    let mut asked_to_keep_window = false;
    // The beacon's answer, kept until the join screen is done.
    let mut lan_welcome = None;

    loop {
        let frame_started = std::time::Instant::now();
        // Anywhere but in the zone: we've left the beacon we were in.
        // To another arena of the beacon we're in, with the connection we
        // have; anywhere else means leaving it.
        if let Screen::Joining(j, _) = &screen {
            let (arena, ship) = (j.other_arena(), j.ship());
            // A region's spot in another arena counts only on the way there.
            if arena.is_none() && !j.is_lan() {
                arena_warp_spot = None;
            }
            if arena.is_some_and(|a| lan.go_to_arena(a, ship)) {
                screen = Screen::Joining(join::Join::lan(ship), None);
            }
        }
        if lan.take_new_files() {
            library = library::Library::load().0;
            zones = zone_crates(&library);
            zone_index = zone_index_of(&zones, &game, zone_index);
            menu.state.zones = zone_entries(&zones);
        }
        if !matches!(screen, Screen::Playing) {
            sounds.hold_at(sound::Sfx::KwRumble, 0.0);
        }
        if lan.session.is_some() && !matches!(screen, Screen::Playing) {
            lan.leave();
            chat.me = None;
        }
        lan.frame(matches!(&screen, Screen::Hangar(h) if h.local_vs_open()));
        chats.frame(lan.flown(), matches!(screen, Screen::Playing), &mut chat);
        if std::mem::take(&mut chats.keepers) {
            lan.look_for_news();
        }
        chats.window.missing = lan.no_chats();
        if std::mem::take(&mut chats.window.wants_pilot) {
            lan.open_pilots(lan::pilots::View::All);
        }
        // (Nothing in front of the hangar; and no questions on pictures for the docs.)
        let bare = matches!(&screen, Screen::Hangar(_))
            && !settings.open
            && bot_editor.is_none()
            && ship_picker.is_none()
            && mode_editor.is_none()
            && arena_picker.is_none()
            && add_zone.is_none()
            && std::env::var("SSR_SCREENSHOT").is_err();
        lan.see_to_names(bare);
        lan.look_online(
            zone_asked.is_some()
                || matches!(&screen, Screen::Hangar(h) if h.online_open()
            || menu.open == Some(ui::Menu::Zones)),
        );
        // While others depend on this game, closing its window asks first
        // and says goodbye properly.
        if lan.busy() && !asked_to_keep_window {
            asked_to_keep_window = true;
            prevent_quit();
        }
        if asked_to_keep_window && is_quit_requested() && lan.may_quit() {
            break;
        }
        if matches!(screen, Screen::Playing) {
            menu.set_ship_roster(game.world.arena.available_ships());
        }
        let wants_sniper_art = matches!(screen, Screen::Playing) && game.world.arena.sniper_1996;
        if wants_sniper_art && !sniper_art_checked {
            sniper_art_checked = true;
            let bonus_path = bot_files::program_dir().join("shipsets/Sniper/prizes.bmp");
            sniper_bonus_tex = art::sniper_bonus_sheet(&bonus_path).map(|img| texture(&img));
            if sniper_bonus_tex.is_none() {
                game.bot_notices.push(
                    "Sniper: original bonus artwork missing or invalid; add shipsets/Sniper/prizes.bmp."
                        .into(),
                );
            }
            let backup = (
                art.ships.clone(),
                art.nightwasp.clone(),
                art.ships_source.clone(),
            );
            if shipset::Picker::apply_sniper(&mut art, &default_nightwasp) {
                sniper_art_backup = Some(backup);
                ships_tex = texture(&art.ships);
                nightwasp_tex = texture(&art.nightwasp);
                wasp.forget_pictures();
            } else {
                game.bot_notices.push(
                    "Sniper: optional shipset missing or invalid; add shipsets/Sniper/ships.bmp."
                        .into(),
                );
            }
        } else if !wants_sniper_art && sniper_art_checked {
            sniper_art_checked = false;
            sniper_bonus_tex = None;
            if let Some((ships, nightwasp, source)) = sniper_art_backup.take() {
                art.ships = ships;
                art.nightwasp = nightwasp;
                art.ships_source = source;
                ships_tex = texture(&art.ships);
                nightwasp_tex = texture(&art.nightwasp);
                wasp.forget_pictures();
                if let Screen::Hangar(h) = &mut screen {
                    h.refresh_shipset(&art);
                }
            }
        }
        freeze_log.stage("settings_input", game.tick);
        // Settings that apply every frame.
        view::set(
            options.zoom as f32 / 100.0,
            view::auto_ui_scale(screen_height()) * options.hud_size as f32 / 100.0,
        );
        sounds.set_volume(options.volume as f32 / 100.0);
        view::set_map_brightness(options.map_brightness as f32 / 100.0);
        chat.lines = options.chat_lines as usize;
        chat.name_len = options.name_column as usize;
        chat.ignore_macros = options.ignore_macros;
        // Settings > Game screen: the stat box's view and height.
        statbox.view = statbox::View::ALL[options.statbox_view as usize % 7];
        statbox.rows = options.statbox_lines as usize;
        if options.fullscreen != fullscreen {
            fullscreen = options.fullscreen;
            fullscreen::set(fullscreen);
            if !fullscreen && options.fill_screen {
                fullscreen::fill(true);
            }
        }
        // Video > Fullscreen windowed (Fullscreen wins while it is on).
        if options.fill_screen != fill_screen {
            fill_screen = options.fill_screen;
            if !fullscreen {
                fullscreen::fill(fill_screen);
            }
        }

        if options.resolution != window_resolution {
            window_resolution = options.resolution;
            pending_window_resize = true;
        }
        // Choosing a size leaves fullscreen (settings_screen), so it
        // applies this frame: the window's inside becomes exactly that
        // many screen pixels.
        if !fullscreen && !fill_screen && std::mem::take(&mut pending_window_resize) {
            let used = fullscreen::resize(window_resolution);
            freeze_log::event(format_args!(
                "window resized to {} (asked {})",
                used.label(),
                window_resolution.label()
            ));
        }

        // Controls through the player's bindings: keys held, and keys
        // pressed this frame (act once). The Settings window takes the
        // keyboard (and stops the ship) while it is open.
        for n in game.bot_notices.drain(..) {
            chat.add(chat::Kind::Arena, "", &n);
        }
        let keyboard = controls::Keyboard::now(&mut backspace_repeat);
        let pad_pressed = pads.poll();
        let banner_was_open = banner.open;
        // Add Zone has the keyboard and mouse while open: input it first
        // (a zone written opens the Zones list with it chosen).
        let add_zone_was_open = add_zone.is_some();
        if let Some(z) = &mut add_zone {
            match add_zone_input(z, &keyboard) {
                Some(add_zone::Done::Close) => add_zone = None,
                Some(add_zone::Done::Stored(key) | add_zone::Done::Deleted(key)) => {
                    freeze_log::event(format_args!("Storage Depot changed crate {key}"));
                    library = library::Library::load().0;
                    zones = zone_crates(&library);
                    zone_index = zone_index_of(&zones, &game, zone_index);
                    menu.state.zones = zone_entries(&zones);
                    menu.state.zone_line = menu.state.zone_line.min(zones.len());
                }
                Some(add_zone::Done::Deployed(key)) => {
                    add_zone = None;
                    freeze_log::event(format_args!("Add Zone deployed {key}"));
                    library = library::Library::load().0;
                    zones = zone_crates(&library);
                    // The zone we're in may have moved in the list.
                    zone_index = zone_index_of(&zones, &game, zone_index);
                    menu.state.zones = zone_entries(&zones);
                    show_new_zone(&mut menu.state, &zones, &key);
                }
                None => {}
            }
        }
        // LAN play's small windows, likewise.
        let lan_dialog_was_open = lan.dialog.is_some();
        if let Some(a) = lan.update_dialog(&keyboard) {
            let ship = match &screen {
                Screen::Hangar(h) => h.picked(),
                _ => game.kind(),
            };
            lan_next = lan.answered(a, ship);
        }
        // Yes to quitting. (In a zone or an editor it goes the way of the
        // menu's Quit below, which asks about unsaved work.)
        if lan_next == Some(lan::Next::Quit) && !matches!(screen, Screen::Playing) {
            freeze_log::event("quit, with LAN beacons running");
            break;
        }
        // The records window in the hangar has the keys and the mouse.
        if records.open && records.hangar != matches!(screen, Screen::Hangar(_)) {
            records.open = false;
        }
        let records_had_keys = records.open && records.hangar;
        if records_had_keys {
            use options::Key::Code;
            let key = |k| keyboard.pressed(Code(k));
            let mut ask = None;
            if is_mouse_button_pressed(MouseButton::Left) {
                ask = records.click(view::ui_w(), view::ui_mouse()).1;
            }
            for (k, by) in [
                (KeyCode::Up, -1),
                (KeyCode::Down, 1),
                (KeyCode::PageUp, -20),
                (KeyCode::PageDown, 20),
            ] {
                if key(k) {
                    records.scroll(by);
                }
            }
            if key(KeyCode::Escape) {
                records.back();
            }
            match ask {
                Some(records_window::Ask::Zone(i)) => {
                    record_book = record_books.get(i).map(|b| b.0.clone());
                    record_copies = None;
                    record_match = None;
                    record_load = record_book.as_ref().map(|p| lan.read_records(p));
                }
                Some(records_window::Ask::World(n)) => world_pilot = Some(lan.world().pilot(&n)),
                Some(records_window::Ask::WorldGame(k)) => {
                    world_game = Some(lan.world().game(k));
                }
                Some(records_window::Ask::Check) => {
                    record_check = record_book
                        .as_ref()
                        .map(|p| lan.check_book(p, record_copies.clone()));
                }
                Some(records_window::Ask::Match(n)) => {
                    record_match = (record_book.as_ref())
                        .map(|p| (n, lan.read_match(p, n, record_copies.clone())));
                }
                None => {}
            }
        }
        if record_load.as_ref().is_some_and(|t| t.is_finished()) {
            let l = record_load.take().and_then(|t| t.join().ok());
            let (view, copies) = l.map_or((None, None), |l| (l.view, l.copies));
            record_copies = copies;
            if records.open && records.hangar {
                records.show(view);
            }
        }
        const CRASHED: &str = "ERROR it crashed";
        if world_pilot.as_ref().is_some_and(|t| t.is_finished()) {
            if let Some(t) = world_pilot.take() {
                records.show_world(t.join().unwrap_or_else(|_| Err(CRASHED.into())));
            }
        }
        if world_game.as_ref().is_some_and(|t| t.is_finished()) {
            if let Some(t) = world_game.take() {
                records.show_world_game(t.join().unwrap_or_else(|_| Err(CRASHED.into())));
            }
        }
        if world_said.as_ref().is_some_and(|t| t.is_finished()) {
            if let Some(t) = world_said.take() {
                let all = match t.join().unwrap_or_else(|_| Err(CRASHED.into())) {
                    Ok(t) => world_records::said(&t),
                    Err(e) => vec![e],
                };
                for t in all {
                    chat.add(chat::Kind::Arena, "", &t);
                }
            }
        }
        if record_match.as_ref().is_some_and(|t| t.1.is_finished()) {
            if let Some((n, t)) = record_match.take() {
                records.show_match(n, t.join().ok().flatten());
            }
        }
        if record_check.as_ref().is_some_and(|c| c.is_finished()) {
            if let Some(Ok(c)) = record_check.take().map(|c| c.join()) {
                freeze_log::event(format_args!(
                    "record checked: {}: {}",
                    if c.good { "good" } else { "ERROR not good" },
                    c.lines.join(" ")
                ));
                records.show_check(c);
            }
        }
        if let Some(c) = lan.check_record() {
            records.show_check(c);
        }
        // In a beacon the host's computer tells them, anew now and then.
        if records.open && !records.hangar {
            records.online = lan.is_online();
            let now = lan.now();
            match &mut lan.session {
                Some(s) => {
                    if let Some(n) = records.wants_match() {
                        s.ask_records(Some(n), now);
                    } else if get_time() - records_asked > 1.0 || records.waits() {
                        records_asked = get_time();
                        s.ask_records(None, now);
                    }
                    if let Some(w) = &s.witness {
                        records.faults.clone_from(&w.memory.faults);
                    }
                    for (of, text) in std::mem::take(&mut s.records) {
                        match of {
                            None => records.show(server::records::View::read(&text)),
                            Some(n) => {
                                records.show_match(n, server::records::Match::read(&text));
                            }
                        }
                    }
                }
                None => records.open = false,
            }
        }
        if bots_window.open && matches!(screen, Screen::Playing) {
            let wheel = mouse_wheel().1;
            if wheel != 0.0 && bots_window.under(view::ui_w(), view::ui_mouse()) {
                let (rights, bots) = lan.bots_here(&game);
                bots_window.wheel(if wheel < 0.0 { 3 } else { -3 }, &rights, &bots);
            }
        }
        if records.open {
            let wheel = mouse_wheel().1;
            if wheel != 0.0 && records.under(view::ui_w(), view::ui_mouse()) {
                records.scroll(if wheel < 0.0 { 3 } else { -3 });
            }
        }
        let settings_was_open = settings.open
            || add_zone_was_open
            || lan_dialog_was_open
            || banner_was_open
            || records_had_keys
            || shipset.open
            || graphics_pack.open
            || sound_pack.open;
        let mut bar_step: Option<bool> = None;
        let mut options_bar_action = None;
        let mut actions = controls::keyboard_actions(&options, &keyboard);
        // While the menu bar is open the gamepad drives it, not the ship.
        let bar_open = menu.selectable();
        if !bar_open {
            pads.add_to(&options, &pad_pressed, &mut actions);
        }
        // Zone admins see Settings > Zone Admin while in a zone; in a LAN
        // beacon its host does, for the bots.
        settings.only_bots = game.lan;
        settings.admin_visible = matches!(screen, Screen::Playing)
            && (!game.lan || lan.session.as_ref().is_some_and(|s| s.welcome.host))
            && game.permissions.may_see_zone_admin("You", true);
        if sound_pack.open {
            if matches!(screen, Screen::Hangar(_)) {
                sound_pack.update(&mut sounds, options.mute).await;
            } else {
                sound_pack.close();
            }
            actions = controls::Actions::default();
        } else if graphics_pack.open {
            if matches!(screen, Screen::Hangar(_)) {
                if graphics_pack.update(&mut art, &graphics_base) {
                    object_tex = art.objects.iter().map(|s| texture(&s.image)).collect();
                    effect_tex = art.effects.iter().map(|s| texture(&s.image)).collect();
                    radar.forget();
                }
            } else {
                graphics_pack.close();
            }
            actions = controls::Actions::default();
        } else if shipset.open {
            if let Screen::Hangar(h) = &mut screen {
                if shipset.update(&mut art, &default_nightwasp, &graphics_base) {
                    ships_tex = texture(&art.ships);
                    nightwasp_tex = texture(&art.nightwasp);
                    wasp.forget_pictures();
                    h.refresh_shipset(&art);
                }
            } else {
                shipset.close();
            }
            actions = controls::Actions::default();
        } else if banner_was_open {
            banner.update(screen.can_set_banner(game.spectating()));
            actions = controls::Actions::default();
        } else if settings.open {
            let was_admin = settings.on_zone_admin();
            let (mx, my) = view::ui_mouse();
            let point = vec2(mx, my);
            let hud_size = vec2(view::ui_w(), view::ui_h());
            if is_mouse_button_pressed(MouseButton::Left)
                && settings.dismiss_outside(point, hud_size)
            {
                options_bar_action = menu.switch_from_options(point, hud_size);
            } else {
                settings.update(&mut options, &keyboard, &pad_pressed);
            }
            if settings.on_zone_admin() {
                if !was_admin {
                    let (lib, problems) = bot_files::library();
                    bot_library = lib;
                    zone_admin.show_problems(&problems);
                }
                // The page of the Zone Admin line chosen in the list.
                zone_admin.set_page(settings.admin_page());
                // Arena settings edit the arena's team spawns.
                zone_admin.spawns = game.world.arena.spawns;
                zone_admin.file_spawns = game.file_spawns();
                zone_admin.crowns = game.crowns_on();
                zone_admin.crowns_fixed = if game.king_mode() {
                    Some("King of the Hill always has crowns.")
                } else if ship_editor.is_some() {
                    Some("Use the Crowns switch at the top of the arena builder.")
                } else {
                    None
                };
                zone_admin_keys(&mut zone_admin, &keyboard, &mut game, &mut bot_library);
                zone_admin_mouse(
                    &mut zone_admin,
                    settings.pane_origin(),
                    &mut game,
                    &mut bot_library,
                );
                if zone_admin.crowns != game.crowns_on() {
                    game.set_crowns(zone_admin.crowns);
                }
                if zone_admin.spawns != game.world.arena.spawns {
                    game.set_spawns(zone_admin.spawns);
                }
            }
            // Left/Right on a Settings window reached by arrowing along
            // the bar: it closed itself; the bar moves on below.
            bar_step = settings.bar_step.take();
            actions = controls::Actions::default();
        } else if add_zone_was_open || lan_dialog_was_open {
            // Add Zone (or a LAN window) is typing: no flying, firing or
            // macros.
            actions = controls::Actions::default();
        } else if !menu.selectable() && matches!(screen, Screen::Playing) {
            let me = game.my_name.as_deref().unwrap_or("You");
            if keyboard_macro(&options, &keyboard) {
                chat.words =
                    message_words::words(&game, &last_kills, statbox.selected_id(&roster(&game)));
            }
            run_macros(&options, &keyboard, &mut chat, me);
        }
        use options::Action as A;
        use options::KeyState as _;
        let banner_shortcut = !settings_was_open
            && matches!(screen, Screen::Playing)
            && menu.selectable()
            && keyboard.pressed(options::Key::Code(KeyCode::B));
        if std::mem::take(&mut settings.banner_requested) || banner_shortcut {
            match banner.request(screen.can_set_banner(game.spectating())) {
                Ok(()) => menu.open = None,
                Err(message) => chat.place(
                    commands::Place::Middle,
                    message.into(),
                    ui::TextColour::Yellow,
                ),
            }
            actions = controls::Actions::default();
        }
        // F1: Continuum's help pages, only while in a zone (owner).
        if actions.pressed(A::Help) && matches!(screen, Screen::Playing) {
            help.next(help::pages().len());
        }
        // F2: the stat box views; PgUp / PgDn move its tick (Continuum).
        if matches!(screen, Screen::Playing) && !menu.selectable() && !settings_was_open {
            if actions.pressed(A::Statbox) {
                statbox.next_view();
                // Settings > Game screen > Stat box follows F2.
                options.statbox_view = statbox.view.index() as u32;
            }
            // Spectating: PgUp / PgDn tick a player, Tab views them (as
            // Continuum; owner, 2026-12-03).
            if keyboard.pressed(options::Key::Code(KeyCode::Tab)) {
                let ticked = statbox.selected_id(&roster(&game));
                game.view_player(ticked);
            }
            // Spectating: the movement keys roam the view (afterburner
            // faster); any of them leaves the watched player.
            let axis =
                |minus: A, plus: A| i32::from(actions.held(plus)) - i32::from(actions.held(minus));
            game.roam(
                axis(A::Left, A::Right),
                axis(A::Forward, A::Backward),
                actions.held(A::Afterburner),
                get_frame_time(),
            );
            // Held PgUp / PgDn keep moving (owner, 2026-12-03).
            let dt = get_frame_time();
            let up = roster_up.update(
                actions.pressed(A::StatboxUp),
                actions.held(A::StatboxUp),
                dt,
            );
            let down = roster_down.update(
                actions.pressed(A::StatboxDown),
                actions.held(A::StatboxDown),
                dt,
            );
            if up + down > 0 {
                let list = roster(&game);
                for _ in 0..up {
                    statbox.move_selected(false, &list);
                }
                for _ in 0..down {
                    statbox.move_selected(true, &list);
                }
            }
        }
        if !matches!(screen, Screen::Playing) && std::env::var("SSR_HELP").is_err() {
            help.page = None;
        }
        if actions.pressed(A::ShowFps) {
            options.frame_rate = !options.frame_rate;
        }
        for (action, up) in [(A::ZoomIn, true), (A::ZoomOut, false)] {
            if actions.pressed(action) {
                options.zoom = options::step(&options::ZOOMS, options.zoom, up);
            }
        }
        let screenshot = actions.pressed(A::Screenshot);
        let (mut input, mut pressed) = actions.ship_input();
        // F7 / Ctrl+F7 act on the player ticked in the roster.
        if matches!(screen, Screen::Playing) && !menu.selectable() && !settings_was_open {
            let keys = actions.roster_input(statbox.selected_id(&roster(&game)));
            pressed.attach = keys.attach;
            pressed.detach_turrets = keys.detach_turrets;
            if actions.pressed(A::Spectate) {
                game.toggle_spectate();
            }
            // Graphics (F8): the decorative background on and off.
            if actions.pressed(A::Graphics) {
                show_graphics = !show_graphics;
            }
        }
        // Esc while writing in Chats only gives the keys back.
        let chats_esc = actions.pressed(A::Menu)
            && matches!(screen, Screen::Playing)
            && !settings_was_open
            && !menu.selectable()
            && chats.escape();
        // The "Game mode details" button; Esc also closes its window.
        if matches!(screen, Screen::Playing) && !settings_was_open && !menu.selectable() {
            let chats_at = chats::Chats::area(view::ui_w(), radar.top());
            let wheel = mouse_wheel().1;
            let over_chats = wheel != 0.0 && chats.wheel(view::ui_mouse(), chats_at, wheel > 0.0);
            // (Those lie on top of it, in a narrow window.)
            let covered = chats_at.x < view::ui_w() / 2.0 + 370.0
                && (records.open || bots_window.open || details.open || stats_window.open);
            if is_mouse_button_pressed(MouseButton::Left)
                && (covered
                    || !chats.click(
                        view::ui_mouse(),
                        view::ui_w(),
                        chats_at,
                        accounts::pilot::unix(),
                    ))
            {
                let lan_now = lan.now();
                let (used, ask) = match game.lan {
                    true => records.click(view::ui_w(), view::ui_mouse()),
                    false => (false, None),
                };
                match ask {
                    Some(records_window::Ask::Check) => {
                        if let Some(s) = &mut lan.session {
                            s.ask_whole(lan_now);
                        }
                    }
                    Some(records_window::Ask::World(n)) => {
                        world_pilot = Some(lan.world().pilot(&n));
                    }
                    Some(records_window::Ask::WorldGame(k)) => {
                        world_game = Some(lan.world().game(k));
                    }
                    _ => {}
                }
                let (rights, bots) = lan.bots_here(&game);
                let (his, ask) = if used {
                    (true, None)
                } else {
                    bots_window.click(view::ui_w(), view::ui_mouse(), &rights, &bots)
                };
                if let (Some(a), Some(s)) = (ask, &mut lan.session) {
                    s.ask_bots(a);
                }
                let used = his
                    || stats_window::source(&game)
                        .is_some_and(|r| stats_window.click(view::ui_mouse(), r));
                if !used {
                    details.click(view::ui_mouse());
                }
            }
            if let Some(r) = stats_window::source(&game) {
                if wheel != 0.0 && !over_chats {
                    stats_window.wheel(view::ui_mouse(), r, if wheel < 0.0 { 3 } else { -3 });
                }
            }
            if actions.pressed(A::Menu) && !chats_esc {
                details.open = false;
                stats_window.open = false;
                records.open = false;
                bots_window.open = false;
                chats.window.open = false;
            }
        }
        if let Some(s) = &script {
            input = s.held();
        }
        if dev.autopilot {
            input = autopilot(game.tick);
            // SSR_AUTOPILOT=bombs: bombs only; =rocket / =burst: fire a
            // rocket or a burst every 2 seconds (screenshots).
            match std::env::var("SSR_AUTOPILOT").as_deref() {
                Ok("bombs") => {
                    input.bomb = input.bullet;
                    input.bullet = false;
                }
                Ok(mode @ ("rocket" | "burst")) => {
                    input.bullet = false;
                    if game.tick % 200 < 2 && game.tick > 20 {
                        pressed.rocket = mode == "rocket";
                        pressed.burst = mode == "burst";
                    }
                }
                _ => {}
            }
        }
        // Keys that belong to the menus this frame (including the one that
        // closes them, e.g. a ship number) must not also reach chat.
        let menu_had_keyboard = menu.selectable()
            || settings_was_open
            || banner_shortcut
            || banner.open
            || shipset.open
            || graphics_pack.open;
        let pad = |b: options::PadButton| pad_pressed.contains(&b);
        let key = |k: KeyCode| keyboard.pressed(options::Key::Code(k));
        let hangar_prompt =
            matches!(screen, Screen::Playing) && menu.open == Some(ui::Menu::Hangar);
        if hangar_prompt {
            input.forward &= !keyboard.down(options::Key::Code(KeyCode::Up));
            input.backward &= !keyboard.down(options::Key::Code(KeyCode::Down));
        }
        let menu_keys = ui::MenuKeys {
            menu: !settings_was_open
                && !chats_esc
                && (actions.pressed(A::Menu)
                    || (bar_open
                        && options
                            .pad_buttons(A::Menu)
                            .iter()
                            .any(|b| pad_pressed.contains(b)))),
            left: key(KeyCode::Left) || pad(options::PadButton::DpadLeft),
            right: key(KeyCode::Right) || pad(options::PadButton::DpadRight),
            up: key(KeyCode::PageUp)
                || (hangar_prompt && key(KeyCode::Up))
                || pad(options::PadButton::DpadUp),
            down: key(KeyCode::PageDown)
                || (hangar_prompt && key(KeyCode::Down))
                || pad(options::PadButton::DpadDown),
            enter: key(KeyCode::Enter) || key(KeyCode::KpEnter) || pad(options::PadButton::South),
            back: pad(options::PadButton::East),
        };
        if !matches!(screen, Screen::Playing) {
            // (Each screen below sets the engine loops itself; switching
            // them off here restarted the hangar's loop every frame.)
            // The hangar and join screen run on the game's 100 Hz clock.
            menu_clock += if dev.screenshot.is_some() {
                1.0 / 60.0
            } else {
                get_frame_time() as f64
            };
            let ticks = (menu_clock * 100.0).floor().min(50.0) as u32;
            menu_clock -= ticks as f64 / 100.0;
            let mut next = None;
            let mut depart = None;
            match &mut screen {
                Screen::Hangar(h) => {
                    // Workshop > Bot editor takes the keyboard while open.
                    let editor_was_open = bot_editor.is_some()
                        || ship_picker.is_some()
                        || mode_editor.is_some()
                        || arena_picker.is_some();
                    if let Some(p) = &mut arena_picker {
                        match arena_picker_input(p, &keyboard) {
                            Some(arena_builder::picker::PickerResult::Close) => arena_picker = None,
                            Some(arena_builder::picker::PickerResult::LibraryChanged) => {
                                library = library::Library::load().0;
                                zones = zone_crates(&library);
                                zone_index = zone_index_of(&zones, &game, zone_index);
                                menu.state.zones = zone_entries(&zones);
                                menu.state.zone_line = menu.state.zone_line.min(zones.len());
                            }
                            Some(arena_builder::picker::PickerResult::Launch(start)) => {
                                arena_picker = None;
                                freeze_log::event(format_args!(
                                    "arena builder going in: {}, {}, {}",
                                    start.mode_name, start.settings_name, start.map_name
                                ));
                                next = Some(Screen::Joining(
                                    join::Join::arena(game.kind(), *start),
                                    None,
                                ));
                            }
                            None => {}
                        }
                    }
                    if let Some(ed) = &mut mode_editor {
                        if mode_editor_input(ed, &keyboard) == mode_editor::Outcome::Close {
                            mode_editor = None;
                            // New or renamed modes and updated crates show
                            // in Local Zones.
                            library = library::Library::load().0;
                            zones = zone_crates(&library);
                            zone_index = zone_index.min(zones.len().saturating_sub(1));
                            menu.state.zones = zone_entries(&zones);
                        }
                    }
                    if let Some(ed) = &mut bot_editor {
                        if bot_editor_keys(ed, &keyboard, &mut bot_library) {
                            bot_editor = None;
                        }
                    }
                    if let Some(p) = &mut ship_picker {
                        match ship_picker_input(p, &keyboard) {
                            Some(ship_editor::picker::PickerResult::Close) => ship_picker = None,
                            Some(ship_editor::picker::PickerResult::Open { name, file }) => {
                                ship_picker = None;
                                freeze_log::event(format_args!(
                                    "ship editor opening {name} ({})",
                                    file.display()
                                ));
                                next = Some(Screen::Joining(
                                    join::Join::ship_settings(game.kind(), name, file),
                                    None,
                                ));
                            }
                            None => {}
                        }
                    }
                    let settings_was_open = settings_was_open || editor_was_open;
                    let fit = h.fit((screen_width(), screen_height()));
                    let (mx, my) = mouse_position();
                    let p = hangar::logic::to_picture((mx, my), fit);
                    let inside =
                        (0..h.layout.size.0).contains(&p.0) && (0..h.layout.size.1).contains(&p.1);
                    let click = !settings_was_open && is_mouse_button_pressed(MouseButton::Left);
                    let on_plate =
                        (menu.plate_rect(&lan.plate())).contains(Vec2::from(view::ui_mouse()));
                    if click && on_plate && lan.dialog.is_none() {
                        freeze_log::event("the pilot's plate clicked");
                        lan.plate_clicked();
                    }
                    let click = click && !on_plate;
                    let input = hangar::HangarInput {
                        ticks,
                        // The player's own flying keys (not while a window
                        // has the keyboard).
                        ship: if settings_was_open {
                            sim::ship::Input::NONE
                        } else {
                            actions.ship_input().0
                        },
                        keys: if let Some(right) = bar_step {
                            ui::MenuKeys {
                                left: !right,
                                right,
                                ..Default::default()
                            }
                        } else if settings_was_open {
                            ui::MenuKeys::default()
                        } else {
                            menu_keys
                        },
                        mouse: inside.then_some(p),
                        ui_mouse: Some(view::ui_mouse()),
                        screen: (screen_width(), screen_height()),
                        ui_scale: view::ui_scale(),
                        busy: settings_was_open,
                        wheel: match mouse_wheel().1 {
                            y if y > 0.0 && !settings_was_open => -1,
                            y if y < 0.0 && !settings_was_open => 1,
                            _ => 0,
                        },
                        bar_step,
                        click,
                        bar_mouse: if settings_was_open {
                            options_bar_action
                        } else {
                            menu.mouse().or_else(|| menu.hangar_keys())
                        },
                        panel_line: if click {
                            h.panel_line_at(view::ui_mouse())
                        } else {
                            None
                        },
                    };
                    // The LAN lists as they are now.
                    if h.panel.is_some() {
                        h.lists = lan.lists(own_crates(&library));
                    }
                    if menu.open == Some(ui::Menu::Zones) {
                        let zones = lan.list_online();
                        menu.state.set_online(zones);
                    }
                    match h.update(&input, &mut menu.state) {
                        Some(hangar::HangarEvent::EnterOnline(i)) => {
                            lan_next = lan.enter_online(i, h.picked());
                        }
                        Some(hangar::HangarEvent::LanPick(kind, line)) => {
                            use hangar::panels::ListKind;
                            lan_next = match kind {
                                ListKind::LocalVs => lan.choose_local(line, h.picked()),
                                ListKind::Online => lan.choose_online(line, h.picked()),
                                ListKind::Deploy => lan.choose_deploy(line),
                                ListKind::Export => lan.choose_export(line),
                                ListKind::ExportSets => {
                                    lan.choose_export_set(line);
                                    None
                                }
                                ListKind::Beacons | ListKind::Scores => None,
                            };
                        }
                        Some(hangar::HangarEvent::ShutDownBeacon(i)) => lan.shut_down(i),
                        Some(hangar::HangarEvent::PutBack(line)) => lan.ask_put_back(line),
                        Some(hangar::HangarEvent::ResetScores(kind, i)) => {
                            lan.reset_scores(kind == hangar::panels::ListKind::Beacons, i);
                        }
                        Some(hangar::HangarEvent::Depart(kind, zone)) => {
                            depart = Some((kind, zone))
                        }
                        Some(hangar::HangarEvent::OpenSettings) => settings.show(),
                        Some(hangar::HangarEvent::PeekSettings) => settings.show_from_bar(),
                        Some(hangar::HangarEvent::OpenBotEditor) => {
                            let (lib, problems) = bot_files::library();
                            let mut ed = bot_editor::BotEditor::new(lib);
                            ed.show_problems(&problems);
                            bot_editor = Some(ed);
                        }
                        Some(hangar::HangarEvent::RemoveZone(i)) => {
                            remove_zone(i, &zones);
                            library = library::Library::load().0;
                            zones = zone_crates(&library);
                            zone_index = zone_index.min(zones.len().saturating_sub(1));
                            menu.state.zones = zone_entries(&zones);
                            menu.state.zone_line = menu.state.zone_line.min(zones.len());
                        }
                        Some(hangar::HangarEvent::OpenRecords) => {
                            freeze_log::event("Pilot records opened");
                            record_books = lan.record_books();
                            let lines = record_books.iter().map(|b| b.1.clone()).collect();
                            records.open_hangar(lines);
                            records.pilots = lan.own_pilots();
                        }
                        Some(hangar::HangarEvent::OpenZoneCrateBuilder) => {
                            freeze_log::event("Storage Depot Zone crate builder opened");
                            add_zone =
                                Some(add_zone::AddZone::crate_builder(&bot_files::program_dir()));
                        }
                        Some(hangar::HangarEvent::AddZone) => {
                            freeze_log::event("Add Zone opened");
                            add_zone = Some(add_zone::AddZone::new(&bot_files::program_dir()));
                        }
                        Some(hangar::HangarEvent::OpenModeWorkspace(workspace)) => {
                            freeze_log::event(format_args!("{} opened", workspace.title()));
                            next = Some(Screen::Joining(
                                join::Join::mode_workspace(game.kind(), workspace),
                                None,
                            ));
                        }
                        Some(hangar::HangarEvent::OpenArenaBuilder) => {
                            arena_picker = Some(arena_builder::picker::Picker::new(
                                &bot_files::program_dir(),
                                &ship_editor::sets::conf_dir(),
                            ));
                        }
                        Some(hangar::HangarEvent::OpenModeEditor) => {
                            mode_editor =
                                Some(mode_editor::ModeEditor::new(&bot_files::program_dir()));
                        }
                        Some(hangar::HangarEvent::OpenShipSettings) => {
                            ship_picker = Some(ship_editor::picker::Picker::new(
                                &ship_editor::sets::conf_dir(),
                            ));
                        }
                        Some(hangar::HangarEvent::OpenShipsetSelector) => {
                            menu.open = None;
                            shipset.request(&graphics_base);
                        }
                        Some(hangar::HangarEvent::OpenGraphicsPackSelector) => {
                            menu.open = None;
                            graphics_pack.request(&graphics_base);
                        }
                        Some(hangar::HangarEvent::OpenSoundPackSelector) => {
                            menu.open = None;
                            sound_pack.request();
                        }
                        Some(hangar::HangarEvent::Quit) if lan.may_quit() => break,
                        // It asks about the running beacons first.
                        Some(hangar::HangarEvent::Quit) => {}
                        None => {}
                    }
                    if let Some(to) = zone_wish.take() {
                        let i = lan.online_names().iter().position(|n| *n == to);
                        lan_next = i.and_then(|i| lan.enter_online(i, h.picked()));
                    }
                    match lan_next.take() {
                        Some(lan::Next::Fly) => {
                            next = Some(Screen::Joining(join::Join::lan(h.picked()), None));
                        }
                        Some(lan::Next::Beacons) => {
                            h.panel = Some(hangar::panels::Panel::list(
                                hangar::panels::ListKind::Beacons,
                            ));
                        }
                        Some(lan::Next::ExportSets) => {
                            h.panel = Some(hangar::panels::Panel::list(
                                hangar::panels::ListKind::ExportSets,
                            ));
                        }
                        Some(lan::Next::Quit) | None => {}
                    }
                    if h.take_bounce_sound() {
                        sounds.play(sound::Sfx::Bounce);
                    }
                    let engine = h.engine();
                    sounds.hold(sound::Sfx::Rocket2, false);
                    sounds.hold(sound::Sfx::Reverse, engine == Some(sound::Sfx::Reverse));
                    sounds.hold(sound::Sfx::Thrust, engine == Some(sound::Sfx::Thrust));
                    h.draw_scene();
                    view::ui_layer();
                    h.draw_ui(&menu.font);
                    menu.draw_plate(&lan.plate());
                    menu.draw(settings.open);
                    if let Some(ed) = &bot_editor {
                        ed.draw(&menu.font);
                    }
                    if let Some(p) = &mut ship_picker {
                        p.draw(&menu.font);
                    }
                    if let Some(ed) = &mode_editor {
                        ed.draw(&menu.font);
                    }
                    if let Some(p) = &mut arena_picker {
                        p.draw(&menu.font);
                    }
                    if let Some(z) = &mut add_zone {
                        z.draw(&menu.font);
                    }
                    records.draw(&menu.font, false);
                    if let Some(d) = &lan.dialog {
                        d.draw(&menu.font);
                    }
                }
                Screen::Joining(j, behind) => {
                    sounds.hold(sound::Sfx::Rocket2, false);
                    sounds.hold(sound::Sfx::Reverse, false);
                    sounds.hold(sound::Sfx::Thrust, true);
                    // The loading screen fades in over the hangar.
                    if let Some(h) = behind.as_ref().filter(|_| j.fade() < 1.0) {
                        h.draw_scene();
                    } else {
                        *behind = None;
                        clear_background(BLACK);
                    }
                    // A LAN beacon: wait to be let in; Esc gives up.
                    let mut lan_over = None;
                    if j.is_lan() {
                        match lan.poll_joining() {
                            Some(Ok(w)) => {
                                j.connected();
                                lan_welcome = Some(w);
                            }
                            Some(Err(e)) => lan_over = Some(Some(e).filter(|e| !e.is_empty())),
                            None if menu_keys.menu => {
                                lan.leave();
                                lan_over = Some(None);
                            }
                            None => {}
                        }
                    }
                    j.line = lan.progress();
                    j.bar = lan.downloaded();
                    let arrived = lan_over.is_none() && j.update(ticks);
                    let mut lan_game = None;
                    if arrived && j.is_lan() {
                        let w = lan_welcome.take().ok_or(lan::session::LOST.to_owned());
                        match w.and_then(|w| lan.enter(w, j.ship())) {
                            Ok(g) => lan_game = Some(g),
                            Err(e) => {
                                lan.leave();
                                lan_over = Some(Some(e));
                            }
                        }
                    }
                    if let Some(why) = &lan_over {
                        arena_warp_spot = None;
                        if let Some(why) = why {
                            lan.dialog = Some(lan.zone_says(why));
                        }
                        menu.set_mode(ui::BarMode::Hangar);
                        sounds.hold(sound::Sfx::Thrust, false);
                        next = Some(Screen::Hangar(Box::new(hangar::Hangar::new(
                            &art,
                            j.ship(),
                            true,
                        ))));
                    }
                    if arrived && lan_over.is_none() {
                        if !j.is_lan() {
                            zone_index = j.zone();
                        }
                        ship_editor = None;
                        // Each arena loads its own pictures (two arenas'
                        // packs may share a name).
                        hud_pictures = hud_graphics::HudGraphics::none();
                        let arena_start = j.arena_start().cloned();
                        mode_builder = None;
                        let into_lan = lan_game.is_some();
                        game = if let Some(g) = lan_game {
                            chat.me = g.my_name.clone();
                            g
                        } else {
                            match (j.workspace(), j.ship_settings_file(), arena_start) {
                                // Both mode workspaces start in empty space.
                                (Some(workspace), _, _) => {
                                    let mut b = mode_builder::ModeBuilder::new(
                                        &bot_files::program_dir(),
                                        workspace,
                                    );
                                    // SSR_MODE_BUILDER=[<conf folder>/<set>,]<maps
                                    // folder>/<map>: pick them and fly the scanned map.
                                    if let Some(name) = dev_graphics.take() {
                                        if let Some(i) = b.packs.iter().position(|p| p.name == name)
                                        {
                                            b.choose_pack(i);
                                            b.edit_graphics();
                                        }
                                    }
                                    // SSR_MODE_BUILDER: the Game mode builder's
                                    // settings and map (the graphics editor
                                    // works on packs).
                                    let dev_builder = dev_builder.take().filter(|_| {
                                        b.workspace == mode_builder::Workspace::GameModeBuilder
                                    });
                                    if let Some(v) = dev_builder {
                                        let (set, map) = match v.split_once(',') {
                                            Some((a, b)) => (Some(a.to_owned()), b.to_owned()),
                                            None => (None, v.clone()),
                                        };
                                        let (sf, sn) = set
                                            .as_deref()
                                            .and_then(|s| s.split_once('/'))
                                            .unwrap_or(("Built-in", "SVS"));
                                        if let Some(i) = b
                                            .sets
                                            .iter()
                                            .position(|s| s.folder == sf && s.name == sn)
                                            .filter(|_| map.contains('/'))
                                        {
                                            b.choose_set(i);
                                        }
                                        if let Some((f, m)) = map.split_once('/') {
                                            // Base Duel: nothing is chosen on
                                            // opening.
                                            b.choose_mode(if sn == "Team versus" { 2 } else { 0 });
                                            let fi = b.folders.iter().position(|x| x.name == f);
                                            let mi = fi.and_then(|fi| {
                                                b.folders[fi].maps.iter().position(|x| x.name == m)
                                            });
                                            if let (Some(fi), Some(mi)) = (fi, mi) {
                                                b.choose_map(fi, mi);
                                                // The mode the map is for.
                                                if b.scan
                                                    .as_ref()
                                                    .is_some_and(|s| s.bases.is_empty())
                                                    && sn != "Team versus"
                                                {
                                                    b.choose_mode(1);
                                                }
                                                b.request_preview();
                                            }
                                        }
                                    }
                                    mode_builder = Some(b);
                                    Game::with(TileMap::empty(), j.ship(), None)
                                }
                                (_, _, Some(start)) => match Game::arena(&start, j.ship()) {
                                    Ok((mut g, warnings)) => {
                                        // The arena as it plays live: greens too.
                                        g.start_greens(dev_seed());
                                        ship_editor = Some(Editor::Arena(Box::new(
                                            arena_builder::ArenaBuilder::open(
                                                start,
                                                warnings,
                                                &bot_files::program_dir(),
                                            ),
                                        )));
                                        g
                                    }
                                    Err(e) => {
                                        freeze_log::event(format_args!("ERROR arena builder: {e}"));
                                        new_game(
                                            &zones,
                                            zone_index,
                                            j.arena_index(),
                                            &library,
                                            j.ship(),
                                            None,
                                        )
                                    }
                                },
                                (_, Some((name, file)), None) => {
                                    match ship_editor::sets::read(file) {
                                        Ok(doc) => {
                                            let mut g = Game::preview(&doc.text(), j.ship());
                                            ship_editor = Some(Editor::Ship(Box::new(
                                                ship_editor::ShipEditor::open(
                                                    name.to_owned(),
                                                    file.to_path_buf(),
                                                    doc,
                                                    &mut g,
                                                ),
                                            )));
                                            g
                                        }
                                        Err(e) => {
                                            freeze_log::event(format_args!("ERROR {e}"));
                                            new_game(
                                                &zones,
                                                zone_index,
                                                j.arena_index(),
                                                &library,
                                                j.ship(),
                                                None,
                                            )
                                        }
                                    }
                                }
                                (_, None, None) => new_game(
                                    &zones,
                                    zone_index,
                                    j.arena_index(),
                                    &library,
                                    j.ship(),
                                    None,
                                ),
                            }
                        };
                        // A LAN zone's own map, not one from our library.
                        let pieces = match lan.zone() {
                            Some(z) if into_lan => z.library(),
                            _ => &library,
                        };
                        if let Some((x, y)) = arena_warp_spot.take() {
                            let s = *game.ship();
                            let tx = if x < 0 { s.x / 16_000 } else { x as i64 };
                            let ty = if y < 0 { s.y / 16_000 } else { y as i64 };
                            let me = game.me;
                            game.world.warp_to_tile(
                                me,
                                tx.clamp(0, 1023),
                                ty.clamp(0, 1023),
                                false,
                            );
                        }
                        // The zone's own tileset and radar picture (the
                        // editor's arena carries its own tileset).
                        let bytes = match &game.zone {
                            // A pack arena of a zone carries its own map.
                            _ if game.carried.is_some() => {
                                game.carried.as_ref().map_or(MAP_BYTES, |c| &c.map[..])
                            }
                            _ if matches!(ship_editor, Some(Editor::Ship(_))) => {
                                ship_editor::arena_map::BYTES
                            }
                            _ if matches!(ship_editor, Some(Editor::Arena(_))) => {
                                match &ship_editor {
                                    Some(Editor::Arena(a)) => &a.start.map[..],
                                    _ => MAP_BYTES,
                                }
                            }
                            Some((_, c)) => &pieces.maps[&c.map][..],
                            None => MAP_BYTES,
                        };
                        tiles_tex = texture(&art::tileset_for(bytes));
                        radar.forget();
                        effects = combat::Effects::default();
                        menu.set_mode(if ship_editor.is_some() || mode_builder.is_some() {
                            ui::BarMode::Editor
                        } else {
                            ui::BarMode::Game
                        });
                        next = Some(Screen::Playing);
                        // The built-in zones greet; the player's own zones
                        // say nothing until they set a welcome message.
                        for t in lan.take_said() {
                            chat.add(chat::Kind::Arena, "", &t);
                        }
                        if ship_editor.is_none() && !into_lan {
                            if let Some(w) = welcome_for(&zones, zone_index) {
                                chat.add(chat::Kind::Arena, "", w);
                            }
                        }
                        sounds.hold(sound::Sfx::Thrust, false);
                    }
                    view::ui_layer();
                    j.draw(&art, &ships_tex, &nightwasp_tex, &effect_tex, &menu.font);
                    if let Some(d) = &lan.dialog {
                        d.draw(&menu.font);
                    }
                }
                Screen::Playing => {}
            }
            if let Some((kind, zone)) = depart {
                if let Screen::Hangar(h) = std::mem::replace(&mut screen, Screen::Playing) {
                    next = Some(Screen::Joining(join::Join::local(kind, zone), None));
                    let _ = h;
                }
            }
            if let Some(n) = next {
                screen = n;
            }
            settings.draw(&options, &menu.font);
            if settings.on_zone_admin() {
                let note = game.bots.note.clone();
                zone_admin.zone_name = game.zone_name().to_owned();
                zone_admin.draw(
                    settings.pane_origin(),
                    &menu.font,
                    &game.bots.lineup,
                    &bot_library,
                    note.as_deref(),
                );
            }
            if matches!(screen, Screen::Hangar(_)) {
                banner.draw(&menu.font);
            }
            shipset.draw(&menu.font);
            graphics_pack.draw(&menu.font);
            sound_pack.draw(&menu.font);
            set_default_camera();
            if screenshot {
                save_screenshot(&mut chat);
            }
            frame += 1;
            if let Some((path, at)) = &dev.screenshot {
                if frame >= *at {
                    get_screen_data().export_png(path);
                    break;
                }
            }
            next_frame().await;
            continue;
        }
        let chosen = if let Some(right) = bar_step {
            menu.open = Some(ui::Menu::Options);
            menu.update(ui::MenuKeys {
                left: !right,
                right,
                ..Default::default()
            })
        } else if settings_was_open
            || banner_shortcut
            || banner.open
            || shipset.open
            || graphics_pack.open
            || sound_pack.open
            // The Game mode builder is asking for a name or about leaving.
            || mode_builder
                .as_ref()
                .is_some_and(|b| b.naming.is_some() || b.overwrite.is_some() || b.leaving)
            // The ship settings editor is typing or asking: Esc and Enter
            // are its own.
            || ship_editor
                .as_ref()
                .is_some_and(|e| e.panel().typing.is_some() || e.panel().prompt.is_some())
        {
            options_bar_action
        } else {
            // The Arenas list: this zone's arenas (a zone of several).
            menu.state.arenas = arena_rows(&game);
            menu.state.arena_here = game.zone_arenas.as_ref().map_or(0, |z| z.current);
            menu.update(menu_keys)
        };
        // Left/Right move along the open menu bar instead of turning.
        if menu.selectable() || bar_open {
            input.left = false;
            input.right = false;
        }
        // Leaving the editor's arena (Quit, the hangar, another zone) asks
        // first about unsaved changes; the panel's answer comes back below.
        let mut chosen = chosen;
        if lan_next.take() == Some(lan::Next::Quit) {
            chosen = Some(ui::Action::Quit);
        }
        // Beacons running here: ask before anything is closed.
        if matches!(chosen, Some(ui::Action::Quit)) && !lan.may_quit() {
            chosen = None;
        }
        if game.world.arena.sniper_1996 && game.player().sniper_safe_expired {
            chosen = Some(ui::Action::ReturnToHangar);
        }
        if let Some(ed) = &mut ship_editor {
            let leaving = matches!(
                chosen,
                Some(ui::Action::Quit | ui::Action::ReturnToHangar | ui::Action::EnterZone(_))
            );
            if leaving && !ed.host().panel_mut().request_leave() {
                editor_leave = chosen.take();
            }
        }
        // Killer Wasp's window where roles are picked goes before what is
        // under it.
        let picking = wasp.takes_mouse(view::ui_mouse())
            && mode_builder::draw::takes_mouse(
                matches!(screen, Screen::Playing),
                settings_was_open || settings.open,
                menu.selectable(),
                stats_window.open || details.open || records.open || bots_window.open,
            );
        if picking && is_mouse_button_pressed(MouseButton::Left) {
            if let Some(line) = wasp.click(view::ui_mouse()) {
                // (In somebody's beacon the match is there.)
                match &mut lan.session {
                    Some(s) => s.command(&line),
                    None => drop(game.mode_command(&line)),
                }
            }
        }
        // Input and flying preview for the active mode workspace.
        if let Some(b) = &mut mode_builder {
            // Leaving a test arena (Back to the columns) wipes its chat
            // (owner, 2026-12-15).
            let was_flying = !b.choosing;
            let mouse = view::ui_mouse();
            // Only while naming: otherwise the letters are the chat's.
            let typed: Vec<char> = if b.naming.is_some() {
                std::iter::from_fn(get_char_pressed).collect()
            } else {
                Vec::new()
            };
            let key = |k: KeyCode| keyboard.pressed(options::Key::Code(k));
            let took = mode_builder::draw::keys(
                b,
                &bot_files::program_dir(),
                &typed,
                keyboard.backspaces(),
                key(KeyCode::Enter) || key(KeyCode::KpEnter),
                key(KeyCode::Escape),
            );
            if took {
                input = sim::ship::Input::NONE;
                pressed = sim::ship::Input::NONE;
            }
            let mouse_ok = mode_builder::draw::takes_mouse(
                matches!(screen, Screen::Playing),
                settings_was_open || settings.open,
                menu.selectable(),
                stats_window.open || details.open || records.open || bots_window.open || picking,
            );
            let wheel = mouse_wheel().1;
            if wheel != 0.0 && mouse_ok {
                mode_builder::draw::wheel(b, mouse, if wheel < 0.0 { 3 } else { -3 });
            }
            if is_mouse_button_pressed(MouseButton::Left) && mouse_ok {
                if let Some(c) = mode_builder::draw::hit(b, mouse) {
                    if mode_builder::draw::click(b, c) == mode_builder::draw::Outcome::Exit
                        && chosen.is_none()
                    {
                        chosen = Some(ui::Action::ReturnToHangar);
                    }
                }
            }
            if was_flying && b.choosing {
                chat.wipe();
            }
            // Base Duel bot teams (owner, 2026-12-15): the Bots section
            // follows the owner's team, and its requests reach the test
            // arena's bots.
            if !b.choosing {
                let freq = game
                    .world
                    .players
                    .get(game.me as usize)
                    .map_or(0, |p| p.frequency);
                b.follow_owner(freq);
            }
            if let Some(request) = b.take_bot_request() {
                freeze_log::event(format_args!(
                    "Game mode builder bots: {}",
                    match &request {
                        mode_builder::BotRequest::Load(specs) => format!("{} bots in", specs.len()),
                        mode_builder::BotRequest::Recall => "all bots out".into(),
                    }
                ));
                mode_builder::apply_bot_request(request, &mut game.bots, &mut game.world, game.me);
            }
            // Team versus: changed rules count at once (a match that is on
            // goes on by its own), and a start spot can be looked at.
            if let (false, Some(v)) = (b.choosing, game.mode.versus_mut()) {
                if let Some(r) = b.versus.take_rules() {
                    v.set_rules(r);
                }
                if let Some((x, y)) = b.versus.take_look() {
                    if v.on() {
                        chat.add(
                            chat::Kind::Arena,
                            "",
                            "A match is on: look at the start spots after it.",
                        );
                    } else {
                        let me = game.me;
                        game.world.warp_to_tile(me, x, y, false);
                    }
                }
            }
            // Graphics saved into a pack: zone crates holding it are read
            // again, so they show the new graphics at once.
            if std::mem::take(&mut b.library_changed) {
                library = library::Library::load().0;
                zones = zone_crates(&library);
                zone_index = zone_index_of(&zones, &game, zone_index);
                menu.state.zones = zone_entries(&zones);
                menu.state.zone_line = menu.state.zone_line.min(zones.len());
            }
            // The graphics editor's assignments show at once (owner,
            // 2026-12-15).
            if let Some(plan) = b.take_live_plan() {
                game.extended = plan;
            }
            if let Some(start) = b.take_preview() {
                match Game::arena(&start, game.kind()) {
                    Ok((mut g, _)) => {
                        // A fresh test arena starts with a clean chat.
                        chat.wipe();
                        g.start_greens(dev_seed());
                        freeze_log::event(format_args!(
                            "{} flying {}",
                            b.workspace.title(),
                            start.map_name
                        ));
                        game = g;
                        countdown = None;
                        announce = None;
                        graphic_cue = None;
                        tiles_tex = texture(&art::tileset_for(&start.map));
                        radar.forget();
                        effects = combat::Effects::default();
                        // Developer option SSR_MODE_BUILDER_BOTS=1: the
                        // Bots section's teams come in (screenshots).
                        if std::env::var_os("SSR_MODE_BUILDER_BOTS").is_some() {
                            b.add_bots();
                        }
                        // Developer option SSR_STARTBD=1: type .startbd as
                        // soon as the map is in (screenshots).
                        if std::env::var_os("SSR_STARTBD").is_some() {
                            game.mode_command(".startbd");
                        }
                        if let Some(v) = stats_open.as_deref() {
                            stats_window.open = true;
                            stats_window.tab = usize::from(v == "match");
                        }
                    }
                    Err(e) => {
                        b.choosing = true;
                        b.status = Some(e);
                    }
                }
            }
        }
        if chosen.is_none() {
            if let Some(ed) = &mut ship_editor {
                let blocked = bar_open || menu.selectable() || settings_was_open || settings.open;
                let action = match ed {
                    Editor::Ship(e) => editor_panel(e.as_mut(), &mut game, &keyboard, blocked),
                    Editor::Arena(a) => editor_panel(a.as_mut(), &mut game, &keyboard, blocked),
                };
                if let Editor::Arena(a) = ed {
                    if std::mem::take(&mut a.library_changed) {
                        library = library::Library::load().0;
                        zones = zone_crates(&library);
                        zone_index = zone_index_of(&zones, &game, zone_index);
                        menu.state.zones = zone_entries(&zones);
                        menu.state.zone_line = menu.state.zone_line.min(zones.len());
                    }
                }
                if action != settings_panel::panel::PanelAction::None {
                    if action == settings_panel::panel::PanelAction::ExitDiscard {
                        ed.host().revert(&mut game);
                    }
                    chosen = Some(editor_leave.take().unwrap_or(ui::Action::ReturnToHangar));
                } else if ed.panel().prompt.is_none() && !ed.panel().leave_after_save_as {
                    // Cancelling a pending save/exit keeps flying; never reuse
                    // that stale destination when the player later exits.
                    editor_leave = None;
                }
            }
        }
        if let Some(ed) = &ship_editor {
            if ed.panel().typing.is_some() || ed.panel().prompt.is_some() {
                input = sim::ship::Input::NONE;
                pressed = sim::ship::Input::NONE;
            }
        }
        // Unsaved extended graphics: ask before leaving the editor.
        if let Some(b) = &mut mode_builder {
            if matches!(
                chosen,
                Some(ui::Action::Quit | ui::Action::ReturnToHangar | ui::Action::EnterZone(_))
            ) && b.unsaved_graphics()
                && !b.leave_ok
            {
                b.leaving = true;
                chosen = None;
            }
        }
        if matches!(
            chosen,
            Some(ui::Action::Quit | ui::Action::ReturnToHangar | ui::Action::EnterZone(_))
        ) {
            if ship_editor.take().is_some() {
                freeze_log::event("settings editor closed");
            }
            if let Some(builder) = mode_builder.take() {
                freeze_log::event(format_args!("{} closed", builder.workspace.title()));
            }
        }
        // `?zone`: the directories are asked first.
        if let Some((to, since)) = &zone_asked {
            let all = lan.online_names();
            let found = (all.iter())
                .find(|n| n.eq_ignore_ascii_case(to))
                .or_else(|| {
                    let to = to.to_lowercase();
                    let mut some = all.iter().filter(|n| n.to_lowercase().contains(&to));
                    some.next().filter(|_| some.next().is_none())
                });
            let late = since.elapsed().as_secs() >= 4;
            match found.filter(|_| !to.is_empty()) {
                Some(n) => {
                    zone_wish = Some(n.clone());
                    zone_asked = None;
                    chosen = Some(ui::Action::ReturnToHangar);
                }
                None if late => {
                    let t = match (all.is_empty(), to.is_empty()) {
                        (true, _) => "No online zones were found.".to_owned(),
                        (_, true) => {
                            format!("Zones: {}. Type ?zone NAME to go there.", all.join(", "))
                        }
                        _ => format!("There is no zone {to}. Zones: {}", all.join(", ")),
                    };
                    chat.add(chat::Kind::Arena, "", &t);
                    zone_asked = None;
                }
                None => {}
            }
        }
        match chosen {
            Some(ui::Action::OpenSettings) => settings.show(),
            Some(ui::Action::PeekSettings) => settings.show_from_bar(),
            Some(ui::Action::Quit) => {
                freeze_log::event("quit from the menu");
                break;
            }
            Some(ui::Action::Spectate) => game.toggle_spectate(),
            Some(ui::Action::ChangeShip(kind)) => match ship_editor.as_mut().and_then(Editor::ship)
            {
                // The settings panel follows the ship you pick.
                Some(ed) => ed.select_ship(&mut game, kind),
                None => game.change_ship(kind),
            },
            Some(ui::Action::ReturnToHangar) => {
                // Going to the hangar ends this game; the ship flies home.
                freeze_log::event("left the game for the hangar");
                if mode_builder.is_some() {
                    // Nothing from a builder's test arena carries over.
                    chat.wipe();
                }
                menu.set_mode(ui::BarMode::Hangar);
                sounds.hold(sound::Sfx::Thrust, false);
                screen = Screen::Hangar(Box::new(hangar::Hangar::new(&art, game.kind(), true)));
            }
            // Choosing a zone in a game: rejoin it with the same ship.
            Some(ui::Action::EnterZone(zone)) => {
                freeze_log::event(format_args!("rejoining, zone {zone}"));
                sounds.hold(sound::Sfx::Thrust, false);
                screen = Screen::Joining(join::Join::local(game.kind(), zone), None);
            }
            // An arena of this zone (Arenas menu): leave this one, enter it
            // from a fresh start, as Continuum does.
            Some(ui::Action::EnterArena(arena)) => {
                let file = game.zone_arenas.as_ref().map_or("?", |z| z.file.as_str());
                freeze_log::event(format_args!("entering arena {arena} of zone {file}"));
                sounds.hold(sound::Sfx::Thrust, false);
                screen = Screen::Joining(
                    join::Join::local_arena(game.kind(), zone_index, arena),
                    None,
                );
            }
            Some(ui::Action::RemoveZone(i)) => {
                remove_zone(i, &zones);
                library = library::Library::load().0;
                zones = zone_crates(&library);
                zone_index = zone_index_of(&zones, &game, zone_index);
                menu.state.zones = zone_entries(&zones);
                menu.state.zone_line = menu.state.zone_line.min(zones.len());
            }
            Some(ui::Action::AddZone) => {
                freeze_log::event("Add Zone opened");
                add_zone = Some(add_zone::AddZone::new(&bot_files::program_dir()));
            }
            Some(ui::Action::OpenLocalVs | ui::Action::OpenOnline | ui::Action::EnterOnline(_)) => {
            }
            None => {}
        }
        let ours = !menu_had_keyboard
            && !menu.selectable()
            && !settings_was_open
            && !settings.open
            && matches!(screen, Screen::Playing)
            && chats.keys(&keyboard);
        if chat.input.contains('%') {
            chat.words =
                message_words::words(&game, &last_kills, statbox.selected_id(&roster(&game)));
        }
        chat.update(
            !ours
                && !menu_had_keyboard
                && !menu.selectable()
                && !settings_was_open
                && !settings.open
                && ship_editor.is_none()
                && mode_builder
                    .as_ref()
                    .is_none_or(|b| b.naming.is_none() && b.overwrite.is_none() && !b.leaving),
            game.my_name.as_deref().unwrap_or("You"),
            &keyboard,
        );
        if let Some(s) = &mut lan.session {
            for (g, yes) in std::mem::take(&mut s.results) {
                chats.played(g, yes);
            }
        }
        for line in std::mem::take(&mut chat.sent) {
            if line.kind == chat::Kind::Squad {
                let to = line.to.as_deref().unwrap_or_default();
                if let Err(e) = chats.speak_to_squad(to, &line.text) {
                    chat.add(chat::Kind::Notice, "", &e);
                }
                continue;
            }
            if line.kind == chat::Kind::Channel {
                if chats.is_here() {
                    if let Err(e) = chats.speak(&line.text) {
                        chat.add(chat::Kind::Notice, "", &e);
                    }
                } else {
                    let me = game.my_name.clone();
                    let me = me.as_deref().unwrap_or("You");
                    chat.add(chat::Kind::Channel, me, &line.text);
                }
                continue;
            }
            // Killer Wasp: the places of the match that is on.
            if line.kind == chat::Kind::Public
                && wasp::is_join(&line.text)
                && game.mode.wasp().is_some()
            {
                if let Some(e) = wasp.join(&mut game) {
                    chat.add(chat::Kind::Notice, "", e);
                }
                continue;
            }
            if let Some(s) = &mut lan.session {
                // Between pilots it goes over the database, whatever zone
                // they are in, and is kept in Chats.
                let ticked = statbox.selected_id(&roster(&game));
                if let Some(name) = s
                    .pilot_for(&line, ticked, &game)
                    .filter(|_| chats.is_here())
                {
                    if let Err(e) = chats.tell(&name, &line.text) {
                        chat.add(chat::Kind::Notice, "", &e);
                    }
                    continue;
                }
                if let Some(e) = s.say(&line, statbox.selected_id(&roster(&game)), &game) {
                    chat.add(chat::Kind::Notice, "", e);
                }
                continue;
            }
            // The game mode's commands first (Base Duel's `.startbd`), as a
            // zone bot heard them; the line still shows in chat.
            if line.kind == chat::Kind::Public && game.mode_command(&line.text) {
                continue;
            }
            bots_hear(&mut game, &mut chat, &statbox, &line);
        }
        // `?stats` to a player, or alone in a beacon.
        for line in std::mem::take(&mut chat.about) {
            let to = line.to.as_deref().unwrap_or("the ticked player");
            freeze_log::event(format_args!("command {} about {to}", line.text));
            let ticked = statbox.selected_id(&roster(&game));
            if commands::is_stats_all(&line.text) {
                let name = (line.to.clone()).or(ticked.map(|t| game.player_name(t)));
                match name.filter(|_| lan.is_online()) {
                    Some(n) => world_said = Some(lan.world().pilot(n.trim())),
                    None => chat.add(chat::Kind::Arena, "", commands::NO_WORLD),
                }
                continue;
            }
            if commands::word(&line.text) == "?usage" {
                let name = (line.to.clone()).or(ticked.map(|t| game.player_name(t)));
                let say = match name {
                    Some(n) => chats.command(&format!("?usage {}", n.trim())),
                    None => Some(vec!["Tick a player first (PgUp and PgDown).".into()]),
                };
                for t in say.unwrap_or_default() {
                    chat.add_quiet(chat::Kind::Arena, "", &t);
                }
                continue;
            }
            if commands::word(&line.text) == "?kick" {
                let e = match &mut lan.session {
                    Some(s) => s.kick(&line, ticked, &game),
                    None => Some("?kick works where others play with you."),
                };
                if let Some(e) = e {
                    chat.add(chat::Kind::Arena, "", e);
                }
                continue;
            }
            let e = match &mut lan.session {
                Some(s) => s.ask_stats(&line, ticked, &game),
                None => Some(commands::NO_STATS),
            };
            if let Some(e) = e {
                chat.add(chat::Kind::Arena, "", e);
            }
        }
        let lan_online = lan.is_online();
        for command in std::mem::take(&mut chat.local_commands) {
            // Team versus: `?next` and the like.
            if modes::versus::Versus::is_command(&command) && game.mode.versus().is_some() {
                freeze_log::event(format_args!("command {command}"));
                game.mode_command(&command);
                continue;
            }
            // (What follows may be a password, as the original wanted it.)
            if lan::pilots::is_command(&command) {
                freeze_log::event(format_args!("command {}", commands::word(&command)));
                lan.open_pilots(lan::pilots::View::All);
                continue;
            }
            // (Or something meant for one person.)
            let word = commands::word(&command);
            if matches!(&word[..], "?message" | "?chat" | "?cheater") || word.starts_with("?squad")
            {
                freeze_log::event(format_args!("command {word}"));
            } else {
                freeze_log::event(format_args!("command {command}"));
            }
            if let Some(say) = chats.command(&command) {
                for t in say {
                    chat.add_quiet(chat::Kind::Arena, "", &t);
                }
                continue;
            }
            if word == "?zone" {
                let to = commands::arg(&command).unwrap_or_default();
                zone_asked = Some((to.trim().to_owned(), std::time::Instant::now()));
                continue;
            }
            if commands::is_stats_all(&command) {
                match game
                    .my_name
                    .clone()
                    .filter(|n| lan_online && !n.starts_with('^'))
                {
                    Some(n) => world_said = Some(lan.world().pilot(&n)),
                    None => chat.add(chat::Kind::Arena, "", commands::NO_WORLD),
                }
                continue;
            }
            if let Some(s) = &mut lan.session {
                let bans = ["?kick", "?listkick", "?delkick", "?liftkick"];
                if lan_online && matches!(&word[..], "?cheater" | "?getnews")
                    || bans.contains(&&word[..])
                {
                    s.command(&command);
                    continue;
                }
                if commands::word(&command) == "?givecopy" {
                    chat.add(chat::Kind::Arena, "", s.offer_copy());
                    continue;
                }
                if commands::word(&command) == "?stats" {
                    let line = chat::Sent {
                        kind: chat::Kind::Public,
                        to: None,
                        text: command,
                    };
                    s.ask_stats(&line, None, &game);
                    continue;
                }
                if commands::word(&command) == "?bot" && !s.welcome.host && lan_online {
                    let names = s.bot_names(&game);
                    match lan::bots_window::command(&command, &s.rights, &names) {
                        Ok(ask) => s.ask_bots(ask),
                        Err(lines) => {
                            for l in lines {
                                chat.add(chat::Kind::Arena, "", &l);
                            }
                        }
                    }
                    continue;
                }
                if let Some(answer) = commands::in_lan(&command, &s.lag_text(), s.welcome.host) {
                    chat.add(chat::Kind::Arena, "", &answer);
                    continue;
                }
            }
            // The zone's launcher is always its admin (local games).
            let effect = commands::run(&command, &mut game, &mut chat, &mut session, true);
            if let ("?ignore", Some(name)) = (&word[..], commands::arg(&command)) {
                let name = name.trim();
                let on = chat.ignored.iter().any(|n| n.eq_ignore_ascii_case(name));
                chats.ignore(name, on);
            }
            if effect == commands::Effect::Records {
                records.open_here();
                continue;
            }
            apply_command(
                effect,
                &command,
                &mut game,
                &mut chat,
                &sounds,
                &mut options,
                &mut screen,
                &menu.state.zones,
                zone_index,
            );
        }

        // Opt-in timing markers survive a hung frame when redirected to a log.
        let perf_start = std::time::Instant::now();
        let perf_frame = frame;
        if perf_trace {
            eprintln!("perf frame={perf_frame} begin tick={}", game.tick);
        }
        // Physics at exactly 100 ticks per second.
        let dt = if dev.screenshot.is_some() {
            1.0 / 60.0
        } else {
            get_frame_time() as f64
        };
        freeze_log::counts(game.world.players.len(), game.world.weapons.list.len());
        freeze_log::map_state(game.world.map.doors_closed, game.world.map.bricks.len());
        freeze_log.stage("simulation", game.tick);
        if let Some(ed) = ship_editor.as_mut().and_then(Editor::ship) {
            ed.targets.before_frame(&mut game);
        }
        // The LAN beacon we're in: what the others did, then what we did.
        let now = lan.now();
        let over = match &mut lan.session {
            Some(s) => s.poll(&mut game, &mut chat, now),
            None => None,
        };
        let ticks = game.advance(dt, input, pressed);
        if let Some(why) = over {
            freeze_log::event(format_args!("lan: over: {why}"));
            lan.session = None;
            lan.dialog = Some(lan.zone_says(&why));
            menu.set_mode(ui::BarMode::Hangar);
            sounds.hold(sound::Sfx::Thrust, false);
            chat.me = None;
            screen = Screen::Hangar(Box::new(hangar::Hangar::new(&art, game.kind(), true)));
        } else if let Some(s) = &mut lan.session {
            let px = |v: f32| v.clamp(0.0, 8000.0) as u16;
            s.screen = (px(view::world_w()), px(view::world_h()));
            s.after_ticks(&mut game, now);
        }
        // Team versus: our match is in another copy of the arena.
        if let Some(i) = lan.session.as_mut().and_then(|s| s.go.take()) {
            sounds.hold(sound::Sfx::Thrust, false);
            screen = Screen::Joining(join::Join::local_arena(game.kind(), zone_index, i), None);
        }
        // A region's auto-warp to another arena of this zone: go there, as
        // `?go` (ASSS `autowarp.c`); other names are logged and ignored.
        if let Some((name, x, y)) = game.pending_arena_warp.take() {
            match game.find_arena(&name) {
                Some(i) => {
                    arena_warp_spot = Some((x, y));
                    screen =
                        Screen::Joining(join::Join::local_arena(game.kind(), zone_index, i), None);
                }
                None => freeze_log::event(format_args!(
                    "region arena-warp to {name} ignored: no such arena in this zone"
                )),
            }
        }
        if let Some(ed) = ship_editor.as_mut().and_then(Editor::ship) {
            ed.targets.after_frame(&mut game);
        }
        log_kills(&game);
        last_kills.follow(&game);
        let sim_us = perf_start.elapsed().as_micros() as u64;
        freeze_log.stage("effects_audio", game.tick);
        if perf_trace {
            eprintln!(
                "perf frame={perf_frame} simulation_done ticks={ticks} ms={:.3} players={} weapons={}",
                perf_start.elapsed().as_secs_f64() * 1000.0,
                game.world.players.len(),
                game.world.weapons.list.len()
            );
        }
        freeze_log.stage("sound_events", game.tick);
        play_sounds(&mut game, &sounds);
        let frequency = game.world.players[game.me as usize].frequency;
        for (freq, id, text) in std::mem::take(&mut game.bots.warzone_chat) {
            if freq == frequency {
                let name = game.bots.name_of(id).unwrap_or("Bot");
                chat.add(chat::Kind::Team, name, &text);
            }
        }
        // What the game mode says: messages (with their sounds) and the
        // countdown before a round.
        // The arena's extended graphics: textures again whenever its plan
        // changes (a new arena, or the graphics editor's live changes).
        if arena_gfx.id() != game.extended.id {
            let (g, warnings) = extended::ArenaGraphics::load(&game.extended);
            for w in warnings {
                freeze_log::event(format_args!("extended graphics: {w}"));
            }
            arena_gfx = g;
        }
        if let Some(slot) = game
            .events
            .iter()
            .filter_map(modes::graphic_slot_for_event)
            .filter(|&slot| arena_gfx.has(slot))
            .min()
        {
            graphic_cue = Some((slot, get_time(), 1.5));
        }
        for out in std::mem::take(&mut game.mode_out) {
            match out {
                modes::Out::Message { text, sound } => {
                    chat.add(chat::Kind::Arena, "", &text);
                    if let Some(sfx) = mode_sound(sound) {
                        sounds.play(sfx);
                    }
                }
                modes::Out::Countdown(n) => {
                    let slot = modes::baseduel::GraphicSlot::NextRoundCountdown;
                    let custom = arena_gfx.has(slot);
                    countdown = Some((n, get_time() + 1.0, custom.then_some(slot)));
                }
                modes::Out::DuelCountdown { slot, seconds } => {
                    countdown = Some((seconds, get_time() + 1.0, Some(slot)));
                }
                modes::Out::RoundWon { .. } => {
                    let slot = modes::baseduel::GraphicSlot::RoundResult;
                    if matches!(game.mode_info.kind, modes::ModeKind::Turf(_))
                        && arena_gfx.has(slot)
                    {
                        graphic_cue = Some((slot, get_time(), 3.0));
                    }
                }
                modes::Out::RoundStarted => {
                    let slot = modes::baseduel::GraphicSlot::RoundStarted;
                    if arena_gfx.has(slot) {
                        graphic_cue = Some((slot, get_time(), ROUND_STARTED_GRAPHIC_SECONDS));
                    }
                    if countdown.is_some_and(|(_, _, slot)| slot.is_some()) {
                        countdown = None;
                    }
                }
                modes::Out::Announce { text, slot } => {
                    graphic_cue = None;
                    announce = Some((text, get_time() + 3.0, slot));
                }
                // A match won: its full stats show for 5 seconds (owner).
                modes::Out::MatchWon { .. } | modes::Out::MatchDrawn => {
                    stats_window.auto_show(get_time());
                }
                modes::Out::Private { player, text } => {
                    if player == game.me {
                        chat.add(chat::Kind::Arena, "", &text);
                    }
                }
                modes::Out::Go { .. }
                | modes::Out::Tag { .. }
                | modes::Out::CrownsGiven { .. }
                | modes::Out::Crown { .. }
                | modes::Out::KingWon { .. } => {}
            }
        }
        // The mode's picture pack: (re)load it when the zone's mode names
        // another one, then switch on what the rules show us now.
        if hud_pictures.name != game.mode_info.graphics {
            hud_pictures = hud_graphics::HudGraphics::none();
            if let Some(name) = game.mode_info.graphics.clone() {
                let start = match &ship_editor {
                    Some(Editor::Arena(a)) => Some(&a.start),
                    _ => game.carried.as_deref(),
                };
                let carried = start
                    .and_then(|s| s.graphics.as_ref())
                    .filter(|(n, _)| *n == name)
                    .map(|(_, p)| p);
                // (In a LAN zone they come with it.)
                let pieces = match lan.zone() {
                    Some(z) if game.lan => z.library(),
                    _ => &library,
                };
                match carried.map_or_else(|| pieces.pack(&name), Ok) {
                    Ok(files) => {
                        let (g, notices) = hud_graphics::HudGraphics::new(&name, files);
                        hud_pictures = g;
                        for n in notices {
                            chat.add(chat::Kind::Arena, "", &n);
                        }
                    }
                    Err(e) => chat.add(chat::Kind::Arena, "", &format!("{e}.")),
                }
                hud_pictures.name = Some(name);
            }
        }
        let mut mode_objects = game
            .mode
            .screen_objects(hud_graphics::viewer_team(game.player()));
        {
            // An assigned extended graphic hides the picture pack's own
            // pictures for the same event.
            use modes::baseduel::GraphicSlot;
            mode_objects.retain(|id| match id {
                10000..=10039 | 10060 => !arena_gfx.has(GraphicSlot::FlagHoldTimer),
                10040..=10059 => !arena_gfx.has(GraphicSlot::NextRoundCountdown),
                10500..=10501 => !arena_gfx.has(GraphicSlot::RoundResult),
                _ => true,
            });
        }
        hud_pictures.update(&mode_objects, game.tick);
        if perf_trace {
            eprintln!(
                "perf frame={perf_frame} effects_begin events={}",
                game.events.len()
            );
        }
        freeze_log.stage("combat_effects", game.tick);
        notes.see(&game, session.kills, &mut chat, get_time());
        effects.on_events(&mut game, &mut sounds, &mut chat);
        effects.exhaust(&game, input, ticks);
        // Engine sounds (zubspace's rules). The low-energy alarm is off: the
        // owner does not want it (2026-11-28).
        let p = game.player();
        let alive = p.in_game && !p.is_dead();
        let engine = sound::engine_loop(
            alive,
            input.forward || input.backward,
            // The key, not whether the afterburner ran this tick: with no
            // energy left it flickers on and off as energy trickles back,
            // and the loop must not restart (owner, 2026-11-28).
            input.afterburner,
            p.ship.shutdown_ticks > 0,
        );
        freeze_log.stage("engine_audio", game.tick);
        sounds.hold(sound::Sfx::Reverse, engine == Some(sound::Sfx::Reverse));
        sounds.hold(sound::Sfx::Thrust, engine == Some(sound::Sfx::Thrust));

        if perf_trace {
            eprintln!(
                "perf frame={perf_frame} audio_effects_done ms={:.3}",
                perf_start.elapsed().as_secs_f64() * 1000.0
            );
        }
        if std::mem::take(&mut game.wants_role) {
            wasp.join(&mut game);
        }
        wasp.update(&game, &art, &mut sounds);
        freeze_log.stage("render", game.tick);
        // Picture.
        clear_background(BLACK);
        view::world_layer();
        let shake = effects.shake(&game);
        let strength = options.screen_shake as f32 / 100.0;
        let shake = (shake.0 * strength, shake.1 * strength);
        // Watching: the camera (and the ships, radar and sounds drawn
        // around it) follows the player chosen with Tab.
        if !game.spectating() {
            game.watched = None;
        }
        let followed = *game.view_ship();
        // In the ship settings editor the panel covers the left: the ship
        // sits in the middle of what is left.
        let panel_shift = if ship_editor.is_some() {
            ship_editor::ShipEditor::panel_width(view::ui_w()) * view::world_w()
                / view::ui_w()
                / 2.0
        } else {
            0.0
        };
        let cam = (
            followed.x as f32 / 1000.0 + shake.0 - panel_shift,
            followed.y as f32 / 1000.0 + shake.1,
        );
        if show_graphics {
            draw_stars(cam);
        }
        draw_tiles(game.map(), &tiles_tex, cam, TileLayer::UnderShips);
        if show_walls {
            draw_walls(game.map(), cam);
        }
        if show_regions {
            draw_regions(game.map(), cam);
        }
        // Settings > Video > Light effects: walls lit by weapons and effects.
        let light_strength = if show_graphics {
            options.lighting as f32 / 100.0
        } else {
            0.0
        };
        let lights: Vec<lighting::Light> = if light_strength > 0.0 {
            combat::light_sources(&game, &effects)
                .into_iter()
                .filter_map(|(effect, frame, x, y, power)| {
                    Some(lighting::Light {
                        x,
                        y,
                        colour: lighting.colour(&art, effect, frame)?,
                        reach: lighting::reach(effect),
                        power,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        freeze_log.stage("lighting", game.tick);
        lighting.light_tiles(
            &lights,
            light_strength,
            |x, y| to_screen(cam, x, y),
            || draw_tiles(game.map(), &tiles_tex, cam, TileLayer::UnderShips),
        );
        freeze_log.stage("world_render", game.tick);
        draw_objects(&game, &art, &object_tex, cam);
        arena_gfx.draw_world(cam, game.tick);
        if let Some(ed) = ship_editor.as_ref().and_then(Editor::ship_ref) {
            ed.targets
                .draw(&game, &menu.font, |x, y| to_screen(cam, x, y));
        }
        wasp.draw_under(&game, &menu.font, cam);
        draw_flags(&game, &art, &object_tex, cam);
        combat::draw_bricks(&game, &art, &effect_tex, cam);
        combat::draw_greens(&game, &art, &effect_tex, cam, sniper_bonus_tex.as_ref());
        lighting.glow(&lights, light_strength, |x, y| to_screen(cam, x, y));
        effects.draw_exhaust(&art, &effect_tex, cam);
        effects.draw(&game, &art, &effect_tex, cam, false);
        combat::draw_weapons(&game, &art, &effect_tex, &ships_tex, &nightwasp_tex, cam);
        draw_ship(
            &game,
            &art,
            &ships_tex,
            &nightwasp_tex,
            &effect_tex,
            &menu.font,
            // Ships are drawn around the view's middle: the editor's panel
            // shift moves it like a camera shake would.
            (shake.0 - panel_shift, shake.1),
            options.names,
            banner.active.as_ref(),
            &wasp,
        );
        wasp.draw_over(&game, cam);
        effects.draw(&game, &art, &effect_tex, cam, true);
        draw_tiles(game.map(), &tiles_tex, cam, TileLayer::OverShips);
        view::ui_layer();
        freeze_log.stage("hud_render", game.tick);
        // The developer read-out (speed, tile, keys) only on request
        // (owner, 2026-11-29: not for players).
        if std::env::var("SSR_DEBUG_HUD").is_ok() {
            draw_hud(&game, &art, &font);
        }
        // (The items at the edge and the numbers stay on top of it.)
        let chats_at = chats::Chats::area(view::ui_w(), radar.top());
        chats.draw(&menu.font, chats_at, accounts::pilot::unix());
        draw_energy(&game, &art, &effect_tex);
        display::draw(&game, &art, &effect_tex);
        hud_pictures.draw(game.tick);
        // Items line up with the editor's panel edge (owner, 2026-12-08).
        let items_left = if ship_editor.is_some() {
            editor_layout().w
        } else {
            0.0
        };
        combat::draw_indicators(&game, &art, &effect_tex, &font, items_left);
        draw_flag_timer(&game, &art, &effect_tex, &menu.font);
        wasp.draw_hud(&game, &menu.font);
        // Team versus: score, pilots left and time, where the countdown was.
        if let Some(lines) = game.mode.versus().and_then(|v| v.board()) {
            for (i, l) in lines.iter().enumerate() {
                menu.font.draw(
                    l,
                    ((view::ui_w() - l.len() as f32 * ui::BitmapFont::W) / 2.0).floor(),
                    28.0 + i as f32 * (ui::BitmapFont::H + 1.0),
                    ui::TextColour::Yellow,
                );
            }
        }
        draw_crown_timer(&game, &art, &effect_tex, &menu.font);
        // Base Duel: the base and score, below the flag timer's place.
        if let Some(line) = game.mode.score_line() {
            menu.font.draw(
                &line,
                view::ui_w() - line.len() as f32 * ui::BitmapFont::W - 4.0,
                134.0,
                ui::TextColour::Yellow,
            );
            // The round's running time just under it (owner's mark).
            if let Some(clock) = game.mode.round_clock() {
                menu.font.draw(
                    &clock,
                    view::ui_w() - clock.len() as f32 * ui::BitmapFont::W - 4.0,
                    134.0 + ui::BitmapFont::H + 2.0,
                    ui::TextColour::Yellow,
                );
            }
        }
        if help.page.is_some() {
            help.draw(&menu.font);
        } else if ship_editor.is_some() {
            // The settings panel takes the roster's place (drawn below,
            // over the chat).
        } else {
            statbox.draw(
                &roster(&game),
                &menu.font,
                &menu.tick,
                banner.active.as_ref(),
            );
        }
        // The Game mode builder's panel, under the two windows above it.
        // The chat (and the line being typed) goes under its see-through
        // background (owner, 2026-12-15).
        if let Some(b) = &mode_builder {
            chat.draw(
                &menu.font,
                view::ui_h() - 32.0,
                view::ui_w() - radar.small_box() - 6.0 - radar::CORNER_INSET - 2.0,
                menu.selectable(),
            );
            mode_builder::draw::draw(b, &menu.font);
        }
        chats.draw_button(&menu.font);
        details.draw(&game, &menu.font);
        stats_window.update(get_time());
        match stats_window::source(&game) {
            Some(r) => stats_window.draw(r, &menu.font),
            None => stats_window.open = false,
        }
        records.draw(&menu.font, game.lan);
        let (rights, bots) = lan.bots_here(&game);
        bots_window.draw(&menu.font, &rights, &bots);
        // Who killed whom, and other short messages.
        notes.draw(&menu.font, (view::ui_w(), view::ui_h()), get_time());
        // Dead: the red countdown to coming back, in the middle.
        if let Some(t) = game.respawn_countdown() {
            menu.font.draw(
                &t,
                (view::ui_w() / 2.0 - t.len() as f32 * ui::BitmapFont::W / 2.0).floor(),
                (view::ui_h() / 2.0 - ui::BitmapFont::H / 2.0).floor(),
                ui::TextColour::Crimson,
            );
        }
        // Spectating someone: their energy and items, from the screen's
        // middle (as nullspace), below the top-centre pictures.
        if let Some(lines) = game.watched_info() {
            for (i, l) in lines.iter().enumerate() {
                menu.font.draw(
                    l,
                    (view::ui_w() / 2.0).floor(),
                    SPECTATE_INFO_Y + i as f32 * ui::BitmapFont::H,
                    ui::TextColour::White,
                );
            }
        }
        if let Some((slot, since, duration)) = graphic_cue {
            let elapsed = get_time() - since;
            if elapsed >= duration {
                graphic_cue = None;
            } else {
                arena_gfx.draw_result(slot, elapsed);
            }
        }
        if let Some(seconds) = game.mode.hold_seconds() {
            arena_gfx.draw_countdown(modes::baseduel::GraphicSlot::FlagHoldTimer, seconds);
        }
        // A game mode's announcement (Base Duel's round and match results).
        if let Some((t, until, slot)) = &announce {
            if get_time() < *until {
                let has_banner = arena_gfx.draw_result(*slot, 3.0 - (*until - get_time()));
                if !has_banner {
                    draw_announcement(&raptor, t);
                }
            } else {
                announce = None;
            }
        }
        // The big countdown number, unless the mode's pictures show it.
        if let Some((n, until, slot)) = countdown {
            if get_time() >= until
                || (hud_pictures.name.is_some() && !slot.is_some_and(|slot| arena_gfx.has(slot)))
            {
                countdown = None;
            } else if slot.is_some_and(|slot| arena_gfx.draw_countdown(slot, n)) {
                // The arena's own countdown picture.
            } else {
                // Every mode: the counter digits under the energy bar, at
                // the Trench Wars turf size, two digits (owner, 2026-12-15).
                counter.draw_countdown(n, view::ui_w());
            }
        }
        // Chat sits just above the menu bar, left of the radar.
        freeze_log.stage("radar", game.tick);
        radar.update(game.map(), options.radar_size, options.radar_zoom);
        let full_map = actions.held(A::BigRadar) || std::env::var("SSR_FULLMAP").is_ok();
        let clock = chrono::Local::now().format("%-I:%M%P").to_string();
        let mut marks =
            combat::radar_marks(&game, &art, session.target, &effects.blasts(game.tick));
        marks.extend(wasp.radar_marks(&game));
        radar.draw(
            &menu.font,
            game.view_ship().pixel_pos(),
            full_map,
            options.radar_fade as f32 / 100.0,
            &thin_font,
            &clock,
            combat::dot_size(game.view_ship().flags),
            &marks,
        );
        freeze_log.stage("chat_ui", game.tick);
        if mode_builder.is_none() {
            chat.draw(
                &menu.font,
                view::ui_h() - 32.0,
                // Chat runs up to the radar, as in the reference client.
                view::ui_w() - radar.small_box() - 6.0 - radar::CORNER_INSET - 2.0,
                menu.selectable(),
            );
        }
        if let Some(ed) = &ship_editor {
            settings_panel::panel::draw(
                ed.host_ref(),
                editor_layout(),
                &menu.font,
                view::ui_mouse(),
            );
        }
        menu.draw(settings.open);
        if options.frame_rate {
            let fps = format!("{} fps", get_fps());
            menu.font.draw(
                &fps,
                view::ui_w() - 4.0 - fps.len() as f32 * ui::BitmapFont::W,
                24.0,
                ui::TextColour::Green,
            );
        }
        settings.draw(&options, &menu.font);
        if settings.on_zone_admin() {
            let note = game.bots.note.clone();
            zone_admin.zone_name = game.zone_name().to_owned();
            zone_admin.draw(
                settings.pane_origin(),
                &menu.font,
                &game.bots.lineup,
                &bot_library,
                note.as_deref(),
            );
        }
        banner.draw(&menu.font);
        if let Some(z) = &mut add_zone {
            z.draw(&menu.font);
        }
        if let Some(d) = &lan.dialog {
            d.draw(&menu.font);
        }
        set_default_camera();
        if screenshot {
            save_screenshot(&mut chat);
        }

        if std::env::var("SSR_SEED").is_ok() {
            if let Some(g) = game.world.greens.list.first() {
                eprintln!("green at {},{}", g.x, g.y);
            }
        }
        frame += 1;
        if let Some((path, at)) = &dev.screenshot {
            if frame >= *at {
                get_screen_data().export_png(path);
                break;
            }
        }
        if let Some(s) = &mut script {
            let asked = s.run(&mut game);
            if let Some((tab, page, who)) = asked.stats {
                stats_window.show(tab, page, who);
            }
            if let Some(i) = asked.arena {
                screen = Screen::Joining(join::Join::local_arena(game.kind(), zone_index, i), None);
            }
            for line in asked.say {
                if wasp::is_join(&line) {
                    wasp.join(&mut game);
                    continue;
                }
                if let Some((x, y)) = line.strip_prefix("click ").and_then(|p| p.split_once(' ')) {
                    let at = (x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0));
                    let Some(line) = wasp.click(at) else { continue };
                    match &mut lan.session {
                        Some(s) => s.command(&line),
                        None => drop(game.mode_command(&line)),
                    }
                    continue;
                }
                match &mut lan.session {
                    Some(s) if !line.starts_with('?') => s.command(&line),
                    _ => drop(game.mode_command(&line)),
                }
            }
            if let Some(path) = asked.shot {
                get_screen_data().export_png(&path);
            }
            if asked.quit {
                break;
            }
        }
        if perf_trace {
            eprintln!(
                "perf frame={perf_frame} present_begin ms={:.3}",
                perf_start.elapsed().as_secs_f64() * 1000.0
            );
        }
        freeze_log.stage("present", game.tick);
        next_frame().await;
        freeze_log.stage("frame_complete", game.tick);
        freeze_log::frame_sample(frame_started.elapsed().as_micros() as u64, ticks, sim_us);
        if perf_trace {
            eprintln!(
                "perf frame={perf_frame} present_done ms={:.3}",
                perf_start.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
    // Tell the beacon we're in that we go; our own beacons say goodbye as
    // `lan` ends.
    chats.close();
    if lan.session.is_some() {
        lan.leave();
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
}

fn keyboard_macro(o: &options::Options, keys: &controls::Keyboard) -> bool {
    let mut all = o.macros.iter();
    all.any(|m| m.text.contains('%') && m.bind.pressed(keys))
}

/// Chat macros (Settings > Macros): a key sends its line as if typed. A
/// macro on a key that types a character only fires while the chat line
/// is empty, and then the character is not typed.
fn run_macros(o: &options::Options, keys: &controls::Keyboard, chat: &mut chat::Chat, me: &str) {
    for m in &o.macros {
        if !m.bind.pressed(keys) {
            continue;
        }
        if m.bind.types_character() {
            if !chat.input.is_empty() {
                continue;
            }
            while get_char_pressed().is_some() {}
        }
        let typed = std::mem::replace(&mut chat.input, m.text.clone());
        chat.send(me);
        chat.input = typed;
    }
}

/// The Screenshot key: the window as a PNG next to the program.
fn save_screenshot(chat: &mut chat::Chat) {
    let name = chrono::Local::now()
        .format("screenshot-%Y%m%d-%H%M%S.png")
        .to_string();
    let path = options::file_path().with_file_name(&name);
    get_screen_data().export_png(&path.to_string_lossy());
    chat.add(chat::Kind::Arena, "", &format!("Screenshot saved: {name}"));
}

/// A fixed flight pattern for automated screenshots.
fn autopilot(tick: u64) -> Input {
    let phase = (tick / 120) % 4;
    Input {
        forward: phase != 3,
        left: phase == 1,
        right: phase == 2,
        afterburner: phase == 0,
        bullet: phase == 1 || phase == 2,
        bomb: phase == 2,
        ..Input::NONE
    }
}

/// Sounds for what happened during this frame's ticks.
fn play_sounds(game: &mut Game, sounds: &sound::Sounds) {
    use sound::Sfx;
    // (Ship explosions, weapons and toggles sound from the world's events:
    // see `combat::Effects::on_events`.)
    // Wall bounce, as in plushmonkey's C nullspace (only hard hits).
    if game.bounce_sound {
        game.bounce_sound = false;
        sounds.play(Sfx::Bounce);
    }
    // The ship appearing after death is silent (owner).
}

/// Every weapon and item a ship may have, at its maximum (`?prize all`).
fn full_loadout(s: &sim::settings::ShipSettings, ship: &mut sim::ship::Ship) {
    use sim::ship::flags;
    let w = &s.weapons;
    ship.guns = w.max_guns;
    ship.bombs = w.max_bombs;
    ship.shrapnel = w.shrapnel_max;
    ship.repels = w.max_repel;
    ship.bursts = w.max_burst;
    ship.decoys = w.max_decoy;
    ship.thors = w.max_thor;
    ship.bricks = w.max_brick;
    ship.rockets = w.max_rocket;
    ship.portals = w.max_portal;
    ship.capability |= flags::MULTIFIRE | flags::PROXIMITY | flags::BOUNCING_BULLETS;
    for (status, flag) in [
        (w.stealth_status, flags::STEALTH),
        (w.cloak_status, flags::CLOAK),
        (w.xradar_status, flags::XRADAR),
        (w.antiwarp_status, flags::ANTIWARP),
    ] {
        if status > 0 {
            ship.capability |= flag;
        }
    }
    ship.energy = ship.max_energy;
}

/// This frame's keys for the Workshop's Bot Editor, saving sets it asks
/// to save. Returns true when it closes.
/// The ship settings editor's panel size on the UI layer (above the menu
/// bar).
/// The settings editor open in the game: Ship settings or the arena
/// builder (both show the shared settings panel).
enum Editor {
    Ship(Box<ship_editor::ShipEditor>),
    Arena(Box<arena_builder::ArenaBuilder>),
}

impl Editor {
    fn panel(&self) -> &settings_panel::Panel {
        match self {
            Editor::Ship(e) => &e.panel,
            Editor::Arena(a) => &a.panel,
        }
    }

    fn host(&mut self) -> &mut dyn settings_panel::Host {
        match self {
            Editor::Ship(e) => e.as_mut(),
            Editor::Arena(a) => a.as_mut(),
        }
    }

    fn host_ref(&self) -> &dyn settings_panel::Host {
        match self {
            Editor::Ship(e) => e.as_ref(),
            Editor::Arena(a) => a.as_ref(),
        }
    }

    fn ship(&mut self) -> Option<&mut ship_editor::ShipEditor> {
        match self {
            Editor::Ship(e) => Some(e.as_mut()),
            Editor::Arena(_) => None,
        }
    }

    fn ship_ref(&self) -> Option<&ship_editor::ShipEditor> {
        match self {
            Editor::Ship(e) => Some(e.as_ref()),
            Editor::Arena(_) => None,
        }
    }
}

fn editor_layout() -> settings_panel::panel::Layout {
    settings_panel::panel::Layout {
        w: ship_editor::ShipEditor::panel_width(view::ui_w()).min(view::ui_w()),
        h: (view::ui_h() - 26.0).max(100.0),
    }
}

/// One frame of the ship settings editor's panel: typing, the
/// unsaved-changes prompt, clicks, slider drags and the mouse wheel.
/// `blocked`: a menu or the Settings window has the keyboard and mouse.
fn editor_panel<H: settings_panel::Host + std::ops::DerefMut<Target = settings_panel::Panel>>(
    ed: &mut H,
    game: &mut Game,
    kb: &controls::Keyboard,
    blocked: bool,
) -> settings_panel::panel::PanelAction {
    use options::KeyState;
    use settings_panel::panel::{self, Hit, PanelAction};
    if blocked {
        ed.drag = None;
        return PanelAction::None;
    }
    let pressed = |k: KeyCode| kb.pressed(options::Key::Code(k));
    if ed
        .prompt
        .and_then(settings_panel::Prompt::yes_no_question)
        .is_some()
    {
        let hit = if pressed(KeyCode::Y) {
            Some(Hit::ConfirmSaveYes)
        } else if pressed(KeyCode::N)
            || pressed(KeyCode::Escape)
            || pressed(KeyCode::Enter)
            || pressed(KeyCode::KpEnter)
        {
            Some(Hit::ConfirmSaveNo)
        } else {
            None
        };
        while get_char_pressed().is_some() {}
        if let Some(hit) = hit {
            return panel::apply(ed, game, hit);
        }
    } else if ed.prompt == Some(settings_panel::Prompt::Overwrite) {
        let hit = if pressed(KeyCode::Y) {
            Some(Hit::OverwriteYes)
        } else if pressed(KeyCode::N)
            || pressed(KeyCode::Escape)
            || pressed(KeyCode::Enter)
            || pressed(KeyCode::KpEnter)
        {
            Some(Hit::OverwriteNo)
        } else {
            None
        };
        while get_char_pressed().is_some() {}
        if let Some(hit) = hit {
            return panel::apply(ed, game, hit);
        }
    } else if ed.prompt.is_some() {
        let action = panel::prompt_keys(
            ed,
            game,
            pressed(KeyCode::S),
            pressed(KeyCode::A),
            pressed(KeyCode::D),
            pressed(KeyCode::Escape),
        );
        // The S/A/D just pressed must not land in a name box opened now.
        while get_char_pressed().is_some() {}
        if action != PanelAction::None {
            return action;
        }
    } else if ed.typing.is_some() {
        let typed: Vec<char> = std::iter::from_fn(get_char_pressed).collect();
        let action = panel::type_keys(
            ed,
            game,
            &typed,
            kb.backspaces(),
            pressed(KeyCode::Enter) || pressed(KeyCode::KpEnter),
            pressed(KeyCode::Escape),
        );
        if action != PanelAction::None {
            return action;
        }
    }
    let layout = editor_layout();
    let (mx, my) = view::ui_mouse();
    let inside = mx < layout.w && my < layout.h;
    if is_mouse_button_down(MouseButton::Left) {
        if let Some(key) = ed.drag.clone() {
            let (sx, sw) = layout.slider();
            panel::apply(ed, game, Hit::Slider(key, ((mx - sx) / sw).clamp(0.0, 1.0)));
        }
    } else {
        ed.drag = None;
    }
    if inside && is_mouse_button_pressed(MouseButton::Left) {
        match layout.hit(ed, mx, my) {
            Some(hit) => return panel::apply(ed, game, hit),
            None if ed.prompt.is_none() => {
                if matches!(ed.typing, Some(settings_panel::Field::SaveAs(_))) {
                    let (px, py, pw, ph) = layout.prompt_for(ed.name_prompt());
                    if !(px..px + pw).contains(&mx) || !(py..py + ph).contains(&my) {
                        return panel::type_keys(ed, game, &[], 0, false, true);
                    }
                    return PanelAction::None;
                }
                ed.typing = None;
            }
            None => {}
        }
    }
    let wheel = mouse_wheel().1;
    if inside && wheel != 0.0 && ed.prompt.is_none() {
        let down = wheel < 0.0;
        let (scroll, len) = if mx < panel::SECTIONS_W {
            let shown = ed.section_list().iter().filter(|r| r.matches).count();
            (&mut ed.section_scroll, shown)
        } else {
            let n = ed.rows().len();
            (&mut ed.scroll, n)
        };
        *scroll = if down {
            (*scroll + 3).min(len.saturating_sub(1))
        } else {
            scroll.saturating_sub(3)
        };
    }
    PanelAction::None
}

/// Keys and clicks for the ship settings editor's set picker.
/// Keys and clicks for the arena builder's first window.
fn arena_picker_input(
    p: &mut arena_builder::picker::Picker,
    kb: &controls::Keyboard,
) -> Option<arena_builder::picker::PickerResult> {
    use bot_editor::EditorKey;
    use options::KeyState;
    let pressed = |k: KeyCode| kb.pressed(options::Key::Code(k));
    while let Some(c) = get_char_pressed() {
        p.type_char(c);
    }
    for _ in 0..kb.backspaces() {
        p.backspace();
    }
    let keys = [
        (KeyCode::Up, EditorKey::Up),
        (KeyCode::Down, EditorKey::Down),
        (KeyCode::Left, EditorKey::Left),
        (KeyCode::Right, EditorKey::Right),
        (KeyCode::Enter, EditorKey::Enter),
        (KeyCode::KpEnter, EditorKey::Enter),
        (KeyCode::Tab, EditorKey::Tab),
        (KeyCode::Escape, EditorKey::Back),
    ];
    for (code, key) in keys {
        if pressed(code) {
            if let Some(r) = p.handle(key) {
                return Some(r);
            }
        }
    }
    // The mouse wheel scrolls the list under it (owner, 2026-12-09).
    let wheel = mouse_wheel().1;
    if wheel != 0.0 {
        let (x, y) = view::ui_mouse();
        p.wheel(x, y, if wheel < 0.0 { 3 } else { -3 });
    }
    if is_mouse_button_pressed(MouseButton::Left) {
        let (x, y) = view::ui_mouse();
        if let Some(hit) = p.hit(x, y) {
            return p.choose(hit);
        }
    }
    None
}

/// Keys, clicks and the wheel for the Add Zone window.
fn add_zone_input(z: &mut add_zone::AddZone, kb: &controls::Keyboard) -> Option<add_zone::Done> {
    use options::KeyState;
    let pressed = |k: KeyCode| kb.pressed(options::Key::Code(k));
    let mut keys = add_zone::Keys::default();
    while let Some(c) = get_char_pressed() {
        keys.text.push(c);
    }
    keys.backspaces = kb.backspaces();
    keys.enter = pressed(KeyCode::Enter) || pressed(KeyCode::KpEnter);
    keys.esc = pressed(KeyCode::Escape);
    if let Some(d) = z.keys(&keys) {
        return Some(d);
    }
    let wheel = mouse_wheel().1;
    if wheel != 0.0 {
        z.wheel_at(view::ui_mouse().0, if wheel < 0.0 { 3 } else { -3 });
    }
    if is_mouse_button_pressed(MouseButton::Left) {
        let (x, y) = view::ui_mouse();
        if let Some(hit) = z.hit(x, y) {
            return z.click(hit);
        }
    }
    None
}

/// Keys and clicks for the Game mode editor.
fn mode_editor_input(
    ed: &mut mode_editor::ModeEditor,
    kb: &controls::Keyboard,
) -> mode_editor::Outcome {
    use bot_editor::EditorKey;
    use mode_editor::Outcome;
    use options::KeyState;
    let pressed = |k: KeyCode| kb.pressed(options::Key::Code(k));
    let ctrl = kb.down(options::Key::Ctrl);
    while let Some(c) = get_char_pressed() {
        if !ctrl {
            ed.type_char(c);
        }
    }
    for _ in 0..kb.backspaces() {
        ed.backspace();
    }
    let keys = [
        (KeyCode::Up, EditorKey::Up),
        (KeyCode::Down, EditorKey::Down),
        (KeyCode::Left, EditorKey::Left),
        (KeyCode::Right, EditorKey::Right),
        (KeyCode::Enter, EditorKey::Enter),
        (KeyCode::KpEnter, EditorKey::Enter),
        (KeyCode::Tab, EditorKey::Tab),
        (KeyCode::Delete, EditorKey::Delete),
        (KeyCode::Escape, EditorKey::Back),
    ];
    let mut todo: Vec<EditorKey> = keys
        .iter()
        .filter(|(k, _)| pressed(*k))
        .map(|(_, e)| *e)
        .collect();
    if ctrl && pressed(KeyCode::S) {
        todo = vec![EditorKey::Save];
    }
    for key in todo {
        if ed.handle(key) == Outcome::Close {
            return Outcome::Close;
        }
    }
    // The mouse wheel moves through the list under it (owner, 2026-12-09).
    let wheel = mouse_wheel().1;
    if wheel != 0.0 {
        let (x, y) = view::ui_mouse();
        ed.wheel(x, y, if wheel < 0.0 { 3 } else { -3 });
    }
    if is_mouse_button_pressed(MouseButton::Left) {
        let (x, y) = view::ui_mouse();
        if let Some(hit) = ed.hit(x, y) {
            return ed.click(hit);
        }
    }
    Outcome::Stay
}

fn ship_picker_input(
    p: &mut ship_editor::picker::Picker,
    kb: &controls::Keyboard,
) -> Option<ship_editor::picker::PickerResult> {
    use bot_editor::EditorKey;
    use options::KeyState;
    p.fit_screen(view::ui_h());
    let pressed = |k: KeyCode| kb.pressed(options::Key::Code(k));
    while let Some(c) = get_char_pressed() {
        p.type_char(c);
    }
    for _ in 0..kb.backspaces() {
        p.backspace();
    }
    let keys = [
        (KeyCode::Up, EditorKey::Up),
        (KeyCode::Down, EditorKey::Down),
        (KeyCode::Enter, EditorKey::Enter),
        (KeyCode::KpEnter, EditorKey::Enter),
        (KeyCode::Escape, EditorKey::Back),
    ];
    for (code, key) in keys {
        if pressed(code) {
            if let Some(r) = p.handle(key) {
                return Some(r);
            }
        }
    }
    // The mouse wheel scrolls the list (owner, 2026-12-09).
    let wheel = mouse_wheel().1;
    if wheel != 0.0 {
        p.wheel(if wheel < 0.0 { 3 } else { -3 });
    }
    if is_mouse_button_pressed(MouseButton::Left) {
        let (x, y) = view::ui_mouse();
        if let Some(row) = p.row_at(x, y) {
            return p.click(row);
        }
    }
    None
}

fn bot_editor_keys(
    ed: &mut bot_editor::BotEditor,
    kb: &controls::Keyboard,
    library: &mut Vec<bots::set::BotSet>,
) -> bool {
    use bot_editor::{EditorKey, EditorResult};
    use options::KeyState;
    let pressed = |k: KeyCode| kb.pressed(options::Key::Code(k));
    let ctrl = kb.down(options::Key::Ctrl);
    while let Some(c) = get_char_pressed() {
        if !ctrl {
            ed.type_char(c);
        }
    }
    // The mouse wheel scrolls the list under it (owner, 2026-12-09).
    let wheel = mouse_wheel().1;
    if wheel != 0.0 {
        ed.wheel_at(view::ui_mouse().0, if wheel < 0.0 { 3 } else { -3 });
    }
    for _ in 0..kb.backspaces() {
        ed.backspace();
    }
    let keys = [
        (KeyCode::Up, EditorKey::Up),
        (KeyCode::Down, EditorKey::Down),
        (KeyCode::Left, EditorKey::Left),
        (KeyCode::Right, EditorKey::Right),
        (KeyCode::Enter, EditorKey::Enter),
        (KeyCode::KpEnter, EditorKey::Enter),
        (KeyCode::Tab, EditorKey::Tab),
        (KeyCode::Delete, EditorKey::Delete),
        (KeyCode::Escape, EditorKey::Back),
    ];
    let mut todo: Vec<EditorKey> = keys
        .iter()
        .filter(|(k, _)| pressed(*k))
        .map(|(_, e)| *e)
        .collect();
    if ctrl && pressed(KeyCode::S) {
        todo = vec![EditorKey::Save];
    }
    let mut results = Vec::new();
    let (mx, my) = view::ui_mouse();
    if is_mouse_button_pressed(MouseButton::Left) {
        results.push(ed.click(mx, my, false));
    } else if is_mouse_button_pressed(MouseButton::Right) {
        results.push(ed.click(mx, my, true));
    }
    for key in todo {
        results.push(ed.handle(key));
    }
    for result in results {
        match result {
            EditorResult::Close => {
                *library = bot_files::library().0;
                return true;
            }
            EditorResult::Save(which) => {
                let mut done = Vec::new();
                let mut error = None;
                for i in which {
                    // Write the replacement before removing the old file.
                    match bot_files::save_set(&ed.sets[i]) {
                        Ok(()) => {
                            if let Some(old) = ed.old_file(i) {
                                let _ = std::fs::remove_file(bot_files::bots_dir().join(old));
                            }
                            done.push(i);
                        }
                        Err(e) => error = Some(e),
                    }
                }
                ed.saved(&done);
                *library = bot_files::library().0;
                if let Some(e) = error {
                    ed.set_status(e);
                }
            }
            EditorResult::None => {}
        }
    }
    false
}

/// This frame's keys for Settings > Zone Admin, and saving what it asks.
fn zone_admin_keys(
    za: &mut zone_admin::ZoneAdmin,
    kb: &controls::Keyboard,
    game: &mut Game,
    library: &mut Vec<bots::set::BotSet>,
) {
    use options::KeyState;
    use zone_admin::AdminKey;
    let pressed = |k: KeyCode| kb.pressed(options::Key::Code(k));
    let ctrl = kb.down(options::Key::Ctrl);
    let keys = [
        (KeyCode::Up, AdminKey::Up),
        (KeyCode::Down, AdminKey::Down),
        (KeyCode::Left, AdminKey::Left),
        (KeyCode::Right, AdminKey::Right),
        (KeyCode::Enter, AdminKey::Enter),
        (KeyCode::KpEnter, AdminKey::Enter),
        (KeyCode::Delete, AdminKey::Delete),
    ];
    let mut todo: Vec<AdminKey> = keys
        .iter()
        // Ctrl+Left / Ctrl+Right fold and open the list's folders.
        .filter(|(k, _)| !(ctrl && matches!(k, KeyCode::Left | KeyCode::Right)))
        .filter(|(k, _)| pressed(*k))
        .map(|(_, a)| *a)
        .collect();
    todo.extend((0..kb.backspaces()).map(|_| AdminKey::Backspace));
    // Digits type a frequency, a spawn or a name; letters a name.
    while let Some(c) = get_char_pressed() {
        match c.to_digit(10) {
            Some(d) => todo.push(AdminKey::Digit(d as u8)),
            None if !c.is_control() => todo.push(AdminKey::Char(c)),
            None => {}
        }
    }
    if ctrl && pressed(KeyCode::S) {
        todo = vec![AdminKey::Save];
    }
    for key in todo {
        let result = za.handle(key, &mut game.bots.lineup, library);
        zone_admin_result(za, result, game, library);
    }
}

/// This frame's mouse for Settings > Zone Admin: a left click or the
/// wheel. `origin` is the Settings window's top-left.
fn zone_admin_mouse(
    za: &mut zone_admin::ZoneAdmin,
    origin: (f32, f32),
    game: &mut Game,
    library: &mut Vec<bots::set::BotSet>,
) {
    let (mx, my) = view::ui_mouse();
    let (x, y) = (mx - origin.0, my - origin.1);
    let wheel = mouse_wheel().1;
    if wheel != 0.0 && x >= 136.0 {
        za.wheel(&game.bots.lineup, wheel > 0.0);
    }
    if is_mouse_button_pressed(MouseButton::Left) {
        let result = za.click(x, y, &mut game.bots.lineup, library);
        zone_admin_result(za, result, game, library);
    }
}

/// Carry out what a Zone Admin key or click asked: save the lineup with
/// the zone, or as a bot set.
fn zone_admin_result(
    za: &mut zone_admin::ZoneAdmin,
    result: zone_admin::AdminResult,
    game: &mut Game,
    library: &mut Vec<bots::set::BotSet>,
) {
    use zone_admin::AdminResult;
    let saved = match result {
        AdminResult::SaveZone => Some(
            game.save_lineup()
                .map(|()| "Lineup saved with the zone.".to_string()),
        ),
        AdminResult::SaveSet(set) => {
            let r = bot_files::save_set(&set)
                .map(|()| format!("Saved as set \"{}\" (rename it in the Workshop).", set.name));
            *library = bot_files::library().0;
            Some(r)
        }
        AdminResult::None | AdminResult::Changed => None,
    };
    match saved {
        Some(Ok(m)) | Some(Err(m)) => za.set_status(m),
        None => {}
    }
}

/// `?bot ...`: the zone admin's quick bot controls (see `bots::command`).
fn bot_command(game: &mut Game, chat: &mut chat::Chat, line: &str) {
    let cmd = match bots::command::parse(line) {
        Ok(c) => c,
        Err(e) => {
            chat.add(chat::Kind::Arena, "", &e);
            return;
        }
    };
    // In the local test zone you are the person who launched it.
    if !game.allowed("You", true, bots::command::sub_name(&cmd)) {
        chat.add(chat::Kind::Arena, "", "Only zone admins can use ?bot.");
        return;
    }
    let (library, _) = bot_files::library();
    let (replies, effect) = bots::command::apply(&cmd, &mut game.bots.lineup, &library);
    for r in replies {
        chat.add(chat::Kind::Arena, "", &r);
    }
    let saved = match effect {
        bots::command::Effect::None => Ok(()),
        bots::command::Effect::SaveZone => game.save_lineup(),
        bots::command::Effect::SaveSet(name) => bot_files::save_set(&bots::set::BotSet {
            name,
            bots: game
                .bots
                .lineup
                .bots
                .iter()
                .map(|b| b.spec.clone())
                .collect(),
        }),
    };
    if let Err(e) = saved {
        chat.add(chat::Kind::Arena, "", &e);
    }
}

/// Carry out what a `?` command asks of the game screen.
#[allow(clippy::too_many_arguments)]
fn apply_command(
    effect: commands::Effect,
    command: &str,
    game: &mut Game,
    chat: &mut chat::Chat,
    sounds: &sound::Sounds,
    options: &mut options::Options,
    screen: &mut Screen,
    zones: &[ui::ZoneEntry],
    zone_index: usize,
) {
    use commands::Effect as E;
    let say = |chat: &mut chat::Chat, t: &str| chat.add(chat::Kind::Arena, "", t);
    match effect {
        E::None | E::Records | E::MusicVolume(_) => {}
        E::Test => test_command(game, chat, sounds, command),
        E::ChatLines(n) => {
            options.chat_lines = n as u32;
            let _ = options.save();
        }
        E::NameLen(n) => {
            options.name_column = n as u32;
            let _ = options.save();
        }
        E::SoundVolume(n) => {
            options.volume = n as u32 * 10;
            let _ = options.save();
        }
        E::SaveMap(file) => {
            let path = bot_files::program_dir().join(&file);
            let text = match std::fs::write(&path, commands::map_bmp(game.map())) {
                Ok(()) => format!("Map saved as {file}."),
                Err(e) => format!("Could not save {file}: {e}"),
            };
            say(chat, &text);
        }
        E::Log(None, _) => chat.log = None,
        E::Log(Some(file), earlier) => {
            let path = bot_files::program_dir().join(&file);
            match std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                Ok(mut f) => {
                    if earlier {
                        use std::io::Write;
                        for m in &chat.messages {
                            let _ = writeln!(f, "{}", chat::log_line(&m.sender, &m.text));
                        }
                    }
                    chat.log = Some(f);
                }
                Err(e) => say(chat, &format!("Could not log: {e}")),
            }
        }
        E::ListZones if game.zone_arenas.is_some() => say(chat, &arena_list_text(game)),
        E::ListZones => say(chat, &zone_list_text(zones)),
        E::GoZone(name) => match go_target(game, zones, &name) {
            Some(GoTo::Arena(i)) => {
                *screen = Screen::Joining(join::Join::local_arena(game.kind(), zone_index, i), None)
            }
            Some(GoTo::Zone(i)) => {
                *screen = Screen::Joining(join::Join::local(game.kind(), i), None)
            }
            None if name.trim().is_empty() => say(chat, &zone_list_text(zones)),
            None if game.zone_arenas.is_some() => {
                say(chat, &format!("No arena or Local Zone called {name}."))
            }
            None => say(chat, &format!("No Local Zone called {name}.")),
        },
        E::SaveMacros | E::LoadMacros => {
            let _ = options.save();
            say(chat, "Macros are kept in your settings (Settings, Macros).");
        }
    }
}

/// Where the zone `game` is in sits in a reloaded zone list (its file
/// name); `old` if it can't be found (the built-in test zone).
fn zone_index_of(
    zones: &[(String, Result<zonecrate::ZoneCrate, String>)],
    game: &Game,
    old: usize,
) -> usize {
    let file = match (&game.zone_arenas, &game.zone) {
        (Some(z), _) => Some(z.file.as_str()),
        (None, Some((f, _))) => Some(f.as_str()),
        _ => None,
    };
    file.and_then(|f| zones.iter().position(|(k, _)| k == f))
        .unwrap_or_else(|| old.min(zones.len().saturating_sub(1)))
}

/// The built-in zones' greeting (owner, 2026-12-09).
const WELCOME: &str = "Welcome to Subspace: Eternal! Press Esc for the menus; type to chat.";

/// The greeting on entering zone `i`: the built-in zones greet; zones the
/// player made say nothing until they set a welcome message (a setting
/// still to come, owner 2026-12-09).
fn welcome_for(
    zones: &[(String, Result<zonecrate::ZoneCrate, String>)],
    i: usize,
) -> Option<&'static str> {
    let (key, _) = zones.get(i)?;
    zonecrate::BUILTIN_ARENAS
        .iter()
        .any(|(k, _)| k == key)
        .then_some(WELCOME)
}

/// "Remove Zone" answered Yes: take zone `i` off the list (its file
/// stays; Add Zone can put it back).
fn remove_zone(i: usize, zones: &[(String, Result<zonecrate::ZoneCrate, String>)]) {
    let Some((key, _)) = zones.get(i) else {
        return;
    };
    match library::set_removed(&bot_files::program_dir(), key, true) {
        Ok(()) => freeze_log::event(format_args!("zone {key} taken off the list")),
        Err(e) => freeze_log::event(format_args!("ERROR {e}")),
    }
}

/// After Add Zone exported zone `key`: the Zones list opens with it
/// chosen (owner, 2026-12-09).
fn show_new_zone(
    bar: &mut ui::BarState,
    zones: &[(String, Result<zonecrate::ZoneCrate, String>)],
    key: &str,
) {
    if let Some(i) = zones.iter().position(|(f, _)| f == key) {
        bar.show_zone(i);
    }
}

/// `?arena` in a zone of several arenas: its arenas, the main one first,
/// each with how many players are in it (only ours runs: the others 0).
fn arena_list_text(game: &Game) -> String {
    let names: Vec<String> = arena_rows(game)
        .iter()
        .map(|a| format!("{} ({})", a.name, a.count))
        .collect();
    format!("Arenas: {}", names.join(", "))
}

/// The Arenas list's lines: this zone's arenas and how many players are
/// in each (only ours runs in single player: the others 0; a LAN beacon
/// tells).
fn arena_rows(game: &Game) -> Vec<ui::ArenaRow> {
    let here = game.zone_arenas.as_ref().map_or(0, |z| z.current);
    let n = game.world.players.len() as u32;
    game.arena_names()
        .into_iter()
        .enumerate()
        .map(|(i, name)| ui::ArenaRow {
            name,
            count: match game.arena_counts.get(i) {
                Some(n) => (*n).into(),
                None if i == here => n,
                None => 0,
            },
        })
        .collect()
}

/// Where `?go NAME` goes: an arena of this zone first, else a Local Zone.
#[derive(Debug, PartialEq, Eq)]
enum GoTo {
    Arena(usize),
    Zone(usize),
}

fn go_target(game: &Game, zones: &[ui::ZoneEntry], name: &str) -> Option<GoTo> {
    // `?go` alone: the main arena (owner, 2026-12-09); outside a zone of
    // arenas it lists the zones.
    if name.trim().is_empty() {
        return game.zone_arenas.as_ref().map(|_| GoTo::Arena(0));
    }
    game.find_arena(name)
        .map(GoTo::Arena)
        .or_else(|| find_zone(zones, name).map(GoTo::Zone))
}

/// `?arena`: the Local Zones.
fn zone_list_text(zones: &[ui::ZoneEntry]) -> String {
    let names: Vec<&str> = zones.iter().map(|z| z.name.as_str()).collect();
    format!("Local Zones: {}", names.join(", "))
}

/// `?go NAME`: the first Local Zone that can be entered whose name has
/// NAME in it (any case).
fn find_zone(zones: &[ui::ZoneEntry], name: &str) -> Option<usize> {
    let n = name.trim().to_lowercase();
    zones
        .iter()
        .position(|z| z.problem.is_none() && z.name.to_lowercase().contains(&n))
}

/// The sound for a Continuum arena sound number a game mode asks for
/// (those the game has; others play nothing).
fn mode_sound(n: Option<u8>) -> Option<sound::Sfx> {
    match n? {
        modes::turf::SOUND_VICTORY_BELL => Some(sound::Sfx::Victory),
        modes::turf::SOUND_GOAL => Some(sound::Sfx::Goal),
        _ => None,
    }
}

/// A chat line we typed reaches the arena's bots: zero bots answer their
/// commands (`!behavior`, `!setfreq` ...). Our security level is an
/// operator's (we launched the zone, so we are its admin).
fn bots_hear(
    game: &mut Game,
    chat: &mut chat::Chat,
    statbox: &statbox::Statbox,
    line: &chat::Sent,
) {
    use bots::zero::commands::{ChatType, DEFAULT_SECURITY_LEVEL, OPERATOR_LEVEL};
    let kind = match line.kind {
        chat::Kind::Public => ChatType::Public,
        chat::Kind::Team => ChatType::Team,
        chat::Kind::Private => ChatType::Private,
        _ => return,
    };
    let to = match kind {
        ChatType::Private => {
            let name = line.to.clone().or_else(|| statbox.selected_name.clone());
            let Some(name) = name else { return };
            let found = game
                .world
                .players
                .iter()
                .filter(|p| !p.left)
                .find(|p| {
                    game.bots
                        .name_of(p.id)
                        .is_some_and(|n| n.eq_ignore_ascii_case(&name))
                })
                .map(|p| p.id);
            let Some(id) = found else { return };
            Some(id)
        }
        _ => None,
    };
    let level = if game.allowed("You", true, "zero") {
        OPERATOR_LEVEL
    } else {
        DEFAULT_SECURITY_LEVEL
    };
    game.bots.owner = game
        .permissions
        .admins
        .first()
        .cloned()
        .unwrap_or_else(|| "You".into());
    game.bots.arena_name = game.zone.as_ref().map(|z| z.0.clone()).unwrap_or_default();
    let me = game.me;
    let replies = game
        .bots
        .hear(&game.world, Some(me), "You", level, kind, to, &line.text);
    for (bot, reply) in replies {
        let name = game.bots.name_of(bot).unwrap_or("Bot").to_string();
        match reply {
            bots::brain::Reply::Private { to, text } if to.eq_ignore_ascii_case("You") => {
                chat.add(chat::Kind::Private, &name, &text);
            }
            bots::brain::Reply::Private { .. } => {}
            bots::brain::Reply::Public(text) => chat.add(chat::Kind::Public, &name, &text),
        }
    }
}

/// Temporary test commands typed in chat, until the server and prize
/// pickups exist: `?kill` blows up your ship, `?shutdown` shuts its engines
/// down as an Engine Shutdown prize would, `?prize` gives a random prize
/// and `?prize all` every weapon and item the ship may have, `?players N`
/// spawns greens as if N players were in the arena, `?sound` lists the
/// original sounds and `?sound NAME` plays one.
fn test_command(game: &mut Game, chat: &mut chat::Chat, sounds: &sound::Sounds, command: &str) {
    let arena = game.world.arena;
    let mut words = command.split_whitespace();
    let first = words.next().unwrap_or("").to_lowercase();
    if first == "?bot" {
        bot_command(game, chat, command);
        return;
    }
    if first == "?sound" {
        match words.next() {
            None => {
                let names: Vec<String> = sound::Sfx::ALL
                    .iter()
                    .map(|s| s.stem().to_string())
                    .collect();
                chat.add(
                    chat::Kind::Arena,
                    "",
                    &format!("Sounds (type ?sound NAME): {}", names.join(" ")),
                );
            }
            Some(name) => match sound::Sfx::ALL
                .iter()
                .find(|s| s.stem().eq_ignore_ascii_case(name))
            {
                Some(&sfx) => {
                    sounds.play(sfx);
                    chat.add(
                        chat::Kind::Arena,
                        "",
                        &format!("Playing {}", sfx.file_name()),
                    );
                }
                None => chat.add(
                    chat::Kind::Arena,
                    "",
                    &format!("No sound called {name}. Type ?sound for the list."),
                ),
            },
        }
        return;
    }
    match first.as_str() {
        "?prize" => {
            let settings = *game.settings();
            let tick = game.world.tick;
            let ship = &mut game.player_mut().ship;
            if words.next().is_some_and(|w| w.eq_ignore_ascii_case("all")) {
                full_loadout(&settings, ship);
                chat.add(
                    chat::Kind::Arena,
                    "",
                    "Test: every weapon and item this ship may have.",
                );
            } else {
                let mut rng = sim::rng::VieRng::new(tick as i32);
                let id = sim::prize::generate_prize_id(&arena, &mut rng, false);
                match sim::prize::apply_prize(&settings, &arena, ship, tick, id) {
                    Some(r) if r.prize != sim::prize::Prize::None => chat.add(
                        chat::Kind::Arena,
                        "",
                        &format!(
                            "Test prize: {}{}",
                            r.prize.message(r.negative),
                            if r.at_limit { " MAX" } else { "" }
                        ),
                    ),
                    _ => chat.add(chat::Kind::Arena, "", "Test prize: nothing."),
                }
            }
        }
        "?players" => {
            let n = words
                .next()
                .and_then(|w| w.parse::<u32>().ok())
                .unwrap_or(1)
                .clamp(1, 250);
            game.world.green_players = n;
            let max = arena.weapons.prize_factor.max(0) as u32 * n / 1000;
            chat.add(
                chat::Kind::Arena,
                "",
                &format!(
                    "Test: greens as if {n} player{} were here (up to {max} at a time).",
                    if n == 1 { "" } else { "s" }
                ),
            );
        }
        "?flags" => {
            // Test: the flag game's state; "?flags now" skips the wait a
            // new player has before touching flags (SVS: 2 minutes).
            if words.next().is_some_and(|w| w.eq_ignore_ascii_case("now")) {
                game.player_mut().flagging_delay = 0;
                chat.add(chat::Kind::Arena, "", "Test: you may touch flags now.");
            }
            let g = &game.world.flag_game;
            let p = game.player();
            let on_map = g
                .flags
                .iter()
                .filter(|f| matches!(f, sim::flaggame::FlagState::OnMap { .. }))
                .count();
            let line = if arena.flags.max_flags <= 0 {
                "This arena has no flag game.".to_owned()
            } else if g.flags.is_empty() {
                format!("Flags appear in {:.0} s.", g.start_wait as f32 / 100.0)
            } else {
                format!(
                    "Flags: {} in play, {on_map} on the map, you carry {}.",
                    g.flags.len(),
                    p.ship.flags
                )
            };
            chat.add(chat::Kind::Arena, "", &line);
            if p.flagging_delay > 0 {
                chat.add(
                    chat::Kind::Arena,
                    "",
                    &format!(
                        "You see flags in {:.0} s (new players wait; ?flags now skips it).",
                        p.flagging_delay as f32 / 100.0
                    ),
                );
            }
        }
        "?explode" => {
            // As a real death: a moving ship drops a death green.
            let me = game.me;
            game.world.events.clear();
            game.world.kill(me as usize, me);
            game.events.append(&mut game.world.events);
            chat.add(chat::Kind::Arena, "", "Test: ship destroyed.");
        }
        "?shutdown" => {
            game.player_mut()
                .ship
                .shut_down_engines(arena.engine_shutdown_time as i32);
            chat.add(
                chat::Kind::Arena,
                "",
                &format!(
                    "Test: engines shut down for {:.1} seconds.",
                    arena.engine_shutdown_time as f32 / 100.0
                ),
            );
        }
        _ => {}
    }
}

/// Screen position of a world pixel.
fn to_screen(cam: (f32, f32), wx: f32, wy: f32) -> (f32, f32) {
    (
        (wx - cam.0 + view::world_w() / 2.0).round(),
        (wy - cam.1 + view::world_h() / 2.0).round(),
    )
}

/// Two layers of background stars that move slower than the map.
fn draw_stars(cam: (f32, f32)) {
    stars::draw(cam, (view::world_w(), view::world_h()));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TileLayer {
    UnderShips,
    OverShips,
}

/// Which tileset picture to draw at a tile, following the reference
/// client: outside the map shows border tile 20; empty space, flags (170),
/// goals (172) and objects above 190 are drawn separately. Doors (162-169)
/// show their closed picture until door opening is built. Fly-over tiles
/// (173-175) go on top of ships, everything else underneath.
fn tile_to_draw(map: &TileMap, tx: i64, ty: i64, layer: TileLayer) -> Option<u8> {
    let outside = !(0..1024).contains(&tx) || !(0..1024).contains(&ty);
    let id = if outside { 20 } else { map.get(tx, ty) };
    let over = (173..=175).contains(&id);
    // An open door shows nothing (zero turns it into an empty tile).
    let open_door = (162..=169).contains(&id) && map.doors_closed >> (id - 162) & 1 == 0;
    let drawn = id != 0 && id != 170 && id != 172 && id <= 190 && !open_door;
    (drawn && over == (layer == TileLayer::OverShips)).then_some(id)
}

pub(crate) fn draw_sub(tex: &Texture2D, x: f32, y: f32, rect: (u32, u32, u32, u32)) {
    let (sx, sy, w, h) = rect;
    draw_texture_ex(
        tex,
        x,
        y,
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(sx as f32, sy as f32, w as f32, h as f32)),
            ..Default::default()
        },
    );
}

/// Range of tiles on screen (with a margin of `extra` tiles).
fn visible_tiles(
    cam: (f32, f32),
    extra: i64,
) -> (std::ops::RangeInclusive<i64>, std::ops::RangeInclusive<i64>) {
    let (sw, sh) = (view::world_w(), view::world_h());
    let tx0 = ((cam.0 - sw / 2.0) / 16.0).floor() as i64 - extra;
    let ty0 = ((cam.1 - sh / 2.0) / 16.0).floor() as i64 - extra;
    (
        tx0..=tx0 + (sw / 16.0) as i64 + 1 + 2 * extra,
        ty0..=ty0 + (sh / 16.0) as i64 + 1 + 2 * extra,
    )
}

/// Developer option `SSR_SHOW_WALLS`: what really stops ships and shots
/// (`sim::walls`), tinted green; red where a wall was kept a whole square.
fn draw_walls(map: &TileMap, cam: (f32, f32)) {
    use sim::walls::Shape;
    let Some(walls) = map.walls() else { return };
    let (xs, ys) = visible_tiles(cam, 0);
    for ty in ys {
        for tx in xs.clone().filter(|tx| map.is_solid(*tx, ty)) {
            let (x, y) = to_screen(cam, tx as f32 * 16.0, ty as f32 * 16.0);
            let green = Color::from_rgba(0, 255, 120, 110);
            match walls.shape(tx, ty) {
                Shape::Square => draw_rectangle(x, y, 16.0, 16.0, green),
                Shape::Kept => {
                    draw_rectangle(x, y, 16.0, 16.0, Color::from_rgba(255, 60, 60, 110));
                }
                Shape::Cut(tile) => {
                    for (j, row) in tile.iter().enumerate() {
                        for i in (0..16).filter(|i| row >> i & 1 == 1) {
                            draw_rectangle(x + i as f32, y + j as f32, 1.0, 1.0, green);
                        }
                    }
                }
            }
        }
    }
}

/// Developer option `SSR_SHOW_REGIONS`: each map region's tiles tinted
/// with its map editor colour (magenta without one), its name at its first
/// tile. Players never see regions (Continuum doesn't draw them).
fn draw_regions(map: &TileMap, cam: (f32, f32)) {
    let (w, h) = (view::world_w(), view::world_h());
    for r in map.regions() {
        let [cr, cg, cb] = r.color.unwrap_or([255, 0, 255]);
        let colour = Color::from_rgba(cr, cg, cb, 90);
        for s in &r.spans {
            let (x0, y) = to_screen(cam, s.x0 as f32 * 16.0, s.y as f32 * 16.0);
            let width = (s.x1 - s.x0 + 1) as f32 * 16.0;
            if y < -16.0 || y > h || x0 > w || x0 + width < 0.0 {
                continue;
            }
            draw_rectangle(x0, y, width, 16.0, colour);
        }
        if let Some(s) = r.spans.first() {
            let (x, y) = to_screen(cam, s.x0 as f32 * 16.0, s.y as f32 * 16.0);
            if (-200.0..w).contains(&x) && (0.0..h + 16.0).contains(&y) {
                draw_text(&r.name, x, y - 2.0, 16.0, WHITE);
            }
        }
    }
}

fn draw_tiles(map: &TileMap, tiles: &Texture2D, cam: (f32, f32), layer: TileLayer) {
    let (xs, ys) = visible_tiles(cam, 0);
    for ty in ys {
        for tx in xs.clone() {
            let Some(id) = tile_to_draw(map, tx, ty, layer) else {
                continue;
            };
            let Some(rect) = art::tile_rect(id) else {
                continue;
            };
            let (px, py) = to_screen(cam, (tx * 16) as f32, (ty * 16) as f32);
            draw_map_sub(tiles, px, py, rect);
        }
    }
}

/// Map pictures (tiles and objects), dimmed by Settings > Video > Map
/// brightness so light effects stand out.
fn draw_map_sub(tex: &Texture2D, x: f32, y: f32, rect: (u32, u32, u32, u32)) {
    let (sx, sy, w, h) = rect;
    let b = view::map_brightness();
    draw_texture_ex(
        tex,
        x,
        y,
        Color::new(b, b, b, 1.0),
        DrawTextureParams {
            source: Some(Rect::new(sx as f32, sy as f32, w as f32, h as f32)),
            ..Default::default()
        },
    );
}

/// Animated asteroids, stations, wormholes and goals from their own pictures.
fn draw_objects(game: &Game, art: &Art, textures: &[Texture2D], cam: (f32, f32)) {
    let draw = |o: Object, tx: i64, ty: i64, row_offset: u32| {
        let i = Object::ALL.iter().position(|x| *x == o).unwrap();
        let sheet = art.object(o);
        let frame = animation_frame(game.tick, o.loop_frames(sheet), o.duration()) + row_offset;
        let (px, py) = to_screen(cam, (tx * 16) as f32, (ty * 16) as f32);
        draw_map_sub(&textures[i], px, py, sheet.frame_rect(frame));
    };
    // Single-tile objects: small asteroids and goals (enemy-goal row until
    // teams exist).
    let (xs, ys) = visible_tiles(cam, 0);
    for ty in ys {
        for tx in xs.clone() {
            match game.map().get(tx, ty) {
                216 => draw(Object::SmallAsteroid, tx, ty, 0),
                218 => draw(Object::SmallAsteroid2, tx, ty, 0),
                172 => draw(Object::Goal, tx, ty, 9),
                _ => {}
            }
        }
    }
    // Multi-tile objects, drawn once from their top-left record.
    let (xs, ys) = visible_tiles(cam, 6);
    for o in &game.map().objects {
        if !xs.contains(&o.x) || !ys.contains(&o.y) {
            continue;
        }
        let kind = match o.id {
            217 => Object::LargeAsteroid,
            219 => Object::SpaceStation,
            220 => Object::Wormhole,
            _ => continue,
        };
        draw(kind, o.x, o.y, 0);
    }
}

/// Flags on the map (C nullspace `AnimatedTileRenderer`): the blue row for
/// other teams' and nobody's flags, the yellow row for your team's. New
/// players don't see flags until `EnterGameFlaggingDelay` has passed.
fn draw_flags(game: &Game, art: &Art, textures: &[Texture2D], cam: (f32, f32)) {
    if game.player().flagging_delay > 0 {
        return;
    }
    let i = Object::ALL.iter().position(|x| *x == Object::Flag).unwrap();
    let sheet = art.object(Object::Flag);
    let frame = animation_frame(
        game.tick,
        Object::Flag.loop_frames(sheet),
        Object::Flag.duration(),
    );
    let me = game.player().frequency;
    for f in &game.world.flag_game.flags {
        if let sim::flaggame::FlagState::OnMap { x, y, owner } = *f {
            let row = if owner == Some(me) { 10 } else { 0 };
            let (px, py) = to_screen(cam, (x * 16) as f32, (y * 16) as f32);
            draw_sub(&textures[i], px, py, sheet.frame_rect(frame + row));
        }
    }
}

/// Draw a frame of an effect sheet centred on screen point `(cx, cy)`.
fn draw_effect(art: &Art, textures: &[Texture2D], e: Effect, frame: u32, cx: f32, cy: f32) {
    let i = Effect::ALL.iter().position(|x| *x == e).unwrap();
    let sheet = art.effect(e);
    let (fw, fh) = sheet.frame_size();
    draw_sub(
        &textures[i],
        (cx - fw as f32 / 2.0).round(),
        (cy - fh as f32 / 2.0).round(),
        sheet.frame_rect(frame),
    );
}

/// Frame of a one-shot animation of `duration` ticks with `remaining` ticks
/// left (as the reference client picks explosion and flash frames).
fn one_shot_frame(sheet: &art::Sheet, duration: u32, remaining: u32) -> u32 {
    let per = (duration / sheet.frames()).max(1);
    ((duration - remaining) / per).min(sheet.frames() - 1)
}

#[allow(clippy::too_many_arguments)]
fn draw_ship(
    game: &Game,
    art: &Art,
    ships: &Texture2D,
    nightwasp: &Texture2D,
    effects: &[Texture2D],
    font: &ui::BitmapFont,
    shake: (f32, f32),
    names: options::Names,
    banner: Option<&Texture2D>,
    wasp: &wasp::Screen,
) {
    // The ship stays put in the world; a camera shake moves it on screen.
    let (cx, cy) = (
        view::world_w() / 2.0 - shake.0,
        view::world_h() / 2.0 - shake.1,
    );
    let p = game.player();
    draw_others(
        game,
        art,
        ships,
        nightwasp,
        effects,
        font,
        (cx, cy),
        names,
        wasp,
    );
    if game.view_ship().x != p.ship.x || game.view_ship().y != p.ship.y {
        // Watching someone else: our own (parked) ship isn't on screen.
        return;
    }
    // While exploding: the explosion instead of the ship. Afterwards
    // nothing until the ship comes back.
    if p.explosion_ticks > 0 {
        let sheet = art.effect(Effect::Explosion);
        let f = one_shot_frame(sheet, sim::player::EXPLOSION_TICKS, p.explosion_ticks);
        draw_effect(art, effects, Effect::Explosion, f, cx, cy);
    }
    if p.is_dead() || !p.in_game {
        return;
    }
    // Riding another ship: we show as a turret on it (drawn with it).
    if p.attached_to.is_some() {
        return;
    }
    let frame = art.ship_frame();
    let index = game.kind().index() as u32;
    // The Nightwasp has its own picture (one ship's 4 rows).
    let (ships, index) = if game.kind() == ShipKind::Nightwasp {
        (nightwasp, 0)
    } else {
        (ships, index)
    };
    let (x, y, w, h) = art::ship_rect(frame, index, game.ship().direction());
    let half = frame as f32 / 2.0;
    if !wasp.draw_ship(game, p.id, cx, cy) {
        draw_texture_ex(
            ships,
            (cx - half).round(),
            (cy - half).round(),
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(x as f32, y as f32, w as f32, h as f32)),
                ..Default::default()
            },
        );
    }
    if p.flash_ticks > 0 {
        let sheet = art.effect(Effect::Flash);
        let f = one_shot_frame(sheet, sim::player::FLASH_TICKS, p.flash_ticks);
        draw_effect(art, effects, Effect::Flash, f, cx, cy);
    }
    draw_turrets(game, art, effects, p.id, cx, cy);
    // Settings > HUD > Names on ships: "Name(bounty)", "Name(bounty:flags)"
    // while carrying flags, in Continuum's own font (owner, 2026-11-29).
    if wasp.hides(p.id) {
        return;
    }
    let me = game.my_name.as_deref().unwrap_or("You");
    let Some(label) = names.tag(me, p.ship.bounty, p.ship.flags) else {
        return;
    };
    font.draw(
        &label,
        (cx + half - 4.0).round(),
        (cy + half - 2.0).round(),
        ui::TextColour::Yellow,
    );
    let (tx, ty) = (cx + half - 4.0, cy + half - 2.0);
    let crown = draw_crown(game, art, effects, p.id, &label, tx, ty);
    if let Some(tex) = banner {
        let end = cx + half - 4.0 + label.chars().count() as f32 * ui::BitmapFont::W;
        draw_texture(tex, (end + 2.0 + crown).round(), (cy + half).round(), WHITE);
    }
    draw_turret_names(
        game,
        art,
        effects,
        font,
        p.id,
        cx + half - 4.0,
        cy + half - 2.0,
        names,
    );
}

/// The riders on `carrier` (at `(x, y)` on screen): each a turret picture
/// in its own facing, centred on the carrier, as zero's client draws
/// attached players (they aren't drawn as ships).
fn draw_turrets(game: &Game, art: &Art, effects: &[Texture2D], carrier: u16, x: f32, y: f32) {
    for c in game.world.players.iter() {
        if c.left || c.attached_to != Some(carrier) {
            continue;
        }
        if c.id != game.me && !combat::ship_drawn(game, c.id) {
            continue;
        }
        draw_effect(art, effects, Effect::Turret, c.ship.direction(), x, y);
    }
}

/// The crown behind the name tag `label` at `(x, y)`, if player `id` has one
/// (Continuum: 4 pixels after the text, 6 higher, a turn a second). Gives
/// back how much room it took.
fn draw_crown(
    game: &Game,
    art: &Art,
    effects: &[Texture2D],
    id: u16,
    label: &str,
    x: f32,
    y: f32,
) -> f32 {
    if !game.mode.has_crown(id) {
        return 0.0;
    }
    let sheet = art.effect(Effect::King);
    let frame = art::animation_frame(game.tick, sheet.frames(), 100);
    let i = Effect::ALL.iter().position(|e| *e == Effect::King).unwrap();
    let end = x + label.chars().count() as f32 * ui::BitmapFont::W;
    let (at, up) = ((end + 4.0).round(), (y - 6.0).round());
    draw_sub(&effects[i], at, up, sheet.frame_rect(frame));
    sheet.frame_size().0 as f32 + 4.0
}

/// The riders' name tags, one line (12 px) each under the carrier's tag
/// at `(x, y)` (zero's client).
#[allow(clippy::too_many_arguments)]
fn draw_turret_names(
    game: &Game,
    art: &Art,
    effects: &[Texture2D],
    font: &ui::BitmapFont,
    carrier: u16,
    x: f32,
    y: f32,
    names: options::Names,
) {
    let me = game.player();
    let mut y = y;
    for c in game.world.players.iter() {
        if c.left || c.attached_to != Some(carrier) {
            continue;
        }
        y += 12.0;
        let name = game.player_name(c.id);
        if let Some(label) = names.tag(&name, c.ship.bounty, c.ship.flags) {
            let colour = if c.frequency == me.frequency {
                ui::TextColour::Yellow
            } else {
                ui::TextColour::Blue
            };
            font.draw(&label, x.round(), y.round(), colour);
            draw_crown(game, art, effects, c.id, &label, x, y);
        }
    }
}

/// Everyone else's ships (the bots), where they are relative to ours at
/// the screen centre `(cx, cy)`, with their name tags: your team yellow,
/// enemies blue. Cloaked enemies aren't drawn.
#[allow(clippy::too_many_arguments)]
fn draw_others(
    game: &Game,
    art: &Art,
    ships: &Texture2D,
    nightwasp: &Texture2D,
    effects: &[Texture2D],
    font: &ui::BitmapFont,
    (cx, cy): (f32, f32),
    names: options::Names,
    wasp: &wasp::Screen,
) {
    let me = game.player();
    let frame = art.ship_frame();
    let half = frame as f32 / 2.0;
    let size = frame as f32;
    let (vw, vh) = (view::world_w(), view::world_h());
    for p in &game.world.players {
        if p.id == me.id || p.left {
            continue;
        }
        // Around the view's centre (ours, or the watched player's).
        let view = game.view_ship();
        let (gx, gy) = if game.world.arena.sniper_1996
            && p.frequency != me.frequency
            && p.ship.status & sim::ship::flags::GHOST != 0
            && view.status & sim::ship::flags::XRADAR == 0
            && p.explosion_ticks == 0
        {
            p.ship.ghost_offset
        } else {
            (0, 0)
        };
        let x = cx + (p.ship.x - view.x) as f32 / 1000.0 + f32::from(gx);
        let y = cy + (p.ship.y - view.y) as f32 / 1000.0 + f32::from(gy);
        if x < -size || y < -size || x > vw + size || y > vh + size {
            continue;
        }
        if p.explosion_ticks > 0 {
            let sheet = art.effect(Effect::Explosion);
            let f = one_shot_frame(sheet, sim::player::EXPLOSION_TICKS, p.explosion_ticks);
            draw_effect(art, effects, Effect::Explosion, f, x, y);
        }
        if !combat::ship_drawn(game, p.id) {
            continue;
        }
        // Riders are drawn as turrets on their carrier.
        if p.attached_to.is_some() {
            continue;
        }
        let team = p.frequency == me.frequency;
        let (tex, index) = if p.kind == ShipKind::Nightwasp {
            (nightwasp, 0)
        } else {
            (ships, p.kind.index() as u32)
        };
        let (sx, sy, w, h) = art::ship_rect(frame, index, p.ship.direction());
        if !wasp.draw_ship(game, p.id, x, y) {
            draw_texture_ex(
                tex,
                (x - half).round(),
                (y - half).round(),
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(sx as f32, sy as f32, w as f32, h as f32)),
                    ..Default::default()
                },
            );
        }
        draw_turrets(game, art, effects, p.id, x, y);
        if p.flash_ticks > 0 {
            let sheet = art.effect(Effect::Flash);
            let f = one_shot_frame(sheet, sim::player::FLASH_TICKS, p.flash_ticks);
            draw_effect(art, effects, Effect::Flash, f, x, y);
        }
        if wasp.hides(p.id) {
            continue;
        }
        let name = game.player_name(p.id);
        if let Some(label) = names.tag(&name, p.ship.bounty, p.ship.flags) {
            let colour = if team {
                ui::TextColour::Yellow
            } else {
                ui::TextColour::Blue
            };
            font.draw(
                &label,
                (x + half - 4.0).round(),
                (y + half - 2.0).round(),
                colour,
            );
            let (tx, ty) = (x + half - 4.0, y + half - 2.0);
            draw_crown(game, art, effects, p.id, &label, tx, ty);
        }
        draw_turret_names(
            game,
            art,
            effects,
            font,
            p.id,
            x + half - 4.0,
            y + half - 2.0,
            names,
        );
        // `Misc:SeeEnergy`: the number ends half a tile left of the ship
        // (nullspace `PlayerManager`).
        if let Some((energy, part)) = game.energy_shown(p.id) {
            let text = energy.to_string();
            let colour = match part {
                0 => ui::TextColour::Red,
                1 => ui::TextColour::Yellow,
                _ => ui::TextColour::Blue,
            };
            font.draw(
                &text,
                (x - half - 2.0 - text.len() as f32 * ui::BitmapFont::W).round(),
                (y - ui::BitmapFont::H / 2.0).round(),
                colour,
            );
        }
    }
}

/// Energy number (top right) and energy bar (top centre), drawn as the
/// reference client draws them:
/// - the number in `engyfont.bm2` digits, right-aligned at the top-right
///   corner, in whole energy points;
/// - three bars 35% of the screen wide, centred: the settings' maximum
///   (gradient colour 5, 2 px tall, centre y 10), this ship's maximum
///   (colour 0, same place, as a share of the settings' maximum), and the
///   current energy (6 px tall, centre y 16) in gradient row 0 at half
///   energy or more, row 1 below half, row 2 below a quarter, its colour
///   cycling through the 14 columns every 140 ticks;
/// - the `hlthbar.bm2` frame on top, centred at the top.
fn draw_energy(game: &Game, art: &Art, effects: &[Texture2D]) {
    let ship = game.ship();
    let w = view::ui_w() as u32;

    // Number.
    let font = art.effect(Effect::EnergyFont);
    let (dw, _) = font.frame_size();
    let mut x = w as f32;
    let mut energy = ship.energy_points();
    loop {
        x -= dw as f32;
        let i = Effect::ALL
            .iter()
            .position(|e| *e == Effect::EnergyFont)
            .unwrap();
        draw_sub(&effects[i], x, 0.0, font.frame_rect(energy % 10));
        energy /= 10;
        if energy == 0 {
            break;
        }
    }

    // Bars.
    let gradient = &art.effect(Effect::Gradient).image;
    let colour = |index: u32| {
        let [r, g, b, a] = gradient.get(index % 14, (index / 14).min(7));
        Color::from_rgba(r, g, b, a)
    };
    let bar = |width: u32, height: u32, centre_y: u32, c: Color| {
        draw_rectangle(
            (w / 2 - width / 2) as f32,
            (centre_y - height / 2) as f32,
            width as f32,
            height as f32,
            c,
        );
    };
    let full = (w as f32 * 0.35) as u32;
    bar(full, 2, 10, colour(5));
    let config_max = game.settings().maximum_energy.max(1) as f32;
    let upgrade = (ship.max_energy / 1000) as f32 / config_max;
    let ship_full = (w as f32 * 0.35 * upgrade) as u32;
    bar(ship_full, 2, 10, colour(0));
    let percent = ship.energy as f32 / ship.max_energy.max(1) as f32;
    let row = if percent < 0.25 {
        2
    } else if percent < 0.5 {
        1
    } else {
        0
    };
    let column = animation_frame(game.tick, 14, 140);
    bar(
        (percent * ship_full as f32) as u32,
        6,
        16,
        colour(row * 14 + column),
    );
    let frame = art.effect(Effect::HealthBar);
    let (_, fh) = frame.frame_size();
    draw_effect(
        art,
        effects,
        Effect::HealthBar,
        0,
        (w / 2) as f32,
        (fh / 2) as f32,
    );
}

/// Load a built-in font with every letter already prepared at the sizes
/// it is drawn at. (macroquad grows a font's letter store when it fills up;
/// growing it in the middle of a frame made all text in that font vanish,
/// e.g. the HUD and ship names in some parts of the map.)
/// A game mode's announcement ("Frequency 0 Wins the Match!"): from the
/// Raptor Hangar gold character sheet, centred, 24 pixels under where Base
/// Duel's countdown digits end (owner, 2026-12-15).
fn draw_announcement(sheet: &raptor_sheet::RaptorSheet, t: &str) {
    let top = raptor_sheet::announcement_top(countdown_bottom()).round();
    sheet.draw(t, view::ui_w() / 2.0, top, raptor_sheet::SCALE);
}

/// Bottom of Base Duel's countdown digits (drawn at twice their size,
/// ending 35% of the way down).
fn countdown_bottom() -> f32 {
    view::ui_h() * 0.35
}

fn ttf_font(bytes: &[u8], sizes: &[u16]) -> Font {
    let font = load_ttf_font_from_bytes(bytes).expect("built-in font is valid");
    let letters: Vec<char> = (' '..='~').collect();
    for &size in sizes {
        font.populate_font_cache(&letters, size);
    }
    font
}

/// Carrying flags: the spinning `dropflag.bm2` flag at the top right,
/// centred on y 117, with the seconds left before our flags drop in dark
/// red, right-aligned against it (nullspace `RenderTimedIndicator`; the
/// owner's Continuum screenshot, 2026-12-09).
fn draw_flag_timer(game: &Game, art: &Art, effects: &[Texture2D], font: &ui::BitmapFont) {
    if let Some(t) = game.flag_timer_text() {
        let (what, colour) = (Effect::DropFlag, ui::TextColour::Crimson);
        draw_indicator(game, art, effects, font, what, 117.0, &t, colour);
    }
}

/// Our crown's time: the crown of `kingex.bm2`, centred on y 149, and the
/// seconds in yellow. Continuum's fifth timer: they stand 16 pixels apart.
fn draw_crown_timer(game: &Game, art: &Art, effects: &[Texture2D], font: &ui::BitmapFont) {
    if let Some(t) = game.crown_timer_text() {
        let (what, colour) = (Effect::KingTimer, ui::TextColour::Yellow);
        draw_indicator(game, art, effects, font, what, 149.0, &t, colour);
    }
}

/// A turning picture at the right edge, centred on `middle`, with a time to
/// its left.
#[allow(clippy::too_many_arguments)]
fn draw_indicator(
    game: &Game,
    art: &Art,
    effects: &[Texture2D],
    font: &ui::BitmapFont,
    what: Effect,
    middle: f32,
    t: &str,
    colour: ui::TextColour,
) {
    let sheet = art.effect(what);
    let (fw, fh) = sheet.frame_size();
    let frame = art::animation_frame(game.tick, 10, 100);
    let x = view::ui_w() - fw as f32;
    let y = (middle - fh as f32 / 2.0).floor();
    let i = Effect::ALL.iter().position(|e| *e == what).unwrap();
    draw_sub(&effects[i], x, y, sheet.frame_rect(frame));
    font.draw(t, x - t.len() as f32 * ui::BitmapFont::W, y + 4.0, colour);
}

fn text(font: &Font, s: &str, x: f32, y: f32, size: u16, color: Color) {
    draw_text_ex(
        s,
        x,
        y,
        TextParams {
            font: Some(font),
            font_size: size,
            color,
            ..Default::default()
        },
    );
}

fn draw_hud(game: &Game, art: &Art, font: &Font) {
    let ship = game.ship();
    let (px, py) = ship.pixel_pos();
    let speed = game.speed();
    let limit = if ship.afterburner {
        game.settings().maximum_speed
    } else {
        ship.speed
    };
    text(
        font,
        &format!("{:?}", game.kind()),
        16.0,
        28.0,
        22,
        MENU_TEXT,
    );
    text(
        font,
        &format!(
            "Speed {speed} / {limit}     Tile ({}, {})     Facing {}",
            px / 16,
            py / 16,
            ship.direction()
        ),
        16.0,
        52.0,
        16,
        LIGHTGRAY,
    );
    let mut status = format!(
        "Energy {} / {}   Recharge {}",
        ship.energy_points(),
        ship.max_energy / 1000,
        ship.recharge
    );
    if ship.flags > 0 {
        status.push_str(&format!("   FLAGS {}", ship.flags));
        if ship.flag_timer > 0 {
            status.push_str(&format!(" (drop in {} s)", ship.flag_timer.div_ceil(100)));
        }
    }
    for (on, label) in [
        (ship.afterburner, "AFTERBURNER"),
        (ship.safe, "SAFE ZONE"),
        (ship.shutdown_ticks > 0, "ENGINES OFF"),
        (game.player().is_dead(), "DESTROYED"),
    ] {
        if on {
            status.push_str("   ");
            status.push_str(label);
        }
    }
    text(font, &status, 16.0, 118.0, 14, GRAY);
    let describe = |s: &Source| match s {
        Source::StandIn => "stand-in pictures".to_owned(),
        Source::BuiltIn => "original (built in)".to_owned(),
        Source::MapTileset => "map's own tileset".to_owned(),
        Source::File(p) => format!("original ({})", p.display()),
    };
    text(
        font,
        &format!(
            "Tiles: {}     Ships: {}",
            describe(&art.tiles_source),
            describe(&art.ships_source)
        ),
        16.0,
        74.0,
        14,
        GRAY,
    );
    text(
        font,
        "Arrows fly  Shift afterburner  Ctrl guns  Tab bombs  Esc menus  Alt map  Test: ?prize all  ?players 20  ?kill",
        16.0,
        96.0,
        14,
        GRAY,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_editing_is_allowed_in_the_hangar_or_while_spectating() {
        let layout =
            hangar::layout::parse(include_str!("../../../assets/hangar/layout.txt")).unwrap();
        let hangar = Screen::Hangar(Box::new(hangar::Hangar::for_test(
            layout,
            ShipKind::Warbird,
            false,
        )));
        assert!(hangar.can_set_banner(false));
        assert!(Screen::Playing.can_set_banner(true));
        assert!(!Screen::Playing.can_set_banner(false));
        let joining = Screen::Joining(join::Join::local(ShipKind::Warbird, 0), None);
        assert!(!joining.can_set_banner(true));
    }

    #[test]
    fn arena_and_go_use_local_zones() {
        let lib = library::Library::builtin();
        let zones = zone_entries(&zone_crates(&lib));
        assert_eq!(
            zone_list_text(&zones),
            "Local Zones: Local test zone (SVS), Trench Wars test zone, King of the Hill, Killer Wasp, \
             Team versus test zone, Sniper 1996"
        );
        assert_eq!(find_zone(&zones, "trench"), Some(1));
        assert_eq!(find_zone(&zones, "SVS"), Some(0));
        assert_eq!(find_zone(&zones, "king"), Some(2));
        assert_eq!(find_zone(&zones, "wasp"), Some(3));
        assert_eq!(find_zone(&zones, "versus"), Some(4));
        assert_eq!(find_zone(&zones, "sniper"), Some(5));
        assert_eq!(find_zone(&zones, "nowhere"), None);
    }

    fn zone_lib() -> library::Library {
        use zonecrate::{write_zone, ArenaSource, ZoneArena};
        let mut lib = library::Library::builtin();
        let arenas = [
            ZoneArena {
                name: "SVS".into(),
                source: ArenaSource::Builtin("svs".into()),
                copy_of: None,
            },
            ZoneArena {
                name: "Mine".into(),
                source: ArenaSource::Pack(arena_builder::pack::sample_bytes("Mine")),
                copy_of: None,
            },
        ];
        lib.zone_files
            .insert("aaa".into(), write_zone("All mine", &arenas));
        lib
    }

    fn plain_game(lib: &library::Library) -> Game {
        new_game(&zone_crates(lib), 0, 0, lib, ShipKind::Warbird, None)
    }

    #[test]
    fn only_built_in_zones_greet() {
        let lib = zone_lib();
        let zones = zone_crates(&lib);
        assert_eq!(welcome_for(&zones, 0), Some(WELCOME));
        assert_eq!(welcome_for(&zones, 1), Some(WELCOME));
        assert_eq!(welcome_for(&zones, 2), Some(WELCOME));
        assert_eq!(welcome_for(&zones, 3), Some(WELCOME));
        assert_eq!(welcome_for(&zones, 4), Some(WELCOME));
        assert_eq!(welcome_for(&zones, 5), None, "a zone the player made");
        assert_eq!(welcome_for(&zones, 9), None);
        assert_eq!(
            WELCOME,
            "Welcome to Subspace: Eternal! Press Esc for the menus; type to chat."
        );
    }

    #[test]
    fn removed_zones_leave_the_list() {
        let mut lib = zone_lib();
        lib.removed.insert("aaa".into());
        let names: Vec<String> = zone_crates(&lib).into_iter().map(|(f, _)| f).collect();
        assert_eq!(
            names,
            [
                "svs",
                "trench",
                "king",
                "killer-wasp",
                "versus",
                "sniper-1996"
            ]
        );
        let entries = zone_entries(&zone_crates(&zone_lib()));
        assert_eq!(
            entries.iter().map(|e| e.removable).collect::<Vec<_>>(),
            [false, false, false, false, false, true, true],
            "the original built-in zones always stay; Sniper is removable"
        );
    }

    #[test]
    fn the_zone_list_holds_zones_of_several_arenas() {
        let lib = zone_lib();
        let zones = zone_crates(&lib);
        let names: Vec<&str> = zones.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(
            names,
            [
                "svs",
                "trench",
                "king",
                "killer-wasp",
                "versus",
                "aaa",
                "sniper-1996"
            ]
        );
        let c = zones[5].1.as_ref().unwrap();
        assert_eq!(c.arenas.len(), 2);
        let g = new_game(&zones, 5, 1, &lib, ShipKind::Warbird, None);
        assert_eq!(g.zone_arenas.as_ref().unwrap().current, 1);
    }

    #[test]
    fn export_highlights_the_new_zone() {
        let lib = zone_lib();
        let zones = zone_crates(&lib);
        let mut bar = ui::BarState::new(ui::BarMode::Game);
        bar.zones = zone_entries(&zones);
        show_new_zone(&mut bar, &zones, "aaa");
        assert_eq!(bar.open, Some(ui::Menu::Zones));
        assert!(bar.zones_open);
        assert_eq!(
            bar.zone_line, 6,
            "the group line, SVS, Trench Wars, King of the Hill, Killer Wasp, Team versus, then it"
        );
        assert!(bar.visible_zone_rows().contains(&6));
    }

    #[test]
    fn the_zone_we_are_in_is_found_again_after_a_reload() {
        let lib = zone_lib();
        let zones = zone_crates(&lib);
        let g = new_game(&zones, 5, 1, &lib, ShipKind::Warbird, None);
        let mut lib2 = zone_lib();
        lib2.zone_files
            .insert("aa0".into(), lib2.zone_files["aaa"].clone());
        let reloaded = zone_crates(&lib2);
        assert_eq!(reloaded[5].0, "aa0", "a new zone sorts in before ours");
        assert_eq!(zone_index_of(&reloaded, &g, 5), 6);
        let plain = new_game(&zones, 1, 0, &lib, ShipKind::Warbird, None);
        assert_eq!(zone_index_of(&reloaded, &plain, 0), 1, "Trench Wars");
    }

    #[test]
    fn arena_list_and_go_in_a_zone_of_arenas() {
        let lib = zone_lib();
        let zones = zone_crates(&lib);
        let entries = zone_entries(&zones);
        let g = new_game(&zones, 5, 0, &lib, ShipKind::Warbird, None);
        let n = g.world.players.len();
        assert_eq!(arena_list_text(&g), format!("Arenas: svs ({n}), mine (0)"));
        assert_eq!(go_target(&g, &entries, "mine"), Some(GoTo::Arena(1)));
        assert_eq!(go_target(&g, &entries, "trench"), Some(GoTo::Zone(1)));
        assert_eq!(go_target(&g, &entries, "nowhere"), None);
        // ?go alone: back to the main arena (owner, 2026-12-09).
        assert_eq!(go_target(&g, &entries, ""), Some(GoTo::Arena(0)));
        assert_eq!(
            go_target(&plain_game(&lib), &entries, ""),
            None,
            "lists zones"
        );
        let plain = new_game(&zones, 0, 0, &lib, ShipKind::Warbird, None);
        assert_eq!(
            go_target(&plain, &entries, "mine"),
            Some(GoTo::Zone(5)),
            "no arenas here: the zone \"All mine\""
        );
    }

    #[test]
    fn open_doors_are_not_drawn() {
        let mut map = TileMap::empty();
        map.set(10, 10, 163); // door type 1
        map.doors_closed = 0xFF;
        assert_eq!(tile_to_draw(&map, 10, 10, TileLayer::UnderShips), Some(163));
        map.doors_closed = !0b10; // type 1 open
        assert_eq!(tile_to_draw(&map, 10, 10, TileLayer::UnderShips), None);
    }

    #[test]
    fn roster_lists_bots_by_name_and_skips_left() {
        let mut g = Game::new(TileMap::empty());
        g.bots.lineup.load(&bots::set::builtin_sets()[1]);
        g.bots.lineup.add_set(&bots::set::builtin_sets()[2]);
        g.bots.lineup.deploy_all = true;
        g.bots.lineup.dispersal.bring_in = bots::lineup::BringIn::AllAtOnce;
        g.run_tick(sim::ship::Input::NONE);
        g.bots.lineup.bots[1].held = true; // Turret 1 recalled
        g.run_tick(sim::ship::Input::NONE);
        let names: Vec<String> = roster(&g).into_iter().map(|p| p.name).collect();
        assert_eq!(
            names,
            ["You", "Duelist", "Turret 2", "Turret 3", "Turret 4"]
        );
    }
}
