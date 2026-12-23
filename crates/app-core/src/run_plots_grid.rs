//! Bounds for the ground track and data display plot kinds.
//!
//! The host sends these within its own caps, but the app does not trust the
//! sizes a frame states. Each frame is cut to these limits here, and what is
//! cut is counted by [`crate::run_plots::PlotSummary`].

use engine_protocol::{
    DisplayCell, DisplaySnapshot, GroundSatellite, GroundTrackPoint, PlotKind, PlotOpenFrame,
};

/// Most satellites kept for one ground track, in the open and in each point.
pub const MAX_GROUND_SATELLITES: usize = 256;
/// Most ground track points kept from one frame. The host sends at most 32.
pub const MAX_GROUND_POINTS_PER_FRAME: usize = 32;
/// Most table rows kept for one data display.
pub const MAX_DISPLAY_ROWS: usize = 256;
/// Most table columns kept for one data display.
pub const MAX_DISPLAY_COLS: usize = 64;
/// Most cells kept in one data display snapshot.
pub const MAX_DISPLAY_CELLS: usize = 1024;
/// Most bytes kept for one cell's label or value.
pub const MAX_DISPLAY_TEXT_BYTES: usize = 256;

/// Values one satellite counts for in the value bound: index, longitude, latitude.
const GROUND_SATELLITE_VALUES: usize = 3;
/// Values one cell counts for in the value bound, before its text: row, column,
/// reading, two warning limits, two critical limits and the two colours.
const DISPLAY_CELL_VALUES: usize = 8;

/// The shape of a plot as the open frame states it, cut to the caps. Kinds
/// other than the two new ones have no shape, so all three are zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GridShape {
    pub satellites: u64,
    pub max_rows: u64,
    pub max_cols: u64,
}

/// Cuts the stated shape of a plot to the caps.
#[must_use]
pub fn grid_shape(frame: &PlotOpenFrame) -> GridShape {
    match frame.kind {
        PlotKind::GroundTrack => GridShape {
            satellites: frame.satellites.min(MAX_GROUND_SATELLITES as u64),
            ..GridShape::default()
        },
        PlotKind::DataDisplay => GridShape {
            satellites: 0,
            max_rows: frame.max_rows.min(MAX_DISPLAY_ROWS as u64),
            max_cols: frame.max_cols.min(MAX_DISPLAY_COLS as u64),
        },
        PlotKind::Xy | PlotKind::OrbitView => GridShape::default(),
    }
}

/// Ground track points that passed the caps, and what was cut.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundBound {
    pub points: Vec<GroundTrackPoint>,
    /// Whole points cut for the per-frame cap.
    pub dropped_points: u64,
    /// Satellites cut for the satellite cap or for an index past it.
    pub dropped_satellites: u64,
}

/// Keeps the first points of a frame up to the cap, and the satellites of each point
/// that are below the satellite cap.
#[must_use]
pub fn bound_ground(points: &[GroundTrackPoint]) -> GroundBound {
    let mut dropped_satellites = 0;
    let kept = points
        .iter()
        .take(MAX_GROUND_POINTS_PER_FRAME)
        .map(|point| bound_ground_point(point, &mut dropped_satellites))
        .collect();
    GroundBound {
        points: kept,
        dropped_points: points.len().saturating_sub(MAX_GROUND_POINTS_PER_FRAME) as u64,
        dropped_satellites,
    }
}

fn bound_ground_point(point: &GroundTrackPoint, dropped: &mut u64) -> GroundTrackPoint {
    let satellites: Vec<GroundSatellite> = point
        .satellites
        .iter()
        .filter(|satellite| satellite.object_index < MAX_GROUND_SATELLITES as u64)
        .take(MAX_GROUND_SATELLITES)
        .cloned()
        .collect();
    let cut = point.satellites.len() - satellites.len();
    *dropped += cut as u64;
    GroundTrackPoint {
        epoch: point.epoch,
        satellites,
        satellites_truncated: point.satellites_truncated || cut > 0,
    }
}

/// Values one ground track point counts for in the value bound.
#[must_use]
pub fn ground_values(point: &GroundTrackPoint) -> usize {
    1 + GROUND_SATELLITE_VALUES * point.satellites.len()
}

/// The data display snapshot that passed the caps, and what was cut.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayBound {
    /// The newest snapshot of the frame, or `None` when the frame had none.
    pub snapshot: Option<DisplaySnapshot>,
    /// Whole snapshots cut because the frame had more than one.
    pub dropped_points: u64,
    /// Cells cut for lying outside the table, for the cell cap, or for the table size.
    pub dropped_cells: u64,
}

/// Keeps the newest snapshot of a frame, and its cells that lie inside the table
/// of `rows` by `cols` up to the cell cap. Text is cut to the byte cap.
#[must_use]
pub fn bound_display(points: &[DisplaySnapshot], shape: GridShape) -> DisplayBound {
    let dropped_points = points.len().saturating_sub(1) as u64;
    let Some(newest) = points.last() else {
        return DisplayBound {
            snapshot: None,
            dropped_points,
            dropped_cells: 0,
        };
    };
    let inside: Vec<&DisplayCell> = newest
        .cells
        .iter()
        .filter(|cell| cell.row < shape.max_rows && cell.col < shape.max_cols)
        .take(MAX_DISPLAY_CELLS)
        .collect();
    let dropped_cells = (newest.cells.len() - inside.len()) as u64;
    let mut text_truncated = newest.text_truncated;
    let cells = inside
        .into_iter()
        .map(|cell| bound_cell(cell, &mut text_truncated))
        .collect();
    DisplayBound {
        snapshot: Some(DisplaySnapshot {
            cells,
            cells_truncated: newest.cells_truncated || dropped_cells > 0,
            text_truncated,
        }),
        dropped_points,
        dropped_cells,
    }
}

fn bound_cell(cell: &DisplayCell, text_truncated: &mut bool) -> DisplayCell {
    let mut cell = cell.clone();
    *text_truncated |= cut_bytes(&mut cell.label);
    *text_truncated |= cut_bytes(&mut cell.value);
    cell
}

/// Values one snapshot counts for in the value bound: a fixed count per cell,
/// plus the bytes of its text.
#[must_use]
pub fn display_values(snapshot: &DisplaySnapshot) -> usize {
    snapshot
        .cells
        .iter()
        .map(|cell| DISPLAY_CELL_VALUES + cell.label.len() + cell.value.len())
        .sum()
}

/// Cuts `text` to the byte cap on a character boundary. Returns true when it cut.
fn cut_bytes(text: &mut String) -> bool {
    if text.len() <= MAX_DISPLAY_TEXT_BYTES {
        return false;
    }
    let mut boundary = MAX_DISPLAY_TEXT_BYTES;
    while !text.is_char_boundary(boundary) {
        boundary -= 1;
    }
    text.truncate(boundary);
    true
}
