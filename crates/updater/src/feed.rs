use crate::error::UpdateError;

/// File name of the signed manifest in a release.
pub const MANIFEST_FILE: &str = "update.json";
/// File name of the Ed25519 signature over the manifest bytes.
pub const SIGNATURE_FILE: &str = "update.json.sig";

/// Where a release lives. The base is a folder URL, for example the GitHub
/// `releases/latest/download/` address. Every URL is built from it.
#[derive(Debug, Clone)]
pub struct Feed {
    base_url: String,
}

impl Feed {
    /// Makes a feed from an `https://` folder URL. A trailing slash is added when missing.
    pub fn new(base_url: &str) -> Result<Self, UpdateError> {
        if !base_url.starts_with("https://") {
            return Err(UpdateError::InvalidUrl("the feed must use https://".into()));
        }
        let mut base_url = base_url.to_string();
        if !base_url.ends_with('/') {
            base_url.push('/');
        }
        Ok(Self { base_url })
    }

    pub fn manifest_url(&self) -> String {
        format!("{}{MANIFEST_FILE}", self.base_url)
    }

    pub fn signature_url(&self) -> String {
        format!("{}{SIGNATURE_FILE}", self.base_url)
    }

    /// URL of one archive file in the same release. Names with a path part are refused.
    pub fn archive_url(&self, file_name: &str) -> Result<String, UpdateError> {
        if file_name.contains('/') || file_name.contains('\\') {
            return Err(UpdateError::InvalidUrl(
                "archive name has a path part".into(),
            ));
        }
        Ok(format!("{}{file_name}", self.base_url))
    }
}
