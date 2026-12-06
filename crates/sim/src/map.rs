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

/// Optional per-cell native collision, independent of the legacy tile ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeCollision(pub [u16; 16]);

impl NativeCollision {
    pub const PASSABLE: Self = Self([0; 16]);
    pub const SOLID: Self = Self([u16::MAX; 16]);

    pub fn any(self) -> bool {
        self.0.iter().any(|&row| row != 0)
    }

    pub fn pixel(self, x: usize, y: usize) -> bool {
        x < 16 && y < 16 && self.0[y] & (1 << x) != 0
    }

    /// Union independent collision contributions from multiple native layers.
    pub fn union(self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] | other.0[i]))
    }
}

/// A full-size map. Coordinates outside the map count as solid walls.
/// Authored native spawn, using a specific frequency or any frequency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeSpawn {
    pub id: u32,
    pub x: u16,
    pub y: u16,
    pub frequency: Option<u16>,
}

/// Named native region, available to mode and bot logic. Bounds are inclusive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeSector {
    pub id: u32,
    pub min: (u16, u16),
    pub max: (u16, u16),
    pub name: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct TileMap {
    native_sectors: Vec<NativeSector>,
    native_spawns: Vec<NativeSpawn>,
    tiles: Vec<u8>,
    native_edge: i64,
    native_collision: std::collections::BTreeMap<usize, NativeCollision>,
    /// Records for multi-tile objects (asteroids, stations, wormholes), as
    /// placed in the file (top-left corner).
    pub objects: Vec<MapObject>,
    /// Bricks currently standing.
    pub bricks: Vec<Brick>,
    /// Closed doors: bit n = door tile 162 + n closed (all closed until the
    /// first door change, `crate::doors`).
    pub doors_closed: u8,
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
    /// A map with no tiles at all.
    pub fn empty() -> Self {
        Self {
            tiles: vec![0; (MAP_TILES * MAP_TILES) as usize],
            native_edge: MAP_TILES,
            native_spawns: Vec::new(),
            native_sectors: Vec::new(),
            native_collision: std::collections::BTreeMap::new(),
            objects: Vec::new(),
            bricks: Vec::new(),
            doors_closed: 0xFF,
        }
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
    /// The tileset and eLVL data are skipped here (the client reads them).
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
        for rec in bytes[offset..].as_chunks::<4>().0 {
            let v = u32::from_le_bytes(*rec);
            let x = (v & 0xFFF) as i64;
            let y = ((v >> 12) & 0xFFF) as i64;
            let id = (v >> 24) as u8;
            let size = object_size(id);
            if size == 1 {
                map.set(x, y, id);
                continue;
            }
            map.objects.push(MapObject { x, y, id });
            let fill = if id == TILE_WORMHOLE {
                TILE_WEAPON_KILLER
            } else {
                id
            };
            for dy in 0..size {
                for dx in 0..size {
                    map.set(x + dx, y + dy, fill);
                }
            }
            if id == TILE_WORMHOLE {
                map.set(x + 2, y + 2, TILE_WORMHOLE);
            }
        }
        Ok(map)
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
            self.tiles[i] = id;
        }
    }

    /// Limit a native arena to its local 512 or 1024 tile coordinates.
    /// This is not used when loading ordinary LVL maps.
    pub fn set_native_sectors(
        &mut self,
        mut sectors: Vec<NativeSector>,
    ) -> Result<(), &'static str> {
        sectors.sort_by_key(|s| s.id);
        if sectors.iter().any(|s| {
            s.id == 0
                || s.min.0 > s.max.0
                || s.min.1 > s.max.1
                || i64::from(s.max.0) >= self.native_edge
                || i64::from(s.max.1) >= self.native_edge
                || s.name.is_empty()
                || s.name.len() > 255
        }) || sectors.windows(2).any(|w| w[0].id == w[1].id)
        {
            return Err("Invalid native sector");
        }
        self.native_sectors = sectors;
        Ok(())
    }

    /// Resolve the most specific named sector, then lowest stable ID.
    pub fn native_sector_at(&self, x: i64, y: i64) -> Option<&NativeSector> {
        self.native_sectors
            .iter()
            .filter(|s| {
                (i64::from(s.min.0)..=i64::from(s.max.0)).contains(&x)
                    && (i64::from(s.min.1)..=i64::from(s.max.1)).contains(&y)
            })
            .min_by_key(|s| {
                (
                    u32::from(s.max.0 - s.min.0 + 1) * u32::from(s.max.1 - s.min.1 + 1),
                    s.id,
                )
            })
    }

    pub fn native_spawns(&self) -> &[NativeSpawn] {
        &self.native_spawns
    }

    pub fn set_native_spawns(&mut self, mut spawns: Vec<NativeSpawn>) -> Result<(), &'static str> {
        spawns.sort_by_key(|s| s.id);
        if spawns.iter().any(|s| {
            s.id == 0 || i64::from(s.x) >= self.native_edge || i64::from(s.y) >= self.native_edge
        }) || spawns.windows(2).any(|w| w[0].id == w[1].id)
        {
            return Err("Invalid native spawn marker");
        }
        self.native_spawns = spawns;
        Ok(())
    }

    pub fn set_native_edge(&mut self, edge: i64) -> Result<(), &'static str> {
        if !matches!(edge, 512 | 1024) {
            return Err("Unsupported native arena size");
        }
        self.native_edge = edge;
        Ok(())
    }

    pub fn set_native_collision(
        &mut self,
        x: i64,
        y: i64,
        mask: NativeCollision,
    ) -> Result<(), &'static str> {
        if !(0..self.native_edge).contains(&x) || !(0..self.native_edge).contains(&y) {
            return Err("Native collision outside arena");
        }
        let i = Self::index(x, y).ok_or("Native collision outside map")?;
        self.native_collision.insert(i, mask);
        Ok(())
    }

    /// Add a solid native contribution without discarding an existing
    /// explicit passable override or freezing dynamic legacy objects.
    pub fn add_native_collision(
        &mut self,
        x: i64,
        y: i64,
        mask: NativeCollision,
    ) -> Result<(), &'static str> {
        if !(0..self.native_edge).contains(&x) || !(0..self.native_edge).contains(&y) {
            return Err("Native collision outside arena");
        }
        let i = Self::index(x, y).ok_or("Native collision outside map")?;
        if matches!(self.tiles[i], 162..=169 | 191..=255) {
            return Err("Native collision overlaps a legacy door or special tile");
        }
        let base = self.native_collision.get(&i).copied().unwrap_or_else(|| {
            if tile_is_solid(self.tiles[i]) {
                NativeCollision::SOLID
            } else {
                NativeCollision::PASSABLE
            }
        });
        self.native_collision.insert(i, base.union(mask));
        Ok(())
    }

    /// Playable arena edge in tiles; legacy arenas retain 1024.
    pub fn edge(&self) -> i64 {
        self.native_edge
    }

    pub fn has_native_collision(&self) -> bool {
        !self.native_collision.is_empty() || self.native_edge != MAP_TILES
    }

    /// Exact integer pixel query for native collision consumers. Legacy
    /// doors and team bricks remain governed by their existing rules.
    pub fn is_pixel_solid_for(&self, x: i64, y: i64, frequency: u16) -> bool {
        let (tx, ty) = (x.div_euclid(16), y.div_euclid(16));
        if !(0..self.native_edge).contains(&tx) || !(0..self.native_edge).contains(&ty) {
            return true;
        }
        let i = Self::index(tx, ty).unwrap();
        let solid = self.native_collision.get(&i).map_or_else(
            || self.is_solid(tx, ty),
            |mask| mask.pixel(x.rem_euclid(16) as usize, y.rem_euclid(16) as usize),
        );
        solid
            || self
                .bricks
                .iter()
                .any(|b| b.x == tx && b.y == ty && b.frequency != frequency)
    }

    /// Whether the tile blocks ships. Outside the map is always solid.
    /// Tile-level consumers conservatively treat any occupied mask pixel
    /// as a solid tile; exact consumers may use the pixel query instead.
    pub fn is_solid(&self, x: i64, y: i64) -> bool {
        if !(0..self.native_edge).contains(&x) || !(0..self.native_edge).contains(&y) {
            return true;
        }
        match Self::index(x, y) {
            Some(i) if self.native_collision.contains_key(&i) => self.native_collision[&i].any(),
            Some(i) => match self.tiles[i] {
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
    use super::*;

    #[test]
    fn native_collision_is_explicit_and_legacy_default_is_unchanged() {
        let mut map = TileMap::empty();
        map.set(4, 5, 1);
        assert!(!map.has_native_collision());
        assert!(map.is_pixel_solid_for(64, 80, 0));
        let mut rows = [0; 16];
        rows[0] = 1;
        map.set_native_collision(4, 5, NativeCollision(rows))
            .unwrap();
        assert!(map.has_native_collision());
        assert!(map.is_solid(4, 5));
        assert!(map.is_pixel_solid_for(64, 80, 0));
        assert!(!map.is_pixel_solid_for(65, 80, 0));
        map.set_native_collision(4, 5, NativeCollision::PASSABLE)
            .unwrap();
        assert!(!map.is_solid(4, 5));
        map.set_native_edge(512).unwrap();
        assert!(map.is_solid(512, 0));
        assert!(map.is_pixel_solid_for(8192, 0, 0));
        assert!(map
            .set_native_collision(512, 0, NativeCollision::SOLID)
            .is_err());
        assert_eq!(
            NativeCollision(rows).union(NativeCollision::SOLID),
            NativeCollision::SOLID
        );
    }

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
    fn outside_map_is_solid() {
        let m = TileMap::empty();
        assert!(!m.is_solid(0, 0));
        assert!(!m.is_solid(1023, 1023));
        assert!(m.is_solid(-1, 5));
        assert!(m.is_solid(5, 1024));
    }
}
