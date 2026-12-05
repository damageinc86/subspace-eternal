//! Offline blueprint rasterization. No network or AI dependencies.
use super::document::Position;
use image::{ImageFormat, ImageReader, RgbaImage};
use std::io::Cursor;

pub fn decode(bytes: &[u8]) -> Result<RgbaImage, String> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map(|im| im.to_rgba8()).map_err(|e| e.to_string())
}

/// Fit the reference into the canvas without stretching. Transparent pixels
/// are always empty. A tile is structural when at least one quarter of its
/// source footprint matches the selected luminance threshold.
pub fn rasterize(
    image: &RgbaImage,
    edge: u16,
    threshold: u8,
    dark_walls: bool,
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
                    let luma = (299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b)) / 1000;
                    if a >= 128 && if dark_walls { luma <= u32::from(threshold) } else { luma >= u32::from(threshold) } {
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

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn preserves_aspect_ratio_and_transparency() {
        let mut image = RgbaImage::from_pixel(4, 2, Rgba([255, 255, 255, 0]));
        image.put_pixel(0, 0, Rgba([0, 0, 0, 255]));
        let cells = rasterize(&image, 512, 128, true);
        assert_eq!(cells.len(), 128 * 128);
        assert_eq!(cells.first(), Some(&((0, 128), 1)));
        assert!(cells.iter().all(|&((x, y), _)| x < 128 && (128..256).contains(&y)));
        assert!(rasterize(&image, 512, 128, false).is_empty());
    }

    #[test]
    fn rejects_invalid_png() {
        assert!(decode(b"not a png").is_err());
    }
}
