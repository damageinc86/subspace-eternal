//! Game-side loading of the same native arena formats the editor writes.
//! The source modules are shared, not independent copies of the codecs.
#[path = "../examples/map_editor/blueprint.rs"]
#[allow(dead_code)]
mod blueprint;
#[path = "../examples/map_editor/collision.rs"]
mod collision;
#[path = "../examples/map_editor/document.rs"]
#[allow(dead_code)]
mod document;
#[path = "../examples/map_editor/egfx.rs"]
#[allow(dead_code)]
mod egfx;
#[path = "../examples/map_editor/tileset.rs"]
#[allow(dead_code)]
mod tileset;

use sim::map::TileMap;
use std::path::Path;

pub struct NativeArena {
    pub document: document::Document,
    pub atlas: Option<tileset::Extension>,
    pub graphics: Option<egfx::Package>,
    pub map: TileMap,
}

pub fn is_native(bytes: &[u8]) -> bool {
    bytes.starts_with(b"ELV\0")
}

// Reject symlink escapes as well as the lexical path traversal already
// rejected by the native document metadata parser.
fn read_asset(root: &Path, name: &str, max: u64) -> Result<Vec<u8>, String> {
    let root = root
        .canonicalize()
        .map_err(|e| format!("Asset root: {e}"))?;
    let path = root
        .join(name)
        .canonicalize()
        .map_err(|e| format!("{name}: {e}"))?;
    if !path.starts_with(&root) {
        return Err(format!("{name}: asset escapes arena directory"));
    }
    let file = std::fs::File::open(&path).map_err(|e| format!("{name}: {e}"))?;
    use std::io::Read;
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{name}: {e}"))?;
    if bytes.len() as u64 > max {
        return Err(format!("{name}: asset exceeds size limit"));
    }
    Ok(bytes)
}

impl NativeArena {
    pub fn load(bytes: &[u8], root: &Path) -> Result<Self, String> {
        if bytes.len() > 64 * 1024 * 1024 {
            return Err("Native arena exceeds the map size limit".into());
        }
        let document = document::Document::parse_native(bytes).map_err(str::to_owned)?;
        let meta = document.metadata();
        let atlas = if meta.tileset.is_empty() {
            None
        } else {
            let bytes = read_asset(root, &meta.tileset, 64 * 1024 * 1024)?;
            Some(
                if meta.tileset.ends_with(".bmp") {
                    tileset::Extension::from_bmp(bytes)
                } else {
                    tileset::Extension::parse(&bytes)
                }
                .map_err(str::to_owned)?,
            )
        };
        if let Some(a) = &atlas {
            if !a.base_bmp.is_empty() {
                tileset::Extension::from_bmp(a.base_bmp.clone()).map_err(str::to_owned)?;
            }
        }
        for p in document.occupied_positions() {
            for layer in 1..=3 {
                let id = document.layer_tile(layer, p);
                if id != 0
                    && !(1..=190).contains(&id)
                    && !atlas.as_ref().is_some_and(|a| a.rect(id).is_some())
                {
                    return Err(format!(
                        "Invalid native tile {id} on layer {layer} at {},{}",
                        p.0, p.1
                    ));
                }
            }
        }
        let graphics = if meta.graphics.is_empty() {
            None
        } else {
            let bytes = read_asset(root, &meta.graphics, 256 * 1024 * 1024)?;
            Some(egfx::Package::parse(&bytes).map_err(str::to_owned)?)
        };
        // Validate the complete asset references, including non-solid art.
        if let Some(package) = &graphics {
            let mut dimensions = Vec::with_capacity(package.artwork.len());
            for art in &package.artwork {
                let image =
                    blueprint::decode(&art.png).map_err(|e| format!("{}: {e}", art.name))?;
                dimensions.push(image.dimensions());
            }
            let mut used = std::collections::BTreeSet::new();
            let mut decoded_bytes = 0u64;
            for p in &package.placements {
                let (w, h) = dimensions[p.artwork as usize];
                if w % u32::from(p.frames_x) != 0 || h % u32::from(p.frames_y) != 0 {
                    return Err(format!("Artwork {} has an invalid animation grid", p.id));
                }
                if used.insert(p.artwork) {
                    decoded_bytes += u64::from(w) * u64::from(h) * 4;
                }
                if w > 4096 || h > 4096 || decoded_bytes > 128 * 1024 * 1024 {
                    return Err("Placed graphics exceed the runtime texture budget".into());
                }
            }
        }
        for name in &meta.objects {
            // The reference must exist; runtime object interpretation is
            // intentionally gated until the object workspace is integrated.
            read_asset(root, name, 64 * 1024 * 1024)?;
        }
        let mut map = collision::compile(&document, atlas.as_ref()).map_err(str::to_owned)?;
        let edge = map.edge();
        for object in &map.objects {
            let size = sim::map::object_size(object.id);
            if object.x < 0 || object.y < 0 || object.x + size > edge || object.y + size > edge {
                return Err(format!(
                    "Legacy object {} at {},{} crosses the arena boundary",
                    object.id, object.x, object.y
                ));
            }
        }
        if let Some(package) = &graphics {
            collision::add_graphics(&mut map, document.edge(), package).map_err(str::to_owned)?;
        }
        // Native entity kind 1 = explicit spawn marker. Team 0 through
        // 9999 are exact frequencies; u16::MAX means any frequency.
        map.set_native_spawns(
            document
                .entities()
                .filter(|e| e.kind == 1)
                .map(|e| sim::map::NativeSpawn {
                    id: e.id,
                    x: e.position.0,
                    y: e.position.1,
                    frequency: (e.team != u16::MAX).then_some(e.team),
                })
                .collect(),
        )
        .map_err(str::to_owned)?;
        map.set_native_sectors(
            document
                .sectors()
                .map(|s| sim::map::NativeSector {
                    id: s.id,
                    min: s.min,
                    max: s.max,
                    name: s.name.clone(),
                })
                .collect(),
        )
        .map_err(str::to_owned)?;
        Ok(Self {
            document,
            atlas,
            graphics,
            map,
        })
    }

