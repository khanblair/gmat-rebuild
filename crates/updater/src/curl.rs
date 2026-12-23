use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::error::UpdateError;
use crate::transport::Transport;

pub const CURL_PATH: &str = "/usr/bin/curl";
const MAX_REDIRECTS: &str = "5";
const CONNECT_TIMEOUT_SECS: &str = "20";
/// Time limit for the manifest and its signature (small files).
const MANIFEST_MAX_TIME_SECS: &str = "600";
/// Time limit for the archive, which can be large on a slow line.
const ARCHIVE_MAX_TIME_SECS: &str = "3600";

/// Downloads with `/usr/bin/curl`. HTTPS only, for the first request and for every redirect.
/// Runs with `--disable`, so no user `.curlrc` can change these rules.
pub struct CurlTransport;

impl CurlTransport {
    /// Builds the curl command. Refuses any address that is not `https://`.
    fn command(url: &str, max_bytes: u64, max_time: &str) -> Result<Command, UpdateError> {
        if !url.starts_with("https://") {
            return Err(UpdateError::InvalidUrl(
                "only https:// addresses are allowed".into(),
            ));
        }
        let mut command = Command::new(CURL_PATH);
        command
            .arg("--disable")
            .args(["--proto", "=https", "--proto-redir", "=https"])
            .args(["--location", "--max-redirs", MAX_REDIRECTS])
            .args(["--connect-timeout", CONNECT_TIMEOUT_SECS])
            .args(["--max-time", max_time])
            .args(["--fail", "--silent", "--show-error"])
            .arg("--max-filesize")
            .arg(max_bytes.to_string())
            .arg("--url")
            .arg(url)
            .stdin(Stdio::null());
        Ok(command)
    }
}

fn stderr_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).trim().to_string()
}

impl Transport for CurlTransport {
    fn fetch(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, UpdateError> {
        let output = Self::command(url, max_bytes, MANIFEST_MAX_TIME_SECS)?.output()?;
        if !output.status.success() {
            return Err(UpdateError::Transport(stderr_text(&output)));
        }
        if output.stdout.len() as u64 > max_bytes {
            return Err(UpdateError::TooLarge);
        }
        Ok(output.stdout)
    }

    fn fetch_to_file(&self, url: &str, dest: &Path, max_bytes: u64) -> Result<u64, UpdateError> {
        let output = Self::command(url, max_bytes, ARCHIVE_MAX_TIME_SECS)?
            .arg("--output")
            .arg(dest)
            .output()?;
        if !output.status.success() {
            return Err(UpdateError::Transport(stderr_text(&output)));
        }
        let size = fs::metadata(dest)?.len();
        if size > max_bytes {
            return Err(UpdateError::TooLarge);
        }
        Ok(size)
    }
}
