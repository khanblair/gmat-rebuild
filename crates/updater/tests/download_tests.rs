mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use common::*;
use updater::download::{create_private_dir, download};
use updater::error::UpdateError;
use updater::manifest::Manifest;

const ZIP_BYTES: &[u8] = b"release archive bytes";

fn manifest_for(bytes: &[u8]) -> Manifest {
    Manifest {
        version: VERSION_NEW.to_string(),
        archive: archive_name(VERSION_NEW),
        sha256: sha256_hex(bytes),
        size: bytes.len() as u64,
    }
}

fn transport_with(manifest: &Manifest, bytes: &[u8]) -> FakeTransport {
    FakeTransport::default().with(&format!("{FEED_BASE}{}", manifest.archive), bytes.to_vec())
}

#[test]
fn good_archive_is_kept() {
    let dir = TempDir::new("download-good");
    let manifest = manifest_for(ZIP_BYTES);
    let transport = transport_with(&manifest, ZIP_BYTES);
    let archive = download(&transport, &feed(), &manifest, dir.path()).expect("download");
    assert_eq!(fs::read(archive.path()).expect("read"), ZIP_BYTES);
}

#[test]
fn wrong_hash_is_refused_and_file_removed() {
    let dir = TempDir::new("download-hash");
    let mut manifest = manifest_for(ZIP_BYTES);
    manifest.sha256 = sha256_hex(b"other bytes of the same kind");
    let transport = transport_with(&manifest, ZIP_BYTES);
    let result = download(&transport, &feed(), &manifest, dir.path());
    assert!(matches!(result, Err(UpdateError::HashMismatch)));
    assert!(!dir.path().join(&manifest.archive).exists());
}

#[test]
fn wrong_size_is_refused_and_file_removed() {
    let dir = TempDir::new("download-size");
    let mut manifest = manifest_for(ZIP_BYTES);
    manifest.size += 1;
    let transport = transport_with(&manifest, ZIP_BYTES);
    let result = download(&transport, &feed(), &manifest, dir.path());
    assert!(matches!(result, Err(UpdateError::SizeMismatch)));
    assert!(!dir.path().join(&manifest.archive).exists());
}

#[test]
fn archive_bigger_than_signed_size_is_refused() {
    let dir = TempDir::new("download-big");
    let mut manifest = manifest_for(ZIP_BYTES);
    manifest.size -= 1;
    let transport = transport_with(&manifest, ZIP_BYTES);
    let result = download(&transport, &feed(), &manifest, dir.path());
    assert!(matches!(result, Err(UpdateError::TooLarge)));
}

#[test]
fn private_dir_is_mode_0700() {
    let dir = create_private_dir().expect("create");
    let mode = fs::metadata(&dir).expect("meta").permissions().mode() & 0o777;
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(mode, 0o700);
}
