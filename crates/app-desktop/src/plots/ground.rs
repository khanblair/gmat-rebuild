//! Ground track views in the plot workspace. Turns run frames into calls on the view.

use engine_protocol::{PlotEndFrame, PlotOpenFrame, PlotPointsFrame};
use gpui_kit::{Context, Entity};
use ui::components::escape_visible_text;
use viz::{GroundPoint, GroundTrackView, format_value};

use super::PlotWorkspace;

/// Most satellite labels made for one open. The app caps the count at this too.
const MAX_LABELS: u64 = 256;

/// The label of a satellite. A count mismatch invalidates every name.
fn satellite_label(objects: &[String], satellites: u64, object_index: u64) -> String {
    if objects.len() == usize::try_from(satellites).unwrap_or(usize::MAX)
        && object_index < MAX_LABELS
        && let Some(object) = objects.get(object_index as usize)
    {
        return escape_visible_text(object).text;
    }
    format!("Satellite {}", object_index.saturating_add(1))
}

/// Opens a ground track with one label per satellite the open states.
pub(super) fn open(
    view: &Entity<GroundTrackView>,
    frame: PlotOpenFrame,
    cx: &mut Context<PlotWorkspace>,
) {
    let labels: Vec<String> = (0..frame.satellites.min(MAX_LABELS))
        .map(|index| satellite_label(&frame.objects, frame.satellites, index))
        .collect();
    let name = escape_visible_text(&frame.name).text;
    view.update(cx, |view, cx| view.open(&name, &labels, cx));
}

/// Adds the satellite positions of a batch. A missing or non-finite position stays a gap.
pub(super) fn append(
    view: &Entity<GroundTrackView>,
    frame: PlotPointsFrame,
    objects: &[String],
    satellites: u64,
    cx: &mut Context<PlotWorkspace>,
) {
    let PlotPointsFrame::GroundTrack { points, .. } = frame else {
        return;
    };
    let samples: Vec<GroundPoint> = points
        .iter()
        .flat_map(|point| {
            point.satellites.iter().map(move |satellite| GroundPoint {
                object: satellite_label(objects, satellites, satellite.object_index),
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

#[cfg(test)]
mod tests {
    use super::satellite_label;

    #[test]
    fn names_follow_object_index_order() {
        let objects = vec!["Second".to_owned(), "First".to_owned()];
        assert_eq!(satellite_label(&objects, 2, 0), "Second");
        assert_eq!(satellite_label(&objects, 2, 1), "First");
    }

    #[test]
    fn count_mismatch_uses_numeric_labels() {
        let objects = vec!["Only".to_owned()];
        assert_eq!(satellite_label(&objects, 2, 0), "Satellite 1");
        assert_eq!(satellite_label(&objects, 2, 1), "Satellite 2");
    }
}
