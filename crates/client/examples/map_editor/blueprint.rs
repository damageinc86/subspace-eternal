//! Offline blueprint rasterization. No network or AI dependencies.
use super::document::Position;
use image::{ImageFormat, ImageReader, RgbaImage};
use std::io::Cursor;

pub fn decode(bytes: &[u8]) -> Result<RgbaImage, String> {
    decode_format(bytes, ImageFormat::Png)
}

pub(super) fn decode_format(bytes: &[u8], format: ImageFormat) -> Result<RgbaImage, String> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    reader
        .decode()
        .map(|im| im.to_rgba8())
        .map_err(|e| e.to_string())
}

/// Fit the reference into the canvas without stretching. Transparent pixels
/// are always empty. A tile is structural when at least one quarter of its
/// source footprint matches the selected luminance threshold.
pub fn rasterize(
    image: &RgbaImage,
    edge: u16,
    threshold: u8,
    dark_walls: bool,
    color: Option<([u8; 3], u8)>,
) -> Vec<(Position, u8)> {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 || !matches!(edge, 512 | 1024) {
        return Vec::new();
    }
    let edge = u32::from(edge);
    let longest = u64::from(w.max(h));
    let tw = (u64::from(w) * u64::from(edge) / longest).max(1) as u32;
    let th = (u64::from(h) * u64::from(edge) / longest).max(1) as u32;
    let ox = (edge - tw) / 2;
    let oy = (edge - th) / 2;
    let mut result = Vec::new();
    for y in 0..th {
        let y0 = y * h / th;
        let y1 = ((y + 1) * h).div_ceil(th).min(h);
        for x in 0..tw {
            let x0 = x * w / tw;
            let x1 = ((x + 1) * w).div_ceil(tw).min(w);
            let mut hits = 0u64;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let [r, g, b, a] = image.get_pixel(xx, yy).0;
                    let luma =
                        (299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b)) / 1000;
                    let matches = if let Some((target, tolerance)) = color {
                        [r, g, b]
                            .iter()
                            .zip(target)
                            .all(|(&v, t)| v.abs_diff(t) <= tolerance)
                    } else if dark_walls {
                        luma <= u32::from(threshold)
                    } else {
                        luma >= u32::from(threshold)
                    };
                    if a >= 128 && matches {
                        hits += 1;
                    }
                }
            }
            let area = u64::from(x1 - x0) * u64::from(y1 - y0);
            if hits * 4 >= area {
                result.push((((ox + x) as u16, (oy + y) as u16), 1));
            }
        }
    }
    result
}

#[derive(Clone, Copy, Default)]
pub struct Cleanup {
    pub min_component: usize,
    pub close_gap: usize,
    pub thicken: bool,
}

/// Cleanup is deterministic and operates on a fresh copy of rasterized geometry.
/// Gap repair only bridges collinear wall ends, never an unbounded flood fill.
pub fn cleanup(edge: u16, cells: &[(Position, u8)], settings: Cleanup) -> Vec<(Position, u8)> {
    let n = usize::from(edge);
    if n == 0 {
        return Vec::new();
    }
    let mut mask = vec![false; n * n];
    for &((x, y), id) in cells {
        if x < edge && y < edge && id != 0 {
            mask[usize::from(y) * n + usize::from(x)] = true;
        }
    }
    if settings.min_component > 1 {
        let mut seen = vec![false; mask.len()];
        for start in 0..mask.len() {
            if !mask[start] || seen[start] {
                continue;
            }
            let mut component = vec![start];
            seen[start] = true;
            let mut cursor = 0;
            while cursor < component.len() {
                let i = component[cursor];
                cursor += 1;
                let (x, y) = (i % n, i / n);
                for yy in y.saturating_sub(1)..=(y + 1).min(n - 1) {
                    for xx in x.saturating_sub(1)..=(x + 1).min(n - 1) {
                        let j = yy * n + xx;
                        if mask[j] && !seen[j] {
                            seen[j] = true;
                            component.push(j);
                        }
                    }
                }
            }
            if component.len() < settings.min_component {
                for i in component {
                    mask[i] = false;
                }
            }
        }
    }
    if settings.close_gap > 0 {
        let original = mask.clone();
        let gap = settings.close_gap.min(8);
        for y in 0..n {
            for x in 0..n {
                if !original[y * n + x] {
                    continue;
                }
                for d in 2..=gap + 1 {
                    if x + d < n
                        && original[y * n + x + d]
                        && (1..d).all(|k| !original[y * n + x + k])
                    {
                        for k in 1..d {
                            mask[y * n + x + k] = true;
                        }
                    }
                    if y + d < n
                        && original[(y + d) * n + x]
                        && (1..d).all(|k| !original[(y + k) * n + x])
                    {
                        for k in 1..d {
                            mask[(y + k) * n + x] = true;
                        }
                    }
                }
            }
        }
    }
    if settings.thicken {
        let original = mask.clone();
        for y in 0..n {
            for x in 0..n {
                if original[y * n + x] {
                    for (xx, yy) in [
                        (x.wrapping_sub(1), y),
                        (x + 1, y),
                        (x, y.wrapping_sub(1)),
                        (x, y + 1),
                    ] {
                        if xx < n && yy < n {
                            mask[yy * n + xx] = true;
                        }
                    }
                }
            }
        }
    }
    mask.into_iter()
        .enumerate()
        .filter_map(|(i, wall)| wall.then_some((((i % n) as u16, (i / n) as u16), 1)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn preserves_aspect_ratio_and_transparency() {
        let mut image = RgbaImage::from_pixel(4, 2, Rgba([255, 255, 255, 0]));
        image.put_pixel(0, 0, Rgba([0, 0, 0, 255]));
        let cells = rasterize(&image, 512, 128, true, None);
        assert_eq!(cells.len(), 128 * 128);
        assert_eq!(cells.first(), Some(&((0, 128), 1)));
        assert!(cells
            .iter()
            .all(|&((x, y), _)| x < 128 && (128..256).contains(&y)));
        assert!(rasterize(&image, 512, 128, false, None).is_empty());
    }

    #[test]
    fn removes_specks_and_bridges_small_gaps() {
        let cells = vec![
            ((1, 1), 1),
            ((5, 5), 1),
            ((6, 5), 1),
            ((8, 5), 1),
            ((9, 5), 1),
        ];
        let result = cleanup(
            16,
            &cells,
            Cleanup {
                min_component: 2,
                close_gap: 1,
                thicken: false,
            },
        );
        assert!(!result.contains(&((1, 1), 1)));
        assert!(result.contains(&((7, 5), 1)));
        assert_eq!(result.len(), 5);
    }

    #[test]
    fn color_matching_excludes_other_colors() {
        let mut image = RgbaImage::from_pixel(2, 1, Rgba([255, 0, 0, 255]));
        image.put_pixel(1, 0, Rgba([0, 255, 0, 255]));
        let cells = rasterize(&image, 512, 128, true, Some(([255, 0, 0], 5)));
        assert_eq!(cells.len(), 256 * 256);
    }

    #[test]
    fn rejects_invalid_png() {
        assert!(decode(b"not a png").is_err());
    }
}
