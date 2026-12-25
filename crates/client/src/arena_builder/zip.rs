//! A small zip reader and writer for `.arena` packs: the writer stores
//! files as they are; the reader also takes deflated entries (as Windows'
//! "Compressed (zipped) folder" makes them).

/// Most a zip may hold: bytes when unpacked, and files (one from another
/// computer could else fill the memory).
pub const MOST_BYTES: usize = 256 << 20;
pub const MOST_FILES: usize = 2000;

/// The standard CRC-32 (as zip files use).
pub fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *t = c;
    }
    let mut crc = !0u32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// A zip holding `files` (name, bytes), stored as they are.
pub fn write(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    build(files, false)
}

/// A zip of `files`, stored or deflated.
pub(crate) fn build(files: &[(String, Vec<u8>)], deflate: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let crc = crc32(data);
        let (method, body) = if deflate {
            (8u16, miniz_oxide::deflate::compress_to_vec(data, 6))
        } else {
            (0u16, data.clone())
        };
        let offset = out.len() as u32;
        let header = |sig: u32, central: bool| {
            let mut h = Vec::new();
            h.extend_from_slice(&sig.to_le_bytes());
            if central {
                h.extend_from_slice(&20u16.to_le_bytes()); // made by
            }
            h.extend_from_slice(&20u16.to_le_bytes()); // needed
            h.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 names
            h.extend_from_slice(&method.to_le_bytes());
            h.extend_from_slice(&0u32.to_le_bytes()); // time, date
            h.extend_from_slice(&crc.to_le_bytes());
            h.extend_from_slice(&(body.len() as u32).to_le_bytes());
            h.extend_from_slice(&(data.len() as u32).to_le_bytes());
            h.extend_from_slice(&(name.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes()); // extra
            if central {
                h.extend_from_slice(&0u16.to_le_bytes()); // comment
                h.extend_from_slice(&0u16.to_le_bytes()); // disk
                h.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
                h.extend_from_slice(&0u32.to_le_bytes()); // external attrs
                h.extend_from_slice(&offset.to_le_bytes());
            }
            h.extend_from_slice(name.as_bytes());
            h
        };
        out.extend(header(0x0403_4b50, false));
        out.extend_from_slice(&body);
        central.extend(header(0x0201_4b50, true));
    }
    let start = out.len() as u32;
    let size = central.len() as u32;
    out.extend(central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]); // disks
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment
    out
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, String> {
    b.get(at..at + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| "The file is cut short.".to_owned())
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| "The file is cut short.".to_owned())
}

/// The files of a zip (name, bytes), in the zip's order. Folders are left
/// out.
pub fn read(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    const NOT_ZIP: &str = "This isn't a zip file.";
    // The end record: in the last 22 bytes plus up to 64 KiB of comment.
    let lo = bytes.len().saturating_sub(22 + 65_535);
    let end = (lo..bytes.len().saturating_sub(21))
        .rev()
        .find(|&i| bytes[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
        .ok_or(NOT_ZIP)?;
    let count = u16_at(bytes, end + 10)? as usize;
    let mut at = u32_at(bytes, end + 16)? as usize;
    if count > MOST_FILES {
        return Err("The file holds too many files.".into());
    }
    let mut all = 0;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if u32_at(bytes, at)? != 0x0201_4b50 {
            return Err(NOT_ZIP.into());
        }
        all += u32_at(bytes, at + 24)? as usize;
        if all > MOST_BYTES {
            return Err("The file is too large when unpacked.".into());
        }
        let method = u16_at(bytes, at + 10)?;
        let crc = u32_at(bytes, at + 16)?;
        let packed = u32_at(bytes, at + 20)? as usize;
        let size = u32_at(bytes, at + 24)? as usize;
        let name_len = u16_at(bytes, at + 28)? as usize;
        let extra = u16_at(bytes, at + 30)? as usize;
        let comment = u16_at(bytes, at + 32)? as usize;
        let local = u32_at(bytes, at + 42)? as usize;
        let name = bytes
            .get(at + 46..at + 46 + name_len)
            .ok_or("The file is cut short.")?;
        let name = String::from_utf8_lossy(name).replace('\\', "/");
        at += 46 + name_len + extra + comment;
        if u32_at(bytes, local)? != 0x0403_4b50 {
            return Err(NOT_ZIP.into());
        }
        let data_at =
            local + 30 + u16_at(bytes, local + 26)? as usize + u16_at(bytes, local + 28)? as usize;
        let body = bytes
            .get(data_at..data_at + packed)
            .ok_or("The file is cut short.")?;
        let data = match method {
            0 => body.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(body, size.max(1))
                .map_err(|_| format!("{name} can't be unpacked."))?,
            _ => return Err(format!("{name} is packed in a way this game can't read.")),
        };
        if name.ends_with('/') {
            continue;
        }
        if data.len() != size || crc32(&data) != crc {
            return Err(format!("{name} is damaged."));
        }
        out.push((name, data));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Vec<(String, Vec<u8>)> {
        vec![
            ("arena.txt".into(), b"name = x\n".to_vec()),
            (
                "graphics/trench/0w.png".into(),
                (0..=255u8).cycle().take(5000).collect(),
            ),
            ("empty.txt".into(), Vec::new()),
        ]
    }

    #[test]
    fn stored_zip_round_trips() {
        assert_eq!(read(&write(&files())).unwrap(), files());
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn deflated_entries_are_read() {
        assert_eq!(read(&build(&files(), true)).unwrap(), files());
    }

    #[test]
    fn garbage_is_refused() {
        assert!(read(b"not a zip at all").is_err());
        let mut z = write(&files());
        let n = z.len();
        z.truncate(n / 2);
        assert!(read(&z).is_err());
    }
}
