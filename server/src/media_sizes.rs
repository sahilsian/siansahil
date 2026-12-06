//! Smaller copies of photos (for map squares, gallery cards and page images), so visitors
//! don't download full-size scans. JPEGs are decoded at a reduced scale straight from the
//! file (down to 1/8), so even a 10800 × 14400 scan needs little memory.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GrayImage, ImageFormat, RgbImage};

/// The widths the website asks for; anything else is rounded up to one of these.
pub const WIDTHS: [u32; 3] = [400, 1000, 2000];
/// Non-JPEG photos larger than this aren't decoded (they'd need too much memory).
const MAX_PIXELS: u64 = 60_000_000;
const QUALITY: u8 = 82;

/// The allowed width for a requested one: the smallest that's at least as wide.
pub fn snap_width(requested: u32) -> u32 {
    WIDTHS.iter().copied().find(|w| *w >= requested).unwrap_or(WIDTHS[WIDTHS.len() - 1])
}

/// A JPEG at most `width` pixels wide (height in proportion). `Ok(None)` when the photo
/// is already that small, so the original should be used as it is.
pub fn resize(bytes: &[u8], width: u32) -> Result<Option<Vec<u8>>, String> {
    let format = image::guess_format(bytes).map_err(|e| format!("not a photo: {e}"))?;
    let img = match format {
        ImageFormat::Jpeg => decode_jpeg_scaled(bytes, width)?,
        _ => {
            let size = imagesize::blob_size(bytes).map_err(|e| format!("unreadable size: {e:?}"))?;
            if (size.width as u64) * (size.height as u64) > MAX_PIXELS {
                return Err(format!("{} x {} is too large to resize", size.width, size.height));
            }
            image::load_from_memory(bytes).map_err(|e| format!("couldn't read the photo: {e}"))?
        }
    };
    if img.width() <= width {
        return Ok(None);
    }
    let small = img.resize(width, u32::MAX, FilterType::Lanczos3);
    // Transparent PNGs go onto white (JPEG has no transparency).
    let rgb = match small {
        DynamicImage::ImageRgba8(rgba) => {
            let mut out = RgbImage::new(rgba.width(), rgba.height());
            for (o, p) in out.pixels_mut().zip(rgba.pixels()) {
                let a = p[3] as u32;
                for c in 0..3 {
                    o[c] = ((p[c] as u32 * a + 255 * (255 - a)) / 255) as u8;
                }
            }
            out
        }
        other => other.to_rgb8(),
    };
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(Cursor::new(&mut out), QUALITY)
        .encode_image(&rgb)
        .map_err(|e| format!("couldn't save the small copy: {e}"))?;
    Ok(Some(out))
}

/// Decode a JPEG at the smallest built-in scale (1/1, 1/2, 1/4 or 1/8) that's still at
/// least `width` wide.
fn decode_jpeg_scaled(bytes: &[u8], width: u32) -> Result<DynamicImage, String> {
    let mut decoder = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    decoder.read_info().map_err(|e| format!("couldn't read the photo: {e}"))?;
    let info = decoder.info().ok_or("couldn't read the photo")?;
    let (w, h) = (info.width as u32, info.height as u32);
    if w > width {
        let target_h = ((h as u64 * width as u64) / w as u64).max(1) as u32;
        decoder
            .scale(width.min(u16::MAX as u32) as u16, target_h.min(u16::MAX as u32) as u16)
            .map_err(|e| format!("couldn't scale the photo: {e}"))?;
    }
    let pixels = decoder.decode().map_err(|e| format!("couldn't read the photo: {e}"))?;
    let info = decoder.info().ok_or("couldn't read the photo")?;
    let (w, h) = (info.width as u32, info.height as u32);
    match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => {
            RgbImage::from_raw(w, h, pixels).map(DynamicImage::ImageRgb8).ok_or_else(|| "bad photo data".to_string())
        }
        jpeg_decoder::PixelFormat::L8 => {
            GrayImage::from_raw(w, h, pixels).map(DynamicImage::ImageLuma8).ok_or_else(|| "bad photo data".to_string())
        }
        jpeg_decoder::PixelFormat::CMYK32 => {
            // Print-ready CMYK files: convert simply to RGB.
            let rgb: Vec<u8> = pixels
                .chunks_exact(4)
                .flat_map(|p| {
                    let k = 255 - p[3] as u32;
                    [(255 - p[0] as u32) * k / 255, (255 - p[1] as u32) * k / 255, (255 - p[2] as u32) * k / 255].map(|v| v as u8)
                })
                .collect();
            RgbImage::from_raw(w, h, rgb).map(DynamicImage::ImageRgb8).ok_or_else(|| "bad photo data".to_string())
        }
        other => Err(format!("unsupported photo colours ({other:?})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let img = RgbImage::from_fn(w, h, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 128]));
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(Cursor::new(&mut out), 90).encode_image(&img).unwrap();
        out
    }

    #[test]
    fn big_photos_shrink_to_the_width_and_keep_their_shape() {
        let small = resize(&jpeg(3000, 4000), 400).unwrap().expect("made smaller");
        let out = image::load_from_memory(&small).unwrap();
        assert_eq!((out.width(), out.height()), (400, 533));
        assert!(resize(&jpeg(300, 200), 400).unwrap().is_none(), "already small: use the original");
    }

    #[test]
    fn pngs_and_widths() {
        let png = {
            let img = image::RgbaImage::from_pixel(1200, 600, image::Rgba([0, 0, 0, 0]));
            let mut out = Vec::new();
            img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
            out
        };
        let small = image::load_from_memory(&resize(&png, 1000).unwrap().unwrap()).unwrap().to_rgb8();
        assert_eq!(small.dimensions(), (1000, 500));
        assert_eq!(small.get_pixel(0, 0).0, [255, 255, 255], "transparent goes white");
        assert!(resize(b"not a photo", 400).is_err());
        assert_eq!(snap_width(300), 400);
        assert_eq!(snap_width(401), 1000);
        assert_eq!(snap_width(9999), 2000);
    }
}
