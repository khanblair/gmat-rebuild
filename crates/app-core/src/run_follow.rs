//! Follows a run's events until it ends, and saves its record as it changes.

use std::sync::Mutex;

use engine_client::{RunEnd, RunEvent};
use engine_protocol::EndStatus;
use futures::StreamExt;
use futures::channel::mpsc::Receiver;
use futures::executor::block_on;

use crate::run_store::{RunStore, RunStoreError, lock};
use crate::runs::{RunRecord, RunState, RunTracker};

/// Follows a run's events until it ends. Blocks, so call it from a worker thread.
///
/// Each event is applied to the tracker. The record is saved when the state
/// changes and at the end. If the channel closes before `Ended`, the run ends
/// as `run-error`. A save failure does not stop the drain, because dropping
/// the receiver would kill the host. The first save error is returned after
/// the final save.
pub fn follow(
    mut receiver: Receiver<RunEvent>,
    tracker: &Mutex<RunTracker>,
    store: &RunStore,
) -> Result<RunRecord, RunStoreError> {
    let mut first_error: Option<RunStoreError> = None;
    let mut last_saved = lock(tracker).state();
    let mut ended = false;
    while !ended {
        let Some(event) = block_on(receiver.next()) else {
            break;
        };
        ended = matches!(event, RunEvent::Ended(_));
        let snapshot = save_if_due(tracker, &event, &mut last_saved, ended);
        if ended {
            let id = lock(tracker).record().id.clone();
            if let Some(reason) = store.source_change_reason(&id) {
                lock(tracker).invalidate_completed(reason);
            }
        }
        let snapshot = if ended {
            Some(lock(tracker).record().clone())
        } else {
            snapshot
        };
        save_snapshot(store, snapshot, &mut first_error);
    }
    if !ended {
        let closed = RunEvent::Ended(RunEnd {
            status: EndStatus::RunError,
            engine_status: None,
            plot_points_dropped: 0,
            reason: Some("event channel closed before the run ended".to_string()),
        });
        let snapshot = save_if_due(tracker, &closed, &mut last_saved, true);
        save_snapshot(store, snapshot, &mut first_error);
    }
    let record = lock(tracker).record().clone();
    match first_error {
        Some(err) => Err(err),
        None => Ok(record),
    }
}

/// Applies the event and returns a snapshot to save, if one is due.
fn save_if_due(
    tracker: &Mutex<RunTracker>,
    event: &RunEvent,
    last_saved: &mut RunState,
    force: bool,
) -> Option<RunRecord> {
    let mut guard = lock(tracker);
    guard.apply(event);
    let state = guard.state();
    if state == *last_saved && !force {
        return None;
    }
    *last_saved = state;
    Some(guard.record().clone())
}

fn save_snapshot(
    store: &RunStore,
    snapshot: Option<RunRecord>,
    first_error: &mut Option<RunStoreError>,
) {
    if let Some(err) = snapshot.and_then(|record| store.save(&record).err()) {
        first_error.get_or_insert(err);
    }
}
