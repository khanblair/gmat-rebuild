//! Tests of the update check. A fake transport serves a release signed with a key pair made
//! for the test, so nothing reaches the network.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;

use updater::error::UpdateError;

use super::*;

/// Serves fixed bytes by file name and records what was asked for.
#[derive(Default)]
pub(crate) struct FakeTransport {
    files: HashMap<String, Vec<u8>>,
    pub(crate) asked: Mutex<Vec<String>>,
}

impl Transport for FakeTransport {
    fn fetch(&self, url: &str, _: u64) -> Result<Vec<u8>, UpdateError> {
        self.asked.lock().expect("list").push(url.to_owned());
        url.strip_prefix(FEED_URL)
            .and_then(|name| self.files.get(name))
            .cloned()
            .ok_or_else(|| UpdateError::Transport("no such file".to_owned()))
    }

    fn fetch_to_file(&self, url: &str, _: &Path, _: u64) -> Result<u64, UpdateError> {
        panic!("the app must not download {url}");
    }
}

/// A release `version` signed with a new key, and the public key that checks it.
pub(crate) fn signed_release(version: &str) -> (FakeTransport, Vec<u8>) {
    let (private, public) = updater::keys::generate_key_pair_hex().expect("key pair");
    let pair = updater::keys::key_pair_from_hex(&private).expect("loads");
    let folder = std::env::temp_dir().join(format!(
        "gmat-update-test-{version}-{}",
        updater::unique_suffix()
    ));
    fs::create_dir_all(&folder).expect("folder");
    let zip = folder.join(updater::release::archive_name(version));
    fs::write(&zip, b"not a real archive").expect("zip");
    updater::release::sign_release(&pair, version, &zip, &folder).expect("sign");
    let files = ["update.json", "update.json.sig"]
        .into_iter()
        .map(|name| (name.to_owned(), fs::read(folder.join(name)).expect("read")))
        .collect();
    let _ = fs::remove_dir_all(&folder);
    let key = updater::keys::public_key_from_hex(Some(&public))
        .expect("public")
        .expect("present");
    let transport = FakeTransport {
        files,
        ..FakeTransport::default()
    };
    (transport, key)
}

fn source(transport: FakeTransport) -> (UpdateSource, Arc<FakeTransport>) {
    let transport = Arc::new(transport);
    let source = UpdateSource {
        transport: transport.clone(),
        key: Ok(None),
    };
    (source, transport)
}

#[test]
fn a_newer_signed_release_is_reported_with_its_version() {
    let (transport, key) = signed_release("999.0.0");
    let (source, transport) = source(transport);
    assert_eq!(
        run_check(&source, &key),
        UpdateStatus::Available("999.0.0".to_owned())
    );
    assert_eq!(
        *transport.asked.lock().expect("list"),
        [
            format!("{FEED_URL}update.json"),
            format!("{FEED_URL}update.json.sig")
        ]
    );
}

#[test]
fn the_running_version_is_up_to_date() {
    let (transport, key) = signed_release(env!("CARGO_PKG_VERSION"));
    let (source, _) = source(transport);
    assert_eq!(run_check(&source, &key), UpdateStatus::UpToDate);
}

#[test]
fn a_release_signed_with_another_key_is_refused() {
    let (transport, _) = signed_release("999.0.0");
    let (_, other_key) = signed_release("999.0.0");
    let (source, _) = source(transport);
    assert!(matches!(
        run_check(&source, &other_key),
        UpdateStatus::Failed(reason) if reason.contains("signature")
    ));
}

#[test]
fn a_failed_download_says_why() {
    let (source, _) = source(FakeTransport::default());
    let (_, key) = signed_release("999.0.0");
    assert!(matches!(
        run_check(&source, &key),
        UpdateStatus::Failed(reason) if reason.contains("download failed")
    ));
}

#[test]
fn the_feed_and_the_releases_page_are_the_project_repository() {
    assert!(Feed::new(FEED_URL).is_ok());
    let repository = crate::panels::settings_about::SOURCE_URL;
    assert!(FEED_URL.starts_with(repository));
    assert!(RELEASES_URL.starts_with(repository));
}
