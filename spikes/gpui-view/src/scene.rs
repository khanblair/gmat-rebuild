//! Point cloud data, camera maths and the CPU pixel renderer.
//!
//! Units: the central body has radius 1. Everything here is plain `f32` maths
//! with no GPUI types, so the cost of this part is easy to see.

use std::f32::consts::TAU;

/// Number of orbits the points are spread over.
pub const ORBITS: usize = 10;
/// Radius of the central body.
pub const BODY_RADIUS: f32 = 1.0;
/// Distance from the camera to the body centre.
const CAMERA_DISTANCE: f32 = 14.0;
/// Half the height of the scene, in body radii, at zoom 1.
const SCENE_EXTENT: f32 = 6.5;

/// Orbit colors: the dark-theme chart series from `docs/ui-tokens.md`.
pub const PALETTE: [[u8; 3]; 5] = [
    [0x56, 0xB4, 0xE9],
    [0xE6, 0x9F, 0x00],
    [0x2F, 0xBF, 0x95],
    [0xE0, 0x8B, 0xB8],
    [0xF0, 0xE4, 0x42],
];

/// The `space` token from `docs/ui-tokens.md`, as RGB.
pub const SPACE_RGB: [u8; 3] = [0x05, 0x07, 0x0A];

/// Small xorshift generator, so the cloud is the same on every run.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A value in `[0, 1)`.
    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// The points, as separate arrays so the projection loop reads them in order.
pub struct Cloud {
    x: Vec<f32>,
    y: Vec<f32>,
    z: Vec<f32>,
    orbit: Vec<u8>,
}

impl Cloud {
    /// `total` points on `ORBITS` ellipses of different size, shape and tilt.
    /// Each point sits on its ellipse with a small random offset, so an orbit
    /// reads as a thin band of dust rather than a line.
    pub fn generate(total: usize) -> Self {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let mut cloud = Self {
            x: Vec::with_capacity(total),
            y: Vec::with_capacity(total),
            z: Vec::with_capacity(total),
            orbit: Vec::with_capacity(total),
        };
        for k in 0..ORBITS {
            let share = total / ORBITS + if k + 1 == ORBITS { total % ORBITS } else { 0 };
            let a = 1.9 + 4.4 * k as f32 / (ORBITS - 1) as f32;
            let e = 0.35 * rng.unit();
            let b = a * (1.0 - e * e).sqrt();
            let (si, ci) = (1.9 * rng.unit()).sin_cos();
            let (so, co) = (TAU * rng.unit()).sin_cos();
            let (sw, cw) = (TAU * rng.unit()).sin_cos();
            let spread = 0.03 * a;
            for _ in 0..share {
                let (se, ce) = (TAU * rng.unit()).sin_cos();
                let px = a * (ce - e) + (rng.unit() - 0.5) * spread;
                let py = b * se + (rng.unit() - 0.5) * spread;
                let pz = (rng.unit() - 0.5) * spread;
                // Perifocal frame to world frame: argument of periapsis,
                // inclination, ascending node.
                let x =
                    px * (co * cw - so * sw * ci) - py * (co * sw + so * cw * ci) + pz * so * si;
                let y =
                    px * (so * cw + co * sw * ci) - py * (so * sw - co * cw * ci) - pz * co * si;
                let z = px * (sw * si) + py * (cw * si) + pz * ci;
                cloud.x.push(x);
                cloud.y.push(y);
                cloud.z.push(z);
                cloud.orbit.push(k as u8);
            }
        }
        cloud
    }

    pub fn len(&self) -> usize {
        self.x.len()
    }
}

/// Orbit camera: yaw around the world Z axis, pitch above the XY plane.
#[derive(Clone, Copy)]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: 0.6,
            pitch: 0.5,
            zoom: 1.0,
        }
    }
}

impl Camera {
    pub const MIN_ZOOM: f32 = 0.3;
    pub const MAX_ZOOM: f32 = 8.0;

    pub fn clamp(&mut self) {
        self.pitch = self.pitch.clamp(-1.55, 1.55);
        self.zoom = self.zoom.clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        self.yaw = self.yaw.rem_euclid(TAU);
    }
}

/// One projected point, in logical pixels from the top left of the view.
#[derive(Clone, Copy)]
pub struct Splat {
    pub x: f32,
    pub y: f32,
    /// 0.2 (far) to 1.0 (near).
    pub shade: f32,
    pub orbit: u8,
}

/// The central body on screen, in logical pixels.
#[derive(Clone, Copy)]
pub struct Body {
    pub x: f32,
    pub y: f32,
    pub r: f32,
}

