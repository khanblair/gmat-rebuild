//! Settings file and key store work for the provider settings screen.
//!
//! Every function here blocks. Call them off the interface thread only. They do not
//! use gpui, so the tests can run them on a temp folder and a `MemoryKeyStore`.
//! A key value is never returned, stored in an error, or written to the settings file.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use providers::{
    KeyStore, KeychainKeyStore, OPENROUTER_AUTO_MODEL, ProviderKind as ApiKind,
    ProviderSettings as SavedProvider, Secret, SettingsDocument, SettingsError, SettingsStore,
    test_connection, validate_base_url,
};
use ui::components::{ProviderEntry, ProviderKind, ProviderSettingsState, ProviderStatus};

#[path = "provider_settings_models.rs"]
mod models;
pub use models::{adopt_default_model, run_list_models, run_pick_model};

/// How long a connection test or a model list may take, key read included.
pub const TEST_TIME_LIMIT: Duration = Duration::from_secs(20);

const MISSING_STORAGE: &str = "Provider settings storage is not set up.";

/// Where the settings screen keeps its file and its keys. Stored as a gpui global.
#[derive(Clone)]
pub struct ProviderStorage {
    pub settings: SettingsStore,
    pub keys: Arc<dyn KeyStore>,
    /// How long a connection test may take. Window tests shorten it.
    pub test_time_limit: Duration,
}

impl gpui_kit::Global for ProviderStorage {}

impl ProviderStorage {
    /// The real storage: the given settings file and the macOS Keychain.
    #[cfg_attr(feature = "driver", allow(dead_code))]
    pub fn keychain(settings_path: PathBuf) -> Self {
        Self {
            settings: SettingsStore::new(settings_path),
            keys: Arc::new(KeychainKeyStore::new()),
            test_time_limit: TEST_TIME_LIMIT,
        }
    }
}

/// Result of a save, removal or connection test for one provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderOutcome {
    pub provider: ProviderKind,
    /// Key state read after the job. `None` when the key store could not answer.
    pub has_key: Option<bool>,
    /// Model and base URL that a successful save wrote.
    pub saved: Option<(String, Option<String>)>,
    /// Model the app wrote for a saved entry that had none, during a test.
    pub adopted: Option<String>,
    /// Status to show when the job succeeds.
    pub ok_status: ProviderStatus,
    /// Failure text. Never contains a key.
    pub result: Result<(), String>,
}

/// What the user typed for a save. The key is a plain string here, so it is never printed.
pub struct SaveRequest {
    pub provider: ProviderKind,
    pub api_key: Option<String>,
    pub model: String,
    pub base_url: Option<String>,
}

/// What the user typed for a test. The test is refused when these differ from what is saved.
pub struct TestRequest {
    pub provider: ProviderKind,
    pub model: String,
    pub base_url: Option<String>,
    pub key_typed: bool,
}

pub fn api_kind(kind: ProviderKind) -> ApiKind {
    match kind {
        ProviderKind::Claude => ApiKind::Anthropic,
        ProviderKind::OpenAi => ApiKind::OpenAi,
        ProviderKind::OpenRouter => ApiKind::OpenRouter,
        ProviderKind::DeepSeek => ApiKind::DeepSeek,
        ProviderKind::Gemini => ApiKind::Gemini,
    }
}

fn kind_for_id(id: &str) -> Option<ProviderKind> {
    ProviderKind::ALL
        .iter()
        .copied()
        .find(|kind| kind.id_slug() == id)
}

fn not_loaded(err: &SettingsError) -> String {
    format!("Saved settings were not loaded: {err}. Fix or move the file, then try again.")
}

/// Held while the settings file is read, changed and written. Its writers run on different
/// threads, and without this one could drop the other's change.
static WRITING: Mutex<()> = Mutex::new(());

fn writing() -> MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// True when a key is stored. The key itself is dropped here.
fn key_present(keys: &dyn KeyStore, id: &str) -> Result<bool, String> {
    match keys.get(id) {
        Ok(Some(secret)) => Ok(!secret.expose().trim().is_empty()),
        Ok(None) => Ok(false),
        Err(err) => Err(err.to_string()),
    }
}

fn failed(storage: &ProviderStorage, provider: ProviderKind, cause: String) -> ProviderOutcome {
    ProviderOutcome {
        provider,
        has_key: key_present(storage.keys.as_ref(), provider.id_slug()).ok(),
        saved: None,
        adopted: None,
        ok_status: ProviderStatus::Empty,
        result: Err(cause),
    }
}

