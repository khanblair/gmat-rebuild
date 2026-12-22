//! Length-prefixed JSON frame encoder and decoder.

use std::io::{self, Read, Write};

use serde::de::DeserializeOwned;
use thiserror::Error;

use crate::solver_progress::SolverProgressFrame;
use crate::summary::CommandSummaryRequest;
use crate::types::{
    ControlAction, FRAME_TYPE_CHECK_RESULT, FRAME_TYPE_CONTROL, FRAME_TYPE_DESCRIBE,
    FRAME_TYPE_END, FRAME_TYPE_LOAD_ERROR, FRAME_TYPE_LOG, FRAME_TYPE_PLOT_END,
    FRAME_TYPE_PLOT_OPEN, FRAME_TYPE_PLOT_POINTS, FRAME_TYPE_READY, FRAME_TYPE_RUN_STATE,
    FRAME_TYPE_SEQUENCE, FRAME_TYPE_SOLVER_PROGRESS, FRAME_TYPE_SOLVER_RESULT, FRAME_TYPE_SUMMARY,
    HostFrame, MAX_FRAME_LEN,
};

/// Errors produced while encoding or decoding protocol frames.
#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("frame length is zero")]
    ZeroLength,

    #[error("frame length {length} exceeds maximum {max}", max = MAX_FRAME_LEN)]
    FrameTooLarge { length: u32 },

    #[error("unknown frame type {frame_type}")]
    UnknownFrameType { frame_type: u8 },

    #[error("invalid JSON in frame type {frame_type}: {source}")]
    BadJson {
        frame_type: u8,
        #[source]
        source: serde_json::Error,
    },

    #[error("unexpected end of stream inside frame")]
    UnexpectedEof,

    #[error("I/O error: {0}")]
    Io(#[from] io::Error),

    #[error("frame type {frame_type} field {field} has {actual}, maximum is {max}")]
    BoundExceeded {
        frame_type: u8,
        field: &'static str,
        max: usize,
        actual: usize,
    },
}

/// Encodes a control action as a length-prefixed frame.
pub fn encode_action(action: ControlAction) -> Result<Vec<u8>, ProtocolError> {
    let payload = serde_json::to_vec(&action).map_err(|source| ProtocolError::BadJson {
        frame_type: FRAME_TYPE_CONTROL,
        source,
    })?;
    encode_raw(FRAME_TYPE_CONTROL, &payload)
}

/// Encodes and writes a control action frame, then flushes the writer.
pub fn write_action<W: Write>(writer: &mut W, action: ControlAction) -> Result<(), ProtocolError> {
    let bytes = encode_action(action)?;
    writer.write_all(&bytes)?;
    writer.flush()?;
    Ok(())
}

/// Encodes a `summary` control frame that asks the host for command summaries.
pub fn encode_summary_request(request: &CommandSummaryRequest) -> Result<Vec<u8>, ProtocolError> {
    let payload = request.to_json().map_err(|source| ProtocolError::BadJson {
        frame_type: FRAME_TYPE_CONTROL,
        source,
    })?;
    encode_raw(FRAME_TYPE_CONTROL, &payload)
}

/// Encodes a host frame as a length-prefixed frame.
pub fn encode_host_frame(frame: &HostFrame) -> Result<Vec<u8>, ProtocolError> {
    let frame_type = frame.frame_type();
    let payload = serialize_host_frame(frame)
        .map_err(|source| ProtocolError::BadJson { frame_type, source })?;
    encode_raw(frame_type, &payload)
}

/// Encodes and writes a host frame, then flushes the writer.
pub fn write_host_frame<W: Write>(writer: &mut W, frame: &HostFrame) -> Result<(), ProtocolError> {
    let bytes = encode_host_frame(frame)?;
    writer.write_all(&bytes)?;
    writer.flush()?;
    Ok(())
}