    /// Check that the largest configured ship has at least one clear spawn.
    /// Native spawn uses a conservative tile footprint and a full-map fallback.
    pub fn check_spawn(map: &TileMap, radius: i64) -> Result<(), String> {
        let edge = map.edge() as u16;
        let centre = edge / 2;
        if radius < 0 || radius * 2 >= i64::from(edge) * 16 {
            return Err(format!(
                "No clear spawn for a ship with a {radius}-pixel radius"
            ));
        }
        if sim::spawn::can_fit(map, centre, centre, radius) {
            return Ok(());
        }
        if (0..edge).any(|y| (0..edge).any(|x| sim::spawn::can_fit(map, x, y, radius))) {
            Ok(())
        } else {
            Err(format!(
                "No clear spawn for a ship with a {radius}-pixel radius"
            ))
        }
    }

    /// Supported native geometry and artwork may enter gameplay. Features
    /// without runtime semantics remain explicitly gated.
    pub fn check_playable(&self) -> Result<(), String> {
        if self.atlas.as_ref().is_some_and(|atlas| {
            self.document
                .used_tile_ids()
                .any(|id| atlas.behaviors.contains_key(&id))
        }) {
            return Err("Advanced tile behaviors require game-mode runtime support".into());
        }
        if let Some(e) = self
            .document
            .entities()
            .find(|e| e.kind != 1 || (e.team > 9999 && e.team != u16::MAX))
        {
            return Err(format!(
                "Native entity #{} has an unsupported type or frequency",
                e.id
            ));
        }
        if self
            .document
            .sectors()
            .any(|s| s.environment != document::Environment::default())
        {
            return Err("Native sector environment behavior is not yet supported".into());
        }
        if !self.document.metadata().objects.is_empty() {
            return Err("Referenced Eternal Objects are not yet supported in gameplay".into());
        }
        if self
            .graphics
            .as_ref()
            .is_some_and(|g| !g.source_lvz.is_empty() || g.placements.iter().any(|p| p.order == 2))
        {
            return Err(
                "Legacy LVZ conversion requires explicit resolution before gameplay".into(),
            );
        }
        Ok(())
    }

    pub fn base_tileset_bytes(&self) -> Vec<u8> {
        self.atlas
            .as_ref()
            .filter(|a| !a.base_bmp.is_empty())
            .map_or_else(
                || self.document.local_legacy_bytes(),
                |a| a.base_bmp.clone(),
            )
    }
}

/// GPU resources for one immutable, validated arena snapshot.
pub struct Scene {
    arena: NativeArena,
    extra: Option<macroquad::prelude::Texture2D>,
    artwork: std::collections::BTreeMap<u32, macroquad::prelude::Texture2D>,
}

fn tile_over(id: u16, properties: tileset::Properties, layer: u8) -> bool {
    match properties.order {
        1 => false,
        2 => true,
        _ => layer == 2 || (173..=175).contains(&id),
    }
}