/// Outcome used when no storage is set up. Keeps every action's failure on the same path.
pub fn unavailable(provider: ProviderKind) -> ProviderOutcome {
    ProviderOutcome {
        provider,
        has_key: None,
        saved: None,
        adopted: None,
        ok_status: ProviderStatus::Empty,
        result: Err(MISSING_STORAGE.to_owned()),
    }
}

/// Settings view state used when no storage is set up.
pub fn unavailable_state() -> ProviderSettingsState {
    let mut state = ProviderSettingsState::default();
    for entry in &mut state.entries {
        entry.status = ProviderStatus::Error {
            cause: MISSING_STORAGE.to_owned(),
        };
    }
    state
}

/// Read the file and the key state of every provider, for the screen when it opens.
///
/// A file that does not load is reported on every provider. A key store error is
/// reported on the provider it belongs to.
pub fn load_state(storage: &ProviderStorage) -> ProviderSettingsState {
    let (doc, load_error) = match storage.settings.load() {
        Ok(doc) => (doc, None),
        Err(err) => (SettingsDocument::default(), Some(not_loaded(&err))),
    };
    let selected = doc
        .selected
        .as_deref()
        .and_then(kind_for_id)
        .unwrap_or(ProviderKind::Claude);
    let entries = ProviderKind::ALL
        .iter()
        .map(|&provider| {
            let saved = doc
                .providers
                .iter()
                .find(|item| item.id == provider.id_slug());
            let (has_key, key_error) = match key_present(storage.keys.as_ref(), provider.id_slug())
            {
                Ok(present) => (present, None),
                Err(cause) => (false, Some(cause)),
            };
            let status = match load_error.clone().or(key_error) {
                Some(cause) => ProviderStatus::Error { cause },
                None => ProviderStatus::Empty,
            };
            ProviderEntry {
                provider,
                has_key,
                model: saved
                    .map(|item| item.default_model.clone())
                    .unwrap_or_default(),
                base_url: saved.and_then(|item| item.base_url.clone()),
                status,
            }
        })
        .collect();
    ProviderSettingsState {
        selected,
        in_use: doc.selected.as_deref().and_then(kind_for_id),
        entries,
    }
}

/// Save one provider. Order: check the URL, read the file (refuse when it does not load),
/// write the key if one was typed, then write the file. A failure at either step is
/// reported and the saved values are not changed.
pub fn run_save(storage: &ProviderStorage, request: SaveRequest) -> ProviderOutcome {
    let provider = request.provider;
    let id = provider.id_slug();
    if let Some(url) = request.base_url.as_deref()
        && let Err(err) = validate_base_url(url)
    {
        return failed(storage, provider, err.to_string());
    }
    let _writing = writing();
    let mut doc = match storage.settings.load() {
        Ok(doc) => doc,
        Err(err) => return failed(storage, provider, not_loaded(&err)),
    };
    if let Some(key) = request.api_key.filter(|value| !value.trim().is_empty())
        && let Err(err) = storage.keys.set(id, &Secret::new(key))
    {
        return failed(storage, provider, err.to_string());
    }
    // With no model chosen, OpenRouter routes by itself. The others get one from their list
    // after this save.
    let model = if request.model.is_empty() && provider == ProviderKind::OpenRouter {
        OPENROUTER_AUTO_MODEL.to_owned()
    } else {
        request.model
    };
    // Saving the form keeps the thinking effort the user already chose.
    let thinking_effort = doc
        .providers
        .iter()
        .find(|item| item.id == id)
        .map(|item| item.thinking_effort)
        .unwrap_or_default();
    let saved = SavedProvider {
        id: id.to_owned(),
        kind: api_kind(provider),
        base_url: request.base_url.clone(),
        default_model: model.clone(),
        thinking_effort,
    };
    match doc.providers.iter_mut().find(|item| item.id == id) {
        Some(slot) => *slot = saved,
        None => doc.providers.push(saved),
    }
    doc.selected = Some(id.to_owned());
    if let Err(err) = storage.settings.save(&doc) {
        return failed(storage, provider, err.to_string());
    }
    let has_key = key_present(storage.keys.as_ref(), id).ok();
    let ok_status = if has_key == Some(true) {
        ProviderStatus::Ready
    } else {
        ProviderStatus::Empty
    };
    ProviderOutcome {
        provider,
        has_key,
        saved: Some((model, request.base_url)),
        adopted: None,
        ok_status,
        result: Ok(()),
    }
}

