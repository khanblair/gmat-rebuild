//! Plot workspace wiring for the desktop window.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use app_core::actions::ActionSession;

use crate::actions::RunMission;
use crate::script_pane::SessionHold;
use app_core::run_plots::{PlotPoint, PlotSample, PlotSummary};
use engine_protocol::{PlotEndFrame, PlotKind, PlotOpenFrame, PlotPointsFrame};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Subscription, Task,
    Window, assets::IconName as LucideIcon, div,
};
use ui::components::{PlaceholderAction, panel_placeholder_with_actions};
use viz::{
    AreaPanel, DynamicDataView, GroundTrackView, OrbitPlotView, ViewArea, ViewAreaEvent, XyPlotView,
};

/// Shown in the Plot tab while the run has no open plot.
const EMPTY_TITLE: &str = "Plots and 3D view";
const EMPTY_DESCRIPTION: &str =
    "Orbit views, ground tracks, and XY plots with data tables will open here.";
/// Failed reads in a row before the reader gives up and the plots are marked stale.
const MAX_READ_RETRIES: u32 = 5;

mod display;
mod ground;
mod reader;
mod snapshot;
mod textures;
mod wiring;

use reader::read_loop;

pub(crate) use snapshot::{CoordStat, PlotStats, SeriesStat};

#[cfg(test)]
mod tests;

struct PlotBatch {
    summary: PlotSummary,
    points: Vec<PlotPoint>,
}

enum PlotView {
    Xy(Entity<XyPlotView>),
    Orbit(Entity<OrbitPlotView>),
    Ground(Entity<GroundTrackView>),
    Display(Entity<DynamicDataView>),
}

struct PlotEntry {
    id: u64,
    view: PlotView,
    /// The latest summary the window has drawn for this plot.
    summary: PlotSummary,
    /// Numbers over every point the window has drawn for this plot.
    stats: PlotStats,
}

/// The plot area shown beside the script and in the Plot tab.
pub(crate) struct PlotWorkspace {
    area: Entity<ViewArea>,
    entries: Vec<PlotEntry>,
    cursors: HashMap<u64, u64>,
    closed: HashSet<u64>,
    generation: u64,
    read_task: Option<Task<()>>,
    /// Failed reads in a row. A good read resets it.
    read_errors: u32,
    /// Why the reader stopped after its retries. `Some` means the plots are stale.
    gave_up: Option<String>,
    /// GMAT's texture folder for the views opened from now on. `None` keeps the fallbacks.
    texture_folder: Option<PathBuf>,
    _area_sub: Subscription,
}

/// What the reader does after one read has been applied.
enum ReadStep {
    /// The run is still live: read again after the normal interval.
    Continue,
    /// The read failed and may work again: wait, then read again.
    Retry,
    /// The run ended, the reader was cancelled, or it gave up.
    Finished,
}

