//! Saved provider list and selected provider, kept in `settings.toml`.
//!
//! The file never holds a key. Provider entries refuse unknown fields, and a
//! key-like field name anywhere in the file is refused on load and on save.
//! Tables that this module does not own are kept as they are on save.

use std::collections::HashSet;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use thiserror::Error;
use toml::{Table, Value};

use crate::{ProviderSettings, validate_base_url};

const PROVIDERS_KEY: &str = "providers";
const SELECTED_KEY: &str = "selected";
/// Field names that would mean a secret is being stored in the file.
const SECRET_LIKE_NAMES: [&str; 6] = ["api_key", "apikey", "key", "secret", "token", "password"];
const MAX_ID_LEN: usize = 64;

/// Failure to read, write or accept `settings.toml`. Never holds a key.
#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("settings file {} could not be {action}: {reason}", .path.display())]
    Io {
        path: PathBuf,
        action: &'static str,
        reason: String,
    },
    #[error("settings file {} is not valid: {reason}", .path.display())]
    Invalid { path: PathBuf, reason: String },
    #[error("settings file {} is a symbolic link and will not be used", .path.display())]
    Symlink { path: PathBuf },
}

/// Saved provider settings: the providers and which one is selected.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingsDocument {
    pub selected: Option<String>,
    pub providers: Vec<ProviderSettings>,
}

/// Check a provider id: 1 to 64 ASCII letters, digits, `-` or `_`.
pub fn validate_id(id: &str) -> Result<(), String> {
    let valid = !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if valid {
        Ok(())
    } else {
        Err(format!(
            "provider id must be 1 to {MAX_ID_LEN} letters, digits, '-' or '_'"
        ))
    }
}

/// Check ids, base URLs and the selected id before anything is read or written.
pub fn validate_document(doc: &SettingsDocument) -> Result<(), String> {
    let mut seen = HashSet::new();
    for provider in &doc.providers {
        validate_id(&provider.id)?;
        if !seen.insert(provider.id.as_str()) {
            return Err("provider ids must be unique".to_string());
        }
        if looks_like_key(&provider.id) || looks_like_key(&provider.default_model) {
            return Err(
                "provider id and model must not start with 'sk-', which is how API keys start"
                    .to_string(),
            );
        }
        if let Some(url) = provider.base_url.as_deref() {
            validate_base_url(url).map_err(|err| err.to_string())?;
        }
    }
    if let Some(selected) = doc.selected.as_deref()
        && !seen.contains(selected)
    {
        return Err("selected provider id matches no saved provider".to_string());
    }
    Ok(())
}

/// True when a value starts like an API key (`sk-`, any case).
fn looks_like_key(value: &str) -> bool {
    value.to_ascii_lowercase().starts_with("sk-")
}

