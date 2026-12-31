//! A zone as a server runs it and as players join it: for LAN beacons in
//! the game, and for public zones.

pub mod files;
pub mod host;
pub mod orders;
pub mod recorder;
#[cfg(any(test, feature = "testing"))]
pub mod testzone;
pub mod wire;
pub mod zone;

/// Zones that need no download: (key, name).
pub const BUILT_IN: [(&str, &str); 5] = [
    ("svs", "SVS"),
    ("trench", "Trench Wars"),
    ("king", "King of the Hill"),
    ("killer-wasp", "Killer Wasp"),
    ("versus", "Team versus"),
];
