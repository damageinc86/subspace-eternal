//! Which pixels of a tileset picture show anything (owner, 2026-12-28:
//! walls are as solid as they look). Pure black is see-through, as drawn.
//!
//! Only what tilesets use: Windows BMP with 1, 4, 8, 16, 24 or 32 bits,
//! plain or RLE8. Kept here, and not in the client, because walls belong to
//! the rules and `sim` has no dependencies.

/// A 16 x 16 tile: row by row, bit `x` set where a pixel shows.
pub type Tile = [u16; 16];
/// Every pixel shows.
pub const FULL: Tile = [0xFFFF; 16];

const COLUMNS: usize = 19;
const TILE: usize = 16;

fn u16_at(b: &[u8], i: usize) -> Option<usize> {
    let s = b.get(i..i + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]) as usize)
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    let s = b.get(i..i + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// The pictures of tile ids 1 to 161 (index 0 = id 1). A tile outside the
/// picture is full. `None` if there is no picture; whole squares if there
/// is one of a kind that isn't read here.
pub fn wall_tiles(bytes: &[u8]) -> Option<Vec<Tile>> {
    if !bytes.starts_with(b"BM") {
        return None;
    }
    let Some((width, height, shows)) = read(bytes) else {
        return Some(vec![FULL; 161]);
    };
    let tile = |i: usize| {
        let (x0, y0) = (i % COLUMNS * TILE, i / COLUMNS * TILE);
        if x0 + TILE > width || y0 + TILE > height {
            return FULL;
        }
        core::array::from_fn(|y| {
            (0..TILE).fold(0, |row, x| {
                row | u16::from(shows[(y0 + y) * width + x0 + x]) << x
            })
        })
    };
    Some((0..161).map(tile).collect())
}

/// Width, height and, from the top left, whether each pixel shows.
fn read(b: &[u8]) -> Option<(usize, usize, Vec<bool>)> {
    let start = u32_at(b, 10)? as usize;
    let header = u32_at(b, 14)? as usize;
    if header < 40 {
        return None;
    }
    let width = u32_at(b, 18)? as i32;
    let tall = u32_at(b, 22)? as i32;
    let bits = u16_at(b, 28)?;
    let packing = u32_at(b, 30)?;
    // No tileset is anywhere near this big; a damaged file may say so.
    if !(1..=4096).contains(&width) || tall == 0 || tall.unsigned_abs() > 4096 {
        return None;
    }
    let (w, h) = (width as usize, tall.unsigned_abs() as usize);
    let mut out = vec![false; w * h];
    // Rows are stored from the bottom up unless the height is negative.
    let row = |y: usize| if tall > 0 { h - 1 - y } else { y };
    let data = b.get(start..)?;

    if bits <= 8 {
        let colours = match u32_at(b, 46)? as usize {
            0 => 1 << bits,
            n => n.min(256),
        };
        let palette = b.get(14 + header..)?;
        let mut shown = [false; 256];
        for (i, s) in shown.iter_mut().enumerate().take(colours) {
            *s = palette.get(i * 4..i * 4 + 3)?.iter().any(|&c| c != 0);
        }
        match (bits, packing) {
            (8, 1) => unpack_rle8(data, w, h, |x, y, c| {
                out[row(y) * w + x] = shown[c as usize];
            }),
            (1 | 4 | 8, 0) => {
                let stride = (w * bits).div_ceil(32) * 4;
                for y in 0..h {
                    let line = data.get(y * stride..(y + 1) * stride)?;
                    for x in 0..w {
                        let at = x * bits;
                        let c = line[at / 8] >> (8 - bits - at % 8) & (0xFFu8 >> (8 - bits));
                        out[row(y) * w + x] = shown[c as usize];
                    }
                }
            }
            _ => return None,
        }
        return Some((w, h, out));
    }

    let mask = match (bits, packing) {
        (16, 0) => 0x7FFF,
        (24, 0) | (32, 0) => 0x00FF_FFFF,
        // Channel masks, right after the 40 bytes every header starts with.
        (16 | 32, 3 | 6) => u32_at(b, 54)? | u32_at(b, 58)? | u32_at(b, 62)?,
        _ => return None,
    };
    let size = bits / 8;
    let stride = (w * size).div_ceil(4) * 4;
    for y in 0..h {
        let line = data.get(y * stride..(y + 1) * stride)?;
        for x in 0..w {
            let v = line[x * size..(x + 1) * size]
                .iter()
                .rev()
                .fold(0u32, |v, &c| v << 8 | u32::from(c));
            out[row(y) * w + x] = v & mask != 0;
        }
    }
    Some((w, h, out))
}

/// Run-length packed 8-bit rows. Pixels the file skips keep colour 0, as
/// does everything after a cut-off end.
fn unpack_rle8(d: &[u8], w: usize, h: usize, mut put: impl FnMut(usize, usize, u8)) {
    for y in 0..h {
        for x in 0..w {
            put(x, y, 0);
        }
    }
    let (mut x, mut y, mut i) = (0, 0, 0);
    while let (Some(&n), Some(&c)) = (d.get(i), d.get(i + 1)) {
        i += 2;
        let mut set = |x: &mut usize, c| {
            if *x < w && y < h {
                put(*x, y, c);
            }
            *x += 1;
        };
        match (n, c) {
            (0, 0) => (x, y) = (0, y + 1),
            (0, 1) => return,
            (0, 2) => {
                let (Some(&dx), Some(&dy)) = (d.get(i), d.get(i + 1)) else {
                    return;
                };
                (x, y) = (x + dx as usize, y + dy as usize);
                i += 2;
            }
            (0, n) => {
                for k in 0..n as usize {
                    let Some(&c) = d.get(i + k) else { return };
                    set(&mut x, c);
                }
                i += (n as usize).next_multiple_of(2);
            }
            (n, c) => (0..n).for_each(|_| set(&mut x, c)),
        }
        if y >= h {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 304 x 160 picture of `bits` bits, black but for the pixel (17, 2).
    fn picture(bits: u16, top_down: bool) -> Vec<u8> {
        let (w, h) = (304usize, 160usize);
        let colours = if bits <= 8 { 1usize << bits } else { 0 };
        let start = 54 + colours * 4;
        let stride = (w * bits as usize).div_ceil(32) * 4;
        let mut b = vec![0u8; start + stride * h];
        b[..2].copy_from_slice(b"BM");
        b[10..14].copy_from_slice(&(start as u32).to_le_bytes());
        b[14] = 40;
        b[18..22].copy_from_slice(&(w as i32).to_le_bytes());
        let tall = if top_down { -(h as i32) } else { h as i32 };
        b[22..26].copy_from_slice(&tall.to_le_bytes());
        b[28..30].copy_from_slice(&bits.to_le_bytes());
        if colours > 0 {
            b[54 + 4] = 9; // colour 1 isn't black
        }
        let y = if top_down { 2 } else { h - 3 };
        let at = start + y * stride + 17 * bits as usize / 8;
        b[at] |= if bits <= 8 {
            1 << (8 - bits as usize - 17 * bits as usize % 8)
        } else {
            1
        };
        b
    }

    #[test]
    fn every_depth_finds_the_one_pixel() {
        for bits in [1, 4, 8, 16, 24, 32] {
            for top_down in [false, true] {
                let t = wall_tiles(&picture(bits, top_down)).unwrap();
                for (i, tile) in t.iter().enumerate() {
                    let mut want = [0; 16];
                    if i == 1 {
                        want[2] = 1 << 1;
                    }
                    assert_eq!(*tile, want, "{bits} bits, tile {i}");
                }
            }
        }
    }

    #[test]
    fn damaged_pictures_are_refused_or_read_but_never_crash() {
        let good = include_bytes!("../../../assets/graphics/tiles.bm2");
        assert!(wall_tiles(good).is_some());
        for cut in (0..good.len()).step_by(97) {
            let _ = wall_tiles(&good[..cut]);
        }
        let mut seed = 1u32;
        for _ in 0..2000 {
            let mut b = good.to_vec();
            for _ in 0..4 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let at = seed as usize >> 8;
                let range = if seed & 1 == 0 { 60 } else { b.len() };
                b[at % range] = seed as u8;
            }
            let _ = wall_tiles(&b);
        }
    }
}
