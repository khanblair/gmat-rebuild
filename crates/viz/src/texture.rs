//! Safe, fixed-name loading for GMAT body and world-map textures.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{Image, ImageFormat as GpuiImageFormat, RenderImage, SvgRenderer};
use image::{ImageFormat, ImageReader, RgbaImage};

/// Maximum compressed file size accepted before a decoder is opened.
pub const MAX_TEXTURE_BYTES: u64 = 32 * 1024 * 1024;
/// Maximum width accepted by the texture decoder.
pub const MAX_TEXTURE_WIDTH: u32 = 8192;
/// Maximum height accepted by the texture decoder.
pub const MAX_TEXTURE_HEIGHT: u32 = 4096;
/// Maximum decoded pixels accepted by the texture decoder.
pub const MAX_TEXTURE_PIXELS: u64 = 16 * 1024 * 1024;

const BODY_TEXTURES: [(&str, &str); 12] = [
    ("sun", "Sun.jpg"),
    ("mercury", "Mercury_JPLCaltech.jpg"),
    ("venus", "Venus_BjornJonsson.jpg"),
    ("earth", "ModifiedBlueMarble.jpg"),
    ("luna", "Moon_HermesCelestiaMotherlode.jpg"),
    ("moon", "Moon_HermesCelestiaMotherlode.jpg"),
    ("mars", "Mars_JPLCaltechUSGS.jpg"),
    ("jupiter", "Jupiter_HermesCelestiaMotherlode.jpg"),
    ("saturn", "Saturn_gradiusCelestiaMotherlode.jpg"),
    ("uranus", "Uranus_JPLCaltech.jpg"),
    ("neptune", "Neptune_BjornJonsson.jpg"),
    ("pluto", "Pluto_JPLCaltech.jpg"),
];

/// Returns the GMAT texture filename for a celestial body, using GMAT's generic
/// texture for names outside the fixed table.
pub fn texture_filename(body_name: &str) -> Option<&'static str> {
    let name = body_name.to_ascii_lowercase();
    BODY_TEXTURES
        .iter()
        .find(|(body, _)| *body == name)
        .map(|(_, filename)| *filename)
        .or(Some("GenericCelestialBody.jpg"))
}

/// Resolves a body name against the fixed GMAT texture table.
pub fn texture_path_for_body(folder: &Path, body_name: &str) -> Option<PathBuf> {
    texture_filename(body_name).map(|filename| folder.join(filename))
}

/// Returns GMAT's Earth world-map texture inside the caller-provided folder.
pub fn world_map_path(folder: &Path) -> PathBuf {
    folder.join("ModifiedBlueMarble.jpg")
}

/// Checks the compressed-size and decoded-dimension caps without decoding pixels.
pub fn is_within_texture_limits(file_bytes: u64, width: u32, height: u32) -> bool {
    file_bytes <= MAX_TEXTURE_BYTES
        && width > 0
        && height > 0
        && width <= MAX_TEXTURE_WIDTH
        && height <= MAX_TEXTURE_HEIGHT
        && u64::from(width).saturating_mul(u64::from(height)) <= MAX_TEXTURE_PIXELS
}

/// Maps an equirectangular latitude and longitude to a source image texel.
/// Both edges represent the date line, and both poles map to the first or last row.
pub fn equirectangular_texel(
    latitude_deg: f64,
    longitude_deg: f64,
    width: u32,
    height: u32,
) -> Option<(u32, u32)> {
    if !latitude_deg.is_finite() || !longitude_deg.is_finite() || width == 0 || height == 0 {
        return None;
    }
    let latitude = latitude_deg.clamp(-90.0, 90.0);
    let longitude = longitude_deg.clamp(-180.0, 180.0);
    let x = (((longitude + 180.0) / 360.0) * f64::from(width)).floor() as u32;
    let y = (((90.0 - latitude) / 180.0) * f64::from(height - 1)).round() as u32;
    Some((x.min(width - 1), y.min(height - 1)))
}

/// Reads at most `limit` bytes. The reader is asked for one byte more than the limit,
/// so a longer input is seen and refused rather than read in full.
fn read_bounded(reader: impl Read, limit: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    (u64::try_from(bytes.len()).ok()? <= limit).then_some(bytes)
}

/// Checks a JPEG or PNG file before any pixel is decoded: format, file size, then
/// dimensions. Returns the format and the file's bytes, read with a hard cap.
fn checked_file(path: &Path) -> Option<(ImageFormat, Vec<u8>)> {
    let format = ImageFormat::from_path(path).ok()?;
    if !matches!(format, ImageFormat::Jpeg | ImageFormat::Png) {
        return None;
    }
    let file_bytes = std::fs::metadata(path).ok()?.len();
    if file_bytes > MAX_TEXTURE_BYTES {
        return None;
    }
    let (width, height) = ImageReader::open(path).ok()?.into_dimensions().ok()?;
    if !is_within_texture_limits(file_bytes, width, height) {
        return None;
    }
    let bytes = read_bounded(File::open(path).ok()?, MAX_TEXTURE_BYTES)?;
    Some((format, bytes))
}

/// Loads a capped JPEG or PNG into a GPUI render image.
/// File I/O, header inspection and pixel decoding all run in the caller's worker task.
pub fn load_render_image(path: &Path) -> Option<Arc<RenderImage>> {
    let (format, bytes) = checked_file(path)?;
    let gpui_format = match format {
        ImageFormat::Jpeg => GpuiImageFormat::Jpeg,
        ImageFormat::Png => GpuiImageFormat::Png,
        _ => return None,
    };
    Image::from_bytes(gpui_format, bytes)
        .to_image_data(SvgRenderer::new(Arc::new(())))
        .ok()
}

/// Loads a capped JPEG or PNG as RGBA pixels, for sampling on the CPU.
/// Runs in the caller's worker task, never on the interface thread.
pub fn load_body_pixels(path: &Path) -> Option<Arc<RgbaImage>> {
    let (format, bytes) = checked_file(path)?;
    let image = image::load_from_memory_with_format(&bytes, format).ok()?;
    Some(Arc::new(image.into_rgba8()))
}

#[cfg(test)]
#[path = "texture_tests.rs"]
mod tests;
