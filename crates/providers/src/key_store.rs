//! Key storage abstraction with macOS Keychain and in-memory implementations.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};
use thiserror::Error;

use crate::Secret;

/// Fixed macOS Keychain service name used for provider API keys.
pub const KEYCHAIN_SERVICE: &str = "gmat-rebuild.providers";

/// OSStatus value for `errSecItemNotFound`.
const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;

/// Errors returned by a [`KeyStore`]. Never contains key material.
#[derive(Debug, Error)]
pub enum KeyStoreError {
    #[error("key store access failed for provider '{provider}': {reason}")]
    Backend { provider: String, reason: String },
    #[error("stored key for provider '{provider}' is not valid UTF-8")]
    InvalidEncoding { provider: String },
    #[error("provider id must not be empty")]
    EmptyProviderId,
}

/// Storage backend for provider API keys, indexed by provider ID.
pub trait KeyStore: Send + Sync {
    /// Look up the key for `provider_id`. Returns `Ok(None)` when absent.
    fn get(&self, provider_id: &str) -> Result<Option<Secret>, KeyStoreError>;
    /// Save or replace the key for `provider_id`.
    fn set(&self, provider_id: &str, key: &Secret) -> Result<(), KeyStoreError>;
    /// Remove the key for `provider_id`. Deleting a missing key succeeds.
    fn delete(&self, provider_id: &str) -> Result<(), KeyStoreError>;
}

/// macOS Keychain key store using generic password items under one service name.
#[derive(Debug, Clone)]
pub struct KeychainKeyStore {
    service: String,
}

impl Default for KeychainKeyStore {
    fn default() -> Self {
        Self::new()
    }
}

impl KeychainKeyStore {
    /// Create a store using the app's fixed Keychain service name.
    pub fn new() -> Self {
        Self {
            service: KEYCHAIN_SERVICE.to_string(),
        }
    }

    /// Create a store scoped to a custom service name for isolated tests.
    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    /// Return the Keychain service name used by this store.
    pub fn service(&self) -> &str {
        &self.service
    }
}

impl KeyStore for KeychainKeyStore {
    fn get(&self, provider_id: &str) -> Result<Option<Secret>, KeyStoreError> {
        check_provider_id(provider_id)?;
        match get_generic_password(&self.service, provider_id) {
            Ok(bytes) => {
                // Drop the conversion error so invalid secret bytes never surface in errors.
                let value =
                    String::from_utf8(bytes).map_err(|_| KeyStoreError::InvalidEncoding {
                        provider: provider_id.to_string(),
                    })?;
                Ok(Some(Secret::new(value)))
            }
            Err(err) if err.code() == ERR_SEC_ITEM_NOT_FOUND => Ok(None),
            Err(err) => Err(keychain_error(provider_id, &err)),
        }
    }

    fn set(&self, provider_id: &str, key: &Secret) -> Result<(), KeyStoreError> {
        check_provider_id(provider_id)?;
        set_generic_password(&self.service, provider_id, key.expose().as_bytes())
            .map_err(|err| keychain_error(provider_id, &err))
    }

    fn delete(&self, provider_id: &str) -> Result<(), KeyStoreError> {
        check_provider_id(provider_id)?;
        match delete_generic_password(&self.service, provider_id) {
            Ok(()) => Ok(()),
            Err(err) if err.code() == ERR_SEC_ITEM_NOT_FOUND => Ok(()),
            Err(err) => Err(keychain_error(provider_id, &err)),
        }
    }
}

/// In-memory key store for tests.
#[derive(Default)]
pub struct MemoryKeyStore {
    entries: Mutex<HashMap<String, Secret>>,
}

impl MemoryKeyStore {
    /// Create an empty in-memory key store.
    pub fn new() -> Self {
        Self::default()
    }
}

impl fmt::Debug for MemoryKeyStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = self.entries.lock().map(|map| map.len()).unwrap_or(0);
        f.debug_struct("MemoryKeyStore")
            .field("entry_count", &count)
            .finish()
    }
}

impl KeyStore for MemoryKeyStore {
    fn get(&self, provider_id: &str) -> Result<Option<Secret>, KeyStoreError> {
        check_provider_id(provider_id)?;
        let map = self.entries.lock().map_err(|_| lock_error(provider_id))?;
        Ok(map.get(provider_id).cloned())
    }

    fn set(&self, provider_id: &str, key: &Secret) -> Result<(), KeyStoreError> {
        check_provider_id(provider_id)?;
        let mut map = self.entries.lock().map_err(|_| lock_error(provider_id))?;
        map.insert(provider_id.to_string(), key.clone());
        Ok(())
    }

    fn delete(&self, provider_id: &str) -> Result<(), KeyStoreError> {
        check_provider_id(provider_id)?;
        let mut map = self.entries.lock().map_err(|_| lock_error(provider_id))?;
        map.remove(provider_id);
        Ok(())
    }
}

fn check_provider_id(provider_id: &str) -> Result<(), KeyStoreError> {
    if provider_id.trim().is_empty() {
        return Err(KeyStoreError::EmptyProviderId);
    }
    Ok(())
}

fn keychain_error(provider_id: &str, err: &security_framework::base::Error) -> KeyStoreError {
    KeyStoreError::Backend {
        provider: provider_id.to_string(),
        reason: format!("OSStatus {}: {}", err.code(), err),
    }
}

fn lock_error(provider_id: &str) -> KeyStoreError {
    KeyStoreError::Backend {
        provider: provider_id.to_string(),
        reason: "in-memory store lock poisoned".to_string(),
    }
}
