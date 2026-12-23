mod common;

use std::fs;

use common::*;
use updater::check::{CheckOutcome, check};
use updater::download::{create_private_dir, download};
use updater::error::UpdateError;
use updater::install::install;

const NEW: &str = "new";
const OLD: &str = "old";

#[test]
fn signed_release_checks_downloads_and_installs() {
    let key = new_key();
    let public = public_key(&key);
    let work = TempDir::new("flow-good-zip");
    let zip = make_zip(&work, &archive_name(VERSION_NEW), &["Periapsis.app"], NEW);
    let bytes = fs::read(&zip).expect("read zip");
    let (manifest, signature) = signed_manifest(&key, VERSION_NEW, &bytes);
    let transport = serve_manifest(manifest, signature)
        .with(&format!("{FEED_BASE}{}", archive_name(VERSION_NEW)), bytes);
    let outcome = check(&transport, &feed(), Some(&public), VERSION_OLD).expect("check");
    let CheckOutcome::Available(manifest) = outcome else {
        panic!("expected an update");
    };
    let private = create_private_dir().expect("private dir");
    let archive = download(&transport, &feed(), &manifest, &private).expect("download");
    let apps = TempDir::new("flow-good-apps");
    let bundle = make_bundle(apps.path(), "Periapsis.app", OLD);
    install(&bundle, archive).expect("install");
    assert_eq!(marker_of(&bundle), NEW);
    let _ = fs::remove_dir_all(&private);
}

#[test]
fn tampered_archive_is_refused_before_install() {
    let key = new_key();
    let public = public_key(&key);
    let work = TempDir::new("flow-tamper");
    let zip = make_zip(&work, &archive_name(VERSION_NEW), &["Periapsis.app"], NEW);
    let good = fs::read(&zip).expect("read zip");
    let (manifest, signature) = signed_manifest(&key, VERSION_NEW, &good);
    let mut tampered = good.clone();
    tampered[0] ^= 0xff;
    let transport = serve_manifest(manifest, signature).with(
        &format!("{FEED_BASE}{}", archive_name(VERSION_NEW)),
        tampered,
    );
    let CheckOutcome::Available(manifest) =
        check(&transport, &feed(), Some(&public), VERSION_OLD).expect("check")
    else {
        panic!("expected an update");
    };
    let private = create_private_dir().expect("private dir");
    let result = download(&transport, &feed(), &manifest, &private);
    assert!(matches!(result, Err(UpdateError::HashMismatch)));
    assert!(!private.join(archive_name(VERSION_NEW)).exists());
    let _ = fs::remove_dir_all(&private);
}
