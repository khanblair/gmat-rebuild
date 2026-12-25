//! The check for a newer release: at start when the setting is on, and from Settings, Updates.
//! It runs off the interface thread. A build without an update key makes no network call. The
//! app downloads and installs nothing here: a newer version is shown, and the user opens the
//! releases page.

use std::sync::Arc;

use gpui_kit::{App, Context, Global};
use updater::check::{CheckOutcome, check};
use updater::feed::Feed;
use updater::transport::Transport;

use crate::shell::MainWindow;

/// The page that lists the releases.
pub(crate) const RELEASES_URL: &str = "https://github.com/khanblair/gmat-rebuild/releases/latest";
/// The folder that holds the newest release's `update.json` and its signature.
const FEED_URL: &str = "https://github.com/khanblair/gmat-rebuild/releases/latest/download/";
/// Where a check reads a release from, and the key it trusts. Tests set their own.
#[derive(Clone)]
pub(crate) struct UpdateSource {
    pub(crate) transport: Arc<dyn Transport + Send + Sync>,
    /// `Ok(None)` when the build has no key. `Err` when the built-in key cannot be read.
    pub(crate) key: Result<Option<Vec<u8>>, String>,
}

impl Global for UpdateSource {}

/// The source this app uses. A test build never gets one that can reach the network.
#[cfg(not(test))]
fn built_in_source() -> UpdateSource {
    UpdateSource {
        transport: Arc::new(updater::curl::CurlTransport),
        key: updater::keys::compiled_public_key().map_err(|err| err.to_string()),
    }
}

#[cfg(test)]
fn built_in_source() -> UpdateSource {
    UpdateSource {
        transport: Arc::new(NoNetwork),
        key: Ok(None),
    }
}

#[cfg(test)]
struct NoNetwork;

#[cfg(test)]
impl Transport for NoNetwork {
    fn fetch(&self, url: &str, _: u64) -> Result<Vec<u8>, updater::error::UpdateError> {
        panic!("a test tried to fetch {url}");
    }

    fn fetch_to_file(
        &self,
        url: &str,
        _: &std::path::Path,
        _: u64,
    ) -> Result<u64, updater::error::UpdateError> {
        panic!("a test tried to download {url}");
    }
}

pub(crate) fn update_source(cx: &App) -> UpdateSource {
    cx.try_global::<UpdateSource>()
        .cloned()
        .unwrap_or_else(built_in_source)
}

/// What the last check of this session found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum UpdateStatus {
    #[default]
    NotChecked,
    Checking,
    UpToDate,
    /// The newer version.
    Available(String),
    Failed(String),
}

fn run_check(source: &UpdateSource, key: &[u8]) -> UpdateStatus {
    let outcome = Feed::new(FEED_URL).and_then(|feed| {
        check(
            source.transport.as_ref(),
            &feed,
            Some(key),
            env!("CARGO_PKG_VERSION"),
        )
    });
    match outcome {
        Ok(CheckOutcome::Available(manifest)) => UpdateStatus::Available(manifest.version),
        Ok(CheckOutcome::UpToDate) => UpdateStatus::UpToDate,
        Ok(CheckOutcome::NotConfigured) => UpdateStatus::NotChecked,
        Err(err) => UpdateStatus::Failed(err.to_string()),
    }
}

impl MainWindow {
    /// The check at start, when the setting is on. Driver builds make none.
    pub(crate) fn check_updates_at_start(&mut self, cx: &mut Context<Self>) {
        if cfg!(feature = "driver") || !self.settings.prefs.check_updates {
            return;
        }
        self.check_for_updates(cx);
    }

    /// Checks for a newer release. A build with no update key does nothing.
    pub(crate) fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if self.settings.update == UpdateStatus::Checking {
            return;
        }
        let source = update_source(cx);
        let key = match &source.key {
            Ok(Some(key)) => key.clone(),
            Ok(None) => return,
            Err(reason) => {
                self.settings.update = UpdateStatus::Failed(reason.clone());
                cx.notify();
                return;
            }
        };
        self.settings.update = UpdateStatus::Checking;
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let status = bg.spawn(async move { run_check(&source, &key) }).await;
            let _ = this.update(cx, |this, cx| this.apply_update_status(status, cx));
        })
        .detach();
    }

    fn apply_update_status(&mut self, status: UpdateStatus, cx: &mut Context<Self>) {
        if let UpdateStatus::Available(version) = &status {
            self.set_notice(
                format!("Periapsis {version} is available. See Settings, Updates."),
                cx,
            );
        }
        self.settings.update = status;
        cx.notify();
    }
}

#[cfg(test)]
#[path = "update_check_tests.rs"]
pub(crate) mod tests;
