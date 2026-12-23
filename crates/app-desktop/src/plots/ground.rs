//! Ground track views in the plot workspace. Turns run frames into calls on the view.

use engine_protocol::{PlotEndFrame, PlotOpenFrame, PlotPointsFrame};
use gpui_kit::{Context, Entity};
use ui::components::escape_visible_text;
use viz::{GroundPoint, GroundTrackView, format_value};

use super::PlotWorkspace;

/// Most satellite labels made for one open. The app caps the count at this too.
const MAX_LABELS: u64 = 256;

/// The label of a satellite. The engine sends no names, so satellites are labelled by number.
fn satellite_label(object_index: u64) -> String {
    format!("Satellite {}", object_index.saturating_add(1))
}

/// Opens a ground track with one label per satellite the open states.
pub(super) fn open(
    view: &Entity<GroundTrackView>,
    frame: PlotOpenFrame,
    cx: &mut Context<PlotWorkspace>,
) {
    let labels: Vec<String> = (0..frame.satellites.min(MAX_LABELS))
        .map(satellite_label)
        .collect();
    let name = escape_visible_text(&frame.name).text;
    view.update(cx, |view, cx| view.open(&name, &labels, cx));
}

/// Adds the satellite positions of a batch. A missing or non-finite position stays a gap.
pub(super) fn append(
    view: &Entity<GroundTrackView>,
    frame: PlotPointsFrame,
    cx: &mut Context<PlotWorkspace>,
) {
    let PlotPointsFrame::GroundTrack { points, .. } = frame else {
        return;
    };
    let samples: Vec<GroundPoint> = points
        .iter()
        .flat_map(|point| {
            point.satellites.iter().map(move |satellite| GroundPoint {
                object: satellite_label(satellite.object_index),
                epoch: format_value(point.epoch),
                latitude_deg: satellite.latitude_deg,
                longitude_deg: satellite.longitude_deg,
            })
        })
        .collect();
    view.update(cx, |view, cx| view.append(samples, cx));
}

/// Ends the track and shows how many points were dropped.
pub(super) fn end(
    view: &Entity<GroundTrackView>,
    frame: PlotEndFrame,
    cx: &mut Context<PlotWorkspace>,
) {
    view.update(cx, |view, cx| {
        view.end(&frame.name, frame.dropped_points, cx)
    });
}
