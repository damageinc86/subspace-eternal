//! The 1024 x 1024 tile map.

/// Map width and height in tiles.
pub const MAP_TILES: i64 = 1024;

/// Whether a tile id blocks ships.
///
/// Follows the classic tile numbering, as in the integer reference client
/// `nullspace-rs`: 0 empty; 1-161 regular tiles; 162-169 doors (solid
/// here; [`TileMap::is_solid`] follows the doors' state); 170 flag; 171 safe zone; 172 goal;
/// 173-175 fly-over; 176-190 fly-under; 191 invisible; 192-240 special
/// solid tiles (216/218 small asteroids, 217 large asteroid, 219 space
/// station) except 220 (wormhole centre); 241 wormhole ring (stops weapons,
/// not ships); 243-251 solid (250 = brick, team rules come later).
pub fn tile_is_solid(id: u8) -> bool {
    match id {
        0 => false,
        1..=169 => true,
        220 => false,
        192..=240 => true,
        243..=251 => true,
        _ => false,
    }
}

/// Tile id of a large asteroid (2 x 2 tiles).
pub const TILE_LARGE_ASTEROID: u8 = 217;
/// Tile id of a space station (6 x 6 tiles).
pub const TILE_SPACE_STATION: u8 = 219;
/// Tile id of a wormhole (5 x 5 tiles; only the centre tile keeps this id).
pub const TILE_WORMHOLE: u8 = 220;
/// Tile filling the wormhole's outer ring: stops weapons, not ships.
pub const TILE_WEAPON_KILLER: u8 = 241;

/// Width and height in tiles of an object placed by one map record.
pub fn object_size(id: u8) -> i64 {
    match id {
        TILE_LARGE_ASTEROID => 2,
        TILE_SPACE_STATION => 6,
        TILE_WORMHOLE => 5,
        _ => 1,
    }
}

/// One tile record from the map file, before big objects are expanded.
/// Kept so the client can draw multi-tile objects as a single picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapObject {
    pub x: i64,
    pub y: i64,
    pub id: u8,
}

/// Why a `.lvl` file could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LvlError {
    /// The file ends in the middle of the tileset or a tile record.
    Truncated,
}

/// A brick dropped by a player: a wall for every other team, for
/// `Brick:BrickTime` ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Brick {
    pub x: i64,
    pub y: i64,
    pub frequency: u16,
    pub remaining_ticks: u32,
}

/// Tile id of the safe zone.
pub const TILE_SAFE: u8 = 171;
/// Tile id that stops weapons but not ships (see [`TILE_WEAPON_KILLER`]).
pub const TILE_WEAPON_SOLID: u8 = 191;
/// Tile id that stops thors too.
pub const TILE_THOR_KILLER: u8 = 242;

/// A full-size map. Coordinates outside the map count as solid walls.
#[derive(Clone, PartialEq, Eq)]
pub struct TileMap {
    tiles: std::sync::Arc<Vec<u8>>,
    /// Records for multi-tile objects (asteroids, stations, wormholes), as
    /// placed in the file (top-left corner).
    pub objects: Vec<MapObject>,
    /// Bricks currently standing.
    pub bricks: Vec<Brick>,
    /// Closed doors: bit n = door tile 162 + n closed (all closed until the
    /// first door change, `crate::doors`).
    pub doors_closed: u8,
    /// Original May 1996 LOCAL.LVL uses tile 152 as a safe tile.
    pub sniper_safe_tiles: bool,
    /// The map's extended data (regions, map editor chunks), if any.
    pub elvl: std::sync::Arc<crate::elvl::Elvl>,
}

impl core::fmt::Debug for TileMap {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "TileMap({} tiles)", self.tile_count())
    }
}

impl Default for TileMap {
    fn default() -> Self {
        Self::empty()
    }
}

