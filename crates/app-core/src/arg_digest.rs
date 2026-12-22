//! Digest of action arguments that is computed while the JSON is written.
//!
//! The digest covers every byte of the value, with no size limit, and uses
//! constant memory. It equals `ArgumentDigest::of_json` for the same value.

use std::fmt::Write as _;
use std::io::{self, Write};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::audit::ArgumentDigest;

/// A writer that feeds every byte to a SHA-256 hash.
struct HashSink(Sha256);

impl Write for HashSink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// SHA-256 of the compact JSON text of `value`, hashed as it is written.
pub(crate) fn streamed_json_digest(value: &Value) -> ArgumentDigest {
    let mut sink = HashSink(Sha256::new());
    // A hash sink never fails, and a `Value` always serializes, so the result is ignored.
    let _ = serde_json::to_writer(&mut sink, value);
    let digest = sink.0.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    ArgumentDigest(hex)
}
