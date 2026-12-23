use std::io::Write;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use engine_protocol::{
    ControlAction, EndFrame, EndStatus, FRAME_TYPE_LOG, HostFrame, LoadErrorFrame, LogFrame,
    PlotEndFrame, PlotKind, PlotOpenFrame, PlotPointsFrame, ReadyFrame, RunState, RunStateFrame,
    SolverResultFrame, SolverSource, SolverStatus, XyPoint, read_action, write_host_frame,
};
use futures::StreamExt;
use futures::channel::mpsc::Receiver;
use futures::executor::block_on;

use crate::error::ClientError;
use crate::host::{RunEvent, RunHost, SuperviseConfig, supervise};

fn test_cfg(event_capacity: usize) -> SuperviseConfig {
    SuperviseConfig {
        stop_timeout: Duration::from_secs(2),
        exit_grace_period: Duration::from_secs(2),
        write_timeout: Duration::from_secs(2),
        event_capacity,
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
    while pid_alive(pid) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    !pid_alive(pid)
}

fn collect_events(mut rx: Receiver<RunEvent>) -> Vec<RunEvent> {
    block_on(async {
        let mut events = Vec::new();
        while let Some(event) = rx.next().await {
            events.push(event);
        }
        events
    })
}

fn send_sample_frames(sock: &mut UnixStream) {
    let frames = [
        HostFrame::Ready(ReadyFrame {
            version: "R2026a".to_owned(),
        }),
        HostFrame::RunState(RunStateFrame {
            state: RunState::Loading,
        }),
        HostFrame::RunState(RunStateFrame {
            state: RunState::Running,
        }),
        HostFrame::Log(LogFrame {
            text: "hello".to_owned(),
        }),
        HostFrame::PlotOpen(PlotOpenFrame {
            central_body: None,
            view: None,
            satellites: 0,
            max_rows: 0,
            max_cols: 0,
            name: "XY1".to_owned(),
            kind: PlotKind::Xy,
            curves: vec!["Sat.Earth.Altitude".to_owned()],
            objects: vec![],
            x_axis: "Sat.A1ModJulian".to_owned(),
            y_axis: "Sat.Earth.Altitude".to_owned(),
        }),
        HostFrame::PlotPoints(PlotPointsFrame::Xy {
            name: "XY1".to_owned(),
            points: vec![XyPoint {
                x: 21545.0,
                y: vec![400.0],
            }],
        }),
        HostFrame::PlotEnd(PlotEndFrame {
            dropped_satellites: 0,
            dropped_cells: 0,
            name: "XY1".to_owned(),
            kind: PlotKind::Xy,
            dropped_points: 0,
        }),
        HostFrame::SolverResult(SolverResultFrame {
            name: "DC1".to_owned(),
            status: SolverStatus::Converged,
            source: SolverSource::EngineStatus,
        }),
        HostFrame::LoadError(LoadErrorFrame {
            message: "warning example".to_owned(),
            lines: vec![5],
        }),
    ];
    for frame in &frames {
        write_host_frame(sock, frame).unwrap();
    }
}

fn run_fake_full_session(mut fake_host: UnixStream) -> [Option<ControlAction>; 4] {
    send_sample_frames(&mut fake_host);
    let actions = std::array::from_fn(|_| read_action(&mut fake_host).unwrap());
    write_host_frame(
        &mut fake_host,
        &HostFrame::End(EndFrame {
            status: EndStatus::Completed,
            engine_status: 1,
            plot_points_dropped: 2,
        }),
    )
    .unwrap();
    let _ = write_host_frame(
        &mut fake_host,
        &HostFrame::Log(LogFrame {
            text: "after end".to_owned(),
        }),
    );
    actions
}

fn assert_controls_rejected(host: &RunHost) {
    assert!(matches!(host.run(), Err(ClientError::HostEnded)));
    assert!(matches!(host.pause(), Err(ClientError::HostEnded)));
    assert!(matches!(host.resume(), Err(ClientError::HostEnded)));
    assert!(matches!(host.stop(), Err(ClientError::HostEnded)));
}

#[test]
fn full_protocol_flow_and_controls_over_socket_pair() {
    let (client_end, fake_host) = UnixStream::pair().unwrap();
    let (host, rx) = supervise(client_end, None, test_cfg(16)).unwrap();
    let server = thread::spawn(move || run_fake_full_session(fake_host));

    host.run().unwrap();
    host.pause().unwrap();
    host.resume().unwrap();
    host.stop().unwrap();

    let events = collect_events(rx);
    let actions = server.join().unwrap();
    assert_eq!(
        actions,
        [
            Some(ControlAction::Run),
            Some(ControlAction::Pause),
            Some(ControlAction::Resume),
            Some(ControlAction::Stop),
        ]
    );
    assert_eq!(events.len(), 10);
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, RunEvent::Ended(_)))
            .count(),
        1
    );
    let Some(RunEvent::Ended(end)) = events.last() else {
        panic!("expected final Ended event");
    };
    assert_eq!(end.status, EndStatus::Completed);
    assert_eq!(end.engine_status, Some(1));
    assert_eq!(end.plot_points_dropped, 2);
    assert_eq!(end.reason, None);
    assert_controls_rejected(&host);
}

