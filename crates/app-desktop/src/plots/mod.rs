//! Plot workspace wiring for the desktop window.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use app_core::actions::{ActionOutput, ActionSession};

use crate::script_pane::SessionHold;
use app_core::run_plots::{PlotPoint, PlotSample, PlotSummary};
use engine_protocol::{PlotEndFrame, PlotKind, PlotOpenFrame, PlotPointsFrame};
use gpui_kit::{
    AppContext as _, AsyncApp, Context, Entity, IntoElement, Render, Subscription, Task,
    WeakEntity, Window, assets::IconName as LucideIcon,
};
use ui::components::panel_placeholder;
use viz::{AreaPanel, OrbitPlotView, ViewArea, ViewAreaEvent, XyPlotView};

/// Shown in the Plot tab while the run has no open plot.
const EMPTY_TITLE: &str = "Plots and 3D view";
const EMPTY_DESCRIPTION: &str =
    "Orbit views, ground tracks, and XY plots with data tables will open here.";

mod wiring;

#[cfg(test)]
mod tests;

struct PlotBatch {
    summary: PlotSummary,
    points: Vec<PlotPoint>,
}

enum PlotView {
    Xy(Entity<XyPlotView>),
    Orbit(Entity<OrbitPlotView>),
}

struct PlotEntry {
    id: u64,
    view: PlotView,
}

/// The plot area shown beside the script and in the Plot tab.
pub(crate) struct PlotWorkspace {
    area: Entity<ViewArea>,
    entries: Vec<PlotEntry>,
    cursors: HashMap<u64, u64>,
    closed: HashSet<u64>,
    generation: u64,
    read_task: Option<Task<()>>,
    _area_sub: Subscription,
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
            _area_sub: area_sub,
        }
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

    fn apply_read(
        &mut self,
        generation: u64,
        result: Result<(Vec<PlotBatch>, bool), String>,
        cx: &mut Context<Self>,
    ) -> bool {
        if generation != self.generation {
            return false;
        }
        let Ok((batches, live)) = result else {
            self.read_task = None;
            return false;
        };
        for batch in batches {
            self.apply_batch(batch, cx);
        }
        cx.notify();
        if !live {
            self.read_task = None;
        }
        live
    }

    fn apply_batch(&mut self, batch: PlotBatch, cx: &mut Context<Self>) {
        let id = batch.summary.id;
        let Some(index) = self.ensure_view(&batch.summary, cx) else {
            self.cursors.insert(id, batch.summary.last_point);
            return;
        };
        let view = &self.entries[index].view;
        if let Some(frame) = points_frame(&batch.summary, &batch.points) {
            append_points(view, frame, cx);
        }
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
        };
        let title = summary.name.clone();
        let panel = match &view {
            PlotView::Xy(view) => {
                let view = view.clone();
                AreaPanel::new(title.clone(), move || view.clone().into_any_element())
            }
            PlotView::Orbit(view) => {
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

impl Render for PlotWorkspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.entries.is_empty() {
            return panel_placeholder(LucideIcon::Globe, EMPTY_TITLE, EMPTY_DESCRIPTION, cx)
                .into_any_element();
        }
        self.area.clone().into_any_element()
    }
}

/// Reads new plot points every 50 ms until the run ends or the read is cancelled.
async fn read_loop(
    this: WeakEntity<PlotWorkspace>,
    cx: &mut AsyncApp,
    generation: u64,
    session: std::sync::Arc<SessionHold>,
    run_id: String,
) {
    let bg = cx.background_executor().clone();
    while let Some(cursors) = this
        .update(cx, |this, _| this.next_cursors(generation))
        .ok()
        .flatten()
    {
        let result = bg
            .spawn(read_in_background(session.clone(), run_id.clone(), cursors))
            .await;
        let keep_reading = this
            .update(cx, |this, cx| this.apply_read(generation, result, cx))
            .unwrap_or(false);
        if !keep_reading {
            break;
        }
        bg.timer(Duration::from_millis(50)).await;
    }
}

/// Runs one read on the background executor. The session is shared with the window.
async fn read_in_background(
    session: std::sync::Arc<SessionHold>,
    run_id: String,
    cursors: HashMap<u64, u64>,
) -> Result<(Vec<PlotBatch>, bool), String> {
    read_batches(&session, &run_id, &cursors)
}

fn read_batches(
    session: &ActionSession,
    run_id: &str,
    cursors: &HashMap<u64, u64>,
) -> Result<(Vec<PlotBatch>, bool), String> {
    let live = match session
        .run_as_user("run.status", serde_json::json!({ "run_id": run_id }))
        .map_err(|err| format!("Could not read run status: {err}"))?
    {
        ActionOutput::RunStatus { live, .. } => live,
        other => return Err(format!("Unexpected run status output: {other:?}")),
    };
    let list = session
        .run_plots(run_id)
        .map_err(|err| format!("Could not read plots: {err}"))?;
    let batches = list
        .plots
        .into_iter()
        .map(|summary| {
            let after = cursors.get(&summary.id).copied().unwrap_or(0);
            let read = session
                .run_plot_points(run_id, summary.id, after)
                .map_err(|err| format!("Could not read plot points: {err}"))?
                .ok_or_else(|| {
                    format!("Plot {} disappeared while it was being read", summary.id)
                })?;
            Ok(PlotBatch {
                summary: read.plot,
                points: read.points,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok((batches, live))
}

fn open_frame(summary: &PlotSummary) -> PlotOpenFrame {
    PlotOpenFrame {
        name: summary.name.clone(),
        kind: summary.kind,
        curves: summary.curves.clone(),
        objects: summary.objects.clone(),
        x_axis: summary.x_axis.clone(),
        y_axis: summary.y_axis.clone(),
    }
}

fn points_frame(summary: &PlotSummary, points: &[PlotPoint]) -> Option<PlotPointsFrame> {
    match summary.kind {
        PlotKind::Xy => Some(PlotPointsFrame::Xy {
            name: summary.name.clone(),
            points: points
                .iter()
                .filter_map(|point| match &point.sample {
                    PlotSample::Xy(value) => Some(value.clone()),
                    PlotSample::Orbit(_) => None,
                })
                .collect(),
        }),
        PlotKind::OrbitView => Some(PlotPointsFrame::OrbitView {
            name: summary.name.clone(),
            points: points
                .iter()
                .filter_map(|point| match &point.sample {
                    PlotSample::Xy(_) => None,
                    PlotSample::Orbit(value) => Some(value.clone()),
                })
                .collect(),
        }),
    }
}

fn append_points(view: &PlotView, frame: PlotPointsFrame, cx: &mut Context<PlotWorkspace>) {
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
    }
}

fn open_view(view: &PlotView, frame: PlotOpenFrame, cx: &mut Context<PlotWorkspace>) {
    match view {
        PlotView::Xy(view) => view.update(cx, |view, cx| view.open(frame, cx)),
        PlotView::Orbit(view) => view.update(cx, |view, cx| view.open(frame, cx)),
    }
}

fn end_view(view: &PlotView, summary: &PlotSummary, cx: &mut Context<PlotWorkspace>) {
    if !summary.ended {
        return;
    }
    let frame = PlotEndFrame {
        name: summary.name.clone(),
        kind: summary.kind,
        dropped_points: summary.host_dropped,
    };
    match view {
        PlotView::Xy(view) => view.update(cx, |view, cx| view.end(frame, cx)),
        PlotView::Orbit(view) => view.update(cx, |view, cx| view.end(frame, cx)),
    }
}
