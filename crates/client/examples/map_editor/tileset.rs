//! Native extension atlas. Legacy artwork remains in its original atlas.
pub const COLUMNS: u16 = 19;
pub const TILE: u16 = 16;
pub const FIRST_NATIVE: u16 = 256;
const WIDTH: u16 = COLUMNS * TILE;
const MAX_ROWS: u16 = 128;

pub struct Extension {
    pub rows: u16,
    pub pixels: Vec<u8>,
}

impl Extension {
    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() < 8 || !bytes.starts_with(b"ETZ\0") {
            return Err("Invalid ETZ header");
        }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        let rows = u16::from_le_bytes([bytes[6], bytes[7]]);
        if version != 1 || rows == 0 || rows > MAX_ROWS {
            return Err("Unsupported ETZ version or row count");
        }
        let expected = usize::from(WIDTH) * usize::from(rows) * usize::from(TILE) * 4;
        if bytes.len() - 8 != expected {
            return Err("Invalid ETZ pixel length");
        }
        Ok(Self {
            rows,
            pixels: bytes[8..].to_vec(),
        })
    }

    pub fn rect(&self, id: u16) -> Option<(u16, u16)> {
        let index = id.checked_sub(FIRST_NATIVE)?;
        if index >= self.rows * COLUMNS {
            return None;
        }
        Some(((index % COLUMNS) * TILE, (index / COLUMNS) * TILE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_rows_preserve_native_id_order() {
        let mut bytes = b"ETZ\0".to_vec();
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.resize(8 + usize::from(WIDTH) * 32 * 4, 0);
        let atlas = Extension::parse(&bytes).unwrap();
        assert_eq!(atlas.rect(255), None);
        assert_eq!(atlas.rect(256), Some((0, 0)));
        assert_eq!(atlas.rect(274), Some((288, 0)));
        assert_eq!(atlas.rect(275), Some((0, 16)));
        assert_eq!(atlas.rect(294), None);
        bytes.pop();
        assert!(Extension::parse(&bytes).is_err());
    }
}
