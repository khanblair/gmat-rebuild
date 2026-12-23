use std::fs::{self, DirBuilder, File};
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use ring::digest::{self, SHA256};

use crate::error::UpdateError;
use crate::feed::Feed;
use crate::hex;
use crate::manifest::Manifest;
use crate::transport::Transport;

const READ_CHUNK: usize = 64 * 1024;

/// Makes a new folder for one download, readable only by this user (mode 0700).
pub fn create_private_dir() -> Result<PathBuf, UpdateError> {
    let dir = std::env::temp_dir().join(format!("app-update-{}", crate::unique_suffix()));
    DirBuilder::new().mode(0o700).create(&dir)?;
    Ok(dir)
}

/// SHA-256 in hex and the size in bytes of a file, read in chunks.
pub fn sha256_of_file(path: &Path) -> Result<(String, u64), UpdateError> {
    let mut file = File::open(path)?;
    let mut context = digest::Context::new(&SHA256);
    let mut buffer = vec![0u8; READ_CHUNK];
    let mut total = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        context.update(&buffer[..read]);
        total += read as u64;
    }
    Ok((hex::encode(context.finish().as_ref()), total))
}

/// Checks a file's size and SHA-256 against the signed manifest. Size is checked first.
pub fn verify_archive(path: &Path, manifest: &Manifest) -> Result<(), UpdateError> {
    let (hash, size) = sha256_of_file(path)?;
    if size != manifest.size {
        return Err(UpdateError::SizeMismatch);
    }
    if hash != manifest.sha256 {
        return Err(UpdateError::HashMismatch);
    }
    Ok(())
}

/// A downloaded archive that passed the size and SHA-256 check against its signed manifest.
/// Only `download` can build one, so `install` accepts nothing else.
#[derive(Debug)]
pub struct VerifiedArchive {
    path: PathBuf,
    manifest: Manifest,
}

impl VerifiedArchive {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
}

/// Fetches the archive into `dir` and verifies it. A file that fails the check is deleted.
pub fn download(
    transport: &dyn Transport,
    feed: &Feed,
    manifest: &Manifest,
    dir: &Path,
) -> Result<VerifiedArchive, UpdateError> {
    manifest.validate()?;
    let url = feed.archive_url(&manifest.archive)?;
    let dest = dir.join(&manifest.archive);
    let result = transport
        .fetch_to_file(&url, &dest, manifest.size)
        .and_then(|_| verify_archive(&dest, manifest));
    match result {
        Ok(()) => Ok(VerifiedArchive {
            path: dest,
            manifest: manifest.clone(),
        }),
        Err(err) => {
            let _ = fs::remove_file(&dest);
            Err(err)
        }
    }
}
