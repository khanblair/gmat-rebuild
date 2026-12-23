//! Describe probe tests with a fake host on a socket pair.

use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use engine_protocol::{
    CommandsFrame, ControlAction, DescribeFrame, DescribeSummaryFrame, EndFrame, EndStatus,
    HostFrame, LoadErrorFrame, LogFrame, ReadyFrame, ResourceField, ResourceTypeFrame, read_action,
    write_host_frame,
};

use crate::describe::{DescribeError, supervise_describe};
use crate::host::SuperviseConfig;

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

fn spacecraft() -> DescribeFrame {
    DescribeFrame::ResourceType(ResourceTypeFrame {
        name: "Spacecraft".to_owned(),
        fields: vec![ResourceField {
            name: "SMA".to_owned(),
            field_type: "Real".to_owned(),
            read_only: Some(false),
            default: None,
            choices: Vec::new(),
            unit: None,
        }],
        fields_truncated: false,
        skipped_fields: 2,
    })
}

fn summary(resource_types_truncated: bool, commands_truncated: bool) -> DescribeFrame {
    DescribeFrame::Summary(DescribeSummaryFrame {
        resource_types_truncated,
        commands_truncated,
        skipped_types: 1,
    })
}

fn end(status: EndStatus) -> HostFrame {
    HostFrame::End(EndFrame {
        status,
        engine_status: 1,
        plot_points_dropped: 0,
    })
}

/// Runs one fake host that reads `describe`, then plays `script`, and returns the client result.
fn run_fake(
    time_limit: Duration,
    script: impl FnOnce(&mut UnixStream) + Send + 'static,
) -> Result<crate::describe::DescribeReport, DescribeError> {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let server = thread::spawn(move || {
        assert_eq!(
            read_action(&mut fake_host).unwrap(),
            Some(ControlAction::Describe)
        );
        script(&mut fake_host);
    });
    let deadline = Instant::now() + time_limit;
    let got = supervise_describe(
        client_end,
        Some(spawn_sleep()),
        test_cfg(),
        time_limit,
        deadline,
    );
    server.join().unwrap();
    got
}

#[test]
fn parts_are_joined_into_one_report() {
    let got = run_fake(Duration::from_secs(10), |sock| {
        write_host_frame(
            sock,
            &HostFrame::Ready(ReadyFrame {
                version: "R2026a".to_owned(),
            }),
        )
        .unwrap();
        write_host_frame(
            sock,
            &HostFrame::Log(LogFrame {
                text: "describing".to_owned(),
            }),
        )
        .unwrap();
        write_host_frame(sock, &HostFrame::Describe(spacecraft())).unwrap();
        write_host_frame(
            sock,
            &HostFrame::Describe(DescribeFrame::Commands(CommandsFrame {
                names: vec!["Propagate".to_owned()],
            })),
        )
        .unwrap();
        write_host_frame(sock, &HostFrame::Describe(summary(false, false))).unwrap();
        write_host_frame(sock, &end(EndStatus::Completed)).unwrap();
    })
    .expect("good answer must succeed");

    assert_eq!(got.resource_types.len(), 1);
    assert_eq!(got.resource_types[0].name, "Spacecraft");
    assert_eq!(got.resource_types[0].fields[0].name, "SMA");
    assert_eq!(got.commands, vec!["Propagate".to_owned()]);
    assert!(!got.resource_types_truncated && !got.commands_truncated);
    assert_eq!(got.skipped_types, 1);
    assert_eq!(got.skipped_fields, 2);
}

#[test]
fn truncation_flags_come_from_the_summary() {
    let got = run_fake(Duration::from_secs(10), |sock| {
        write_host_frame(sock, &HostFrame::Describe(spacecraft())).unwrap();
        write_host_frame(sock, &HostFrame::Describe(summary(true, true))).unwrap();
        write_host_frame(sock, &end(EndStatus::Completed)).unwrap();
    })
    .expect("truncated answer is still an answer");

    assert!(got.resource_types_truncated);
    assert!(got.commands_truncated);
}

