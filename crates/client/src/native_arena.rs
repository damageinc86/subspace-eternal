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
    let root = root.canonicalize().map_err(|e| format!("Asset root: {e}"))?;
    let path = root.join(name).canonicalize().map_err(|e| format!("{name}: {e}"))?;
    if !path.starts_with(&root) {
        return Err(format!("{name}: asset escapes arena directory"));
    }
    let file = std::fs::File::open(&path).map_err(|e| format!("{name}: {e}"))?;
    use std::io::Read;
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes).map_err(|e| format!("{name}: {e}"))?;
    if bytes.len() as u64 > max {
        return Err(format!("{name}: asset exceeds size limit"));
    }
    Ok(bytes)
}

impl NativeArena {
    pub fn load(bytes: &[u8], root: &Path) -> Result<Self, String> {
        let document = document::Document::parse_native(bytes).map_err(str::to_owned)?;
        let meta = document.metadata();
        let atlas = if meta.tileset.is_empty() {
            None
        } else {
            let bytes = read_asset(root, &meta.tileset, 64 * 1024 * 1024)?;
            Some(if meta.tileset.ends_with(".bmp") {
                tileset::Extension::from_bmp(bytes)
            } else {
                tileset::Extension::parse(&bytes)
            }.map_err(str::to_owned)?)
        };
        let graphics = if meta.graphics.is_empty() {
            None
        } else {
            let bytes = read_asset(root, &meta.graphics, 256 * 1024 * 1024)?;
            Some(egfx::Package::parse(&bytes).map_err(str::to_owned)?)
        };
        // Validate the complete asset references, including non-solid art.
        if let Some(package) = &graphics {
            for art in &package.artwork {
                blueprint::decode(&art.png).map_err(|e| format!("{}: {e}", art.name))?;
            }
        }
        for name in &meta.objects {
            // The reference must exist; runtime object interpretation is
            // intentionally gated until the object workspace is integrated.
            read_asset(root, name, 64 * 1024 * 1024)?;
        }
        let mut map = collision::compile(&document, atlas.as_ref()).map_err(str::to_owned)?;
        if let Some(package) = &graphics {
            collision::add_graphics(&mut map, document.edge(), package).map_err(str::to_owned)?;
        }
        Ok(Self { document, atlas, graphics, map })
    }

    /// Until the native renderer and small-arena spawn logic are integrated,
    /// allow only arenas that the existing renderer can represent faithfully.
    pub fn check_playable(&self) -> Result<(), String> {
        if self.document.edge() != 1024
            || self.document.occupied_positions().any(|p| (1..=3).any(|layer| self.document.layer_tile(layer, p) != 0))
            || self.atlas.as_ref().is_some_and(|a| a.requires_etz(self.document.used_tile_ids()))
            || self.graphics.as_ref().is_some_and(|g| !g.placements.is_empty() || !g.source_lvz.is_empty())
            || self.document.entities().next().is_some()
            || self.document.sectors().next().is_some()
            || !self.document.metadata().objects.is_empty()
        {
            return Err("Native arena loaded, but its extended rendering, spawn or gameplay features are not yet enabled".into());
        }
        Ok(())
    }

    pub fn base_tileset_bytes(&self) -> Vec<u8> {
        self.atlas.as_ref().filter(|a| !a.base_bmp.is_empty()).map_or_else(
            || self.document.local_legacy_bytes(),
            |a| a.base_bmp.clone(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_loader_compiles_geometry_and_gates_unrendered_features() {
        let mut doc = document::Document::blank(1024);
        doc.paint((10, 11), 1);
        let loaded = NativeArena::load(&doc.encode_native(), Path::new(".")).unwrap();
        assert!(loaded.map.is_solid(10, 11));
        assert!(loaded.check_playable().is_ok());
        doc.paint_layer_many(3, [((20, 21), 1)]);
        let loaded = NativeArena::load(&doc.encode_native(), Path::new(".")).unwrap();
        assert!(loaded.map.is_solid(20, 21));
        assert!(loaded.check_playable().is_err());
        let mut metadata = doc.metadata().clone();
        metadata.tileset = "missing-tileset.etz".into();
        doc.update_metadata(metadata).unwrap();
        assert!(NativeArena::load(&doc.encode_native(), Path::new(".")).is_err());
    }
}
