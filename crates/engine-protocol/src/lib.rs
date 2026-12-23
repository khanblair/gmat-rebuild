//! Messages between the app and a run host.

#![forbid(unsafe_code)]

mod codec;
mod describe;
mod plot_grid;
mod plot_view;
mod sequence;
mod solver_progress;
mod summary;
mod types;

pub use codec::{
    ProtocolError, decode_frame, encode_action, encode_host_frame, encode_summary_request,
    read_action, write_action, write_host_frame,
};
pub use describe::{
    CommandsFrame, DescribeFrame, DescribeSummaryFrame, ResourceField, ResourceTypeFrame,
};
pub use plot_grid::{DisplayCell, DisplaySnapshot, GroundSatellite, GroundTrackPoint};
pub use plot_view::{ViewCamera, ViewOptions};
pub use sequence::{SequenceCommandFrame, SequenceEndFrame, SequenceErrorFrame, SequenceFrame};
pub use solver_progress::{
    MAX_SOLVER_PROGRESS_ITEMS, MAX_SOLVER_PROGRESS_NAME_BYTES, SolverProgressFrame,
    SolverProgressGoal, SolverProgressObjective, SolverProgressState, SolverProgressVariable,
};
pub use summary::{
    CommandSummaryFrame, CommandSummaryRequest, SummaryEndFrame, SummaryErrorFrame, SummaryFrame,
};
pub use types::{
    CheckCall, CheckFile, CheckOutput, CheckResultFrame, CheckTruncated, CheckUnknown,
    ControlAction, EndFrame, EndStatus, FRAME_TYPE_CHECK_RESULT, FRAME_TYPE_CONTROL,
    FRAME_TYPE_DESCRIBE, FRAME_TYPE_END, FRAME_TYPE_LOAD_ERROR, FRAME_TYPE_LOG,
    FRAME_TYPE_PLOT_END, FRAME_TYPE_PLOT_OPEN, FRAME_TYPE_PLOT_POINTS, FRAME_TYPE_READY,
    FRAME_TYPE_RUN_STATE, FRAME_TYPE_SOLVER_PROGRESS, FRAME_TYPE_SOLVER_RESULT, FRAME_TYPE_SUMMARY,
    HostFrame, LoadErrorFrame, LogFrame, MAX_FRAME_LEN, OrbitPoint, OrbitReference, PlotEndFrame,
    PlotKind, PlotOpenFrame, PlotPointsFrame, ReadyFrame, RunState, RunStateFrame,
    SolverResultFrame, SolverSource, SolverStatus, XyPoint,
};
