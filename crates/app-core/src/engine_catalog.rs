//! The engine's describe catalog: its creatable resource types, their fields and
//! its mission command names. The engine is asked once; a good answer is kept,
//! and later reads return it without asking again. A failed answer is not kept.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use engine_client::{DescribeError, DescribeReport, LaunchConfig, describe};
use engine_protocol::{ResourceField, ResourceTypeFrame};
use thiserror::Error;

/// Longest time one describe call may take, host start-up included.
pub const DESCRIBE_TIME_LIMIT: Duration = Duration::from_secs(30);

/// Asks a sandboxed host to describe the engine. Tests pass a fake.
pub trait DescribeSource: Send + Sync {
    fn describe(
        &self,
        config: &LaunchConfig,
        time_limit: Duration,
    ) -> Result<DescribeReport, DescribeError>;
}

/// The production source, backed by the engine host.
#[derive(Debug, Default, Clone, Copy)]
pub struct EngineDescriber;

impl DescribeSource for EngineDescriber {
    fn describe(
        &self,
        config: &LaunchConfig,
        time_limit: Duration,
    ) -> Result<DescribeReport, DescribeError> {
        describe(config, time_limit)
    }
}

/// Most choices the host sends for one enumerated field.
pub const CHOICE_LIMIT: usize = 256;

/// Longest text for one choice. A longer choice drops the whole list.
pub const CHOICE_BYTES: usize = 256;

/// The engine's choices for a field, shown whole or not at all. A list over either cap, or
/// with an empty choice, gives none, so the field stays text.
#[must_use]
pub fn field_choices(field: &ResourceField) -> Vec<String> {
    let fits = field.choices.len() <= CHOICE_LIMIT
        && field
            .choices
            .iter()
            .all(|choice| !choice.is_empty() && choice.len() <= CHOICE_BYTES);
    if fits {
        field.choices.clone()
    } else {
        Vec::new()
    }
}

/// Longest unit text kept for one field.
pub const UNIT_BYTES: usize = 32;

/// The engine's unit for a field, shown whole or not at all. An empty unit, one over the
/// length cap, one with a control character, or a placeholder ("?" or "TBD") gives none.
#[must_use]
pub fn field_unit(field: &ResourceField) -> Option<String> {
    let unit = field.unit.as_deref()?;
    let usable = !unit.trim().is_empty()
        && unit.len() <= UNIT_BYTES
        && !unit
            .chars()
            .any(|character| character.is_control() || character == '?')
        && unit != "TBD";
    usable.then(|| unit.to_owned())
}

/// Why the catalog could not be given.
#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("no engine is configured")]
    NotConfigured,

    #[error(transparent)]
    Describe(#[from] DescribeError),
    #[error("the describe folder could not be prepared: {0}")]
    Folder(String),
}

/// The engine's describe answer, with queries over it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    report: DescribeReport,
}

impl Catalog {
    /// Wraps a describe report.
    #[must_use]
    pub const fn from_report(report: DescribeReport) -> Self {
        Self { report }
    }

    /// The report as the engine host sent it, including the skipped counts.
    #[must_use]
    pub const fn report(&self) -> &DescribeReport {
        &self.report
    }

    /// Every creatable resource type, in the order the engine listed them.
    #[must_use]
    pub fn resource_types(&self) -> &[ResourceTypeFrame] {
        &self.report.resource_types
    }

    /// The resource type with this exact name, if the engine can create it.
    #[must_use]
    pub fn resource_type(&self, name: &str) -> Option<&ResourceTypeFrame> {
        self.report.resource_types.iter().find(|t| t.name == name)
    }

    /// The fields of the resource type with this exact name.
    #[must_use]
    pub fn fields(&self, type_name: &str) -> Option<&[ResourceField]> {
        self.resource_type(type_name)
            .map(|resource| resource.fields.as_slice())
    }

    /// Every resource type that has a field with this exact name.
    #[must_use]
    pub fn types_with_field(&self, field_name: &str) -> Vec<&ResourceTypeFrame> {
        self.report
            .resource_types
            .iter()
            .filter(|t| t.fields.iter().any(|f| f.name == field_name))
            .collect()
    }

    /// Every mission command name, in the order the engine listed them.
    #[must_use]
    pub fn commands(&self) -> &[String] {
        &self.report.commands
    }

    /// True when the engine lists a mission command with this exact name.
    #[must_use]
    pub fn has_command(&self, name: &str) -> bool {
        self.report.commands.iter().any(|c| c == name)
    }

    /// True when the host stopped listing resource types at its cap.
    #[must_use]
    pub const fn resource_types_truncated(&self) -> bool {
        self.report.resource_types_truncated
    }

    /// True when the host stopped listing commands at its cap.
    #[must_use]
    pub const fn commands_truncated(&self) -> bool {
        self.report.commands_truncated
    }

    /// True when the engine cut any list short: the resource types, the
    /// commands, or the fields of any one resource type.
    #[must_use]
    pub fn any_truncated(&self) -> bool {
        self.report.resource_types_truncated
            || self.report.commands_truncated
            || self
                .report
                .resource_types
                .iter()
                .any(|t| t.fields_truncated)
    }
}

/// The engine settings and the kept catalog. Share it with `Arc` across threads.
///
/// The first successful [`EngineCatalog::catalog`] call asks the engine. Calls
/// that arrive while that call runs wait for it and then get the same answer.
/// A failed call is returned as an error and is not kept, so the next call
/// asks again. The describe call can take a while, so run it off the interface
/// thread.
pub struct EngineCatalog {
    settings: Option<LaunchConfig>,
    source: Arc<dyn DescribeSource>,
    time_limit: Duration,
    kept: Mutex<Option<Arc<Catalog>>>,
}

impl EngineCatalog {
    /// Creates a catalog over `source`. With `None` settings, every call fails
    /// with [`CatalogError::NotConfigured`] and the engine is never asked.
    #[must_use]
    pub fn new(settings: Option<LaunchConfig>, source: Arc<dyn DescribeSource>) -> Self {
        Self {
            settings,
            source,
            time_limit: DESCRIBE_TIME_LIMIT,
            kept: Mutex::new(None),
        }
    }

    /// Creates a catalog that asks the real engine host.
    #[must_use]
    pub fn engine(settings: Option<LaunchConfig>) -> Self {
        Self::new(settings, Arc::new(EngineDescriber))
    }

    /// Replaces the time limit given to each describe call.
    #[must_use]
    pub const fn with_time_limit(mut self, time_limit: Duration) -> Self {
        self.time_limit = time_limit;
        self
    }

    /// The engine settings, or `None` when no engine is configured.
    #[must_use]
    pub const fn settings(&self) -> Option<&LaunchConfig> {
        self.settings.as_ref()
    }

    /// The engine's catalog. Asks the engine only when no answer is kept yet.
    pub fn catalog(&self) -> Result<Arc<Catalog>, CatalogError> {
        let Some(config) = self.settings.as_ref() else {
            return Err(CatalogError::NotConfigured);
        };
        let mut kept = self.lock_kept();
        if let Some(catalog) = kept.as_ref() {
            return Ok(Arc::clone(catalog));
        }
        let report = self.source.describe(config, self.time_limit)?;
        let catalog = Arc::new(Catalog::from_report(report));
        *kept = Some(Arc::clone(&catalog));
        Ok(catalog)
    }

    fn lock_kept(&self) -> MutexGuard<'_, Option<Arc<Catalog>>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
