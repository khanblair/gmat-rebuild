//! Plot workspace wiring for the desktop window.

use std::collections::HashMap;
use std::path::PathBuf;

use app_core::actions::ActionSession;

use crate::script_pane::SessionHold;
use app_core::run_plots::{PlotPoint, PlotSummary};
use engine_protocol::PlotKind;
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Task, Window, component::v_flex, div,
};
use viz::{
    AreaPanel, DynamicDataView, GroundTrackView, OrbitPlotView, ViewArea, ViewAreaEvent, XyPlotView,
};

/// Failed reads in a row before the reader gives up and the plots are marked stale.
const MAX_READ_RETRIES: u32 = 5;

mod display;
mod frames;
mod ground;
mod pane;
mod reader;
mod runs;
mod snapshot;
mod textures;
mod wiring;

use frames::{append_points, end_view, open_frame, open_view, points_frame};
use reader::read_loop;

pub(crate) use snapshot::{CoordStat, PlotStats, SeriesStat};

#[cfg(test)]
mod tab_tests;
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

/// The grid's close control took this plot away, so its tab closes too.
pub(crate) struct PlotClosed(pub(crate) String);

impl EventEmitter<PlotClosed> for PlotWorkspace {}

/// The plots of the open run, shown one per tab or side by side.
pub(crate) struct PlotWorkspace {
    area: Entity<ViewArea>,
    entries: Vec<PlotEntry>,
    cursors: HashMap<u64, u64>,
    /// Plots closed in the side by side view, by id, with their names.
    closed: HashMap<u64, String>,
    generation: u64,
    read_task: Option<Task<()>>,
    /// Failed reads in a row. A good read resets it.
    read_errors: u32,
    /// Why the reader stopped after its retries. `Some` means the plots are stale.
    gave_up: Option<String>,
    /// GMAT's texture folder for the views opened from now on. `None` keeps the fallbacks.
    texture_folder: Option<PathBuf>,
    /// The run the plots are read from.
    run_id: Option<String>,
    /// "run 2", as the plot bars say it.
    run_label: Option<String>,
    /// An earlier run whose plots are shown in place of this one's.
    past: Option<Entity<PlotWorkspace>>,
    _past_sub: Option<(Subscription, Subscription)>,
    /// What the plot tabs showed last, to draw them again only when that changes.
    pane: runs::PaneState,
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
            closed: HashMap::new(),
            generation: 0,
            read_task: None,
            read_errors: 0,
            gave_up: None,
            texture_folder: None,
            run_id: None,
            run_label: None,
            past: None,
            _past_sub: None,
            pane: runs::PaneState::default(),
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
        self.run_id = Some(run_id.clone());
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
        self.run_id = None;
        self.run_label = None;
        self.past = None;
        self._past_sub = None;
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
        if self.closed.contains_key(&summary.id) {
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
        runs::describe(&view, summary, self.run_label.clone(), cx);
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
        let (id, name) = (entry.id, entry.summary.name.clone());
        self.closed.insert(id, name.clone());
        if self.area.update(cx, |area, cx| area.remove_view(index, cx)) {
            self.entries.remove(index);
            self.cursors.remove(&id);
            cx.emit(PlotClosed(name));
            cx.notify();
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

/// What a view says while its plots can no longer be read.
fn stale_notice(reason: &str) -> String {
    format!("The plots are stale: {reason}. Run the mission again to read them.")
}

/// The plots side by side.
impl Render for PlotWorkspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(past) = self.past.clone() {
            return past.into_any_element();
        }
        if let Some(reason) = self.gave_up.as_deref() {
            // The plots below are the last ones read. Say that they are not current.
            return v_flex()
                .size_full()
                .child(stale_notice(reason))
                .child(div().flex_1().min_h_0().child(self.area.clone()))
                .into_any_element();
        }
        if self.entries.is_empty() {
            // The run is the step that fills the plots, so the button runs the mission.
            let empty = pane::Empty::no_run("Run the mission to see its plots.");
            return pane::empty_state("Plots", empty, cx);
        }
        self.area.clone().into_any_element()
    }
}
