//! Pre-run check tests with a fake host on a socket pair.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use engine_protocol::{
    CheckCall, CheckFile, CheckOutput, CheckResultFrame, CheckTruncated, CheckUnknown,
    ControlAction, EndFrame, EndStatus, FRAME_TYPE_CHECK_RESULT, HostFrame, LoadErrorFrame,
    LogFrame, ReadyFrame, RunState, RunStateFrame, read_action, write_host_frame,
};

use crate::check::{CheckError, supervise_check};
use crate::host::{RunEvent, SuperviseConfig, supervise};
use futures::StreamExt;
use futures::executor::block_on;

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

fn spawn_exit(code: u8) -> Child {
    Command::new("/bin/sh")
        .arg("-c")
        .arg(format!("exit {code}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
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

fn sample_report() -> CheckResultFrame {
    CheckResultFrame {
        python_calls: vec![CheckCall {
            kind: "python".to_owned(),
            name: "Python.hostile.run".to_owned(),
            location: "mission.script:4".to_owned(),
        }],
        matlab_calls: vec![],
        outputs: vec![CheckOutput {
            field: "ReportFile".to_owned(),
            path: "/run/Report.txt".to_owned(),
            location: "mission.script:9".to_owned(),
            inside_engine: false,
        }],
        files: vec![CheckFile {
            kind: "include".to_owned(),
            path: "/mission/inc.script".to_owned(),
            location: "mission.script:2".to_owned(),
            inside_engine: false,
        }],
        risks: vec![CheckCall {
            kind: "external".to_owned(),
            name: "System".to_owned(),
            location: "mission.script:7".to_owned(),
        }],
        unknown: vec![CheckUnknown {
            reason: "dynamic filename".to_owned(),
            location: "mission.script:11".to_owned(),
        }],
        truncated: CheckTruncated {
            python_calls: false,
            matlab_calls: false,
            outputs: false,
            files: true,
            risks: false,
            unknown: false,
        },
    }
}

fn read_check_action(sock: &mut UnixStream) {
    let action = read_action(sock).unwrap();
    assert_eq!(action, Some(ControlAction::Check));
}

#[test]
fn full_report_is_returned_after_end() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let report = sample_report();
    let sent = report.clone();
    let server = thread::spawn(move || {
        read_check_action(&mut fake_host);
        write_host_frame(
            &mut fake_host,
            &HostFrame::Ready(ReadyFrame {
                version: "R2026a".to_owned(),
            }),
        )
        .unwrap();
        write_host_frame(
            &mut fake_host,
            &HostFrame::Log(LogFrame {
                text: "checking".to_owned(),
            }),
        )
        .unwrap();
        write_host_frame(&mut fake_host, &HostFrame::CheckResult(sent)).unwrap();
        write_host_frame(
            &mut fake_host,
            &HostFrame::End(EndFrame {
                status: EndStatus::Completed,
                engine_status: 1,
                plot_points_dropped: 0,
            }),
        )
        .unwrap();
    });

    let deadline = Instant::now() + Duration::from_secs(5);
    let got = supervise_check(
        client_end,
        None,
        test_cfg(),
        Duration::from_secs(5),
        deadline,
    );
    server.join().unwrap();
    assert_eq!(got.unwrap(), report);
}

#[test]
fn run_state_frames_before_check_result_are_ignored() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let report = sample_report();
    let sent = report.clone();
    let server = thread::spawn(move || {
        read_check_action(&mut fake_host);
        for state in [RunState::Loading, RunState::Running] {
            write_host_frame(
                &mut fake_host,
                &HostFrame::RunState(RunStateFrame { state }),
            )
            .unwrap();
        }
        write_host_frame(&mut fake_host, &HostFrame::CheckResult(sent)).unwrap();
        write_host_frame(
            &mut fake_host,
            &HostFrame::End(EndFrame {
                status: EndStatus::Completed,
                engine_status: 1,
                plot_points_dropped: 0,
            }),
        )
        .unwrap();
    });

    let limit = Duration::from_secs(5);
    let deadline = Instant::now() + limit;
    let got = supervise_check(client_end, None, test_cfg(), limit, deadline);
    server.join().unwrap();
    assert_eq!(got.unwrap(), report);
}

#[test]
fn check_result_decodes_protocol_field_names() {
    // Raw wire bytes, so the `where` key and the flag names are checked as the host sends them.
    let payload = r#"{"python_calls":[{"kind":"python","name":"Python.x.run","where":"m.script:3"}],
        "matlab_calls":[],
        "outputs":[{"field":"ReportFile","path":"/run/r.txt","where":"m.script:5","inside_engine":true}],
        "files":[],"risks":[],"unknown":[{"reason":"dynamic","where":"m.script:8"}],
        "truncated":{"python_calls":false,"matlab_calls":false,"outputs":true,"files":false,"risks":false,"unknown":false}}"#;
    let mut bytes = Vec::new();
    let length = u32::try_from(1 + payload.len()).unwrap();
    bytes.extend_from_slice(&length.to_le_bytes());
    bytes.push(FRAME_TYPE_CHECK_RESULT);
    bytes.extend_from_slice(payload.as_bytes());

    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let server = thread::spawn(move || {
        read_check_action(&mut fake_host);
        fake_host.write_all(&bytes).unwrap();
        write_host_frame(
            &mut fake_host,
            &HostFrame::End(EndFrame {
                status: EndStatus::Completed,
                engine_status: 1,
                plot_points_dropped: 0,
            }),
        )
        .unwrap();
    });

    let deadline = Instant::now() + Duration::from_secs(5);
    let got = supervise_check(
        client_end,
        None,
        test_cfg(),
        Duration::from_secs(5),
        deadline,
    )
    .unwrap();
    server.join().unwrap();
    assert_eq!(got.python_calls[0].location, "m.script:3");
    assert_eq!(got.outputs[0].location, "m.script:5");
    assert!(got.outputs[0].inside_engine);
    assert_eq!(got.unknown[0].location, "m.script:8");
    assert!(got.truncated.outputs);
    assert!(!got.truncated.files);
}