fn pid_alive(pid: u32) -> bool {
    Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

fn wait_until_pid_gone(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if !pid_alive(pid) {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    !pid_alive(pid)
}

#[test]
fn silent_host_times_out_and_is_killed() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let server = thread::spawn(move || {
        assert_eq!(
            read_action(&mut fake_host).unwrap(),
            Some(ControlAction::Describe)
        );
        // Stay silent, but keep the socket open past the time limit.
        thread::sleep(Duration::from_secs(2));
    });
    let child = spawn_sleep();
    let pid = child.id();
    let time_limit = Duration::from_millis(300);
    let got = supervise_describe(
        client_end,
        Some(child),
        test_cfg(),
        time_limit,
        Instant::now() + time_limit,
    );
    assert!(
        matches!(got, Err(DescribeError::TimedOut { .. })),
        "expected timeout, got {got:?}"
    );
    assert!(
        wait_until_pid_gone(pid, Duration::from_secs(5)),
        "host child {pid} is still alive after the timeout"
    );
    server.join().unwrap();
}

#[test]
fn commands_over_the_cap_are_a_failure() {
    let names: Vec<String> = (0..1001).map(|index| format!("Command{index}")).collect();
    let got = run_fake(Duration::from_secs(10), move |sock| {
        let _ = write_host_frame(
            sock,
            &HostFrame::Describe(DescribeFrame::Commands(CommandsFrame { names })),
        );
    });
    assert!(
        matches!(got, Err(DescribeError::HostFailed { .. })),
        "expected host failure, got {got:?}"
    );
}

#[test]
fn fields_over_the_cap_are_a_failure() {
    let fields: Vec<ResourceField> = (0..1001)
        .map(|index| ResourceField {
            name: format!("Field{index}"),
            field_type: "Real".to_owned(),
            read_only: Some(false),
            default: None,
            choices: Vec::new(),
            unit: None,
        })
        .collect();
    let got = run_fake(Duration::from_secs(10), move |sock| {
        let _ = write_host_frame(
            sock,
            &HostFrame::Describe(DescribeFrame::ResourceType(ResourceTypeFrame {
                name: "Spacecraft".to_owned(),
                fields,
                fields_truncated: false,
                skipped_fields: 0,
            })),
        );
    });
    assert!(
        matches!(got, Err(DescribeError::HostFailed { .. })),
        "expected host failure, got {got:?}"
    );
}

#[test]
fn resource_types_over_the_cap_are_a_failure() {
    let got = run_fake(Duration::from_secs(10), |sock| {
        for index in 0..1001 {
            let frame = DescribeFrame::ResourceType(ResourceTypeFrame {
                name: format!("Type{index}"),
                fields: vec![],
                fields_truncated: false,
                skipped_fields: 0,
            });
            if write_host_frame(sock, &HostFrame::Describe(frame)).is_err() {
                break;
            }
        }
    });
    assert!(
        matches!(got, Err(DescribeError::HostFailed { .. })),
        "expected host failure, got {got:?}"
    );
}

#[test]
fn host_exit_before_end_is_a_failure() {
    let got = run_fake(Duration::from_secs(10), |sock| {
        write_host_frame(sock, &HostFrame::Describe(spacecraft())).unwrap();
    });
    assert!(
        matches!(got, Err(DescribeError::HostFailed { .. })),
        "expected host failure, got {got:?}"
    );
}

#[test]
fn end_without_summary_is_a_failure() {
    let got = run_fake(Duration::from_secs(10), |sock| {
        write_host_frame(sock, &HostFrame::Describe(spacecraft())).unwrap();
        write_host_frame(sock, &end(EndStatus::Completed)).unwrap();
    });
    assert!(
        matches!(got, Err(DescribeError::HostFailed { .. })),
        "expected host failure, got {got:?}"
    );
}

#[test]
fn part_after_summary_is_a_failure() {
    let got = run_fake(Duration::from_secs(10), |sock| {
        write_host_frame(sock, &HostFrame::Describe(summary(false, false))).unwrap();
        write_host_frame(sock, &HostFrame::Describe(spacecraft())).unwrap();
        write_host_frame(sock, &end(EndStatus::Completed)).unwrap();
    });
    assert!(
        matches!(got, Err(DescribeError::HostFailed { .. })),
        "expected host failure, got {got:?}"
    );
}

#[test]
fn run_error_end_is_a_failure() {
    let got = run_fake(Duration::from_secs(10), |sock| {
        write_host_frame(sock, &HostFrame::Describe(summary(false, false))).unwrap();
        write_host_frame(sock, &end(EndStatus::RunError)).unwrap();
    });
    assert!(
        matches!(got, Err(DescribeError::HostFailed { .. })),
        "expected host failure, got {got:?}"
    );
}

#[test]
fn load_error_is_reported_as_load_error() {
    let got = run_fake(Duration::from_secs(10), |sock| {
        write_host_frame(
            sock,
            &HostFrame::LoadError(LoadErrorFrame {
                message: "engine refused".to_owned(),
                lines: vec![3],
            }),
        )
        .unwrap();
        write_host_frame(sock, &end(EndStatus::LoadError)).unwrap();
    });
    match got {
        Err(DescribeError::LoadError { message, lines }) => {
            assert_eq!(message, "engine refused");
            assert_eq!(lines, vec![3]);
        }
        other => panic!("expected load error, got {other:?}"),
    }
}

#[test]
fn check_result_during_describe_is_a_failure() {
    let got = run_fake(Duration::from_secs(10), |sock| {
        write_host_frame(
            sock,
            &HostFrame::CheckResult(engine_protocol::CheckResultFrame {
                python_calls: vec![],
                matlab_calls: vec![],
                outputs: vec![],
                files: vec![],
                risks: vec![],
                unknown: vec![],
                truncated: engine_protocol::CheckTruncated {
                    python_calls: false,
                    matlab_calls: false,
                    outputs: false,
                    files: false,
                    risks: false,
                    unknown: false,
                },
            }),
        )
        .unwrap();
    });
    assert!(
        matches!(got, Err(DescribeError::HostFailed { .. })),
        "expected host failure, got {got:?}"
    );
}
