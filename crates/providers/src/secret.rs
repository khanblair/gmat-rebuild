//! Redacted wrapper type for API keys and other credentials.

use std::fmt;

/// Wrapper for sensitive values such as API keys.
///
/// Implements `Debug` with a fixed redacted marker and intentionally omits
/// `Display`, `Serialize`, and `Deserialize`.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Wrap a secret string value.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Borrow the underlying value only at the boundary that needs it.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// True when the wrapped value is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([REDACTED])")
    }
}
