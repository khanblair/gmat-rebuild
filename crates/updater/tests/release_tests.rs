mod common;

use std::fs;

use common::*;
use updater::error::UpdateError;
use updater::manifest::{Manifest, verify_signature};
use updater::release::sign_release;

#[test]
fn signed_release_files_verify_and_parse() {
    let key = new_key();
    let public = public_key(&key);
    let work = TempDir::new("release-good");
    let zip = make_zip(&work, &archive_name(VERSION_NEW), &["Periapsis.app"], "new");
    let out = TempDir::new("release-out");
    let manifest = sign_release(&key, VERSION_NEW, &zip, out.path()).expect("sign");
    let bytes = fs::read(out.path().join("update.json")).expect("read manifest");
    let signature = fs::read(out.path().join("update.json.sig")).expect("read signature");
    verify_signature(&public, &bytes, &signature).expect("signature verifies");
    assert_eq!(Manifest::parse(&bytes).expect("parse"), manifest);
    assert_eq!(manifest.archive, archive_name(VERSION_NEW));
}

#[test]
fn zip_with_wrong_name_is_refused() {
    let key = new_key();
    let work = TempDir::new("release-name");
    let zip = make_zip(&work, "other.zip", &["Periapsis.app"], "new");
    let out = TempDir::new("release-name-out");
    let result = sign_release(&key, VERSION_NEW, &zip, out.path());
    assert!(matches!(result, Err(UpdateError::BadManifest(_))));
    assert!(!out.path().join("update.json").exists());
}
