use std::path::Path;

use crate::error::UpdateError;

/// Fetches bytes over the network. The app uses `curl`; tests use a fake.
pub trait Transport {
    /// Returns the response body. Fails when the body is bigger than `max_bytes`.
    fn fetch(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, UpdateError>;

    /// Writes the response body to `dest` and returns its size in bytes.
    fn fetch_to_file(&self, url: &str, dest: &Path, max_bytes: u64) -> Result<u64, UpdateError>;
}