#[test]
fn socket_close_before_end_emits_run_error() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let (host, rx) = supervise(client_end, None, test_cfg(8)).unwrap();

    let server = thread::spawn(move || {
        write_host_frame(
            &mut fake_host,
            &HostFrame::Ready(ReadyFrame {
                version: "R2026a".to_owned(),
            }),
        )
        .unwrap();
        drop(fake_host);
    });

    let events = collect_events(rx);
    server.join().unwrap();
    assert_eq!(events.len(), 2);
    let RunEvent::Ended(end) = &events[1] else {
        panic!("expected Ended");
    };
    assert_eq!(end.status, EndStatus::RunError);
    assert_eq!(end.engine_status, None);
    assert!(end.reason.as_deref().unwrap().contains("closed the socket"));
    assert!(matches!(host.pause(), Err(ClientError::HostEnded)));
}

#[test]
fn bounded_channel_keeps_every_frame_under_slow_reader() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let (_host, mut rx) = supervise(client_end, None, test_cfg(2)).unwrap();

    let total = 25usize;
    let server = thread::spawn(move || {
        for idx in 0..total {
            write_host_frame(
                &mut fake_host,
                &HostFrame::Log(LogFrame {
                    text: idx.to_string(),
                }),
            )
            .unwrap();
        }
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

    thread::sleep(Duration::from_millis(50));
    let mut logs = Vec::new();
    let mut ended = None;
    block_on(async {
        while let Some(event) = rx.next().await {
            match event {
                RunEvent::Log(log) => logs.push(log.text),
                RunEvent::Ended(end) => ended = Some(end),
                other => panic!("unexpected event {other:?}"),
            }
        }
    });
    server.join().unwrap();

    let expected: Vec<String> = (0..total).map(|i| i.to_string()).collect();
    assert_eq!(logs, expected);
    assert_eq!(ended.unwrap().status, EndStatus::Completed);
}

#[test]
fn after_end_closes_socket_and_reaps_child_after_grace_period() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let child = spawn_sleep();
    let pid = child.id();
    let mut cfg = test_cfg(8);
    cfg.exit_grace_period = Duration::from_millis(160);
    let (host, rx) = supervise(client_end, Some(child), cfg).unwrap();

    let server = thread::spawn(move || {
        write_host_frame(
            &mut fake_host,
            &HostFrame::End(EndFrame {
                status: EndStatus::Completed,
                engine_status: 1,
                plot_points_dropped: 0,
            }),
        )
        .unwrap();
        // The client must close the connection after `end`, even while `host` is alive.
        assert_eq!(read_action(&mut fake_host).unwrap(), None);
    });

    let events = collect_events(rx);
    server.join().unwrap();
    assert!(matches!(
        events.last(),
        Some(RunEvent::Ended(end)) if end.status == EndStatus::Completed
    ));
    // Still alive during the grace period, then killed and reaped once it expires.
    assert!(pid_alive(pid));
    assert!(wait_until_pid_gone(pid, Duration::from_secs(2)));
    drop(host);
}

#[test]
fn after_end_reaps_cleanly_exiting_child_before_grace_period() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let child = Command::new("/bin/sh")
        .args(["-c", "sleep 0.05"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let mut cfg = test_cfg(8);
    cfg.exit_grace_period = Duration::from_secs(5);
    let (host, rx) = supervise(client_end, Some(child), cfg).unwrap();

    let server = thread::spawn(move || {
        write_host_frame(
            &mut fake_host,
            &HostFrame::End(EndFrame {
                status: EndStatus::Completed,
                engine_status: 1,
                plot_points_dropped: 0,
            }),
        )
        .unwrap();
        assert_eq!(read_action(&mut fake_host).unwrap(), None);
    });

    let _events = collect_events(rx);
    server.join().unwrap();
    // Child exits on its own and is reaped in the background while `host` is still alive.
    assert!(wait_until_pid_gone(pid, Duration::from_secs(1)));
    drop(host);
}

#[test]
fn protocol_error_closes_connection_and_kills_and_reaps_child() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let child = spawn_sleep();
    let pid = child.id();
    let (host, rx) = supervise(client_end, Some(child), test_cfg(8)).unwrap();

    let server = thread::spawn(move || {
        let mut raw = Vec::new();
        raw.extend_from_slice(&4u32.to_le_bytes());
        raw.push(FRAME_TYPE_LOG);
        raw.extend_from_slice(b"{xx");
        fake_host.write_all(&raw).unwrap();
        assert_eq!(read_action(&mut fake_host).unwrap(), None);
    });

    let events = collect_events(rx);
    server.join().unwrap();
    let RunEvent::Ended(end) = &events[0] else {
        panic!("expected Ended");
    };
    assert_eq!(end.status, EndStatus::RunError);
    assert!(end.reason.as_deref().unwrap().contains("protocol error"));
    assert!(wait_until_pid_gone(pid, Duration::from_secs(1)));
    assert!(matches!(host.stop(), Err(ClientError::HostEnded)));
}

