//! Bridge authored native tiles to the simulation's integer collision map.
use super::{document::Document, tileset::Extension};
use sim::map::{tile_is_solid, NativeCollision, TileMap};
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
    let mut map =
        TileMap::from_lvl(&doc.local_legacy_bytes()).map_err(|_| "Invalid legacy geometry")?;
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

/// Rasterize a solid EGFX placement as its transformed frame rectangle.
/// This is intentionally independent of visual opacity and animation.
/// World pixel centers are sampled using deterministic integer transforms.
pub fn add_graphics(
    map: &mut TileMap,
    edge: u16,
    package: &super::egfx::Package,
) -> Result<(), &'static str> {
    package.validate()?;
    const SCALE: i64 = 1_000_000;
    const SUB: i64 = 100;
    const MAX_SAMPLES: i64 = 16_777_216;
    let limit = i64::from(edge) * 16;
    let mut samples = 0i64;
    let mut dimensions = std::collections::BTreeMap::new();
    let mut contributions = std::collections::BTreeMap::<(i64, i64), NativeCollision>::new();
    for p in package.placements.iter().filter(|p| p.solid) {
        if p.order == 2 {
            return Err(
                "Resolve imported artwork rendering and placement before enabling collision",
            );
        }
        let (w, h) = if let Some(&size) = dimensions.get(&p.artwork) {
            size
        } else {
            let image = super::blueprint::decode(&package.artwork[p.artwork as usize].png)
                .map_err(|_| "Invalid solid artwork PNG")?;
            let size = (i64::from(image.width()), i64::from(image.height()));
            dimensions.insert(p.artwork, size);
            size
        };
        let (fx, fy) = (i64::from(p.frames_x), i64::from(p.frames_y));
        if w % fx != 0 || h % fy != 0 {
            return Err("Solid artwork frame grid must divide the image exactly");
        }
        // Half extents and center are stored in doubled hundredths of pixels.
        let width = w / fx * i64::from(p.scale_x);
        let height = h / fy * i64::from(p.scale_y);
        let cx = i64::from(p.x) * 2 * SUB + width;
        let cy = i64::from(p.y) * 2 * SUB + height;
        let (sin, neg_cos) =
            sim::trig::scaled_angle(i64::from(p.rotation) * sim::trig::ANGLE_PER_DEGREE, SCALE);
        let cos = -neg_cos;
        let bx = (width * cos.abs() + height * sin.abs() + SCALE - 1) / SCALE;
        let by = (width * sin.abs() + height * cos.abs() + SCALE - 1) / SCALE;
        let unit = 2 * SUB;
        if cx - bx < 0 || cy - by < 0 || cx + bx > limit * unit || cy + by > limit * unit {
            return Err("Solid artwork extends outside the native arena");
        }
        let x0 = (cx - bx).div_euclid(unit);
        let y0 = (cy - by).div_euclid(unit);
        let x1 = ((cx + bx + unit - 1) / unit).min(limit);
        let y1 = ((cy + by + unit - 1) / unit).min(limit);
        samples += (x1 - x0) * (y1 - y0);
        if samples > MAX_SAMPLES {
            return Err("Solid artwork exceeds collision rasterization budget");
        }
        for y in y0..y1 {
            let dy = y * unit + SUB - cy;
            for x in x0..x1 {
                let dx = x * unit + SUB - cx;
                let lx = dx * cos + dy * sin;
                let ly = -dx * sin + dy * cos;
                if lx >= -width * SCALE
                    && lx < width * SCALE
                    && ly >= -height * SCALE
                    && ly < height * SCALE
                {
                    let mask = contributions
                        .entry((x / 16, y / 16))
                        .or_insert(NativeCollision::PASSABLE);
                    mask.0[(y % 16) as usize] |= 1 << (x % 16);
                }
            }
        }
    }
    // Validate every contribution before mutating the map.
    for &(x, y) in contributions.keys() {
        if matches!(map.get(x, y), 162..=169 | 191..=255) {
            return Err("Solid artwork overlaps a legacy door or special tile");
        }
    }
    for ((x, y), mask) in contributions {
        map.add_native_collision(x, y, mask)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::tileset::{CollisionMask, Properties};
    use super::*;

    #[test]
    fn solid_graphics_respects_rotation_scale_and_decoration() {
        use super::super::egfx::{Package, Placement};
        let mut package = Package::default();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(4, 2)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        package
            .add_png("test.png".into(), png.into_inner())
            .unwrap();
        package.placements.push(Placement {
            id: 1,
            artwork: 0,
            x: 32,
            y: 32,
            order: 0,
            opacity: 0,
            solid: true,
            frames_x: 1,
            frames_y: 1,
            frame_time: 0,
            legacy: None,
            scale_x: 200,
            scale_y: 100,
            rotation: 90,
        });
        let mut decorative = package.placements[0].clone();
        decorative.id = 2;
        decorative.x = 64;
        decorative.solid = false;
        package.placements.push(decorative);
        let mut map = TileMap::empty();
        add_graphics(&mut map, 1024, &package).unwrap();
        assert!(map.is_pixel_solid_for(35, 29, 0));
        assert!(map.is_pixel_solid_for(36, 36, 0));
        assert!(!map.is_pixel_solid_for(34, 32, 0));
        assert!(!map.is_pixel_solid_for(67, 29, 0));
    }

    #[test]
    fn native_layers_union_without_changing_legacy_ids() {
        let mut doc = Document::blank(512);
        doc.paint((3, 4), 1);
        doc.paint_layer_many(1, [((3, 4), 2), ((5, 6), 2)]);
        doc.paint_layer_many(3, [((7, 8), 3)]);
        let mut atlas = Extension::default();
        atlas
            .set_properties(
                1,
                Properties {
                    collision: 1,
                    ..Properties::default()
                },
            )
            .unwrap();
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
