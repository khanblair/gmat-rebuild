//! Reading a provider's model list, and taking a model when the user chose none.
//!
//! Every function here blocks, like the rest of the store. The list request runs without the
//! file lock, so a slow provider holds up no save.

use providers::{
    ModelInfo, OPENROUTER_AUTO_MODEL, ProviderKind as ApiKind, ProviderSettings as SavedProvider,
    SettingsDocument, ThinkingEffort, list_models, pick_default_model,
};
use ui::components::{ProviderKind, ProviderStatus};

use super::{
    ProviderOutcome, ProviderStorage, api_kind, failed, key_present, kind_for_id, not_loaded,
    writing,
};

/// The provider's models, read with its saved key and base URL. A failure never holds the key.
pub fn run_list_models(
    storage: &ProviderStorage,
    provider: ProviderKind,
) -> Result<Vec<ModelInfo>, String> {
    let id = provider.id_slug();
    let doc = storage.settings.load().map_err(|err| not_loaded(&err))?;
    let saved = doc.providers.into_iter().find(|item| item.id == id);
    let saved = saved.unwrap_or_else(|| SavedProvider {
        id: id.to_owned(),
        kind: api_kind(provider),
        base_url: None,
        default_model: String::new(),
        thinking_effort: ThinkingEffort::Default,
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| format!("Could not start the request: {err}"))?;
    let keys = std::sync::Arc::clone(&storage.keys);
    runtime
        .block_on(list_models(&saved, keys, storage.test_time_limit))
        .map_err(|err| err.to_string())
}

/// Takes a model from `listed` and saves it, when the saved provider still has none and the
/// same base URL.
pub fn run_pick_model(
    storage: &ProviderStorage,
    provider: ProviderKind,
    base_url: Option<String>,
    listed: Result<Vec<ModelInfo>, String>,
) -> ProviderOutcome {
    let picked = listed.and_then(|models| {
        pick_default_model(api_kind(provider), &models)
            .ok_or_else(|| "the provider listed no models".to_owned())
    });
    let no_model = |reason: String| {
        let reason = reason.trim_end_matches('.');
        failed(
            storage,
            provider,
            format!("Could not pick a model: {reason}. Type one or retry."),
        )
    };
    let model = match picked {
        Ok(model) => model,
        Err(reason) => return no_model(reason),
    };

    let _writing = writing();
    let mut doc = match storage.settings.load() {
        Ok(doc) => doc,
        Err(err) => return no_model(not_loaded(&err)),
    };
    let id = provider.id_slug();
    let waiting = doc
        .providers
        .iter_mut()
        .find(|item| item.id == id && item.default_model.is_empty() && item.base_url == base_url);
    let saved = match waiting {
        Some(slot) => {
            slot.default_model = model.clone();
            if let Err(err) = storage.settings.save(&doc) {
                return no_model(err.to_string());
            }
            Some((model, base_url))
        }
        None => None,
    };
    ProviderOutcome {
        provider,
        has_key: key_present(storage.keys.as_ref(), id).ok(),
        saved,
        adopted: None,
        ok_status: ProviderStatus::Ready,
        result: Ok(()),
    }
}

/// Writes OpenRouter's router as the model of a saved entry that has none.
pub(super) fn save_router_model(
    storage: &ProviderStorage,
    mut doc: SettingsDocument,
    id: &str,
) -> Result<(), String> {
    let Some(slot) = doc.providers.iter_mut().find(|item| item.id == id) else {
        return Err("That provider is not saved. Open Settings and save it again.".into());
    };
    slot.default_model = OPENROUTER_AUTO_MODEL.to_owned();
    storage
        .settings
        .save(&doc)
        .map_err(|err| format!("The model could not be saved: {err}."))
}

/// Gives `saved` a model before a test, when it has none and needs no list. Returns the
/// model written, or why there is nothing to test.
pub(super) fn model_for_test(
    storage: &ProviderStorage,
    provider: ProviderKind,
    saved: &mut SavedProvider,
) -> Result<Option<String>, String> {
    if !saved.default_model.is_empty() {
        return Ok(None);
    }
    if provider != ProviderKind::OpenRouter {
        return Err("No model is saved. Press Save to pick one.".to_owned());
    }
    let _writing = writing();
    // Read again under the lock, so a save made since is not written over.
    let doc = storage.settings.load().map_err(|err| not_loaded(&err))?;
    save_router_model(storage, doc, provider.id_slug())?;
    saved.default_model = OPENROUTER_AUTO_MODEL.to_owned();
    Ok(Some(saved.default_model.clone()))
}

/// Before an agent message: a selected provider with a key and no model gets one when that
/// needs no list (OpenRouter), and returns it. Other providers ask for a Save, which lists.
/// Every other problem is left for the provider to report.
pub fn adopt_default_model(
    storage: &ProviderStorage,
) -> Result<Option<(ProviderKind, String)>, String> {
    let _writing = writing();
    let Ok(doc) = storage.settings.load() else {
        return Ok(None);
    };
    let Some(saved) = doc
        .selected
        .as_ref()
        .and_then(|selected| doc.providers.iter().find(|item| &item.id == selected))
    else {
        return Ok(None);
    };
    let Some(provider) = kind_for_id(&saved.id) else {
        return Ok(None);
    };
    if !saved.default_model.trim().is_empty()
        || key_present(storage.keys.as_ref(), &saved.id) != Ok(true)
    {
        return Ok(None);
    }
    if saved.kind != ApiKind::OpenRouter {
        return Err(format!(
            "No model is saved for {}. Open Settings and press Save to pick one, then send again.",
            provider.label()
        ));
    }
    let id = saved.id.clone();
    save_router_model(storage, doc, &id)?;
    Ok(Some((provider, OPENROUTER_AUTO_MODEL.to_owned())))
}
