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

/// A frame for a script camera whose up is not Z or whose target is not the origin. Data points
/// are turned into the frame before the yaw and pitch apply, so the turntable math stays the same.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewFrame {
    /// Rows are the frame's x, y and z axes in data units. They are unit vectors and right-handed.
    /// The z row is the script's up.
    pub basis: [[f32; 3]; 3],
    /// The point the camera looks at, in data units. It is the centre of the view.
    pub target: [f32; 3],
}

impl ViewFrame {
    /// Turns a data point into the frame: its offset from the target, turned by the basis.
    pub fn to_frame(&self, p: [f32; 3]) -> [f32; 3] {
        let d = [
            p[0] - self.target[0],
            p[1] - self.target[1],
            p[2] - self.target[2],
        ];
        self.basis
            .map(|row| row[0] * d[0] + row[1] * d[1] + row[2] * d[2])
    }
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
    /// Set for a script camera with another up or target. None for the turntable around the origin.
    pub frame: Option<ViewFrame>,
    /// Resolved eye to target distance from the script, or automatic fit.
    pub distance: Option<f32>,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            zoom: 1.0,
            pan: [0.0, 0.0],
            extent: 1.0,
            frame: None,
            distance: None,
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

    /// Back to the default turntable angles, and the fit. The frame goes too.
    pub fn reset(&mut self) {
        self.yaw = DEFAULT_YAW;
        self.pitch = DEFAULT_PITCH;
        self.zoom = 1.0;
        self.pan = [0.0, 0.0];
        self.frame = None;
        self.distance = None;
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
        self.focal(width, height) / self.eye_distance()
    }

    /// Pixels per data unit at the scene centre, for a body of `body_radius`, in pixels.
    pub fn body_pixel_radius(&self, width: f32, height: f32, body_radius: f32) -> f32 {
        let body = self
            .frame
            .map_or([0.0; 3], |frame| frame.to_frame([0.0; 3]));
        let (_, _, toward) = self.turn(body);
        let depth = self.eye_distance() - toward;
        if depth <= 0.05 * self.eye_distance() {
            return 0.0;
        }
        disc_radius(body_radius, depth, self.focal(width, height))
    }

    /// Projects a point. Returns None when the point is at or past the camera.
    pub fn project(
        &self,
        p: [f32; 3],
        width: f32,
        height: f32,
        body_radius: f32,
    ) -> Option<Projected> {
        let q = self.frame.map_or(p, |frame| frame.to_frame(p));
        let (sx, sy, toward) = self.turn(q);
        let distance = self.eye_distance();
        let depth = distance - toward;
        if depth <= 0.05 * distance {
            return None;
        }
        let scale = self.focal(width, height) / depth;
        let half = width.min(height) * 0.5;
        // The body sits at the data origin, which a frame may move on screen.
        let body = self
            .frame
            .map_or([0.0; 3], |frame| frame.to_frame([0.0; 3]));
        let (bx, by, body_toward) = self.turn(body);
        let body_depth = distance - body_toward;
        let body_scale = self.focal(width, height) / body_depth;
        let dx = sx * scale - bx * body_scale;
        let dy = sy * scale - by * body_scale;
        let body_r = disc_radius(body_radius, body_depth, self.focal(width, height));
        Some(Projected {
            x: width * 0.5 + self.pan[0] * half + sx * scale,
            y: height * 0.5 + self.pan[1] * half - sy * scale,
            toward,
            hidden: body_depth > 0.05 * distance
                && toward < body_toward
                && dx * dx + dy * dy < body_r * body_r,
        })
    }

    /// Turns a point in frame coordinates by the yaw and pitch. Returns the screen x and y,
    /// before the scale, and the distance towards the camera.
    fn turn(&self, q: [f32; 3]) -> (f32, f32, f32) {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        let x1 = q[0] * cos_yaw - q[1] * sin_yaw;
        let y1 = q[0] * sin_yaw + q[1] * cos_yaw;
        let sy = y1 * sin_pitch + q[2] * cos_pitch;
        let toward = -y1 * cos_pitch + q[2] * sin_pitch;
        (x1, sy, toward)
    }

    /// Focal length in pixels. With the depth in data units it gives pixels per unit.
    fn focal(&self, width: f32, height: f32) -> f32 {
        FIT_SHARE * width.min(height) * self.zoom * (DISTANCE_FACTOR - 1.0)
    }

    fn eye_distance(&self) -> f32 {
        self.distance.unwrap_or(DISTANCE_FACTOR * self.extent)
    }
}

/// Pixel radius of a sphere whose centre is `depth` from the eye. Its limb is where a ray from the
/// eye touches it, so a near sphere looks larger than its radius at the centre's depth. Zero when
/// the eye is inside the sphere.
fn disc_radius(radius: f32, depth: f32, focal: f32) -> f32 {
    if depth <= radius {
        return 0.0;
    }
    radius * focal / (depth * depth - radius * radius).sqrt()
}

#[cfg(test)]
#[path = "orbit_camera_tests.rs"]
mod tests;
