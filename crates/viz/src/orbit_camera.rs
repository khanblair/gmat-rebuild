//! Orbit camera: yaw, pitch, zoom and pan, the fit to the data, and the
//! projection of 3D points onto the view. Plain f32 maths with no GPUI types.
//!
//! Units: positions are in the engine's units (km for Earth-centred orbits).
//! The camera sits `DISTANCE_FACTOR` fit extents from the centre. At zoom 1 a
//! point `extent` away from the centre lands `FIT_SHARE` of the smaller view
//! side from the middle, whatever its direction, so the fit shows all of it.

use std::f32::consts::TAU;

/// Camera distance from the scene centre, in fit extents.
pub const DISTANCE_FACTOR: f32 = 4.0;
/// Largest offset from the middle of a point at the fit radius, as a share of the smaller view side.
/// It stays under half the side, so the fitted points stay on screen.
const FIT_SHARE: f32 = 0.45;
/// Closest and farthest zoom.
pub const MIN_ZOOM: f32 = 0.2;
pub const MAX_ZOOM: f32 = 40.0;
/// Largest pitch, in radians, either way from the orbit plane.
pub const PITCH_LIMIT: f32 = 1.5;
/// Largest pan, as a share of half the smaller view side, on each axis.
pub const PAN_LIMIT: f32 = 1.5;
/// Yaw and pitch of a view that has not been moved.
pub const DEFAULT_YAW: f32 = 0.6;
pub const DEFAULT_PITCH: f32 = 0.5;

/// One point after projection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projected {
    /// Pixels from the top left of the view.
    pub x: f32,
    pub y: f32,
    /// Distance from the centre towards the camera, in data units.
    pub toward: f32,
    /// True when the point is behind the central body.
    pub hidden: bool,
}

/// Camera state. `extent` is the radius of everything the view must show.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    /// Screen pan as a share of half the smaller view side, `[x, y]`.
    pub pan: [f32; 2],
    /// Radius of the data and the body, in data units.
    pub extent: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            zoom: 1.0,
            pan: [0.0, 0.0],
            extent: 1.0,
        }
    }
}

impl OrbitCamera {
    /// Sets the radius to show. Zoom and pan go back to the fit; the angles stay.
    /// A radius that is not finite and positive is treated as 1.
    pub fn fit(&mut self, extent: f64) {
        self.extent = if extent.is_finite() && extent > 0.0 {
            extent as f32
        } else {
            1.0
        };
        self.zoom = 1.0;
        self.pan = [0.0, 0.0];
    }

    /// Back to the default angles, and the fit.
    pub fn reset(&mut self) {
        self.yaw = DEFAULT_YAW;
        self.pitch = DEFAULT_PITCH;
        self.zoom = 1.0;
        self.pan = [0.0, 0.0];
    }

    /// Turns the view by `dyaw` and `dpitch` radians.
    pub fn rotate(&mut self, dyaw: f32, dpitch: f32) {
        self.yaw += dyaw;
        self.pitch += dpitch;
        self.clamp();
    }

    /// Multiplies the zoom by `factor`.
    pub fn zoom_by(&mut self, factor: f32) {
        self.zoom *= factor;
        self.clamp();
    }

    /// Moves the scene by `dx` and `dy`, in shares of half the smaller view side.
    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        self.pan[0] += dx;
        self.pan[1] += dy;
        self.clamp();
    }

    /// Keeps every angle, zoom and pan inside its limit.
    pub fn clamp(&mut self) {
        self.pitch = self.pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
        self.zoom = self.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.pan = self.pan.map(|p| p.clamp(-PAN_LIMIT, PAN_LIMIT));
        self.yaw = self.yaw.rem_euclid(TAU);
    }

    /// Pixels per data unit at the scene centre, for a view `width` by `height`.
    pub fn centre_scale(&self, width: f32, height: f32) -> f32 {
        self.focal(width, height) / (DISTANCE_FACTOR * self.extent)
    }

    /// Pixels per data unit at the scene centre, for a body of `body_radius`, in pixels.
    pub fn body_pixel_radius(&self, width: f32, height: f32, body_radius: f32) -> f32 {
        body_radius * self.centre_scale(width, height)
    }

    /// Projects a point. Returns None when the point is at or past the camera.
    pub fn project(
        &self,
        p: [f32; 3],
        width: f32,
        height: f32,
        body_radius: f32,
    ) -> Option<Projected> {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        let x1 = p[0] * cos_yaw - p[1] * sin_yaw;
        let y1 = p[0] * sin_yaw + p[1] * cos_yaw;
        let sx = x1;
        let sy = y1 * sin_pitch + p[2] * cos_pitch;
        let toward = -y1 * cos_pitch + p[2] * sin_pitch;
        let distance = DISTANCE_FACTOR * self.extent;
        let depth = distance - toward;
        if depth <= 0.05 * distance {
            return None;
        }
        let scale = self.focal(width, height) / depth;
        let half = width.min(height) * 0.5;
        let body_r2 = body_radius * body_radius;
        Some(Projected {
            x: width * 0.5 + self.pan[0] * half + sx * scale,
            y: height * 0.5 + self.pan[1] * half - sy * scale,
            toward,
            hidden: toward < 0.0 && sx * sx + sy * sy < body_r2,
        })
    }

    /// Focal length in pixels. With the depth in data units it gives pixels per unit.
    fn focal(&self, width: f32, height: f32) -> f32 {
        FIT_SHARE * width.min(height) * self.zoom * (DISTANCE_FACTOR - 1.0)
    }
}

#[cfg(test)]
#[path = "orbit_camera_tests.rs"]
mod tests;
