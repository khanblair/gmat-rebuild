//! The orbit view block of a plot-open frame: the switches and camera the script sets.
//!
//! The host resolves the script's view point, direction and up axis to fixed vectors in the
//! plot's frame. A reference it cannot resolve to a fixed point is left out, so `camera` is
//! absent. Every field defaults when missing, so a plot-open without a block reads as all off.

use serde::{Deserialize, Serialize};

/// Camera from the script, in the plot's frame: where the eye is, what it looks at, and which
/// way is up.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewCamera {
    pub eye: [f64; 3],
    pub target: [f64; 3],
    pub up: [f64; 3],
}

/// Orbit view switches and camera, as the script sets them. GMAT's default is off for each switch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewOptions {
    pub axes: bool,
    pub xy_plane: bool,
    pub ecliptic_plane: bool,
    pub grid: bool,
    pub sun_line: bool,
    pub use_initial_view: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<ViewCamera>,
}