#[test]
fn load_error_is_an_error_not_a_report() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let server = thread::spawn(move || {
        read_check_action(&mut fake_host);
        write_host_frame(
            &mut fake_host,
            &HostFrame::LoadError(LoadErrorFrame {
                message: "cannot read include".to_owned(),
                lines: vec![3],
            }),
        )
        .unwrap();
        write_host_frame(
            &mut fake_host,
            &HostFrame::End(EndFrame {
                status: EndStatus::LoadError,
                engine_status: -1,
                plot_points_dropped: 0,
            }),
        )
        .unwrap();
    });

    let deadline = Instant::now() + Duration::from_secs(5);
    let got = supervise_check(
        client_end,
        None,
        test_cfg(),
        Duration::from_secs(5),
        deadline,
    );
    server.join().unwrap();
    match got {
        Err(CheckError::LoadError { message, lines }) => {
            assert_eq!(message, "cannot read include");
            assert_eq!(lines, vec![3]);
        }
        other => panic!("expected load error, got {other:?}"),
    }
}

#[test]
fn time_limit_kills_and_reaps_the_host() {
    let child = spawn_sleep();
    let pid = child.id();
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let server = thread::spawn(move || {
        read_check_action(&mut fake_host);
        // Send nothing and keep the socket open past the time limit.
        thread::sleep(Duration::from_secs(1));
    });

    let limit = Duration::from_millis(200);
    let deadline = Instant::now() + limit;
    let got = supervise_check(client_end, Some(child), test_cfg(), limit, deadline);
    server.join().unwrap();
    assert!(
        matches!(got, Err(CheckError::TimedOut { limit: l }) if l == limit),
        "expected time limit error, got {got:?}"
    );
    assert!(
        wait_until_pid_gone(pid, Duration::from_secs(2)),
        "host process {pid} is still alive after the time limit"
    );
}