/// Decodes one host frame from `reader`.
///
/// Returns `Ok(None)` when the stream ends cleanly between frames.
pub fn decode_frame<R: Read>(reader: &mut R) -> Result<Option<HostFrame>, ProtocolError> {
    let Some((frame_type, payload)) = read_raw_frame(reader, is_known_host_type)? else {
        return Ok(None);
    };
    let frame = decode_host_payload(frame_type, &payload)?;
    Ok(Some(frame))
}

/// Decodes one control action frame from `reader`.
///
/// Returns `Ok(None)` when the stream ends cleanly between frames.
pub fn read_action<R: Read>(reader: &mut R) -> Result<Option<ControlAction>, ProtocolError> {
    let Some((frame_type, payload)) = read_raw_frame(reader, |kind| kind == FRAME_TYPE_CONTROL)?
    else {
        return Ok(None);
    };
    let action = parse_json(frame_type, &payload)?;
    Ok(Some(action))
}

fn encode_raw(frame_type: u8, payload: &[u8]) -> Result<Vec<u8>, ProtocolError> {
    let length = 1usize
        .checked_add(payload.len())
        .ok_or(ProtocolError::FrameTooLarge { length: u32::MAX })?;
    if length > MAX_FRAME_LEN {
        return Err(ProtocolError::FrameTooLarge {
            length: u32::try_from(length).unwrap_or(u32::MAX),
        });
    }
    let length_u32 = u32::try_from(length).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(4 + length);
    out.extend_from_slice(&length_u32.to_le_bytes());
    out.push(frame_type);
    out.extend_from_slice(payload);
    Ok(out)
}

fn serialize_host_frame(frame: &HostFrame) -> Result<Vec<u8>, serde_json::Error> {
    match frame {
        HostFrame::Ready(body) => serde_json::to_vec(body),
        HostFrame::Log(body) => serde_json::to_vec(body),
        HostFrame::LoadError(body) => serde_json::to_vec(body),
        HostFrame::RunState(body) => serde_json::to_vec(body),
        HostFrame::SolverResult(body) => serde_json::to_vec(body),
        HostFrame::End(body) => serde_json::to_vec(body),
        HostFrame::PlotOpen(body) => serde_json::to_vec(body),
        HostFrame::PlotPoints(body) => serde_json::to_vec(body),
        HostFrame::PlotEnd(body) => serde_json::to_vec(body),
        HostFrame::CheckResult(body) => serde_json::to_vec(body),
        HostFrame::Describe(body) => serde_json::to_vec(body),
        HostFrame::Summary(body) => serde_json::to_vec(body),
        HostFrame::Sequence(body) => serde_json::to_vec(body),
        HostFrame::SolverProgress(body) => serde_json::to_vec(body),
    }
}

fn is_known_host_type(frame_type: u8) -> bool {
    matches!(
        frame_type,
        FRAME_TYPE_READY
            | FRAME_TYPE_LOG
            | FRAME_TYPE_LOAD_ERROR
            | FRAME_TYPE_RUN_STATE
            | FRAME_TYPE_SOLVER_RESULT
            | FRAME_TYPE_END
            | FRAME_TYPE_PLOT_OPEN
            | FRAME_TYPE_PLOT_POINTS
            | FRAME_TYPE_PLOT_END
            | FRAME_TYPE_CHECK_RESULT
            | FRAME_TYPE_DESCRIBE
            | FRAME_TYPE_SUMMARY
            | FRAME_TYPE_SEQUENCE
            | FRAME_TYPE_SOLVER_PROGRESS
    )
}

fn read_raw_frame<R: Read>(
    reader: &mut R,
    accept_type: fn(u8) -> bool,
) -> Result<Option<(u8, Vec<u8>)>, ProtocolError> {
    let Some(header) = read_header(reader)? else {
        return Ok(None);
    };
    let length = u32::from_le_bytes(header);
    if length == 0 {
        return Err(ProtocolError::ZeroLength);
    }
    let max_len = u32::try_from(MAX_FRAME_LEN).unwrap_or(u32::MAX);
    if length > max_len {
        return Err(ProtocolError::FrameTooLarge { length });
    }

    let mut frame_type = [0u8; 1];
    read_exact_frame_bytes(reader, &mut frame_type)?;
    if !accept_type(frame_type[0]) {
        return Err(ProtocolError::UnknownFrameType {
            frame_type: frame_type[0],
        });
    }

    let payload_len = (length - 1) as usize;
    let payload = if payload_len == 0 {
        Vec::new()
    } else {
        let mut buf = vec![0u8; payload_len];
        read_exact_frame_bytes(reader, &mut buf)?;
        buf
    };
    Ok(Some((frame_type[0], payload)))
}

