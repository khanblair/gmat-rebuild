#![allow(dead_code)]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use ring::digest::{self, SHA256};
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use updater::error::UpdateError;
use updater::feed::Feed;
use updater::transport::Transport;

pub const VERSION_OLD: &str = "0.1.0";
pub const VERSION_NEW: &str = "0.2.0";
pub const FEED_BASE: &str = "https://updates.test/latest/";

/// A folder under the system temp dir, removed when dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("updater-test-{label}-{}", updater::unique_suffix()));
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Serves fixed bytes by URL. Never touches the network.
#[derive(Default)]
pub struct FakeTransport {
    files: HashMap<String, Vec<u8>>,
}

impl FakeTransport {
    pub fn with(mut self, url: &str, bytes: Vec<u8>) -> Self {
        self.files.insert(url.to_string(), bytes);
        self
    }

    fn body(&self, url: &str, max_bytes: u64) -> Result<&Vec<u8>, UpdateError> {
        let body = self
            .files
            .get(url)
            .ok_or_else(|| UpdateError::Transport(format!("no fake file for {url}")))?;
        if body.len() as u64 > max_bytes {
            return Err(UpdateError::TooLarge);
        }
        Ok(body)
    }
}

impl Transport for FakeTransport {
    fn fetch(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, UpdateError> {
        Ok(self.body(url, max_bytes)?.clone())
    }

    fn fetch_to_file(&self, url: &str, dest: &Path, max_bytes: u64) -> Result<u64, UpdateError> {
        let body = self.body(url, max_bytes)?;
        fs::write(dest, body)?;
        Ok(body.len() as u64)
    }
}

pub fn new_key() -> Ed25519KeyPair {
    let document = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).expect("generate key");
    Ed25519KeyPair::from_pkcs8(document.as_ref()).expect("load key")
}

pub fn public_key(key: &Ed25519KeyPair) -> Vec<u8> {
    key.public_key().as_ref().to_vec()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    digest::digest(&SHA256, bytes)
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn archive_name(version: &str) -> String {
    format!("periapsis-{version}-macos-arm64.zip")
}

/// Manifest JSON with the given fields, written by hand so tests do not use our own code.
pub fn manifest_json(version: &str, archive: &str, sha256: &str, size: u64) -> Vec<u8> {
    format!(r#"{{"version":"{version}","archive":"{archive}","sha256":"{sha256}","size":{size}}}"#)
        .into_bytes()
}

/// A manifest for `zip_bytes` plus its signature by `key`.
pub fn signed_manifest(
    key: &Ed25519KeyPair,
    version: &str,
    zip_bytes: &[u8],
) -> (Vec<u8>, Vec<u8>) {
    let manifest = manifest_json(
        version,
        &archive_name(version),
        &sha256_hex(zip_bytes),
        zip_bytes.len() as u64,
    );
    let signature = key.sign(&manifest).as_ref().to_vec();
    (manifest, signature)
}

/// A transport that serves the manifest and signature under the feed.
pub fn serve_manifest(manifest: Vec<u8>, signature: Vec<u8>) -> FakeTransport {
    FakeTransport::default()
        .with(&format!("{FEED_BASE}update.json"), manifest)
        .with(&format!("{FEED_BASE}update.json.sig"), signature)
}

pub fn feed() -> Feed {
    Feed::new(FEED_BASE).expect("feed url")
}

/// An `Info.plist` with the given `CFBundleShortVersionString`.
pub fn info_plist(version: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n\
         \t<key>CFBundleShortVersionString</key>\n\t<string>{version}</string>\n</dict>\n</plist>\n"
    )
}

/// Makes a release zip whose apps report `VERSION_NEW`.
pub fn make_zip(dir: &TempDir, zip_name: &str, apps: &[&str], marker: &str) -> PathBuf {
    make_zip_with_version(dir, zip_name, apps, marker, VERSION_NEW)
}

/// Makes a release zip. Holds a `readme.txt`, plus per app a `Contents/marker.txt` and an
/// `Contents/Info.plist` that reports `app_version`.
pub fn make_zip_with_version(
    dir: &TempDir,
    zip_name: &str,
    apps: &[&str],
    marker: &str,
    app_version: &str,
) -> PathBuf {
    let src = dir.path().join(format!("src-{zip_name}"));
    fs::create_dir_all(&src).expect("src dir");
    fs::write(src.join("readme.txt"), "release notes").expect("readme");
    for app in apps {
        let contents = src.join(app).join("Contents");
        fs::create_dir_all(&contents).expect("contents dir");
        fs::write(contents.join("marker.txt"), marker).expect("marker");
        fs::write(contents.join("Info.plist"), info_plist(app_version)).expect("plist");
    }
    let zip = dir.path().join(zip_name);
    let status = Command::new("/usr/bin/ditto")
        .args(["-c", "-k"])
        .arg(&src)
        .arg(&zip)
        .status()
        .expect("run ditto");
    assert!(status.success(), "ditto could not make the test zip");
    zip
}

/// Makes an installed app folder with a marker file and a plist reporting `VERSION_OLD`.
pub fn make_bundle(parent: &Path, name: &str, marker: &str) -> PathBuf {
    let bundle = parent.join(name);
    let contents = bundle.join("Contents");
    fs::create_dir_all(&contents).expect("bundle dir");
    fs::write(contents.join("marker.txt"), marker).expect("bundle marker");
    fs::write(contents.join("Info.plist"), info_plist(VERSION_OLD)).expect("bundle plist");
    bundle
}

/// Downloads a zip through a fake transport, as the app would, and returns the verified archive.
/// The manifest claims `version`. The download folder is `<dir>/download`.
pub fn verified_archive(
    dir: &TempDir,
    zip: &Path,
    version: &str,
) -> updater::download::VerifiedArchive {
    let bytes = fs::read(zip).expect("read zip");
    let file_name = zip
        .file_name()
        .expect("zip name")
        .to_string_lossy()
        .to_string();
    let manifest = updater::manifest::Manifest {
        version: version.to_string(),
        archive: file_name.clone(),
        sha256: sha256_hex(&bytes),
        size: bytes.len() as u64,
    };
    let transport = FakeTransport::default().with(&format!("{FEED_BASE}{file_name}"), bytes);
    let dest = dir.path().join("download");
    fs::create_dir_all(&dest).expect("download dir");
    updater::download::download(&transport, &feed(), &manifest, &dest).expect("download")
}

pub fn marker_of(bundle: &Path) -> String {
    fs::read_to_string(bundle.join("Contents/marker.txt")).expect("read marker")
}
