//! Messages between the app and a run host.

#![forbid(unsafe_code)]

mod codec;
mod types;

pub use codec::{
    ProtocolError, decode_frame, encode_action, encode_host_frame, read_action, write_action,
    write_host_frame,
};
pub use types::{
    CheckCall, CheckFile, CheckOutput, CheckResultFrame, CheckTruncated, CheckUnknown,
    ControlAction, EndFrame, EndStatus, FRAME_TYPE_CHECK_RESULT, FRAME_TYPE_CONTROL,
    FRAME_TYPE_END, FRAME_TYPE_LOAD_ERROR, FRAME_TYPE_LOG, FRAME_TYPE_PLOT_END,
    FRAME_TYPE_PLOT_OPEN, FRAME_TYPE_PLOT_POINTS, FRAME_TYPE_READY, FRAME_TYPE_RUN_STATE,
    FRAME_TYPE_SOLVER_RESULT, HostFrame, LoadErrorFrame, LogFrame, MAX_FRAME_LEN, OrbitPoint,
    PlotEndFrame, PlotKind, PlotOpenFrame, PlotPointsFrame, ReadyFrame, RunState, RunStateFrame,
    SolverResultFrame, SolverSource, SolverStatus, XyPoint,
};