impl PlotWorkspace {
    /// Creates an empty workspace. Views are added when a run opens plots.
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let area = cx.new(ViewArea::new);
        let area_sub = cx.subscribe(&area, |this, _, event, cx| {
            this.on_area_event(*event, cx);
        });
        Self {
            area,
            entries: Vec::new(),
            cursors: HashMap::new(),
            closed: HashSet::new(),
            generation: 0,
            read_task: None,
            read_errors: 0,
            gave_up: None,
            texture_folder: None,
            _area_sub: area_sub,
        }
    }

    /// Sets the texture folder for the views opened from now on. Open views keep theirs.
    pub(crate) fn set_texture_folder(&mut self, folder: Option<PathBuf>) {
        self.texture_folder = folder;
    }

    /// Starts a cancellable background reader for one run.
    pub(crate) fn start(
        &mut self,
        session: std::sync::Arc<ActionSession>,
        run_id: String,
        cx: &mut Context<Self>,
    ) {
        // A reader must never drop the last session reference on the interface thread.
        let session = std::sync::Arc::new(SessionHold::new(session));
        if self.read_task.is_some() {
            return;
        }
        let generation = self.generation;
        self.read_task = Some(cx.spawn(async move |this, cx| {
            read_loop(this, cx, generation, session, run_id).await;
        }));
    }

    /// The cursors for the next read, or None when this read has been cancelled.
    fn next_cursors(&self, generation: u64) -> Option<HashMap<u64, u64>> {
        (self.generation == generation).then(|| self.cursors.clone())
    }

    /// Clears all views and cancels a read from the previous run.
    pub(crate) fn clear(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.read_task = None;
        self.read_errors = 0;
        self.gave_up = None;
        self.cursors.clear();
        self.closed.clear();
        self.entries.clear();
        let area = self.area.clone();
        area.update(cx, |area, cx| {
            let count = area.layout().count();
            for index in (0..count).rev() {
                area.remove_view(index, cx);
            }
        });
        cx.notify();
    }

    /// Applies one read. A failed read is retried up to `MAX_READ_RETRIES` times in a row;
    /// after that the reader stops and the plots are marked stale. A run that has ended
    /// stops the reader at once.
    fn apply_read(
        &mut self,
        generation: u64,
        result: Result<(Vec<PlotBatch>, bool), String>,
        cx: &mut Context<Self>,
    ) -> ReadStep {
        if generation != self.generation {
            return ReadStep::Finished;
        }
        let (batches, live) = match result {
            Ok(read) => read,
            Err(message) => return self.read_failed(message, cx),
        };
        self.read_errors = 0;
        self.gave_up = None;
        for batch in batches {
            self.apply_batch(batch, cx);
        }
        cx.notify();
        if live {
            ReadStep::Continue
        } else {
            self.read_task = None;
            ReadStep::Finished
        }
    }

    fn read_failed(&mut self, message: String, cx: &mut Context<Self>) -> ReadStep {
        self.read_errors += 1;
        cx.notify();
        if self.read_errors <= MAX_READ_RETRIES {
            return ReadStep::Retry;
        }
        self.read_task = None;
        self.gave_up = Some(format!(
            "the window could not read the run {} times: {message}",
            self.read_errors
        ));
        ReadStep::Finished
    }

    /// Why the plots stopped updating, or `None` while they are current.
    pub(crate) fn stale_reason(&self) -> Option<String> {
        self.gave_up.clone()
    }

    fn apply_batch(&mut self, batch: PlotBatch, cx: &mut Context<Self>) {
        let id = batch.summary.id;
        let Some(index) = self.ensure_view(&batch.summary, cx) else {
            self.cursors.insert(id, batch.summary.last_point);
            return;
        };
        let entry = &mut self.entries[index];
        entry.stats.observe(&batch.summary, &batch.points);
        entry.summary = batch.summary.clone();
        let view = &self.entries[index].view;
        append_points(
            view,
            points_frame(&batch.summary, &batch.points),
            &batch.summary,
            cx,
        );
        end_view(view, &batch.summary, cx);
        self.cursors.insert(id, batch.summary.last_point);
    }

    fn ensure_view(&mut self, summary: &PlotSummary, cx: &mut Context<Self>) -> Option<usize> {
        if self.closed.contains(&summary.id) {
            return None;
        }
        if let Some(index) = self.entries.iter().position(|entry| entry.id == summary.id) {
            return Some(index);
        }
        let view = match summary.kind {
            PlotKind::Xy => PlotView::Xy(cx.new(XyPlotView::new)),
            PlotKind::OrbitView => PlotView::Orbit(cx.new(OrbitPlotView::new)),
            PlotKind::GroundTrack => PlotView::Ground(cx.new(GroundTrackView::new)),
            PlotKind::DataDisplay => PlotView::Display(cx.new(DynamicDataView::new)),
        };
        textures::apply(
            &view,
            self.texture_folder.clone(),
            summary.central_body.as_deref(),
            cx,
        );
        let title = summary.name.clone();
        let panel = match &view {
            PlotView::Xy(view) => {
                let view = view.clone();
                AreaPanel::new(title.clone(), move || view.clone().into_any_element())
            }
            PlotView::Orbit(view) => {
                let view = view.clone();
                AreaPanel::new(title.clone(), move || view.clone().into_any_element())
            }
            PlotView::Ground(view) => {
                let view = view.clone();
                AreaPanel::new(title.clone(), move || view.clone().into_any_element())
            }
            PlotView::Display(view) => {
                let view = view.clone();
                AreaPanel::new(title, move || view.clone().into_any_element())
            }
        };
        let area = self.area.clone();
        area.update(cx, |area, cx| {
            area.add_view(panel, cx);
        });
        self.entries.push(PlotEntry {
            id: summary.id,
            view,
            summary: summary.clone(),
            stats: PlotStats::default(),
        });
        let index = self.entries.len() - 1;
        open_view(&self.entries[index].view, open_frame(summary), cx);
        Some(index)
    }

    fn on_area_event(&mut self, event: ViewAreaEvent, cx: &mut Context<Self>) {
        let ViewAreaEvent::Close(index) = event;
        let Some(entry) = self.entries.get(index) else {
            return;
        };
        self.closed.insert(entry.id);
        let id = entry.id;
        if self.area.update(cx, |area, cx| area.remove_view(index, cx)) {
            self.entries.remove(index);
            self.cursors.remove(&id);
        }
    }
}