#[test]
fn dropping_receiver_closes_connection_and_kills_and_reaps_child() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let child = spawn_sleep();
    let pid = child.id();
    let (host, rx) = supervise(client_end, Some(child), test_cfg(8)).unwrap();
    drop(rx);

    let server = thread::spawn(move || {
        write_host_frame(
            &mut fake_host,
            &HostFrame::Log(LogFrame {
                text: "trigger".to_owned(),
            }),
        )
        .unwrap();
        assert_eq!(read_action(&mut fake_host).unwrap(), None);
    });

    server.join().unwrap();
    assert!(wait_until_pid_gone(pid, Duration::from_secs(1)));
    assert!(matches!(host.stop(), Err(ClientError::HostEnded)));
}

#[test]
fn stop_watchdog_kills_child_without_discarding_queued_end_frame() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let child = spawn_sleep();
    let pid = child.id();
    let mut cfg = test_cfg(1);
    cfg.stop_timeout = Duration::from_millis(80);
    let (host, rx) = supervise(client_end, Some(child), cfg).unwrap();

    let server = thread::spawn(move || {
        for idx in 0..6 {
            write_host_frame(
                &mut fake_host,
                &HostFrame::Log(LogFrame {
                    text: idx.to_string(),
                }),
            )
            .unwrap();
        }
        write_host_frame(
            &mut fake_host,
            &HostFrame::End(EndFrame {
                status: EndStatus::Stopped,
                engine_status: 0,
                plot_points_dropped: 1,
            }),
        )
        .unwrap();
        assert_eq!(
            read_action(&mut fake_host).unwrap(),
            Some(ControlAction::Stop)
        );
    });

    // Wait briefly so the reader fills the bounded channel and blocks before reading End.
    thread::sleep(Duration::from_millis(30));
    host.stop().unwrap();
    // Wait past stop_timeout so the watchdog fires and kills the child.
    thread::sleep(Duration::from_millis(160));
    server.join().unwrap();

    let events = collect_events(rx);
    assert_eq!(events.len(), 7);
    let Some(RunEvent::Ended(end)) = events.last() else {
        panic!("expected Ended");
    };
    assert_eq!(end.status, EndStatus::Stopped);
    assert_eq!(end.plot_points_dropped, 1);
    assert!(wait_until_pid_gone(pid, Duration::from_secs(1)));
}

#[test]
fn killed_host_mid_frame_reports_signal_not_protocol_error() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let child = spawn_sleep();
    let pid = child.id();
    let (_host, rx) = supervise(client_end, Some(child), test_cfg(8)).unwrap();

    let server = thread::spawn(move || {
        let mut partial = Vec::new();
        partial.extend_from_slice(&20u32.to_le_bytes());
        partial.push(FRAME_TYPE_LOG);
        partial.extend_from_slice(b"{\"t");
        fake_host.write_all(&partial).unwrap();
        let status = Command::new("/bin/kill")
            .args(["-KILL", &pid.to_string()])
            .status()
            .unwrap();
        assert!(status.success());
        drop(fake_host);
    });

    let events = collect_events(rx);
    server.join().unwrap();
    let RunEvent::Ended(end) = &events[0] else {
        panic!("expected Ended");
    };
    let reason = end.reason.as_deref().unwrap();
    assert_eq!(end.status, EndStatus::RunError);
    assert!(reason.contains("signal 9"), "unexpected reason: {reason}");
    assert!(!reason.contains("protocol error"));
}

#[test]
fn exiting_host_mid_frame_reports_exit_code_not_protocol_error() {
    let (client_end, mut fake_host) = UnixStream::pair().unwrap();
    let child = Command::new("/bin/sh")
        .args(["-c", "sleep 0.04; exit 42"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let (_host, rx) = supervise(client_end, Some(child), test_cfg(8)).unwrap();

    let server = thread::spawn(move || {
        let mut partial = Vec::new();
        partial.extend_from_slice(&20u32.to_le_bytes());
        partial.push(FRAME_TYPE_LOG);
        partial.extend_from_slice(b"{\"t");
        fake_host.write_all(&partial).unwrap();
        drop(fake_host);
    });

    let events = collect_events(rx);
    server.join().unwrap();
    let RunEvent::Ended(end) = &events[0] else {
        panic!("expected Ended");
    };
    let reason = end.reason.as_deref().unwrap();
    assert_eq!(end.status, EndStatus::RunError);
    assert!(reason.contains("status 42"), "unexpected reason: {reason}");
    assert!(!reason.contains("protocol error"));
}
