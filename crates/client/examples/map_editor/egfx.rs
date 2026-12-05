//! Native extended graphics: embedded PNGs and independent pixel placements.
use std::collections::BTreeSet;

const MAX_BYTES: usize = 256 * 1024 * 1024;
const MAX_ITEMS: usize = 65_536;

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
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Package {
    pub artwork: Vec<Artwork>,
    pub placements: Vec<Placement>,
    // Original LVZ retained until all legacy semantics can be migrated.
    pub source_lvz: Vec<u8>,
}

impl Package {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.artwork.len() > MAX_ITEMS || self.placements.len() > MAX_ITEMS {
            return Err("Too many EGFX items");
        }
        let mut size = self.source_lvz.len();
        for art in &self.artwork {
            if art.name.is_empty() || art.name.len() > 4096
                || !art.png.starts_with(b"\x89PNG\r\n\x1a\n")
            {
                return Err("Invalid EGFX artwork");
            }
            size = size.checked_add(art.png.len() + art.name.len() + 6)
                .ok_or("EGFX size overflow")?;
        }
        if size > MAX_BYTES {
            return Err("EGFX exceeds size limit");
        }
        let mut ids = BTreeSet::new();
        for p in &self.placements {
            if p.id == 0 || !ids.insert(p.id)
                || p.artwork as usize >= self.artwork.len()
                || p.order > 2 || p.frames_x == 0 || p.frames_y == 0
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
        out.extend_from_slice(&1u16.to_le_bytes());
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
        if read16(&mut r)? != 1 {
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
                .map_err(|_| "Invalid artwork name")?.to_owned();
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
            let legacy = match take(&mut r, 1)?[0] {
                0 => None,
                1 => Some(take(&mut r, 10)?.try_into().unwrap()),
                _ => return Err("Invalid legacy marker"),
            };
            if properties[2] > 1 {
                return Err("Invalid collision marker");
            }
            package.placements.push(Placement {
                id, artwork, x, y,
                order: properties[0], opacity: properties[1], solid: properties[2] != 0,
                frames_x, frames_y, frame_time, legacy,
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
    fn roundtrip_and_invalid_reference() {
        let mut p = Package {
            artwork: vec![Artwork { name: "gate.png".into(), png: b"\x89PNG\r\n\x1a\n".to_vec() }],
            placements: vec![Placement {
                id: 1, artwork: 0, x: -20, y: 123, order: 2, opacity: 255,
                solid: false, frames_x: 2, frames_y: 1, frame_time: 50,
                legacy: Some([3; 10]),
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
