//! Provider storage for `driver` builds, which are used to take screenshots of the app.
//!
//! Keys live in memory only, so a driver run never reads or writes the macOS Keychain.
//! `PERIAPSIS_DRIVER_KEYS` names the providers that get a placeholder key, for example
//! `claude,deepseek`. Point a provider at a local mock server with its base URL.

use std::path::PathBuf;
use std::sync::Arc;

use providers::{KeyStore, MemoryKeyStore, Secret, SettingsStore};

use crate::provider_settings_store::{ProviderStorage, TEST_TIME_LIMIT};

/// Placeholder value. It is not a key of any provider.
const PLACEHOLDER: &str = "driver-placeholder";

pub(crate) fn storage(settings_path: PathBuf) -> ProviderStorage {
    let keys = MemoryKeyStore::new();
    let names = std::env::var("PERIAPSIS_DRIVER_KEYS").unwrap_or_default();
    for id in names.split(',').map(str::trim).filter(|id| !id.is_empty()) {
        if let Err(err) = keys.set(id, &Secret::new(PLACEHOLDER)) {
            eprintln!("{err}");
        }
    }
    ProviderStorage {
        settings: SettingsStore::new(settings_path),
        keys: Arc::new(keys),
        test_time_limit: TEST_TIME_LIMIT,
    }
}
