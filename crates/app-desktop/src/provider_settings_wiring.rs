//! Connects the provider settings view to its settings file and key store.
//!
//! The view emits save, remove and test events. Each one runs off the interface thread and
//! its result is applied only if no newer action on the same provider has started since.
//! File and key work goes through one worker thread in the order the user asked, so two
//! quick saves reach the disk in that order. Tests run on their own thread, so a slow
//! connection never holds up a save.

use std::collections::HashMap;
use std::sync::mpsc;

use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Task, Window};
use tokio::sync::oneshot;
use ui::components::{
    ProviderEntry, ProviderKind, ProviderSettings, ProviderSettingsEvent, ProviderSettingsState,
    ProviderStatus,
};

use crate::provider_settings_store::{
    ProviderOutcome, ProviderStorage, SaveRequest, TEST_TIME_LIMIT, TestRequest, load_state,
    run_remove, run_save, run_test, save_selected_provider, unavailable, unavailable_state,
};

type Job = Box<dyn FnOnce() + Send>;

/// Owns the worker thread and applies results to the settings view.
pub struct ProviderSettingsWiring {
    view: Entity<ProviderSettings>,
    jobs: mpsc::Sender<Job>,
    /// Sequence number of the newest action per provider. Older results are dropped.
    latest: HashMap<ProviderKind, u64>,
    next_seq: u64,
    tasks: HashMap<ProviderKind, Task<()>>,
    reload_task: Option<Task<()>>,
    _sub: Subscription,
}

impl ProviderSettingsWiring {
    /// Creates the wiring for `view` and starts listening to its events.
    pub fn install<V: 'static>(
        view: &Entity<ProviderSettings>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Entity<Self> {
        let view = view.clone();
        cx.new(|cx| {
            let sub = cx.subscribe_in(&view, window, |this: &mut Self, _, event, _, cx| {
                this.on_event(event, cx);
            });
            Self {
                view,
                jobs: spawn_worker(),
                latest: HashMap::new(),
                next_seq: 0,
                tasks: HashMap::new(),
                reload_task: None,
                _sub: sub,
            }
        })
    }

