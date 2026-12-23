//! The background reader that pulls plot points for one live run.

use std::collections::HashMap;
use std::time::Duration;

use app_core::actions::{ActionOutput, ActionSession};

use super::{PlotBatch, PlotWorkspace, ReadStep};
use crate::script_pane::SessionHold;
use gpui_kit::{AsyncApp, WeakEntity};

/// Time between reads while the run is live.
const READ_INTERVAL: Duration = Duration::from_millis(50);
/// Time before the next read after a failed one.
const READ_RETRY_DELAY: Duration = Duration::from_millis(500);

/// Reads new plot points every 50 ms until the run ends or the read is cancelled.
pub(super) async fn read_loop(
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
        let step = this
            .update(cx, |this, cx| this.apply_read(generation, result, cx))
            .unwrap_or(ReadStep::Finished);
        match step {
            ReadStep::Continue => bg.timer(READ_INTERVAL).await,
            ReadStep::Retry => bg.timer(READ_RETRY_DELAY).await,
            ReadStep::Finished => break,
        }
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