/// Reads and writes one `settings.toml` at a fixed path.
#[derive(Debug, Clone)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    /// Create a store for the file at `path`. The file need not exist yet.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The file this store reads and writes.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Load the settings. A missing file gives an empty document. Never writes.
    pub fn load(&self) -> Result<SettingsDocument, SettingsError> {
        match self.read_table()? {
            Some(table) => document_from_table(&self.path, &table),
            None => Ok(SettingsDocument::default()),
        }
    }

    /// Replace the providers and selection, keeping other top-level tables.
    ///
    /// The write is atomic: a temporary file in the same folder is renamed over
    /// the old one. The file is mode 0600 and a folder this call creates is 0700.
    pub fn save(&self, doc: &SettingsDocument) -> Result<(), SettingsError> {
        self.invalid(validate_document(doc))?;
        let mut table = self.read_table()?.unwrap_or_default();
        table.remove(PROVIDERS_KEY);
        table.remove(SELECTED_KEY);
        if let Some(selected) = &doc.selected {
            table.insert(SELECTED_KEY.to_string(), Value::String(selected.clone()));
        }
        let mut providers = Vec::with_capacity(doc.providers.len());
        for provider in &doc.providers {
            let value = Value::try_from(provider).map_err(|err| SettingsError::Invalid {
                path: self.path.clone(),
                reason: err.to_string(),
            })?;
            providers.push(value);
        }
        table.insert(PROVIDERS_KEY.to_string(), Value::Array(providers));
        self.invalid(ensure_no_secret_names(&table))?;
        let text = toml::to_string_pretty(&table).map_err(|err| SettingsError::Invalid {
            path: self.path.clone(),
            reason: err.to_string(),
        })?;
        self.write_atomic(&text)
    }

    /// Read and parse the file. `None` when it does not exist.
    fn read_table(&self) -> Result<Option<Table>, SettingsError> {
        match fs::symlink_metadata(&self.path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(SettingsError::Symlink {
                    path: self.path.clone(),
                });
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(self.io("read", &err)),
        }
        let text = fs::read_to_string(&self.path).map_err(|err| self.io("read", &err))?;
        // The parser's own text can quote the bad value, so only a line number is reported.
        let table: Table = toml::from_str(&text).map_err(|err| SettingsError::Invalid {
            path: self.path.clone(),
            reason: match err.span() {
                Some(span) => format!("not valid TOML at line {}", line_of(&text, span.start)),
                None => "not valid TOML".to_string(),
            },
        })?;
        self.invalid(ensure_no_secret_names(&table))?;
        Ok(Some(table))
    }

    /// Write `text` to a new 0600 temporary file, then rename it over the target.
    fn write_atomic(&self, text: &str) -> Result<(), SettingsError> {
        let parent = self
            .path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if !parent.exists() {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(|err| self.io("written", &err))?;
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let file_name = self
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "settings.toml".to_string());
        let temp = parent.join(format!(".{file_name}.{}.{stamp}.tmp", std::process::id()));

        let result = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&temp)
                .map_err(|err| self.io("written", &err))?;
            file.write_all(text.as_bytes())
                .and_then(|()| file.sync_all())
                .map_err(|err| self.io("written", &err))?;
            fs::rename(&temp, &self.path).map_err(|err| self.io("written", &err))
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }

    fn io(&self, action: &'static str, err: &std::io::Error) -> SettingsError {
        SettingsError::Io {
            path: self.path.clone(),
            action,
            reason: err.kind().to_string(),
        }
    }

    fn invalid<T>(&self, result: Result<T, String>) -> Result<T, SettingsError> {
        result.map_err(|reason| SettingsError::Invalid {
            path: self.path.clone(),
            reason,
        })
    }
}

fn document_from_table(path: &Path, table: &Table) -> Result<SettingsDocument, SettingsError> {
    let invalid = |reason: String| SettingsError::Invalid {
        path: path.to_path_buf(),
        reason,
    };
    let selected = match table.get(SELECTED_KEY) {
        None => None,
        Some(Value::String(id)) => Some(id.clone()),
        Some(_) => return Err(invalid("selected must be a string".to_string())),
    };
    let providers = match table.get(PROVIDERS_KEY) {
        None => Vec::new(),
        Some(value) => value
            .clone()
            .try_into::<Vec<ProviderSettings>>()
            // Serde's message quotes the rejected value, so it is not passed on.
            .map_err(|_| {
                invalid(
                    "a provider entry has a missing, unknown or wrongly typed field".to_string(),
                )
            })?,
    };
    let doc = SettingsDocument {
        selected,
        providers,
    };
    validate_document(&doc).map_err(invalid)?;
    Ok(doc)
}

/// Line number (1-based) of a byte offset in `text`. Clamped, never panics.
fn line_of(text: &str, offset: usize) -> usize {
    let end = offset.min(text.len());
    text.as_bytes()[..end]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

/// Refuse any table key that names a secret, at any depth.
fn ensure_no_secret_names(table: &Table) -> Result<(), String> {
    for (name, value) in table {
        if SECRET_LIKE_NAMES.contains(&name.to_ascii_lowercase().as_str()) {
            return Err(format!(
                "field '{name}' is not allowed; keys stay in the Keychain"
            ));
        }
        ensure_value_has_no_secret_names(value)?;
    }
    Ok(())
}

fn ensure_value_has_no_secret_names(value: &Value) -> Result<(), String> {
    match value {
        Value::Table(table) => ensure_no_secret_names(table),
        Value::Array(items) => items.iter().try_for_each(ensure_value_has_no_secret_names),
        _ => Ok(()),
    }
}