/// Project every point. Points outside the view, and points hidden behind the
/// body, are dropped. `out` is cleared first and keeps its allocation.
pub fn project(cloud: &Cloud, cam: &Camera, width: f32, height: f32, out: &mut Vec<Splat>) -> Body {
    out.clear();
    let (sy, cy) = cam.yaw.sin_cos();
    let (sp, cp) = cam.pitch.sin_cos();
    let focal = 0.45 * width.min(height) * CAMERA_DISTANCE / SCENE_EXTENT * cam.zoom;
    let (mid_x, mid_y) = (width * 0.5, height * 0.5);
    let body_r2 = BODY_RADIUS * BODY_RADIUS;
    for i in 0..cloud.len() {
        let (x, y, z) = (cloud.x[i], cloud.y[i], cloud.z[i]);
        let x1 = x * cy - y * sy;
        let y1 = x * sy + y * cy;
        let screen_x = x1;
        let screen_y = y1 * sp + z * cp;
        // Distance towards the camera from the body centre.
        let toward = -y1 * cp + z * sp;
        if toward < 0.0 && screen_x * screen_x + screen_y * screen_y < body_r2 {
            continue;
        }
        let depth = CAMERA_DISTANCE - toward;
        if depth < 0.5 {
            continue;
        }
        let scale = focal / depth;
        let px = mid_x + screen_x * scale;
        let py = mid_y - screen_y * scale;
        if px < 0.0 || py < 0.0 || px >= width || py >= height {
            continue;
        }
        let shade = (0.35 + 0.65 * (toward + SCENE_EXTENT) / (2.0 * SCENE_EXTENT)).clamp(0.2, 1.0);
        out.push(Splat {
            x: px,
            y: py,
            shade,
            orbit: cloud.orbit[i],
        });
    }
    Body {
        x: mid_x,
        y: mid_y,
        r: focal / CAMERA_DISTANCE * BODY_RADIUS,
    }
}

/// Draws the scene into a BGRA byte buffer, the layout GPUI's `RenderImage`
/// expects. It keeps a background template between frames.
#[derive(Default)]
pub struct Raster {
    template: Vec<u8>,
    size: (u32, u32),
}

impl Raster {
    /// Render one frame at `width` by `height` device pixels. `scale` is device
    /// pixels per logical pixel; `splats` and `body` are in logical pixels.
    pub fn render(
        &mut self,
        width: u32,
        height: u32,
        splats: &[Splat],
        body: &Body,
        scale: f32,
        point_px: f32,
    ) -> Vec<u8> {
        if self.size != (width, height) {
            let pixel = [SPACE_RGB[2], SPACE_RGB[1], SPACE_RGB[0], 0xFF];
            self.template = pixel
                .iter()
                .copied()
                .cycle()
                .take(width as usize * height as usize * 4)
                .collect();
            self.size = (width, height);
        }
        let mut buf = self.template.clone();
        let (w, h) = (width as usize, height as usize);
        draw_body(&mut buf, w, h, body, scale);

        let size = (point_px * scale).round().max(1.0) as usize;
        let stride = w * 4;
        for s in splats {
            let x0 = (s.x * scale) as usize;
            let y0 = (s.y * scale) as usize;
            let [r, g, b] = PALETTE[usize::from(s.orbit) % PALETTE.len()];
            let (r, g, b) = (
                (f32::from(r) * s.shade) as u8,
                (f32::from(g) * s.shade) as u8,
                (f32::from(b) * s.shade) as u8,
            );
            for y in y0..(y0 + size).min(h) {
                let row = y * stride;
                for x in x0..(x0 + size).min(w) {
                    let i = row + x * 4;
                    buf[i] = buf[i].saturating_add(b);
                    buf[i + 1] = buf[i + 1].saturating_add(g);
                    buf[i + 2] = buf[i + 2].saturating_add(r);
                }
            }
        }
        buf
    }
}

/// A lit sphere: a disc whose brightness follows a fixed light direction.
fn draw_body(buf: &mut [u8], w: usize, h: usize, body: &Body, scale: f32) {
    let (cx, cy, r) = (body.x * scale, body.y * scale, body.r * scale);
    if r < 1.0 || w == 0 || h == 0 {
        return;
    }
    let y_min = (cy - r).floor().max(0.0) as usize;
    let y_max = ((cy + r).ceil().max(0.0) as usize).min(h - 1);
    let x_min = (cx - r).floor().max(0.0) as usize;
    let x_max = ((cx + r).ceil().max(0.0) as usize).min(w - 1);
    for y in y_min..=y_max {
        for x in x_min..=x_max {
            let nx = (x as f32 + 0.5 - cx) / r;
            let ny = (y as f32 + 0.5 - cy) / r;
            let d2 = nx * nx + ny * ny;
            if d2 > 1.0 {
                continue;
            }
            let nz = (1.0 - d2).sqrt();
            let light = ((-0.4 * nx - 0.5 * ny + 0.75 * nz) / 0.986).max(0.0);
            let shade = 0.2 + 0.8 * light;
            let i = (y * w + x) * 4;
            buf[i] = (181.0 * shade) as u8;
            buf[i + 1] = (170.0 * shade) as u8;
            buf[i + 2] = (160.0 * shade) as u8;
        }
    }
}
