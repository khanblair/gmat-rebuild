use ring::signature::{ED25519, UnparsedPublicKey};
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::error::UpdateError;

/// Largest archive the manifest may describe (2 GiB).
pub const MAX_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// The signed description of one release archive (`update.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    pub archive: String,
    pub sha256: String,
    pub size: u64,
}

impl Manifest {
    /// Parses and checks manifest bytes. Call this only after the signature is verified.
    pub fn parse(bytes: &[u8]) -> Result<Self, UpdateError> {
        let manifest: Manifest =
            serde_json::from_slice(bytes).map_err(|err| bad(&format!("not valid JSON: {err}")))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Checks every field. The archive name must be a plain `.zip` file name.
    pub fn validate(&self) -> Result<(), UpdateError> {
        self.parsed_version()?;
        if !is_plain_zip_name(&self.archive) {
            return Err(bad("archive must be a plain .zip file name"));
        }
        if !is_sha256_hex(&self.sha256) {
            return Err(bad("sha256 must be 64 lowercase hex characters"));
        }
        if self.size == 0 || self.size > MAX_ARCHIVE_BYTES {
            return Err(bad("size is out of range"));
        }
        Ok(())
    }

    /// The version as a semantic version.
    pub fn parsed_version(&self) -> Result<Version, UpdateError> {
        Version::parse(&self.version).map_err(|err| bad(&format!("version: {err}")))
    }
}

/// Checks an Ed25519 signature over the exact manifest bytes.
pub fn verify_signature(
    public_key: &[u8],
    manifest_bytes: &[u8],
    signature: &[u8],
) -> Result<(), UpdateError> {
    UnparsedPublicKey::new(&ED25519, public_key)
        .verify(manifest_bytes, signature)
        .map_err(|_| UpdateError::BadSignature)
}

fn bad(message: &str) -> UpdateError {
    UpdateError::BadManifest(message.to_string())
}

fn is_plain_zip_name(name: &str) -> bool {
    name.len() <= 255
        && name.ends_with(".zip")
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
