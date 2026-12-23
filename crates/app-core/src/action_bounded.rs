//! Bounded JSON serialization for action arguments: stops writing once the limit is passed.

use std::io;

/// Serializes `value` to JSON bytes, or returns `None` once the output would
/// pass `limit` bytes. Memory use is bounded by `limit`.
pub(crate) fn bounded_json_bytes(value: &serde_json::Value, limit: usize) -> Option<Vec<u8>> {
    let mut sink = BoundedBuf {
        bytes: Vec::new(),
        limit,
    };
    serde_json::to_writer(&mut sink, value)
        .ok()
        .map(|()| sink.bytes)
}

struct BoundedBuf {
    bytes: Vec<u8>,
    limit: usize,
}

impl io::Write for BoundedBuf {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.bytes.len() + buf.len() > self.limit {
            return Err(io::Error::other("argument limit exceeded"));
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
