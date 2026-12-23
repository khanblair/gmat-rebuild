use std::path::Path;

use updater::curl::CurlTransport;
use updater::error::UpdateError;
use updater::transport::Transport;

/// These checks run before curl starts, so no network is used.
#[test]
fn plain_http_is_refused_before_curl_runs() {
    let transport = CurlTransport;
    let fetched = transport.fetch("http://updates.test/update.json", 1024);
    assert!(matches!(fetched, Err(UpdateError::InvalidUrl(_))));
    let downloaded = transport.fetch_to_file(
        "ftp://updates.test/archive.zip",
        Path::new("/nonexistent/never-written"),
        1024,
    );
    assert!(matches!(downloaded, Err(UpdateError::InvalidUrl(_))));
}