impl TileMap {
    /// Cheap identity check for unchanged static tiles in world snapshots.
    pub fn shares_tiles(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.tiles, &other.tiles)
    }

    /// The map as `.lvl` tile records (no tileset picture): what
    /// [`TileMap::from_lvl`] reads back into the same map.
    pub fn to_lvl(&self) -> Vec<u8> {
        let n = MAP_TILES as usize;
        let mut covered = vec![false; n * n];
        for o in &self.objects {
            let size = object_size(o.id);
            for y in o.y..(o.y + size).min(MAP_TILES) {
                for x in o.x..(o.x + size).min(MAP_TILES) {
                    covered[y as usize * n + x as usize] = true;
                }
            }
        }
        let record = |x: i64, y: i64, id: u8| {
            ((x as u32 & 0xFFF) | ((y as u32 & 0xFFF) << 12) | ((id as u32) << 24)).to_le_bytes()
        };
        let mut out = Vec::new();
        for y in 0..MAP_TILES {
            for x in 0..MAP_TILES {
                let id = self.get(x, y);
                if id != 0 && !covered[y as usize * n + x as usize] {
                    out.extend_from_slice(&record(x, y, id));
                }
            }
        }
        for o in &self.objects {
            out.extend_from_slice(&record(o.x, o.y, o.id));
        }
        out
    }

    /// A map with no tiles at all.
    pub fn empty() -> Self {
        Self {
            tiles: std::sync::Arc::new(vec![0; (MAP_TILES * MAP_TILES) as usize]),
            objects: Vec::new(),
            bricks: Vec::new(),
            doors_closed: 0xFF,
            sniper_safe_tiles: false,
            elvl: Default::default(),
        }
    }

    /// The map's regions (none for a map without eLVL data).
    pub fn regions(&self) -> &[crate::elvl::Region] {
        &self.elvl.regions
    }

    /// Load the tiles of a `.lvl` map file.
    ///
    /// Format: an optional embedded tileset bitmap (starts with `BM`; its
    /// length is the little-endian `u32` at byte 2, and any eLVL extra data
    /// lives inside it), followed by 4-byte little-endian tile records:
    /// bits 0-11 x, bits 12-23 y, bits 24-31 tile id. Like the reference
    /// client, a large asteroid, space station or wormhole fills its whole
    /// square (a wormhole's ring gets [`TILE_WEAPON_KILLER`], its centre
    /// keeps the wormhole id), and leftover bytes at the end are ignored.
    /// The eLVL data inside the bitmap is kept in [`TileMap::elvl`] (its
    /// `TILE` chunks join the tiles); the tileset is skipped (the client
    /// reads it).
    pub fn from_lvl(bytes: &[u8]) -> Result<Self, LvlError> {
        let mut offset = 0;
        if bytes.starts_with(b"BM") {
            let len = bytes.get(2..6).ok_or(LvlError::Truncated)?;
            offset = u32::from_le_bytes([len[0], len[1], len[2], len[3]]) as usize;
            if offset > bytes.len() {
                return Err(LvlError::Truncated);
            }
        }
        let mut map = Self::empty();
        // Recognize the archived LOCAL.LVL record stream, whether raw or
        // preceded by a tileset. Never infer legacy tile semantics from
        // the arena rules alone: other Continuum maps can use tile 152 as a wall.
        let records = &bytes[offset..];
        map.sniper_safe_tiles = records.len() == 121848
            && records.iter().fold(2166136261u32, |h, b| {
                (h ^ u32::from(*b)).wrapping_mul(16777619)
            }) == 0x0b4f3b41;
        let elvl = crate::elvl::Elvl::parse(bytes);
        // Tiles kept in eLVL `TILE` chunks first, then the map's own.
        for rec in elvl.tiles.as_chunks::<4>().0 {
            map.place_record(u32::from_le_bytes(*rec));
        }
        for rec in bytes[offset..].as_chunks::<4>().0 {
            map.place_record(u32::from_le_bytes(*rec));
        }
        map.elvl = std::sync::Arc::new(elvl);
        Ok(map)
    }

    /// Place one 4-byte tile record (bits 0-11 x, 12-23 y, 24-31 id),
    /// filling a big object's whole square.
    fn place_record(&mut self, v: u32) {
        let x = (v & 0xFFF) as i64;
        let y = ((v >> 12) & 0xFFF) as i64;
        let id = (v >> 24) as u8;
        let size = object_size(id);
        if size == 1 {
            self.set(x, y, id);
            return;
        }
        self.objects.push(MapObject { x, y, id });
        let fill = if id == TILE_WORMHOLE {
            TILE_WEAPON_KILLER
        } else {
            id
        };
        for dy in 0..size {
            for dx in 0..size {
                self.set(x + dx, y + dy, fill);
            }
        }
        if id == TILE_WORMHOLE {
            self.set(x + 2, y + 2, TILE_WORMHOLE);
        }
    }

    /// Number of non-empty tiles.
    pub fn tile_count(&self) -> usize {
        self.tiles.iter().filter(|&&t| t != 0).count()
    }

    fn index(x: i64, y: i64) -> Option<usize> {
        if (0..MAP_TILES).contains(&x) && (0..MAP_TILES).contains(&y) {
            Some((y * MAP_TILES + x) as usize)
        } else {
            None
        }
    }

    /// Tile id at `(x, y)` in tile coordinates (0 outside the map).
    pub fn get(&self, x: i64, y: i64) -> u8 {
        Self::index(x, y).map_or(0, |i| self.tiles[i])
    }

    /// Set the tile at `(x, y)`. Out-of-range coordinates are ignored.
    pub fn set(&mut self, x: i64, y: i64, id: u8) {
        if let Some(i) = Self::index(x, y) {
            std::sync::Arc::make_mut(&mut self.tiles)[i] = id;
        }
    }

    /// Logical safe zone, without changing the tile's original artwork.
    pub fn is_safe_tile(&self, id: u8) -> bool {
        id == TILE_SAFE || (self.sniper_safe_tiles && id == 152)
    }

    /// Whether the tile blocks ships. Outside the map is always solid.
    pub fn is_solid(&self, x: i64, y: i64) -> bool {
        match Self::index(x, y) {
            Some(i) => match self.tiles[i] {
                id if self.is_safe_tile(id) => false,
                id @ 162..=169 => self.doors_closed >> (id - 162) & 1 != 0,
                id => tile_is_solid(id),
            },
            None => true,
        }
    }

    /// Whether the tile blocks a ship or weapon of team `frequency`: walls,
    /// plus bricks dropped by other teams.
    pub fn is_solid_for(&self, x: i64, y: i64, frequency: u16) -> bool {
        self.is_solid(x, y)
            || self
                .bricks
                .iter()
                .any(|b| b.x == x && b.y == y && b.frequency != frequency)
    }

    /// The brick at a tile, if any.
    pub fn brick_at(&self, x: i64, y: i64) -> Option<&Brick> {
        self.bricks.iter().find(|b| b.x == x && b.y == y)
    }

    /// Count down brick lifetimes; expired bricks disappear.
    pub fn tick_bricks(&mut self) {
        for b in &mut self.bricks {
            b.remaining_ticks = b.remaining_ticks.saturating_sub(1);
        }
        self.bricks.retain(|b| b.remaining_ticks > 0);
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn to_lvl_round_trips() {
        let mut m = TileMap::empty();
        m.set(0, 0, 1);
        m.set(1023, 1023, 162);
        m.set(10, 500, 171);
        // A large asteroid written once, its 2x2 square filled on reading.
        let mut bytes = m.to_lvl();
        let rec = 300u32 | (400u32 << 12) | ((TILE_LARGE_ASTEROID as u32) << 24);
        bytes.extend_from_slice(&rec.to_le_bytes());
        let with_object = TileMap::from_lvl(&bytes).unwrap();
        assert_eq!(TileMap::from_lvl(&m.to_lvl()).unwrap(), m);
        assert_eq!(
            TileMap::from_lvl(&with_object.to_lvl()).unwrap(),
            with_object
        );
        assert_eq!(
            with_object.to_lvl().len(),
            4 * 4,
            "3 tiles + 1 object record"
        );
    }

    use super::*;

    #[test]
    fn solidity_table() {
        assert!(!tile_is_solid(0));
        assert!(tile_is_solid(1));
        assert!(tile_is_solid(161));
        assert!(tile_is_solid(165)); // door, closed for now
        assert!(!tile_is_solid(170)); // flag
        assert!(!tile_is_solid(171)); // safe zone
        assert!(!tile_is_solid(173)); // fly-over
        assert!(!tile_is_solid(180)); // fly-under
        assert!(tile_is_solid(200));
        assert!(!tile_is_solid(220));
        assert!(!tile_is_solid(241)); // wormhole ring
        assert!(!tile_is_solid(242));
        assert!(tile_is_solid(243));
        assert!(tile_is_solid(250)); // brick
        assert!(!tile_is_solid(252));
    }

    #[test]
    fn loads_the_svs_map() {
        let map = TileMap::from_lvl(include_bytes!("../../../testdata/svs/svs.lvl")).unwrap();
        assert_eq!(map.get(0, 0), 18); // first record in the file
                                       // The space station at (333, 317) fills 6 x 6 tiles, all solid.
        for d in 0..36 {
            assert_eq!(map.get(333 + d % 6, 317 + d / 6), 219);
        }
        // The wormhole at (678, 256): ring of 241, centre 220, none solid.
        assert_eq!(map.get(678, 256), 241);
        assert_eq!(map.get(680, 258), 220);
        assert!(!map.is_solid(680, 258) && !map.is_solid(678, 256));
        // 30 903 records; 23 large asteroids add 3 tiles each, the station
        // 35 and the wormhole 24.
        assert_eq!(map.tile_count(), 30_903 + 23 * 3 + 35 + 24);
        assert_eq!(map.objects.len(), 23 + 1 + 1);
    }

    #[test]
    fn lvl_with_tileset_and_bad_lengths() {
        // A fake 10-byte "bitmap" followed by one record: tile 5 at (3, 4).
        let mut bytes = b"BM".to_vec();
        bytes.extend_from_slice(&10u32.to_le_bytes());
        bytes.extend_from_slice(&[0; 4]);
        bytes.extend_from_slice(&(3u32 | (4 << 12) | (5 << 24)).to_le_bytes());
        let map = TileMap::from_lvl(&bytes).unwrap();
        assert_eq!((map.get(3, 4), map.tile_count()), (5, 1));
        // A cut-off last record is ignored, like the reference client.
        assert_eq!(TileMap::from_lvl(&bytes[..13]).unwrap().tile_count(), 0);
        assert_eq!(TileMap::from_lvl(b"BM\xff\xff"), Err(LvlError::Truncated));
    }

    #[test]
    fn sniper_safe_tile_does_not_change_continuum_maps() {
        let mut map = TileMap::empty();
        map.set(10, 10, 152);
        assert!(map.is_solid(10, 10));
        assert!(!map.is_safe_tile(152));
        map.sniper_safe_tiles = true;
        assert!(!map.is_solid(10, 10));
        assert!(map.is_safe_tile(152));
        assert_eq!(map.get(10, 10), 152);
    }

    #[test]
    fn outside_map_is_solid() {
        let m = TileMap::empty();
        assert!(!m.is_solid(0, 0));
        assert!(!m.is_solid(1023, 1023));
        assert!(m.is_solid(-1, 5));
        assert!(m.is_solid(5, 1024));
    }
}