impl Scene {
    pub fn new(arena: NativeArena) -> Result<Self, String> {
        use macroquad::prelude::*;
        let extra = arena.atlas.as_ref().filter(|a| a.rows > 0).map(|a| {
            let tex = Texture2D::from_rgba8(
                tileset::COLUMNS * tileset::TILE,
                a.rows * tileset::TILE,
                &a.pixels,
            );
            tex.set_filter(FilterMode::Nearest);
            tex
        });
        let mut artwork = std::collections::BTreeMap::new();
        if let Some(g) = &arena.graphics {
            for p in &g.placements {
                if artwork.contains_key(&p.artwork) {
                    continue;
                }
                let a = &g.artwork[p.artwork as usize];
                let img = blueprint::decode(&a.png)?;
                let tex =
                    Texture2D::from_rgba8(img.width() as u16, img.height() as u16, img.as_raw());
                tex.set_filter(FilterMode::Nearest);
                artwork.insert(p.artwork, tex);
            }
        }
        Ok(Self {
            arena,
            extra,
            artwork,
        })
    }

    /// Draw ordinary map tiles and native art, then pixel-positioned
    /// graphics. Collision geometry is never rendered as artwork.
    pub fn draw(
        &self,
        map: &TileMap,
        base: &macroquad::prelude::Texture2D,
        cam: (f32, f32),
        tick: u64,
        over: bool,
    ) {
        use macroquad::prelude::*;
        let (xs, ys) = super::visible_tiles(cam, 0);
        let edge = i64::from(self.arena.document.edge());
        let brightness = crate::view::map_brightness();
        let atlas = self.arena.atlas.as_ref();
        for ty in ys {
            for tx in xs.clone() {
                let outside = !(0..edge).contains(&tx) || !(0..edge).contains(&ty);
                let id = if outside { 20 } else { map.get(tx, ty) };
                let open = (162..=169).contains(&id) && map.doors_closed >> (id - 162) & 1 == 0;
                let base_id = if id != 170 && id != 172 && id <= 190 && !open {
                    u16::from(id)
                } else {
                    0
                };
                let p = (tx as u16, ty as u16);
                let ids = if outside {
                    [base_id, 0, 0]
                } else {
                    [
                        base_id,
                        self.arena.document.layer_tile(1, p),
                        self.arena.document.layer_tile(2, p),
                    ]
                };
                let (x, y) = super::to_screen(cam, (tx * 16) as f32, (ty * 16) as f32);
                for (layer, id) in ids.into_iter().enumerate() {
                    if id == 0 {
                        continue;
                    }
                    let properties = atlas
                        .and_then(|a| a.properties.get(&id))
                        .copied()
                        .unwrap_or_default();
                    if tile_over(id, properties, layer as u8) != over {
                        continue;
                    }
                    let visual = atlas.map_or(id, |a| a.visual_id(id, tick));
                    let source = if visual < tileset::FIRST_NATIVE {
                        crate::art::tile_rect(visual as u8).map(|(sx, sy, w, h)| {
                            (base, Rect::new(sx as f32, sy as f32, w as f32, h as f32))
                        })
                    } else {
                        atlas.zip(self.extra.as_ref()).and_then(|(a, tex)| {
                            a.rect(visual).map(|(sx, sy)| {
                                (tex, Rect::new(f32::from(sx), f32::from(sy), 16.0, 16.0))
                            })
                        })
                    };
                    if let Some((tex, rect)) = source {
                        draw_texture_ex(
                            tex,
                            x,
                            y,
                            Color::new(
                                brightness,
                                brightness,
                                brightness,
                                f32::from(properties.opacity) / 255.0,
                            ),
                            DrawTextureParams {
                                source: Some(rect),
                                dest_size: Some(vec2(16.0, 16.0)),
                                ..Default::default()
                            },
                        );
                    }
                }
            }
        }
        if let Some(g) = &self.arena.graphics {
            for p in &g.placements {
                if p.order != u8::from(over) {
                    continue;
                }
                let Some(tex) = self.artwork.get(&p.artwork) else {
                    continue;
                };
                let fw = tex.width() / f32::from(p.frames_x);
                let fh = tex.height() / f32::from(p.frames_y);
                let w = fw * f32::from(p.scale_x) / 100.0;
                let h = fh * f32::from(p.scale_y) / 100.0;
                let (x, y) = super::to_screen(cam, p.x as f32, p.y as f32);
                // Conservative bounding radius for rotated frames.
                let radius = w.hypot(h) * 0.5;
                let cx = x + w * 0.5;
                let cy = y + h * 0.5;
                if cx + radius < 0.0
                    || cy + radius < 0.0
                    || cx - radius > crate::view::world_w()
                    || cy - radius > crate::view::world_h()
                {
                    continue;
                }
                let count = u64::from(p.frames_x) * u64::from(p.frames_y);
                let frame = if p.frame_time > 0 {
                    (tick % u64::from(p.frame_time)) * count / u64::from(p.frame_time)
                } else {
                    0
                };
                let sx = (frame % u64::from(p.frames_x)) as f32 * fw;
                let sy = (frame / u64::from(p.frames_x)) as f32 * fh;
                draw_texture_ex(
                    tex,
                    x,
                    y,
                    Color::new(
                        brightness,
                        brightness,
                        brightness,
                        f32::from(p.opacity) / 255.0,
                    ),
                    DrawTextureParams {
                        source: Some(Rect::new(sx, sy, fw, fh)),
                        dest_size: Some(vec2(w, h)),
                        rotation: f32::from(p.rotation).to_radians(),
                        ..Default::default()
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_native_arena_is_eligible_for_gameplay() {
        let mut doc = document::Document::blank(512);
        doc.paint_layer_many(1, [((20, 21), 3)]);
        doc.paint_layer_many(3, [((20, 21), 3)]);
        let loaded = NativeArena::load(&doc.encode_native(), Path::new(".")).unwrap();
        assert_eq!(loaded.map.edge(), 512);
        assert!(loaded.map.is_solid(20, 21));
        assert!(loaded.check_playable().is_ok());
        assert!(NativeArena::check_spawn(&loaded.map, 14).is_ok());
    }

    #[test]
    fn native_render_order_preserves_legacy_and_explicit_overrides() {
        let default = tileset::Properties::default();
        assert!(!tile_over(1, default, 0));
        assert!(tile_over(173, default, 0));
        assert!(tile_over(256, default, 2));
        assert!(!tile_over(
            173,
            tileset::Properties {
                order: 1,
                ..default
            },
            2
        ));
        assert!(tile_over(
            1,
            tileset::Properties {
                order: 2,
                ..default
            },
            1
        ));
    }

    #[test]
    fn rejects_missing_artwork_and_boundary_crossing_objects() {
        let mut doc = document::Document::blank(512);
        doc.paint_layer_many(1, [((1, 1), 191)]);
        assert!(NativeArena::load(&doc.encode_native(), Path::new(".")).is_err());
        doc.paint_layer_many(1, [((1, 1), 0)]);
        doc.paint((510, 510), 219);
        assert!(NativeArena::load(&doc.encode_native(), Path::new(".")).is_err());
    }

    #[test]
    fn spawn_validation_requires_ship_clearance() {
        let doc = document::Document::blank(512);
        let arena = NativeArena::load(&doc.encode_native(), Path::new(".")).unwrap();
        assert!(NativeArena::check_spawn(&arena.map, 14).is_ok());
        assert!(NativeArena::check_spawn(&arena.map, 8192).is_err());
    }

    #[test]
    fn native_loader_compiles_geometry_and_gates_unsupported_features() {
        let mut doc = document::Document::blank(1024);
        doc.paint((10, 11), 1);
        let loaded = NativeArena::load(&doc.encode_native(), Path::new(".")).unwrap();
        assert!(loaded.map.is_solid(10, 11));
        assert!(loaded.check_playable().is_ok());
        doc.paint_layer_many(3, [((20, 21), 1)]);
        let loaded = NativeArena::load(&doc.encode_native(), Path::new(".")).unwrap();
        assert!(loaded.map.is_solid(20, 21));
        assert!(loaded.check_playable().is_ok());
        doc.place_entity(1, (30, 30), 0).unwrap();
        let outer = doc.create_sector((20, 20), (50, 50)).unwrap();
        let inner = doc.create_sector((25, 25), (35, 35)).unwrap();
        let loaded = NativeArena::load(&doc.encode_native(), Path::new(".")).unwrap();
        assert!(loaded.check_playable().is_ok());
        assert_eq!(loaded.map.native_spawns()[0].frequency, Some(0));
        assert_eq!(loaded.map.native_sector_at(30, 30).unwrap().id, inner);
        assert_eq!(loaded.map.native_sector_at(40, 40).unwrap().id, outer);
        assert!(loaded.map.native_sector_at(10, 10).is_none());
        doc.place_entity(2, (40, 40), 0).unwrap();
        let loaded = NativeArena::load(&doc.encode_native(), Path::new(".")).unwrap();
        assert!(loaded.check_playable().is_err());
        let mut metadata = doc.metadata().clone();
        metadata.tileset = "missing-tileset.etz".into();
        doc.update_metadata(metadata).unwrap();
        assert!(NativeArena::load(&doc.encode_native(), Path::new(".")).is_err());
    }
}
