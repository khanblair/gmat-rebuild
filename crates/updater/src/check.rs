use semver::Version;

use crate::error::UpdateError;
use crate::feed::Feed;
use crate::manifest::{Manifest, verify_signature};
use crate::transport::Transport;

const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_SIGNATURE_BYTES: u64 = 4 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    /// The build has no public key. Nothing was fetched.
    NotConfigured,
    /// The release is the same as or older than the running app.
    UpToDate,
    /// A newer signed release. Holds its verified manifest.
    Available(Manifest),
}

/// Fetches the manifest and its signature, verifies the signature first, then parses.
/// Only a newer semantic version counts as an update.
pub fn check(
    transport: &dyn Transport,
    feed: &Feed,
    public_key: Option<&[u8]>,
    current_version: &str,
) -> Result<CheckOutcome, UpdateError> {
    let Some(key) = public_key else {
        return Ok(CheckOutcome::NotConfigured);
    };
    let current = Version::parse(current_version)
        .map_err(|err| UpdateError::BadManifest(format!("current version: {err}")))?;
    let manifest_bytes = transport.fetch(&feed.manifest_url(), MAX_MANIFEST_BYTES)?;
    let signature = transport.fetch(&feed.signature_url(), MAX_SIGNATURE_BYTES)?;
    verify_signature(key, &manifest_bytes, &signature)?;
    let manifest = Manifest::parse(&manifest_bytes)?;
    if manifest.parsed_version()? > current {
        Ok(CheckOutcome::Available(manifest))
    } else {
        Ok(CheckOutcome::UpToDate)
    }
}
