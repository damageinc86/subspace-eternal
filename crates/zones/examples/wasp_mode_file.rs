//! Writes the built-in zone's game mode, `assets/modes/killer-wasp.mode`, for
//! the map as it is now: run it again whenever the map changes.
//! cargo run -p zones --example wasp_mode_file

use modes::wasp::rules::{mode_text, WaspRules};

fn main() {
    let map = std::fs::read("assets/maps/killer-wasp.lvl").expect("run it in the project's folder");
    let rules = WaspRules {
        map: "killer-wasp.lvl".into(),
        map_size: map.len() as u64,
        map_check: modes::baseduel::crc32(&map),
        map_folder: Some("Built-in".into()),
        settings_folder: Some("Built-in".into()),
        settings_file: Some("killer-wasp.conf".into()),
        ..WaspRules::default()
    };
    let text = mode_text("Killer Wasp", &rules).replace(
        "; A Killer Wasp mode built by the Game mode builder for one map.",
        "; The built-in zone's Killer Wasp (scripts: the example wasp_mode_file writes this).",
    );
    std::fs::write("assets/modes/killer-wasp.mode", text).expect("written");
}
