//! Native extended graphics: embedded PNGs and independent pixel placements.
use std::collections::BTreeSet;

const MAX_BYTES: usize = 256 * 1024 * 1024;
const MAX_ITEMS: usize = 65_536;

fn preview_png(name: &str, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    use image::ImageFormat;

    let format = image::guess_format(&bytes)
        .ok()
        .or_else(|| ImageFormat::from_path(name).ok());
    let format = match format {
        Some(format) if format.reading_enabled() => format,
        Some(format) => return Err(format!("unsupported {format:?} image format")),
        None => return Err("unrecognized image format".into()),
    };
    let artwork = super::blueprint::decode_format(&bytes, format)?;
    transparent_png(artwork, (format == ImageFormat::Png).then_some(bytes))
}

fn transparent_png(
    mut artwork: image::RgbaImage,
    original: Option<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    use image::ImageFormat;

    let mut changed = false;
    for pixel in artwork.pixels_mut() {
        if pixel.0[..3] == [0, 0, 0] && pixel[3] != 0 {
            pixel[3] = 0;
            changed = true;
        }
    }
    if !changed {
        if let Some(original) = original {
            return Ok(original);
        }
    }
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(artwork)
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    Ok(png.into_inner())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artwork {
    pub name: String,
    pub png: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    pub id: u32,
    pub artwork: u32,
    pub x: i32,
    pub y: i32,
    // 0 = below ships, 1 = above ships, 2 = unresolved legacy order.
    pub order: u8,
    pub opacity: u8,
    pub solid: bool,
    pub frames_x: u16,
    pub frames_y: u16,
    pub frame_time: u16,
    pub legacy: Option<[u8; 10]>,
    pub scale_x: u16,
    pub scale_y: u16,
    pub rotation: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Package {
    pub artwork: Vec<Artwork>,
    pub placements: Vec<Placement>,
    // Original LVZ retained until all legacy semantics can be migrated.
    pub source_lvz: Vec<u8>,
}

impl Package {
    /// Import every PNG, including artwork not referenced by any placement.
    /// Unresolved rendering semantics remain explicit rather than guessed.
    pub fn import_lvz(bytes: &[u8]) -> Result<(Self, Vec<String>), String> {
        let archive = crate::lvz::archive(bytes)?;
        let mut package = Self {
            source_lvz: bytes.to_vec(),
            ..Self::default()
        };
        let mut warnings = Vec::new();
        for (name, bytes) in archive.files {
            match preview_png(&name, bytes) {
                Ok(png) => {
                    // Keep the legacy filename so placement records still resolve.
                    package.push_png(name, png).map_err(str::to_owned)?;
                }
                Err(error) => warnings.push(format!("{name} retained in original LVZ: {error}")),
            }
        }
        for list in archive.lists {
            for object in list.objects {
                if object.id_and_kind & 1 == 0 {
                    warnings.push(format!(
                        "Screen object {} retained in original LVZ",
                        object.id_and_kind >> 1
                    ));
                    continue;
                }
                let Some(picture) = list.pictures.get(usize::from(object.image)) else {
                    warnings.push(format!(
                        "Missing picture definition for object {}",
                        object.id_and_kind >> 1
                    ));
                    continue;
                };
                let mut matches = package
                    .artwork
                    .iter()
                    .enumerate()
                    .filter(|(_, art)| art.name.eq_ignore_ascii_case(&picture.name));
                let Some((artwork, _)) = matches.next() else {
                    warnings.push(format!("Missing embedded PNG: {}", picture.name));
                    continue;
                };
                if matches.next().is_some() {
                    warnings.push(format!("Ambiguous artwork name: {}", picture.name));
                    continue;
                }
                let mut raw = [0u8; 10];
                raw[..2].copy_from_slice(&object.id_and_kind.to_le_bytes());
                raw[2..4].copy_from_slice(&object.x.to_le_bytes());
                raw[4..6].copy_from_slice(&object.y.to_le_bytes());
                raw[6] = object.image;
                raw[7] = object.layer;
                raw[8..].copy_from_slice(&object.time_and_mode.to_le_bytes());
                package.placements.push(Placement {
                    id: (package.placements.len() + 1) as u32,
                    artwork: artwork as u32,
                    x: i32::from(object.x),
                    y: i32::from(object.y),
                    order: 2,
                    opacity: 255,
                    solid: false,
                    frames_x: picture.frames_x.max(1) as u16,
                    frames_y: picture.frames_y.max(1) as u16,
                    frame_time: picture.frame_time.max(0) as u16,
                    legacy: Some(raw),
                    scale_x: 100,
                    scale_y: 100,
                    rotation: 0,
                });
                warnings.push(format!("CLV{} object {}: confirm legacy coordinates, rendering order and activation mode", list.version, object.id_and_kind >> 1));
            }
        }
        package.validate().map_err(str::to_owned)?;
        Ok((package, warnings))
    }

    pub fn append(&mut self, mut incoming: Self, high_water: u32) -> Result<u32, String> {
        let images = self.artwork.len();
        let placements = self.placements.len();
        let mut last_id = self
            .placements
            .iter()
            .map(|p| p.id)
            .max()
            .unwrap_or(0)
            .max(high_water);
        for placement in &mut incoming.placements {
            last_id = last_id
                .checked_add(1)
                .ok_or("Placement identity exhausted")?;
            placement.id = last_id;
            placement.artwork = placement
                .artwork
                .checked_add(images as u32)
                .ok_or("Artwork identity exhausted")?;
        }
        let combined_source = match (self.source_lvz.is_empty(), incoming.source_lvz.is_empty()) {
            (_, true) => None,
            (true, false) => Some(incoming.source_lvz),
            (false, false) => {
                let (left, left_count) = crate::lvz::section_data(&self.source_lvz)?;
                let (right, right_count) = crate::lvz::section_data(&incoming.source_lvz)?;
                let count = left_count
                    .checked_add(right_count)
                    .filter(|count| *count <= 65_536)
                    .ok_or("Too many LVZ sections")?;
                let mut source = b"CONT".to_vec();
                source.extend_from_slice(&count.to_le_bytes());
                source.extend_from_slice(left);
                source.extend_from_slice(right);
                Some(source)
            }
        };
        let previous_source =
            combined_source.map(|source| std::mem::replace(&mut self.source_lvz, source));
        self.artwork.extend(incoming.artwork);
        self.placements.extend(incoming.placements);
        if let Err(error) = self.validate() {
            self.artwork.truncate(images);
            self.placements.truncate(placements);
            if let Some(previous_source) = previous_source {
                self.source_lvz = previous_source;
            }
            return Err(error.into());
        }
        Ok(last_id)
    }

    pub fn remove_unused_artwork(&mut self, index: usize) -> Result<(), &'static str> {
        if index >= self.artwork.len() {
            return Err("Select artwork first");
        }
        if self
            .placements
            .iter()
            .any(|placement| placement.artwork as usize == index)
        {
            return Err("Remove this graphic's map placements first");
        }
        let name = &self.artwork[index].name;
        if !self.source_lvz.is_empty()
            && !self
                .artwork
                .iter()
                .enumerate()
                .any(|(i, art)| i != index && art.name.eq_ignore_ascii_case(name))
        {
            self.source_lvz = crate::lvz::without_file(&self.source_lvz, name)
                .map_err(|_| "Cannot update the retained source archive")?;
        }
        self.artwork.remove(index);
        for placement in &mut self.placements {
            if placement.artwork as usize > index {
                placement.artwork -= 1;
            }
        }
        Ok(())
    }

    pub fn add_png(&mut self, name: String, png: Vec<u8>) -> Result<u32, &'static str> {
        let artwork = super::blueprint::decode(&png).map_err(|_| "Invalid or oversized PNG")?;
        let png = transparent_png(artwork, Some(png)).map_err(|_| "Cannot encode artwork PNG")?;
        self.push_png(name, png)
    }

    fn push_png(&mut self, name: String, png: Vec<u8>) -> Result<u32, &'static str> {
        if self.artwork.len() >= MAX_ITEMS {
            return Err("Too many artwork assets");
        }
        let index = self.artwork.len() as u32;
        self.artwork.push(Artwork { name, png });
        if let Err(e) = self.validate() {
            self.artwork.pop();
            return Err(e);
        }
        Ok(index)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.artwork.len() > MAX_ITEMS || self.placements.len() > MAX_ITEMS {
            return Err("Too many EGFX items");
        }
        let mut size = self.source_lvz.len();
        for art in &self.artwork {
            if art.name.is_empty()
                || art.name.len() > 4096
                || !art.png.starts_with(b"\x89PNG\r\n\x1a\n")
            {
                return Err("Invalid EGFX artwork");
            }
            size = size
                .checked_add(art.png.len() + art.name.len() + 6)
                .ok_or("EGFX size overflow")?;
        }
        if size > MAX_BYTES {
            return Err("EGFX exceeds size limit");
        }
        let mut ids = BTreeSet::new();
        for p in &self.placements {
            if p.id == 0
                || !ids.insert(p.id)
                || p.artwork as usize >= self.artwork.len()
                || p.order > 2
                || p.frames_x == 0
                || p.frames_y == 0
                || !(1..=800).contains(&p.scale_x)
                || !(1..=800).contains(&p.scale_y)
                || p.rotation >= 360
                || (p.order == 2 && p.legacy.is_none())
            {
                return Err("Invalid EGFX placement");
            }
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, &'static str> {
        self.validate()?;
        let mut out = b"EGFX".to_vec();
        out.extend_from_slice(&2u16.to_le_bytes());
        put32(&mut out, self.artwork.len() as u32);
        put32(&mut out, self.placements.len() as u32);
        put32(&mut out, self.source_lvz.len() as u32);
        for art in &self.artwork {
            out.extend_from_slice(&(art.name.len() as u16).to_le_bytes());
            put32(&mut out, art.png.len() as u32);
            out.extend_from_slice(art.name.as_bytes());
            out.extend_from_slice(&art.png);
        }
        for p in &self.placements {
            put32(&mut out, p.id);
            put32(&mut out, p.artwork);
            out.extend_from_slice(&p.x.to_le_bytes());
            out.extend_from_slice(&p.y.to_le_bytes());
            out.extend_from_slice(&[p.order, p.opacity, u8::from(p.solid)]);
            for v in [p.frames_x, p.frames_y, p.frame_time] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            for v in [p.scale_x, p.scale_y, p.rotation] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.push(u8::from(p.legacy.is_some()));
            if let Some(raw) = p.legacy {
                out.extend_from_slice(&raw);
            }
        }
        out.extend_from_slice(&self.source_lvz);
        if out.len() > MAX_BYTES {
            return Err("EGFX exceeds size limit");
        }
        Ok(out)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() > MAX_BYTES || !bytes.starts_with(b"EGFX") {
            return Err("Invalid EGFX header or size");
        }
        let mut r = &bytes[4..];
        let version = read16(&mut r)?;
        if !matches!(version, 1 | 2) {
            return Err("Unsupported EGFX version");
        }
        let images = read32(&mut r)? as usize;
        let objects = read32(&mut r)? as usize;
        let source_size = read32(&mut r)? as usize;
        if images > MAX_ITEMS || objects > MAX_ITEMS {
            return Err("Too many EGFX items");
        }
        let mut package = Self::default();
        for _ in 0..images {
            let name_size = usize::from(read16(&mut r)?);
            let png_size = read32(&mut r)? as usize;
            let name = std::str::from_utf8(take(&mut r, name_size)?)
                .map_err(|_| "Invalid artwork name")?
                .to_owned();
            let png = take(&mut r, png_size)?.to_vec();
            package.artwork.push(Artwork { name, png });
        }
        for _ in 0..objects {
            let id = read32(&mut r)?;
            let artwork = read32(&mut r)?;
            let x = read32(&mut r)? as i32;
            let y = read32(&mut r)? as i32;
            let properties = take(&mut r, 3)?;
            let frames_x = read16(&mut r)?;
            let frames_y = read16(&mut r)?;
            let frame_time = read16(&mut r)?;
            let (scale_x, scale_y, rotation) = if version == 2 {
                (read16(&mut r)?, read16(&mut r)?, read16(&mut r)?)
            } else {
                (100, 100, 0)
            };
            let legacy = match take(&mut r, 1)?[0] {
                0 => None,
                1 => Some(take(&mut r, 10)?.try_into().unwrap()),
                _ => return Err("Invalid legacy marker"),
            };
            if properties[2] > 1 {
                return Err("Invalid collision marker");
            }
            package.placements.push(Placement {
                id,
                artwork,
                x,
                y,
                order: properties[0],
                opacity: properties[1],
                solid: properties[2] != 0,
                frames_x,
                frames_y,
                frame_time,
                legacy,
                scale_x,
                scale_y,
                rotation,
            });
        }
        package.source_lvz = take(&mut r, source_size)?.to_vec();
        if !r.is_empty() {
            return Err("Unexpected EGFX trailing data");
        }
        package.validate()?;
        Ok(package)
    }
}

