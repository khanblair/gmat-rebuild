//! Sphere mapping for the orbit view's body: which texel of the body's equirectangular
//! texture shows at each disc pixel, as seen from the camera. Plain f32 and f64 maths,
//! no GPUI types.
//!
//! Disc coordinates are screen units: `u` runs right, `v` runs up, and the body's edge
//! is at radius 1. The camera (see `OrbitCamera::project`) turns the orbit frame by
//! `yaw` about the z axis, then tilts it by `pitch` about the x axis. The inverse of
//! those two turns maps a disc point to a point on the body.

use image::RgbaImage;

use crate::texture::equirectangular_texel;

/// Largest side of the disc image, in pixels.
pub const DISC_MAX_SIDE: u32 = 512;
/// Disc sides round up to a multiple of this, so small size changes reuse the image.
pub const DISC_SIDE_STEP: u32 = 64;
/// Brightness at the limb, where the disc edge is. The centre is 1.0.
const LIMB_SHADE: f32 = 0.6;

/// Side of the disc image, in pixels, for a body `diameter_px` pixels across.
pub fn disc_side(diameter_px: f32) -> u32 {
    let wanted = if diameter_px.is_finite() {
        diameter_px.ceil().max(0.0) as u32
    } else {
        0
    };
    wanted
        .div_ceil(DISC_SIDE_STEP)
        .max(1)
        .saturating_mul(DISC_SIDE_STEP)
        .min(DISC_MAX_SIDE)
}

/// The camera's rotation, with its sines and cosines taken once for a whole disc.
#[derive(Debug, Clone, Copy)]
struct Orientation {
    sin_yaw: f32,
    cos_yaw: f32,
    sin_pitch: f32,
    cos_pitch: f32,
}

impl Orientation {
    fn new(yaw: f32, pitch: f32) -> Self {
        let (sin_yaw, cos_yaw) = yaw.sin_cos();
        let (sin_pitch, cos_pitch) = pitch.sin_cos();
        Self {
            sin_yaw,
            cos_yaw,
            sin_pitch,
            cos_pitch,
        }
    }

    /// The unit vector on the body under disc point (`u`, `v`), in the orbit frame.
    /// None outside the disc.
    fn point(self, u: f32, v: f32) -> Option<[f32; 3]> {
        let r2 = u * u + v * v;
        if r2.is_nan() || r2 > 1.0 {
            return None;
        }
        // Distance towards the camera on the front of the body.
        let toward = (1.0 - r2).max(0.0).sqrt();
        // Undo the pitch: screen height and depth become the orbit frame's y1 and z.
        let y1 = v * self.sin_pitch - toward * self.cos_pitch;
        let z = v * self.cos_pitch + toward * self.sin_pitch;
        // Undo the yaw: screen x and y1 become the world x and y.
        let x = u * self.cos_yaw + y1 * self.sin_yaw;
        let y = -u * self.sin_yaw + y1 * self.cos_yaw;
        Some([x, y, z])
    }
}

/// Latitude and longitude, in degrees, of a unit vector. The z axis is the pole axis,
/// and longitude 0 is the +x axis. Longitude is in (-180, 180].
pub fn lat_lon_deg(point: [f32; 3]) -> (f64, f64) {
    let latitude = f64::from(point[2].clamp(-1.0, 1.0)).asin().to_degrees();
    let longitude = f64::from(point[1]).atan2(f64::from(point[0])).to_degrees();
    (latitude, longitude)
}

/// Brightness of the disc at (`u`, `v`): 1.0 at the centre, falling to `LIMB_SHADE` at the edge.
pub fn limb_shade(u: f32, v: f32) -> f32 {
    let toward = (1.0 - u * u - v * v).max(0.0).sqrt();
    LIMB_SHADE + (1.0 - LIMB_SHADE) * toward
}

/// Coverage of a pixel centre at (`u`, `v`) for a disc `side` pixels across: 1 inside
/// the edge, 0 outside, and a one-pixel ramp across the edge.
fn coverage(u: f32, v: f32, side: u32) -> f32 {
    let r = (u * u + v * v).sqrt();
    ((1.0 - r) * side as f32 * 0.5 + 0.5).clamp(0.0, 1.0)
}

/// Colour of the texture at a latitude and longitude, as straight RGB.
fn texel_rgb(texture: &RgbaImage, latitude: f64, longitude: f64) -> [u8; 3] {
    let (width, height) = texture.dimensions();
    let Some((x, y)) = equirectangular_texel(latitude, longitude, width, height) else {
        return [0; 3];
    };
    let [red, green, blue, _] = texture.get_pixel(x, y).0;
    [red, green, blue]
}

/// Multiplies a colour channel by `factor`, rounding and clamping to 0..=255.
fn scaled(channel: u8, factor: f32) -> u8 {
    (f32::from(channel) * factor).round().clamp(0.0, 255.0) as u8
}

/// Renders the body as `side` by `side` pixels, in BGRA with straight alpha, as seen
/// from the camera at `yaw` and `pitch`. Pixels off the disc are transparent, and the
/// edge is anti-aliased over one pixel.
pub fn render_disc(texture: &RgbaImage, yaw: f32, pitch: f32, side: u32) -> Vec<u8> {
    let orientation = Orientation::new(yaw, pitch);
    let pixels = side as usize;
    let mut out = vec![0u8; pixels * pixels * 4];
    let step = 2.0 / side.max(1) as f32;
    for row in 0..side {
        let v = 1.0 - (row as f32 + 0.5) * step;
        for col in 0..side {
            let u = (col as f32 + 0.5) * step - 1.0;
            let Some(point) = orientation.point(u, v) else {
                continue;
            };
            let (latitude, longitude) = lat_lon_deg(point);
            let [red, green, blue] = texel_rgb(texture, latitude, longitude);
            let shade = limb_shade(u, v);
            let at = (row as usize * pixels + col as usize) * 4;
            out[at..at + 4].copy_from_slice(&[
                scaled(blue, shade),
                scaled(green, shade),
                scaled(red, shade),
                scaled(255, coverage(u, v, side)),
            ]);
        }
    }
    out
}

#[cfg(test)]
#[path = "orbit_sphere_tests.rs"]
mod tests;
