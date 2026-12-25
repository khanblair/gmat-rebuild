//! Reading a provider's model list for the settings view. A child of the wiring, in its own
//! file to keep that one under the file limit.

use gpui_kit::Context;
use tokio::sync::oneshot;
use ui::components::{ModelChoice, ModelList, ProviderKind};

use super::{Listed, ProviderSettingsWiring, run_in_thread, run_on_worker};
use crate::provider_settings_store::{ProviderStorage, run_list_models};

impl ProviderSettingsWiring {
    /// Reads the provider's model list on its own thread and shows it. The receiver also gets
    /// the list, for a save that has to take a model from it.
    pub(super) fn list_models(
        &mut self,
        provider: ProviderKind,
        cx: &mut Context<Self>,
    ) -> oneshot::Receiver<Listed> {
        self.next_seq += 1;
        let seq = self.next_seq;
        self.view.update(cx, |view, cx| {
            view.set_model_list(provider, ModelList::Loading, cx);
        });
        let storage = cx.try_global::<ProviderStorage>().cloned();
        let barrier = run_on_worker(&self.jobs, || ());
        let rx = run_in_thread(move || {
            let _ = barrier.blocking_recv();
            match storage {
                Some(storage) => run_list_models(&storage, provider),
                None => Err("Provider settings storage is not set up.".to_owned()),
            }
        });
        let (tx, out) = oneshot::channel();
        let task = cx.spawn(async move |this, cx| {
            let Ok(listed) = rx.await else { return };
            let _ = this.update(cx, |this, cx| this.show_models(seq, provider, &listed, cx));
            let _ = tx.send(listed);
        });
        self.listing.insert(provider, (seq, task));
        out
    }

    fn show_models(
        &mut self,
        seq: u64,
        provider: ProviderKind,
        listed: &Listed,
        cx: &mut Context<Self>,
    ) {
        if self.listing.get(&provider).map(|listing| listing.0) != Some(seq) {
            return;
        }
        let list = match listed {
            Ok(models) => ModelList::Loaded(
                models
                    .iter()
                    .map(|model| ModelChoice {
                        id: model.id.clone(),
                        name: model.name.clone(),
                    })
                    .collect(),
            ),
            Err(reason) => ModelList::Failed(reason.clone()),
        };
        self.view
            .update(cx, |view, cx| view.set_model_list(provider, list, cx));
    }

    pub(super) fn forget_models(&mut self, provider: ProviderKind, cx: &mut Context<Self>) {
        self.listing.remove(&provider);
        self.view
            .update(cx, |view, cx| view.forget_models(provider, cx));
    }
}