impl PlotWorkspace {
    /// The open plots in window order, each with its latest summary and its stats.
    pub(crate) fn snapshots(&self) -> Vec<(PlotSummary, PlotStats)> {
        self.entries
            .iter()
            .map(|entry| (entry.summary.clone(), entry.stats.clone()))
            .collect()
    }

    /// True while at least one plot is open.
    pub(crate) fn has_plots(&self) -> bool {
        !self.entries.is_empty()
    }

    /// The names of the open plots, in window order.
    pub(crate) fn plot_names(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|entry| entry.summary.name.clone())
            .collect()
    }

    /// Brings the plot with this name to the front. Returns `false` when no open plot has it.
    pub(crate) fn activate_named(&mut self, name: &str, cx: &mut Context<Self>) -> bool {
        let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.summary.name == name)
        else {
            return false;
        };
        let area = self.area.clone();
        area.update(cx, |area, cx| area.activate(index, cx))
    }

    /// Fails reads until the reader gives up, for window tests.
    #[cfg(test)]
    pub(crate) fn give_up_for_test(&mut self, cx: &mut Context<Self>) {
        for _ in 0..=MAX_READ_RETRIES {
            self.read_failed("run not found".to_owned(), cx);
        }
    }

    /// Feeds one batch through the same path the reader uses, for window tests.
    #[cfg(test)]
    pub(crate) fn inject_batch_for_test(
        &mut self,
        summary: PlotSummary,
        points: Vec<PlotPoint>,
        cx: &mut Context<Self>,
    ) {
        self.apply_batch(PlotBatch { summary, points }, cx);
        cx.notify();
    }
}

impl Render for PlotWorkspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(reason) = self.gave_up.clone() {
            // The plots below are the last ones read. Say that they are not current.
            let notice =
                format!("The plots are stale: {reason}. Run the mission again to read them.");
            return div()
                .child(notice)
                .child(self.area.clone())
                .into_any_element();
        }
        if self.entries.is_empty() {
            // The run is the step that fills the plots, so the button runs the mission.
            let action = PlaceholderAction::new("plot-run", "Run mission", |window, cx| {
                window.dispatch_action(Box::new(RunMission), cx);
            });
            return panel_placeholder_with_actions(
                LucideIcon::Globe,
                EMPTY_TITLE,
                EMPTY_DESCRIPTION,
                vec![action],
                cx,
            )
            .into_any_element();
        }
        self.area.clone().into_any_element()
    }
}