/// Remove the stored key. The saved settings file is not changed.
pub fn run_remove(storage: &ProviderStorage, provider: ProviderKind) -> ProviderOutcome {
    match storage.keys.delete(provider.id_slug()) {
        Ok(()) => ProviderOutcome {
            provider,
            has_key: Some(false),
            saved: None,
            adopted: None,
            ok_status: ProviderStatus::Empty,
            result: Ok(()),
        },
        Err(err) => failed(storage, provider, err.to_string()),
    }
}

/// Test the saved settings for one provider. Refused when the fields on screen differ from
/// the saved ones, so a result never claims that unsaved values were tested.
pub fn run_test(
    storage: &ProviderStorage,
    request: TestRequest,
    time_limit: Duration,
) -> ProviderOutcome {
    let provider = request.provider;
    let doc = match storage.settings.load() {
        Ok(doc) => doc,
        Err(err) => return failed(storage, provider, not_loaded(&err)),
    };
    let Some(mut saved) = doc
        .providers
        .iter()
        .find(|item| item.id == provider.id_slug())
        .cloned()
    else {
        return failed(
            storage,
            provider,
            "Save this provider before testing.".to_owned(),
        );
    };
    let same = saved.default_model == request.model && saved.base_url == request.base_url;
    if !same || request.key_typed {
        return failed(
            storage,
            provider,
            "The fields on screen differ from the saved settings. Save them, then test.".to_owned(),
        );
    }
    let adopted = match models::model_for_test(storage, provider, &mut saved) {
        Ok(adopted) => adopted,
        Err(cause) => return failed(storage, provider, cause),
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            return failed(
                storage,
                provider,
                format!("Could not start the test: {err}"),
            );
        }
    };
    let tested = runtime.block_on(test_connection(
        &saved,
        Arc::clone(&storage.keys),
        time_limit,
    ));
    let outcome = match tested {
        Ok(()) => ProviderOutcome {
            provider,
            has_key: key_present(storage.keys.as_ref(), provider.id_slug()).ok(),
            saved: None,
            adopted: None,
            ok_status: ProviderStatus::Ready,
            result: Ok(()),
        },
        Err(err) => failed(storage, provider, err.cause),
    };
    ProviderOutcome { adopted, ..outcome }
}

/// Makes a saved provider the one the agent uses. Its key and fields are kept.
/// Blocking: call it off the interface thread.
pub fn save_selected_provider(
    storage: &ProviderStorage,
    provider: ProviderKind,
) -> Result<(), String> {
    let _writing = writing();
    let mut doc = storage.settings.load().map_err(|err| not_loaded(&err))?;
    let id = provider.id_slug();
    if !doc.providers.iter().any(|item| item.id == id) {
        return Err("That provider is not saved. Open Settings and save it again.".into());
    }
    doc.selected = Some(id.to_owned());
    storage
        .settings
        .save(&doc)
        .map_err(|err| format!("The provider could not be chosen: {err}."))
}

/// The thinking effort saved for the selected provider, and why the model takes none (if so).
/// `Default` and no note when nothing is saved. Blocking: call it off the interface thread.
pub fn load_thinking_effort(
    storage: &ProviderStorage,
) -> (providers::ThinkingEffort, Option<&'static str>) {
    let Ok(doc) = storage.settings.load() else {
        return (providers::ThinkingEffort::Default, None);
    };
    let Some(saved) = doc
        .selected
        .as_ref()
        .and_then(|selected| doc.providers.iter().find(|item| &item.id == selected))
    else {
        return (providers::ThinkingEffort::Default, None);
    };
    let note = match providers::effort_support(saved.kind, &saved.default_model) {
        providers::EffortSupport::Supported => None,
        providers::EffortSupport::NoControl(reason) => Some(reason),
    };
    (saved.thinking_effort, note)
}

/// Saves the thinking effort on the selected provider. The key and the other fields are kept.
/// Blocking: call it off the interface thread.
pub fn save_thinking_effort(
    storage: &ProviderStorage,
    effort: providers::ThinkingEffort,
) -> Result<(), String> {
    let _writing = writing();
    let mut doc = storage.settings.load().map_err(|err| not_loaded(&err))?;
    let Some(selected) = doc.selected.clone() else {
        return Err(
            "No provider is selected. Open Settings, choose a provider and save it.".into(),
        );
    };
    let Some(saved) = doc.providers.iter_mut().find(|item| item.id == selected) else {
        return Err("The selected provider is not saved. Open Settings and save it again.".into());
    };
    saved.thinking_effort = effort;
    storage
        .settings
        .save(&doc)
        .map_err(|err| format!("The thinking effort could not be saved: {err}."))
}