fn put32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn take<'a>(r: &mut &'a [u8], n: usize) -> Result<&'a [u8], &'static str> {
    let data = r.get(..n).ok_or("Truncated EGFX")?;
    *r = &r[n..];
    Ok(data)
}

fn read16(r: &mut &[u8]) -> Result<u16, &'static str> {
    Ok(u16::from_le_bytes(take(r, 2)?.try_into().unwrap()))
}

fn read32(r: &mut &[u8]) -> Result<u32, &'static str> {
    Ok(u32::from_le_bytes(take(r, 4)?.try_into().unwrap()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_exact_black_becomes_transparent() {
        let mut artwork = image::RgbaImage::new(3, 1);
        for (x, pixel) in [[0, 0, 0, 255], [1, 0, 0, 128], [200, 3, 5, 0]]
            .into_iter()
            .enumerate()
        {
            artwork.put_pixel(x as u32, 0, image::Rgba(pixel));
        }
        let mut bytes = std::io::Cursor::new(Vec::new());
        artwork
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let bytes = bytes.into_inner();
        let mut package = Package::default();
        package.add_png("art.png".into(), bytes.clone()).unwrap();
        let normalized = preview_png("embedded.png", bytes).unwrap();
        assert_eq!(normalized, package.artwork[0].png);
        let output = super::super::blueprint::decode(&normalized).unwrap();
        assert_eq!(output.get_pixel(0, 0).0, [0, 0, 0, 0]);
        assert_eq!(output.get_pixel(1, 0), artwork.get_pixel(1, 0));
        assert_eq!(output.get_pixel(2, 0), artwork.get_pixel(2, 0));
    }

    #[test]
    fn append_lvz_and_remove_unused_artwork_preserves_remaining_archives() {
        fn fixture(name: &str) -> Package {
            use image::{ImageFormat, RgbaImage};
            let mut image = std::io::Cursor::new(Vec::new());
            RgbaImage::new(2, 2)
                .write_to(&mut image, ImageFormat::Png)
                .unwrap();
            let png = image.into_inner();
            let mut lvz = b"CONT".to_vec();
            put32(&mut lvz, 1);
            lvz.extend(b"CONT");
            put32(&mut lvz, png.len() as u32);
            put32(&mut lvz, 0);
            put32(&mut lvz, png.len() as u32);
            lvz.extend(name.as_bytes());
            lvz.push(0);
            lvz.extend(png);
            Package::import_lvz(&lvz).unwrap().0
        }

        let mut package = fixture("first.png");
        package.append(fixture("second.png"), 0).unwrap();
        assert_eq!(package.artwork.len(), 2);
        assert_eq!(
            crate::lvz::archive(&package.source_lvz)
                .unwrap()
                .files
                .len(),
            2
        );
        package.remove_unused_artwork(0).unwrap();
        assert_eq!(package.artwork[0].name, "second.png");
        let files = crate::lvz::archive(&package.source_lvz).unwrap().files;
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, "second.png");
        assert_eq!(Package::parse(&package.encode().unwrap()).unwrap(), package);
        package.remove_unused_artwork(0).unwrap();
        assert!(package.artwork.is_empty() && package.source_lvz.is_empty());
    }

    #[test]
    fn lvz_import_identifies_images_by_content_and_retains_other_entries() {
        use image::{DynamicImage, ImageFormat, RgbaImage};
        let image =
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(3, 2, image::Rgba([7, 8, 9, 255])));
        let mut archive = b"CONT".to_vec();
        put32(&mut archive, 5);
        for (name, format) in [
            ("damaged.png", None),
            ("preview.dat", Some(ImageFormat::Gif)),
            ("different.bmp", Some(ImageFormat::Jpeg)),
            ("sprite.tga", Some(ImageFormat::Tga)),
            ("readme.txt", None),
        ] {
            let mut encoded = std::io::Cursor::new(Vec::new());
            if let Some(format) = format {
                image.write_to(&mut encoded, format).unwrap();
            } else {
                encoded.get_mut().extend_from_slice(b"notes");
            }
            let data = encoded.into_inner();
            archive.extend_from_slice(b"CONT");
            put32(&mut archive, data.len() as u32);
            put32(&mut archive, 0);
            put32(&mut archive, data.len() as u32);
            archive.extend_from_slice(name.as_bytes());
            archive.push(0);
            archive.extend_from_slice(&data);
        }
        let (package, warnings) = Package::import_lvz(&archive).unwrap();
        assert_eq!(package.source_lvz, archive);
        assert_eq!(package.artwork.len(), 3);
        assert_eq!(package.artwork[0].name, "preview.dat");
        assert!(package
            .artwork
            .iter()
            .all(|art| super::super::blueprint::decode(&art.png)
                .unwrap()
                .dimensions()
                == (3, 2)));
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("damaged.png"));
        assert!(warnings[1].contains("readme.txt"));
    }

    #[test]
    fn roundtrip_and_invalid_reference() {
        let mut p = Package {
            artwork: vec![Artwork {
                name: "gate.png".into(),
                png: b"\x89PNG\r\n\x1a\n".to_vec(),
            }],
            placements: vec![Placement {
                id: 1,
                artwork: 0,
                x: -20,
                y: 123,
                order: 2,
                opacity: 255,
                solid: false,
                frames_x: 2,
                frames_y: 1,
                frame_time: 50,
                legacy: Some([3; 10]),
                scale_x: 150,
                scale_y: 75,
                rotation: 90,
            }],
            source_lvz: b"CONT".to_vec(),
        };
        let bytes = p.encode().unwrap();
        assert_eq!(Package::parse(&bytes).unwrap(), p);
        assert!(Package::parse(&bytes[..bytes.len() - 1]).is_err());
        p.placements[0].artwork = 1;
        assert!(p.encode().is_err());
    }
}