fn read_header<R: Read>(reader: &mut R) -> Result<Option<[u8; 4]>, ProtocolError> {
    let mut header = [0u8; 4];
    let mut read = 0usize;
    while read < header.len() {
        match reader.read(&mut header[read..]) {
            Ok(0) if read == 0 => return Ok(None),
            Ok(0) => return Err(ProtocolError::UnexpectedEof),
            Ok(n) => read += n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(err) => return Err(ProtocolError::Io(err)),
        }
    }
    Ok(Some(header))
}

fn read_exact_frame_bytes<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<(), ProtocolError> {
    reader.read_exact(buf).map_err(|err| {
        if err.kind() == io::ErrorKind::UnexpectedEof {
            ProtocolError::UnexpectedEof
        } else {
            ProtocolError::Io(err)
        }
    })
}

fn decode_host_payload(frame_type: u8, payload: &[u8]) -> Result<HostFrame, ProtocolError> {
    match frame_type {
        FRAME_TYPE_READY => parse_json(frame_type, payload).map(HostFrame::Ready),
        FRAME_TYPE_LOG => parse_json(frame_type, payload).map(HostFrame::Log),
        FRAME_TYPE_LOAD_ERROR => parse_json(frame_type, payload).map(HostFrame::LoadError),
        FRAME_TYPE_RUN_STATE => parse_json(frame_type, payload).map(HostFrame::RunState),
        FRAME_TYPE_SOLVER_RESULT => parse_json(frame_type, payload).map(HostFrame::SolverResult),
        FRAME_TYPE_END => parse_json(frame_type, payload).map(HostFrame::End),
        FRAME_TYPE_PLOT_OPEN => parse_json(frame_type, payload).map(HostFrame::PlotOpen),
        FRAME_TYPE_PLOT_POINTS => parse_json(frame_type, payload).map(HostFrame::PlotPoints),
        FRAME_TYPE_PLOT_END => parse_json(frame_type, payload).map(HostFrame::PlotEnd),
        FRAME_TYPE_CHECK_RESULT => parse_json(frame_type, payload).map(HostFrame::CheckResult),
        FRAME_TYPE_DESCRIBE => parse_json(frame_type, payload).map(HostFrame::Describe),
        FRAME_TYPE_SUMMARY => parse_json(frame_type, payload).map(HostFrame::Summary),
        FRAME_TYPE_SEQUENCE => parse_json(frame_type, payload).map(HostFrame::Sequence),
        FRAME_TYPE_SOLVER_PROGRESS => {
            // The host cuts names at 256 raw bytes, so a name may end in a partial UTF-8
            // sequence. Each bad byte becomes U+FFFD, and `bound_names` then limits the length.
            let text = String::from_utf8_lossy(payload);
            let mut frame: SolverProgressFrame = serde_json::from_str(&text)
                .map_err(|source| ProtocolError::BadJson { frame_type, source })?;
            if let Some((field, max, actual)) = frame.exceeded_bound() {
                return Err(ProtocolError::BoundExceeded {
                    frame_type,
                    field,
                    max,
                    actual,
                });
            }
            frame.bound_names();
            Ok(HostFrame::SolverProgress(frame))
        }
        _ => Err(ProtocolError::UnknownFrameType { frame_type }),
    }
}

fn parse_json<T: DeserializeOwned>(frame_type: u8, payload: &[u8]) -> Result<T, ProtocolError> {
    serde_json::from_slice(payload).map_err(|source| ProtocolError::BadJson { frame_type, source })
}
