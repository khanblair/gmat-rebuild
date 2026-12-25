//! Save, and what follows it: the model list for a new key or a missing model, a model when
//! none was chosen, and the test when it was asked for. Each step runs only after the one
//! before it, and none after a newer action on the provider. A child of the wiring.

use gpui_kit::{AsyncApp, Context, WeakEntity};
use tokio::sync::oneshot;
use ui::components::{ProviderKind, ProviderStatus};

use super::{Listed, ProviderSettingsWiring, run_in_thread, run_on_worker};
use crate::provider_settings_store::{
    ProviderOutcome, ProviderStorage, SaveRequest, TestRequest, run_pick_model, run_save, run_test,
    unavailable,
};

/// What a save still has to do once it is on disk.
struct Next {
    seq: u64,
    then_test: bool,
    key_saved: bool,
}

/// What the save wrote, for the steps after it.
struct Written {
    seq: u64,
    storage: ProviderStorage,
    model: String,
    base_url: Option<String>,
    has_key: bool,
}

impl Written {
    fn take_picked(&mut self, picked: &ProviderOutcome) {
        if let Some((model, _)) = &picked.saved {
            self.model.clone_from(model);
        }
    }
}

impl ProviderSettingsWiring {
    pub(super) fn save(&mut self, request: SaveRequest, then_test: bool, cx: &mut Context<Self>) {
        let provider = request.provider;
        let key_saved = request
            .api_key
            .as_ref()
            .is_some_and(|key| !key.trim().is_empty());
        let url_changed = self
            .view
            .read(cx)
            .state()
            .entry(provider)
            .is_some_and(|entry| entry.base_url != request.base_url);
        if key_saved || url_changed {
            self.forget_models(provider, cx);
        }
        self.view
            .update(cx, |view, cx| view.set_tested(provider, false, cx));
        let seq = self.begin(provider);
        self.set_status(provider, ProviderStatus::Saving, cx);
        let storage = cx.try_global::<ProviderStorage>().cloned();
        let job_storage = storage.clone();
        let rx = run_on_worker(&self.jobs, move || match job_storage {
            Some(storage) => run_save(&storage, request),
            None => unavailable(provider),
        });
        let next = Next {
            seq,
            then_test,
            key_saved,
        };
        let task = cx.spawn(async move |this, cx| {
            let Ok(outcome) = rx.await else { return };
            after_save(&this, cx, storage, outcome, next).await;
        });
        self.tasks.insert(provider, task);
    }
}

/// Runs the steps after a save and shows the last result. `None` when a newer action on the
/// provider, or a closed window, ended it early.
async fn after_save(
    this: &WeakEntity<ProviderSettingsWiring>,
    cx: &mut AsyncApp,
    storage: Option<ProviderStorage>,
    mut outcome: ProviderOutcome,
    next: Next,
) -> Option<()> {
    let provider = outcome.provider;
    let has_key = outcome.has_key == Some(true);
    let saved = outcome.saved.clone().filter(|_| outcome.result.is_ok());
    if let Some((storage, (model, base_url))) = storage.zip(saved) {
        let mut written = Written {
            seq: next.seq,
            storage,
            model,
            base_url,
            has_key,
        };
        let pick = written.model.is_empty() && has_key;
        let mut listed = None;
        if pick || (next.key_saved && has_key) {
            let rx = this.update(cx, |this, cx| this.list_models(provider, cx));
            listed = Some(rx.ok()?);
        }
        if let Some(listed) = listed.filter(|_| pick) {
            outcome = pick_model(this, cx, outcome, listed, &written).await?;
            written.take_picked(&outcome);
        }
        if next.then_test && outcome.result.is_ok() && written.has_key {
            return test_saved(this, cx, outcome, written).await;
        }
    }
    this.update(cx, |this, cx| this.apply_outcome(next.seq, outcome, cx))
        .ok()
}

/// Shows what the save wrote, waits for the list and saves a model from it.
async fn pick_model(
    this: &WeakEntity<ProviderSettingsWiring>,
    cx: &mut AsyncApp,
    outcome: ProviderOutcome,
    listed: oneshot::Receiver<Listed>,
    written: &Written,
) -> Option<ProviderOutcome> {
    let provider: ProviderKind = outcome.provider;
    if !apply_step(this, cx, written.seq, outcome, ProviderStatus::Saving) {
        return None;
    }
    let listed = listed
        .await
        .unwrap_or_else(|_| Err("the model list was not read".to_owned()));
    let storage = written.storage.clone();
    let url = written.base_url.clone();
    run_in_thread(move || run_pick_model(&storage, provider, url, listed))
        .await
        .ok()
}

/// Shows what was saved and then tests it.
async fn test_saved(
    this: &WeakEntity<ProviderSettingsWiring>,
    cx: &mut AsyncApp,
    outcome: ProviderOutcome,
    written: Written,
) -> Option<()> {
    let seq = written.seq;
    let request = TestRequest {
        provider: outcome.provider,
        model: written.model,
        base_url: written.base_url,
        key_typed: false,
    };
    if !apply_step(this, cx, seq, outcome, ProviderStatus::Testing) {
        return None;
    }
    let storage = written.storage;
    let limit = storage.test_time_limit;
    let tested = run_in_thread(move || run_test(&storage, request, limit))
        .await
        .ok()?;
    this.update(cx, |this, cx| this.apply_test(seq, tested, cx))
        .ok()
}

/// Shows what one step of a save wrote while the next step runs, with `still` as the status.
/// False when a newer action on the provider replaced this one.
fn apply_step(
    this: &WeakEntity<ProviderSettingsWiring>,
    cx: &mut AsyncApp,
    seq: u64,
    mut outcome: ProviderOutcome,
    still: ProviderStatus,
) -> bool {
    this.update(cx, |this, cx| {
        let current = this.latest.get(&outcome.provider) == Some(&seq);
        outcome.ok_status = still;
        this.apply_outcome(seq, outcome, cx);
        current
    })
    .unwrap_or(false)
}
