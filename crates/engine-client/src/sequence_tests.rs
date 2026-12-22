//! Mission sequence probe tests with a fake host on a socket pair.

use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use engine_protocol::{
    ControlAction, EndFrame, EndStatus, HostFrame, LoadErrorFrame, SequenceCommandFrame,
    SequenceEndFrame, SequenceErrorFrame, SequenceFrame, read_action, write_host_frame,
};

use crate::host::SuperviseConfig;
use crate::sequence::{SequenceError, SequenceReport, supervise_sequence};

fn test_cfg() -> SuperviseConfig {
    SuperviseConfig {
        stop_timeout: Duration::from_secs(2),
        exit_grace_period: Duration::from_secs(2),
        write_timeout: Duration::from_secs(2),
        event_capacity: 16,
        keep_alive: None,
    }
}

fn spawn_sleep() -> Child {
    Command::new("/bin/sleep")
        .arg("30")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

fn node(
    index: usize,
    parent: Option<usize>,
    depth: usize,
    command_type: &str,
    has_children: bool,
) -> HostFrame {
    HostFrame::Sequence(SequenceFrame::Command(SequenceCommandFrame {
        index,
        parent,
        depth,
        command_type: command_type.to_owned(),
        name: String::new(),
        script: format!("{command_type};"),
        script_truncated: false,
        children_truncated: false,
        has_children,
    }))
}

fn sequence_end(commands: usize, depth_truncated: bool) -> HostFrame {
    HostFrame::Sequence(SequenceFrame::SequenceEnd(SequenceEndFrame {
        commands,
        commands_truncated: commands > 1000,
        depth_truncated,
    }))
}

fn end(status: EndStatus) -> HostFrame {
    HostFrame::End(EndFrame {
        status,
        engine_status: 1,
        plot_points_dropped: 0,
    })
}

/// The If / While / Target tree with an Else branch, as the host sends it in pre-order.
fn nested_parts() -> Vec<HostFrame> {
    vec![
        node(0, None, 0, "If", true),
        node(1, Some(0), 1, "While", true),
        node(2, Some(1), 2, "Target", true),
        node(3, Some(2), 3, "Vary", false),
        node(4, Some(0), 1, "Else", false),
        node(5, Some(0), 1, "Propagate", false),
        sequence_end(6, false),
        end(EndStatus::Completed),
    ]
}

/// Runs one fake host that reads `sequence`, then plays `script`, and returns the client result.
fn run_fake(
    time_limit: Duration,
    script: impl FnOnce(&mut UnixStream) + Send + 'static,
) -> Result<SequenceReport, SequenceError> {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let server = thread::spawn(move || {
        assert_eq!(
            read_action(&mut fake_host).unwrap(),
            Some(ControlAction::Sequence)
        );
        script(&mut fake_host);
    });
    let deadline = Instant::now() + time_limit;
    let got = supervise_sequence(
        client_end,
        Some(spawn_sleep()),
        test_cfg(),
        time_limit,
        deadline,
    );
    server.join().unwrap();
    got
}

/// Sends each frame. A write that fails (the client gave up) is not an error for the fake host.
fn send_all(sock: &mut UnixStream, frames: Vec<HostFrame>) {
    for frame in frames {
        if write_host_frame(sock, &frame).is_err() {
            return;
        }
    }
}

fn run_frames(frames: Vec<HostFrame>) -> Result<SequenceReport, SequenceError> {
    run_fake(Duration::from_secs(5), move |sock| send_all(sock, frames))
}

#[test]
fn nested_tree_is_joined_in_mission_order() {
    let report = run_frames(nested_parts()).unwrap();
    assert_eq!(report.command_count, 6);
    assert!(!report.commands_truncated && !report.depth_truncated);
    assert_eq!(report.commands.len(), 1);
    let root = &report.commands[0];
    assert_eq!(root.command_type, "If");
    let branch: Vec<&str> = root
        .children
        .iter()
        .map(|c| c.command_type.as_str())
        .collect();
    assert_eq!(branch, ["While", "Else", "Propagate"]);
    let target = &root.children[0].children[0];
    assert_eq!(target.command_type, "Target");
    assert_eq!(target.children[0].command_type, "Vary");
    assert!(target.children[0].children.is_empty());
    assert_eq!(target.script, "Target;");
}

#[test]
fn host_error_part_is_refused() {
    let err = run_frames(vec![HostFrame::Sequence(SequenceFrame::Error(
        SequenceErrorFrame {
            message: "Sequence request is malformed.".to_owned(),
        },
    ))])
    .unwrap_err();
    assert!(
        matches!(&err, SequenceError::Refused { message } if message == "Sequence request is malformed."),
        "{err:?}"
    );
}

#[test]
fn load_error_keeps_gmat_text_and_lines() {
    let err = run_frames(vec![HostFrame::LoadError(LoadErrorFrame {
        message: "Unknown object MissingProp".to_owned(),
        lines: vec![5],
    })])
    .unwrap_err();
    assert!(
        matches!(&err, SequenceError::LoadError { message, lines }
            if message.contains("MissingProp") && lines == &[5]),
        "{err:?}"
    );
}

#[test]
fn out_of_order_index_is_refused() {
    let err = run_frames(vec![node(1, None, 0, "If", false)]).unwrap_err();
    assert!(matches!(err, SequenceError::HostFailed { .. }), "{err:?}");
}

#[test]
fn parent_that_cannot_hold_children_is_refused() {
    let err = run_frames(vec![
        node(0, None, 0, "NoOp", false),
        node(1, Some(0), 1, "Propagate", false),
    ])
    .unwrap_err();
    assert!(matches!(err, SequenceError::HostFailed { .. }), "{err:?}");
}

#[test]
fn depth_over_the_cap_is_refused() {
    let err = run_frames(vec![node(0, None, 33, "If", true)]).unwrap_err();
    assert!(matches!(err, SequenceError::HostFailed { .. }), "{err:?}");
}

#[test]
fn more_than_the_command_cap_is_refused() {
    let frames: Vec<HostFrame> = (0..1001).map(|i| node(i, None, 0, "NoOp", false)).collect();
    let err = run_frames(frames).unwrap_err();
    assert!(matches!(err, SequenceError::HostFailed { .. }), "{err:?}");
}

#[test]
fn count_that_disagrees_with_the_parts_is_refused() {
    let err = run_frames(vec![
        node(0, None, 0, "NoOp", false),
        sequence_end(2, false),
        end(EndStatus::Completed),
    ])
    .unwrap_err();
    assert!(matches!(err, SequenceError::HostFailed { .. }), "{err:?}");
}

#[test]
fn end_before_the_sequence_end_is_refused() {
    let err = run_frames(vec![end(EndStatus::Completed)]).unwrap_err();
    assert!(matches!(err, SequenceError::HostFailed { .. }), "{err:?}");
}

#[test]
fn part_after_the_sequence_end_is_refused() {
    let err = run_frames(vec![
        node(0, None, 0, "NoOp", false),
        sequence_end(1, false),
        node(1, None, 0, "NoOp", false),
    ])
    .unwrap_err();
    assert!(matches!(err, SequenceError::HostFailed { .. }), "{err:?}");
}

#[test]
fn non_completed_end_is_refused() {
    let err = run_frames(vec![
        node(0, None, 0, "NoOp", false),
        sequence_end(1, false),
        end(EndStatus::RunError),
    ])
    .unwrap_err();
    assert!(matches!(err, SequenceError::HostFailed { .. }), "{err:?}");
}

#[test]
fn closed_socket_before_the_answer_is_reported() {
    let err = run_frames(vec![node(0, None, 0, "NoOp", false)]).unwrap_err();
    assert!(matches!(err, SequenceError::HostFailed { .. }), "{err:?}");
}

#[test]
fn silent_host_hits_the_time_limit() {
    let limit = Duration::from_millis(200);
    let started = Instant::now();
    let err = run_fake(limit, |_sock| thread::sleep(Duration::from_millis(900))).unwrap_err();
    assert!(matches!(err, SequenceError::TimedOut { .. }), "{err:?}");
    assert!(started.elapsed() < Duration::from_secs(3));
}
