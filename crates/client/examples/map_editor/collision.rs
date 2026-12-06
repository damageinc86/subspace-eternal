//! Bridge authored native tiles to the simulation's integer collision map.
use super::{document::Document, tileset::Extension};
use sim::map::{NativeCollision, TileMap, tile_is_solid};
use std::collections::BTreeSet;

fn override_mask(atlas: Option<&Extension>, id: u16) -> Option<NativeCollision> {
    let atlas = atlas?;
    if let Some(mask) = atlas.collision_masks.get(&id) {
        return Some(NativeCollision(mask.0));
    }
    match atlas.properties.get(&id)?.collision {
        1 => Some(NativeCollision::PASSABLE),
        2 => Some(NativeCollision::SOLID),
        _ => None,
    }
}

/// Compile an arena without changing its artwork or legacy tile identity.
/// Native artwork layers inherit passability, and the explicit collision
/// layer inherits full solidity. Contributions combine by union.
pub fn compile(doc: &Document, atlas: Option<&Extension>) -> Result<TileMap, &'static str> {
    let mut map = TileMap::from_lvl(&doc.local_legacy_bytes()).map_err(|_| "Invalid legacy geometry")?;
    map.set_native_edge(i64::from(doc.edge()))?;
    let positions: BTreeSet<_> = doc.occupied_positions().collect();
    for p in positions {
        let (x, y) = (i64::from(p.0), i64::from(p.1));
        let base = map.get(x, y);
        let base_override = override_mask(atlas, u16::from(base));
        let mut added = NativeCollision::PASSABLE;
        for layer in 1..=3 {
            let id = doc.layer_tile(layer, p);
            if id == 0 {
                continue;
            }
            if id >= super::tileset::FIRST_NATIVE && !atlas.is_some_and(|a| a.rect(id).is_some()) {
                return Err("Collision compilation requires the arena's extended tileset");
            }
            let contribution = override_mask(atlas, id).unwrap_or(if layer == 3 {
                NativeCollision::SOLID
            } else {
                NativeCollision::PASSABLE
            });
            added = added.union(contribution);
        }
        if base_override.is_none() && !added.any() {
            continue;
        }
        // Dynamic doors and special legacy objects must not be frozen or
        // replaced by an absolute mask. Report the conflict explicitly.
        if matches!(base, 162..=169 | 191..=255) {
            return Err("Native collision overlaps a legacy door or special tile");
        }
        let inherited = if tile_is_solid(base) {
            NativeCollision::SOLID
        } else {
            NativeCollision::PASSABLE
        };
        let mask = base_override.unwrap_or(inherited).union(added);
        map.set_native_collision(x, y, mask)?;
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tileset::{CollisionMask, Properties};

    #[test]
    fn native_layers_union_without_changing_legacy_ids() {
        let mut doc = Document::blank(512);
        doc.paint((3, 4), 1);
        doc.paint_layer_many(1, [((3, 4), 2), ((5, 6), 2)]);
        doc.paint_layer_many(3, [((7, 8), 3)]);
        let mut atlas = Extension::default();
        atlas.set_properties(1, Properties { collision: 1, ..Properties::default() }).unwrap();
        let mut mask = CollisionMask::default();
        mask.set(0, 0, true);
        atlas.set_collision_mask(2, Some(mask)).unwrap();
        let map = compile(&doc, Some(&atlas)).unwrap();
        assert_eq!(map.get(3, 4), 1);
        assert!(map.is_pixel_solid_for(48, 64, 0));
        assert!(!map.is_pixel_solid_for(49, 64, 0));
        assert!(map.is_solid(5, 6));
        assert!(map.is_solid(7, 8));
        assert!(map.is_solid(512, 0));
    }

    #[test]
    fn collision_cannot_silently_freeze_doors() {
        let mut doc = Document::blank(1024);
        doc.paint((3, 4), 162);
        doc.paint_layer_many(3, [((3, 4), 1)]);
        assert!(compile(&doc, None).is_err());
    }
}
