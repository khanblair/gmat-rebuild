mod common;

use common::*;
use updater::check::{CheckOutcome, check};
use updater::error::UpdateError;
use updater::feed::Feed;
use updater::keys::public_key_from_hex;
use updater::manifest::{Manifest, verify_signature};

const ZIP_BYTES: &[u8] = b"zip bytes for version checks";

#[test]
fn newer_signed_version_is_available() {
    let key = new_key();
    let (manifest, signature) = signed_manifest(&key, VERSION_NEW, ZIP_BYTES);
    let transport = serve_manifest(manifest, signature);
    let public = public_key(&key);
    match check(&transport, &feed(), Some(&public), VERSION_OLD).expect("check") {
        CheckOutcome::Available(found) => assert_eq!(found.version, VERSION_NEW),
        other => panic!("expected an update, got {other:?}"),
    }
}

#[test]
fn equal_and_older_versions_are_up_to_date() {
    let key = new_key();
    let public = public_key(&key);
    let (manifest, signature) = signed_manifest(&key, VERSION_OLD, ZIP_BYTES);
    let transport = serve_manifest(manifest, signature);
    let equal = check(&transport, &feed(), Some(&public), VERSION_OLD).expect("equal");
    assert_eq!(equal, CheckOutcome::UpToDate);

    let (manifest, signature) = signed_manifest(&key, "0.0.9", ZIP_BYTES);
    let transport = serve_manifest(manifest, signature);
    let older = check(&transport, &feed(), Some(&public), VERSION_OLD).expect("older");
    assert_eq!(older, CheckOutcome::UpToDate);
}

#[test]
fn bad_signature_is_refused() {
    let key = new_key();
    let public = public_key(&key);
    let (manifest, mut signature) = signed_manifest(&key, VERSION_NEW, ZIP_BYTES);
    signature[0] ^= 0x01;
    let transport = serve_manifest(manifest, signature);
    let result = check(&transport, &feed(), Some(&public), VERSION_OLD);
    assert!(matches!(result, Err(UpdateError::BadSignature)));
}

#[test]
fn changed_manifest_is_refused() {
    let key = new_key();
    let public = public_key(&key);
    let (_, signature) = signed_manifest(&key, VERSION_NEW, ZIP_BYTES);
    let (changed, _) = signed_manifest(&key, "0.9.0", ZIP_BYTES);
    let transport = serve_manifest(changed, signature);
    let result = check(&transport, &feed(), Some(&public), VERSION_OLD);
    assert!(matches!(result, Err(UpdateError::BadSignature)));
}

#[test]
fn signature_from_another_key_is_refused() {
    let signer = new_key();
    let other = new_key();
    let (manifest, signature) = signed_manifest(&signer, VERSION_NEW, ZIP_BYTES);
    let transport = serve_manifest(manifest, signature);
    let public = public_key(&other);
    let result = check(&transport, &feed(), Some(&public), VERSION_OLD);
    assert!(matches!(result, Err(UpdateError::BadSignature)));
}

#[test]
fn no_key_means_not_configured_and_no_fetch() {
    let transport = FakeTransport::default();
    let outcome = check(&transport, &feed(), None, VERSION_OLD).expect("check");
    assert_eq!(outcome, CheckOutcome::NotConfigured);
}

#[test]
fn signed_manifest_with_bad_fields_is_refused() {
    let key = new_key();
    let public = public_key(&key);
    let zero_size = manifest_json(VERSION_NEW, &archive_name(VERSION_NEW), &"a".repeat(64), 0);
    let signature = key.sign(&zero_size).as_ref().to_vec();
    let transport = serve_manifest(zero_size, signature);
    let result = check(&transport, &feed(), Some(&public), VERSION_OLD);
    assert!(matches!(result, Err(UpdateError::BadManifest(_))));

    let path_archive = manifest_json(VERSION_NEW, "../evil.zip", &"a".repeat(64), 10);
    let signature = key.sign(&path_archive).as_ref().to_vec();
    let transport = serve_manifest(path_archive, signature);
    let result = check(&transport, &feed(), Some(&public), VERSION_OLD);
    assert!(matches!(result, Err(UpdateError::BadManifest(_))));
}

#[test]
fn parse_refuses_uppercase_hash_and_bad_version() {
    let upper = manifest_json(VERSION_NEW, &archive_name(VERSION_NEW), &"A".repeat(64), 10);
    assert!(matches!(
        Manifest::parse(&upper),
        Err(UpdateError::BadManifest(_))
    ));
    let bad_version = manifest_json("v0.2", &archive_name("v0.2"), &"a".repeat(64), 10);
    assert!(matches!(
        Manifest::parse(&bad_version),
        Err(UpdateError::BadManifest(_))
    ));
}

#[test]
fn verify_signature_checks_raw_bytes() {
    let key = new_key();
    let public = public_key(&key);
    let (manifest, signature) = signed_manifest(&key, VERSION_NEW, ZIP_BYTES);
    assert!(verify_signature(&public, &manifest, &signature).is_ok());
    assert!(matches!(
        verify_signature(&public, b"other", &signature),
        Err(UpdateError::BadSignature)
    ));
}

#[test]
fn compiled_key_text_must_be_32_bytes() {
    assert!(matches!(
        public_key_from_hex(Some("abcd")),
        Err(UpdateError::BadKey(_))
    ));
    let text = "ab".repeat(32);
    let key = public_key_from_hex(Some(&text))
        .expect("valid key")
        .expect("some key");
    assert_eq!(key.len(), 32);
}

#[test]
fn feed_must_be_https() {
    assert!(matches!(
        Feed::new("http://updates.test/"),
        Err(UpdateError::InvalidUrl(_))
    ));
    let feed = Feed::new("https://updates.test/latest").expect("https feed");
    assert_eq!(
        feed.manifest_url(),
        "https://updates.test/latest/update.json"
    );
    assert!(feed.archive_url("../x.zip").is_err());
}