fn open_frame(summary: &PlotSummary) -> PlotOpenFrame {
    PlotOpenFrame {
        name: summary.name.clone(),
        kind: summary.kind,
        curves: summary.curves.clone(),
        objects: summary.objects.clone(),
        x_axis: summary.x_axis.clone(),
        y_axis: summary.y_axis.clone(),
        satellites: summary.satellites,
        max_rows: summary.max_rows,
        max_cols: summary.max_cols,
        central_body: summary.central_body.clone(),
        view: summary.view,
    }
}

fn points_frame(summary: &PlotSummary, points: &[PlotPoint]) -> PlotPointsFrame {
    let name = summary.name.clone();
    match summary.kind {
        PlotKind::Xy => PlotPointsFrame::Xy {
            name,
            points: kept_samples(points, |sample| match sample {
                PlotSample::Xy(value) => Some(value),
                _ => None,
            }),
        },
        PlotKind::OrbitView => PlotPointsFrame::OrbitView {
            name,
            points: kept_samples(points, |sample| match sample {
                PlotSample::Orbit(value) => Some(value),
                _ => None,
            }),
        },
        PlotKind::GroundTrack => PlotPointsFrame::GroundTrack {
            name,
            points: kept_samples(points, |sample| match sample {
                PlotSample::Ground(value) => Some(value),
                _ => None,
            }),
        },
        PlotKind::DataDisplay => PlotPointsFrame::DataDisplay {
            name,
            points: kept_samples(points, |sample| match sample {
                PlotSample::Display(value) => Some(value),
                _ => None,
            }),
        },
    }
}

/// The samples of one kind, cloned from the points in arrival order.
fn kept_samples<T: Clone>(
    points: &[PlotPoint],
    pick: impl Fn(&PlotSample) -> Option<&T>,
) -> Vec<T> {
    points
        .iter()
        .filter_map(|point| pick(&point.sample).cloned())
        .collect()
}

fn append_points(
    view: &PlotView,
    frame: PlotPointsFrame,
    summary: &PlotSummary,
    cx: &mut Context<PlotWorkspace>,
) {
    match view {
        PlotView::Xy(view) => {
            if let PlotPointsFrame::Xy { .. } = frame {
                view.update(cx, |view, cx| view.append(frame, cx));
            }
        }
        PlotView::Orbit(view) => {
            if let PlotPointsFrame::OrbitView { .. } = frame {
                view.update(cx, |view, cx| view.append(frame, cx));
            }
        }
        PlotView::Ground(view) => {
            ground::append(view, frame, &summary.objects, summary.satellites, cx)
        }
        PlotView::Display(view) => display::append(view, frame, cx),
    }
}

fn open_view(view: &PlotView, frame: PlotOpenFrame, cx: &mut Context<PlotWorkspace>) {
    match view {
        PlotView::Xy(view) => view.update(cx, |view, cx| view.open(frame, cx)),
        PlotView::Orbit(view) => view.update(cx, |view, cx| view.open(frame, cx)),
        PlotView::Ground(view) => ground::open(view, frame, cx),
        PlotView::Display(view) => display::open(view, frame, cx),
    }
}

fn end_view(view: &PlotView, summary: &PlotSummary, cx: &mut Context<PlotWorkspace>) {
    if !summary.ended {
        return;
    }
    // A ground track also shows the points it cut for its bounds. XY and orbit views show
    // only the host's count, as before.
    let dropped_points = match summary.kind {
        PlotKind::GroundTrack => summary.host_dropped + summary.dropped,
        _ => summary.host_dropped,
    };
    let frame = PlotEndFrame {
        dropped_satellites: 0,
        dropped_cells: 0,
        name: summary.name.clone(),
        kind: summary.kind,
        dropped_points,
    };
    match view {
        PlotView::Xy(view) => view.update(cx, |view, cx| view.end(frame, cx)),
        PlotView::Orbit(view) => view.update(cx, |view, cx| view.end(frame, cx)),
        PlotView::Ground(view) => ground::end(view, frame, cx),
        PlotView::Display(view) => display::end(view, frame, cx),
    }
}
