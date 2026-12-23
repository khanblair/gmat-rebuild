use thiserror::Error;

/// Every way an update step can fail. Messages hold no keys and no file contents.
#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("the update signature is not valid")]
    BadSignature,
    #[error("the update manifest is not valid: {0}")]
    BadManifest(String),
    #[error("the update key is not valid: {0}")]
    BadKey(String),
    #[error("the text is not valid hex")]
    InvalidHex,
    #[error("the update address is not allowed: {0}")]
    InvalidUrl(String),
    #[error("the download failed: {0}")]
    Transport(String),
    #[error("the download is bigger than the allowed size")]
    TooLarge,
    #[error("the download size does not match the signed manifest")]
    SizeMismatch,
    #[error("the download hash does not match the signed manifest")]
    HashMismatch,
    #[error("the archive could not be unpacked: {0}")]
    Unpack(String),
    #[error("the app in the archive is not the release version: {0}")]
    WrongAppVersion(String),
    #[error("the archive holds {0} app bundles, expected exactly one")]
    AppCount(usize),
    #[error("the path is not an existing .app folder")]
    NotAppBundle,
    #[error("the folder that holds the app is not writable")]
    NotWritable,
    #[error("the app could not be swapped: {0}")]
    Swap(String),
    #[error("the app could not be restarted: {0}")]
    Restart(String),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
}
