use std::fs;
use std::path::Path;

use ring::signature::Ed25519KeyPair;
use semver::Version;

use crate::download::sha256_of_file;
use crate::error::UpdateError;
use crate::feed::{MANIFEST_FILE, SIGNATURE_FILE};
use crate::manifest::Manifest;

/// The archive name for a version: `periapsis-<version>-macos-arm64.zip`.
pub fn archive_name(version: &str) -> String {
    format!("periapsis-{version}-macos-arm64.zip")
}

/// Writes `update.json` and its signature for a release zip into `out_dir`.
/// The signature is raw Ed25519 bytes over the exact `update.json` bytes.
pub fn sign_release(
    key_pair: &Ed25519KeyPair,
    version: &str,
    zip: &Path,
    out_dir: &Path,
) -> Result<Manifest, UpdateError> {
    Version::parse(version).map_err(|err| UpdateError::BadManifest(format!("version: {err}")))?;
    let file_name = zip
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| UpdateError::BadManifest("zip has no file name".into()))?;
    if file_name != archive_name(version) {
        return Err(UpdateError::BadManifest(format!(
            "zip must be named {}",
            archive_name(version)
        )));
    }
    let (sha256, size) = sha256_of_file(zip)?;
    let manifest = Manifest {
        version: version.to_string(),
        archive: file_name.to_string(),
        sha256,
        size,
    };
    manifest.validate()?;
    let bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|err| UpdateError::BadManifest(err.to_string()))?;
    let signature = key_pair.sign(&bytes);
    fs::write(out_dir.join(MANIFEST_FILE), &bytes)?;
    fs::write(out_dir.join(SIGNATURE_FILE), signature.as_ref())?;
    Ok(manifest)
}
