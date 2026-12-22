//! The per-start secret that a client must send before any MCP traffic.

use std::fmt;
use std::fs::File;
use std::io::Read;

use crate::error::SocketError;

/// Random bytes in a token.
const TOKEN_BYTES: usize = 32;

/// Length of a token as text: two hex characters per byte.
pub const TOKEN_LEN: usize = TOKEN_BYTES * 2;

/// A random token. Its value is never shown in `Debug` output or errors.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

impl Token {
    /// Makes a new token from `/dev/urandom`.
    pub fn random() -> Result<Self, SocketError> {
        let path = "/dev/urandom";
        let io_error = |source| SocketError::Io {
            path: path.into(),
            source,
        };
        let mut bytes = [0u8; TOKEN_BYTES];
        File::open(path)
            .and_then(|mut file| file.read_exact(&mut bytes))
            .map_err(io_error)?;
        Ok(Self(hex(&bytes)))
    }

    /// The token as the text written to the token file.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// True when `presented` is this token. The comparison takes the same
    /// time whatever the bytes are, so a timing probe learns nothing.
    pub fn matches(&self, presented: &[u8]) -> bool {
        let expected = self.0.as_bytes();
        if presented.len() != expected.len() {
            return false;
        }
        let difference = presented
            .iter()
            .zip(expected)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b));
        difference == 0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(<redacted>)")
    }
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    text
}