    /// Reads the file and key state again. Called when the settings screen opens.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let seq = self.begin_all(cx);
        let storage = cx.try_global::<ProviderStorage>().cloned();
        let rx = run_on_worker(&self.jobs, move || match storage {
            Some(storage) => load_state(&storage),
            None => unavailable_state(),
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let Ok(loaded) = rx.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                this.apply_loaded(seq, loaded, window, cx);
            });
        });
        self.reload_task = Some(task);
    }

    /// Saves `provider` as the one the agent uses. It runs after the work already queued, so
    /// an older reload or save cannot finish later and undo it.
    pub fn choose(
        &self,
        provider: ProviderKind,
        cx: &App,
    ) -> oneshot::Receiver<Result<(), String>> {
        let storage = cx.try_global::<ProviderStorage>().cloned();
        run_on_worker(&self.jobs, move || match storage {
            Some(storage) => save_selected_provider(&storage, provider),
            None => unavailable(provider).result,
        })
    }

    fn on_event(&mut self, event: &ProviderSettingsEvent, cx: &mut Context<Self>) {
        match event {
            ProviderSettingsEvent::Save {
                provider,
                api_key,
                model,
                base_url,
            } => {
                let request = SaveRequest {
                    provider: *provider,
                    api_key: api_key.as_ref().map(|key| key.expose().to_owned()),
                    model: model.clone(),
                    base_url: base_url.clone(),
                };
                self.save(request, cx);
            }
            ProviderSettingsEvent::RemoveKey { provider } => self.remove_key(*provider, cx),
            ProviderSettingsEvent::Test { provider } => self.test(*provider, cx),
            ProviderSettingsEvent::Close => {}
        }
    }

    fn save(&mut self, request: SaveRequest, cx: &mut Context<Self>) {
        let provider = request.provider;
        let seq = self.begin(provider);
        let storage = cx.try_global::<ProviderStorage>().cloned();
        let rx = run_on_worker(&self.jobs, move || match storage {
            Some(storage) => run_save(&storage, request),
            None => unavailable(provider),
        });
        self.track(provider, seq, rx, cx);
    }

    fn remove_key(&mut self, provider: ProviderKind, cx: &mut Context<Self>) {
        let seq = self.begin(provider);
        let storage = cx.try_global::<ProviderStorage>().cloned();
        let rx = run_on_worker(&self.jobs, move || match storage {
            Some(storage) => run_remove(&storage, provider),
            None => unavailable(provider),
        });
        self.track(provider, seq, rx, cx);
    }

    fn test(&mut self, provider: ProviderKind, cx: &mut Context<Self>) {
        let seq = self.begin(provider);
        let view = self.view.read(cx);
        let request = TestRequest {
            provider,
            model: view.model_input().read(cx).value().trim().to_owned(),
            base_url: Some(view.base_url_input().read(cx).value().trim().to_owned())
                .filter(|url| !url.is_empty()),
            key_typed: !view.key_input().read(cx).value().is_empty(),
        };
        self.set_status(provider, ProviderStatus::Testing, cx);
        let storage = cx.try_global::<ProviderStorage>().cloned();
        let limit = storage
            .as_ref()
            .map_or(TEST_TIME_LIMIT, |storage| storage.test_time_limit);
        // The test starts only after the jobs queued before it on the worker, so it reads
        // the file and the key as the user left them.
        let barrier = run_on_worker(&self.jobs, || ());
        let rx = run_in_thread(move || {
            let _ = barrier.blocking_recv();
            match storage {
                Some(storage) => run_test(&storage, request, limit),
                None => unavailable(provider),
            }
        });
        self.track(provider, seq, rx, cx);
    }

    /// Claims the next sequence number for `provider`. Results with an older number are dropped.
    fn begin(&mut self, provider: ProviderKind) -> u64 {
        self.next_seq += 1;
        self.latest.insert(provider, self.next_seq);
        self.next_seq
    }

    /// Claims a new number for every provider the reload may replace. A provider with a test
    /// running keeps its number, so the test result still lands.
    fn begin_all(&mut self, cx: &App) -> u64 {
        self.next_seq += 1;
        for provider in ProviderKind::ALL {
            let testing = self
                .view
                .read(cx)
                .state()
                .entry(*provider)
                .is_some_and(|entry| entry.status == ProviderStatus::Testing);
            if !testing {
                self.latest.insert(*provider, self.next_seq);
            }
        }
        self.next_seq
    }

    fn track(
        &mut self,
        provider: ProviderKind,
        seq: u64,
        rx: oneshot::Receiver<ProviderOutcome>,
        cx: &mut Context<Self>,
    ) {
        let task = cx.spawn(async move |this, cx| {
            let Ok(outcome) = rx.await else { return };
            let _ = this.update(cx, |this, cx| this.apply_outcome(seq, outcome, cx));
        });
        self.tasks.insert(provider, task);
    }

    fn apply_outcome(&mut self, seq: u64, outcome: ProviderOutcome, cx: &mut Context<Self>) {
        let provider = outcome.provider;
        if self.latest.get(&provider) != Some(&seq) {
            return;
        }
        let Some(mut entry) = self.view.read(cx).state().entry(provider).cloned() else {
            return;
        };
        if let Some(has_key) = outcome.has_key {
            entry.has_key = has_key;
        }
        match outcome.result {
            Ok(()) => {
                // Only a save carries these, and a saved provider is the one the agent uses.
                if let Some((model, base_url)) = outcome.saved {
                    entry.model = model;
                    entry.base_url = base_url;
                    self.view
                        .update(cx, |view, cx| view.set_in_use(provider, cx));
                }
                entry.status = outcome.ok_status;
            }
            Err(cause) => entry.status = ProviderStatus::Error { cause },
        }
        self.view.update(cx, |view, cx| view.set_entry(entry, cx));
    }

    fn apply_loaded(
        &mut self,
        seq: u64,
        loaded: ProviderSettingsState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.view.read(cx).state().clone();
        let entries = ProviderKind::ALL
            .iter()
            .map(|&provider| {
                let source = if self.latest.get(&provider) == Some(&seq) {
                    &loaded
                } else {
                    &current
                };
                source
                    .entry(provider)
                    .cloned()
                    .unwrap_or_else(|| ProviderEntry::empty(provider))
            })
            .collect();
        let state = ProviderSettingsState {
            selected: loaded.selected,
            in_use: loaded.in_use,
            entries,
        };
        self.view
            .update(cx, |view, cx| view.apply_loaded(state, window, cx));
    }

    fn set_status(
        &mut self,
        provider: ProviderKind,
        status: ProviderStatus,
        cx: &mut Context<Self>,
    ) {
        let Some(mut entry) = self.view.read(cx).state().entry(provider).cloned() else {
            return;
        };
        entry.status = status;
        self.view.update(cx, |view, cx| view.set_entry(entry, cx));
    }
}

/// Starts the one worker thread that runs file and key jobs in order. It stops when the
/// wiring is dropped and its sender closes.
fn spawn_worker() -> mpsc::Sender<Job> {
    let (tx, rx) = mpsc::channel::<Job>();
    let _ = std::thread::Builder::new()
        .name("provider-settings".to_owned())
        .spawn(move || {
            for job in rx {
                job();
            }
        });
    tx
}

/// Queues `work` on the worker. The receiver gets nothing if the worker has stopped.
fn run_on_worker<T: Send + 'static>(
    jobs: &mpsc::Sender<Job>,
    work: impl FnOnce() -> T + Send + 'static,
) -> oneshot::Receiver<T> {
    let (tx, rx) = oneshot::channel();
    let job: Job = Box::new(move || {
        let _ = tx.send(work());
    });
    let _ = jobs.send(job);
    rx
}

/// Runs `work` on its own thread. Used for connection tests, which can take a while.
fn run_in_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> oneshot::Receiver<T> {
    let (tx, rx) = oneshot::channel();
    let _ = std::thread::Builder::new()
        .name("provider-test".to_owned())
        .spawn(move || {
            let _ = tx.send(work());
        });
    rx
}