#[cfg(test)]
mod elvl_tests {
    use super::*;

    #[test]
    fn bdeg_map_keeps_its_regions_and_tiles() {
        let m = TileMap::from_lvl(include_bytes!("../../../testdata/bdeg/bdeg.lvl")).unwrap();
        assert_eq!(m.regions().len(), 98);
        assert_eq!(m.get(128, 42), TILE_SAFE);
    }

    #[test]
    fn tile_chunk_tiles_join_the_map() {
        let rec = (5u32 | (6 << 12) | (1 << 24)).to_le_bytes().to_vec();
        let bytes = crate::elvl::lvl_with_chunks(&[(b"TILE", rec)], &[]);
        let m = TileMap::from_lvl(&bytes).unwrap();
        assert_eq!(m.get(5, 6), 1);
        assert_eq!(m.tile_count(), 1);
    }

    #[test]
    fn maps_without_regions_have_the_same_tiles() {
        for bytes in [
            &include_bytes!("../../../assets/maps/svs.lvl")[..],
            &include_bytes!("../../../assets/maps/trench.lvl")[..],
        ] {
            let m = TileMap::from_lvl(bytes).unwrap();
            assert!(m.regions().is_empty());
            let mut plain = m.clone();
            plain.elvl = Default::default();
            assert_eq!(m.to_lvl(), plain.to_lvl());
        }
        assert!(TileMap::empty().regions().is_empty());
    }
}
