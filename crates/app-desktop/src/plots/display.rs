//! Data display views in the plot workspace. Turns run frames into calls on the view.

use std::collections::HashMap;

use engine_protocol::{DisplayCell, DisplaySnapshot, PlotEndFrame, PlotOpenFrame, PlotPointsFrame};
use gpui_kit::{Context, Entity};
use ui::components::escape_visible_text;
use viz::dynamic_data_model::UNSET_LIMIT;
use viz::{CellUpdate, DynamicDataView, Limits};

use super::PlotWorkspace;

/// Opens a display of the table size the open states, cut to the app's caps.
pub(super) fn open(
    view: &Entity<DynamicDataView>,
    frame: PlotOpenFrame,
    cx: &mut Context<PlotWorkspace>,
) {
    let rows = usize::try_from(frame.max_rows).unwrap_or(0);
    let cols = usize::try_from(frame.max_cols).unwrap_or(0);
    let name = escape_visible_text(&frame.name).text;
    view.update(cx, |view, cx| view.open(&name, rows, cols, cx));
}

/// Shows the newest snapshot of a batch. Each snapshot is the whole grid, so the older
/// ones in the batch are already replaced.
pub(super) fn append(
    view: &Entity<DynamicDataView>,
    frame: PlotPointsFrame,
    cx: &mut Context<PlotWorkspace>,
) {
    let PlotPointsFrame::DataDisplay { points, .. } = frame else {
        return;
    };
    let Some(newest) = points.last() else {
        return;
    };
    view.update(cx, |view, cx| apply_snapshot(view, newest, cx));
}

/// Writes every cell of the grid. A cell the snapshot does not list is emptied, and every
/// cell takes its limits from the snapshot (a missing limit means no bound).
fn apply_snapshot(
    view: &mut DynamicDataView,
    snapshot: &DisplaySnapshot,
    cx: &mut Context<DynamicDataView>,
) {
    let Some(grid) = view.state().grid() else {
        return;
    };
    let (rows, cols) = (grid.rows(), grid.cols());
    let listed: HashMap<(usize, usize), &DisplayCell> = snapshot
        .cells
        .iter()
        .filter_map(|cell| {
            let row = usize::try_from(cell.row).ok()?;
            let col = usize::try_from(cell.col).ok()?;
            Some(((row, col), cell))
        })
        .collect();
    for row in 0..rows {
        for col in 0..cols {
            let (update, limits) = match listed.get(&(row, col)) {
                Some(cell) => (cell_update(cell), cell_limits(cell)),
                None => (empty_update(), Limits::default()),
            };
            let _ = view.update_cell(row, col, update, cx);
            let _ = view.set_limits(row, col, limits, cx);
        }
    }
}

/// Labels and values come from the mission file, so control and direction characters
/// are made visible before they are drawn.
fn cell_update(cell: &DisplayCell) -> CellUpdate {
    CellUpdate {
        label: escape_visible_text(&cell.label).text,
        value: escape_visible_text(&cell.value).text,
        reading: cell.reading.is_finite().then_some(cell.reading),
    }
}

fn empty_update() -> CellUpdate {
    CellUpdate {
        label: String::new(),
        value: String::new(),
        reading: None,
    }
}

fn cell_limits(cell: &DisplayCell) -> Limits {
    Limits {
        warn_low: bound_or(cell.warn_limits[0], -UNSET_LIMIT),
        warn_high: bound_or(cell.warn_limits[1], UNSET_LIMIT),
        crit_low: bound_or(cell.crit_limits[0], -UNSET_LIMIT),
        crit_high: bound_or(cell.crit_limits[1], UNSET_LIMIT),
    }
}

/// A limit the host sent as `null` is no bound on that side, so it becomes GMAT's unset limit.
fn bound_or(limit: f64, unset: f64) -> f64 {
    if limit.is_finite() { limit } else { unset }
}

/// Ends the display. Its values are final.
pub(super) fn end(
    view: &Entity<DynamicDataView>,
    _frame: PlotEndFrame,
    cx: &mut Context<PlotWorkspace>,
) {
    view.update(cx, |view, cx| view.end(cx));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_values_show_control_and_direction_characters() {
        let cell = DisplayCell {
            row: 0,
            col: 0,
            label: "Sat\u{202E}SMA".to_owned(),
            value: "7000\u{200B}".to_owned(),
            reading: 7000.0,
            warn_limits: [f64::NAN, f64::NAN],
            crit_limits: [f64::NAN, f64::NAN],
            text_color: [0, 0, 0],
            background_color: [255, 255, 255],
        };
        let update = cell_update(&cell);
        assert!(!update.label.contains('\u{202E}'));
        assert!(!update.value.contains('\u{200B}'));
        assert_eq!(update.label, escape_visible_text("Sat\u{202E}SMA").text);
        assert_eq!(update.value, escape_visible_text("7000\u{200B}").text);
    }
}