#[test]
fn host_exit_before_end_is_an_error_with_its_status() {
    let child = spawn_exit(3);
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let server = thread::spawn(move || {
        read_check_action(&mut fake_host);
        write_host_frame(
            &mut fake_host,
            &HostFrame::Ready(ReadyFrame {
                version: "R2026a".to_owned(),
            }),
        )
        .unwrap();
        // Dropping the stream closes the socket with no end frame.
    });

    let limit = Duration::from_secs(5);
    let deadline = Instant::now() + limit;
    let got = supervise_check(client_end, Some(child), test_cfg(), limit, deadline);
    server.join().unwrap();
    match got {
        Err(CheckError::HostFailed { reason }) => {
            assert!(reason.contains("status 3"), "reason was: {reason}");
        }
        other => panic!("expected host failure, got {other:?}"),
    }
}

#[test]
fn socket_close_without_end_is_an_error() {
    let child = spawn_sleep();
    let pid = child.id();
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let server = thread::spawn(move || {
        read_check_action(&mut fake_host);
    });

    let limit = Duration::from_secs(5);
    let deadline = Instant::now() + limit;
    let got = supervise_check(client_end, Some(child), test_cfg(), limit, deadline);
    server.join().unwrap();
    assert!(
        matches!(got, Err(CheckError::HostFailed { .. })),
        "expected host failure, got {got:?}"
    );
    assert!(
        wait_until_pid_gone(pid, Duration::from_secs(5)),
        "host process {pid} is still alive after its socket closed"
    );
}

#[test]
fn end_without_check_result_is_an_error() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let server = thread::spawn(move || {
        read_check_action(&mut fake_host);
        write_host_frame(
            &mut fake_host,
            &HostFrame::End(EndFrame {
                status: EndStatus::Completed,
                engine_status: 1,
                plot_points_dropped: 0,
            }),
        )
        .unwrap();
    });

    let limit = Duration::from_secs(5);
    let deadline = Instant::now() + limit;
    let got = supervise_check(client_end, None, test_cfg(), limit, deadline);
    server.join().unwrap();
    assert!(
        matches!(got, Err(CheckError::HostFailed { .. })),
        "expected host failure, got {got:?}"
    );
}

#[test]
fn run_error_end_is_an_error() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let server = thread::spawn(move || {
        read_check_action(&mut fake_host);
        write_host_frame(
            &mut fake_host,
            &HostFrame::End(EndFrame {
                status: EndStatus::RunError,
                engine_status: -1,
                plot_points_dropped: 0,
            }),
        )
        .unwrap();
    });

    let limit = Duration::from_secs(5);
    let deadline = Instant::now() + limit;
    let got = supervise_check(client_end, None, test_cfg(), limit, deadline);
    server.join().unwrap();
    match got {
        Err(CheckError::HostFailed { reason }) => {
            assert!(reason.contains("RunError"), "reason was: {reason}");
        }
        other => panic!("expected host failure, got {other:?}"),
    }
}

#[test]
fn check_result_during_a_run_ends_the_run_as_an_error() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let (_host, rx) = supervise(client_end, None, test_cfg()).unwrap();
    let server = thread::spawn(move || {
        write_host_frame(&mut fake_host, &HostFrame::CheckResult(sample_report())).unwrap();
    });

    let events = block_on(async {
        let mut events = Vec::new();
        let mut rx = rx;
        while let Some(event) = rx.next().await {
            events.push(event);
        }
        events
    });
    server.join().unwrap();
    match events.last() {
        Some(RunEvent::Ended(end)) => {
            assert_eq!(end.status, EndStatus::RunError);
            assert!(end.reason.is_some(), "run error should explain itself");
        }
        other => panic!("expected run error end, got {other:?}"),
    }
}

#[test]
fn sandbox_off_is_refused_before_any_spawn() {
    let config = crate::LaunchConfig::new(
        "/nonexistent/host".into(),
        "/nonexistent/engine".into(),
        "/nonexistent/mission.script".into(),
        "/nonexistent/run".into(),
        false,
    );
    let got = crate::pre_run_check(&config, Duration::from_secs(1));
    assert!(
        matches!(got, Err(CheckError::SandboxDisabled)),
        "expected sandbox refusal, got {got:?}"
    );
}
