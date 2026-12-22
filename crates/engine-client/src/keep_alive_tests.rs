use std::io::Read;
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::{Duration, Instant};

use engine_protocol::{
    CommandSummaryFrame, CommandSummaryRequest, EndFrame, EndStatus, HostFrame, SummaryEndFrame,
    SummaryFrame, write_host_frame,
};
use futures::StreamExt;
use futures::executor::block_on;

use crate::host::{RunEnd, RunEvent, RunHost, SuperviseConfig, supervise};
use crate::summary::SummaryError;

const TIMEOUT: Duration = Duration::from_secs(5);

fn config(keep_alive: Option<Duration>) -> SuperviseConfig {
    SuperviseConfig {
        stop_timeout: Duration::from_secs(5),
        exit_grace_period: Duration::from_secs(1),
        write_timeout: Duration::from_secs(5),
        event_capacity: 16,
        keep_alive,
    }
}

fn request() -> CommandSummaryRequest {
    CommandSummaryRequest {
        coordinate_system: "EarthMJ2000Eq".to_owned(),
        command: None,
    }
}

/// Reads one client frame (header and payload) from the fake host's side.
fn read_client_frame(host: &mut UnixStream) -> Option<Vec<u8>> {
    let mut header = [0_u8; 4];
    host.read_exact(&mut header).ok()?;
    let mut body = vec![0_u8; u32::from_le_bytes(header) as usize];
    host.read_exact(&mut body).ok()?;
    Some(body)
}

fn end(status: EndStatus) -> HostFrame {
    HostFrame::End(EndFrame {
        status,
        engine_status: 1,
        plot_points_dropped: 0,
    })
}

fn summary_part(index: usize, text: &str) -> HostFrame {
    HostFrame::Summary(SummaryFrame::Command(CommandSummaryFrame {
        index,
        command_type: "Propagate".to_owned(),
        summary: text.to_owned(),
        summary_truncated: false,
    }))
}

/// The answer to any summary request: two parts, the end part and `end`.
fn answer_summary(host: &mut UnixStream) {
    write_host_frame(host, &summary_part(0, "NoOp")).unwrap();
    write_host_frame(host, &summary_part(1, "Cartesian State")).unwrap();
    write_host_frame(
        host,
        &HostFrame::Summary(SummaryFrame::SummaryEnd(SummaryEndFrame {
            commands: 2,
            commands_truncated: false,
        })),
    )
    .unwrap();
    write_host_frame(host, &end(EndStatus::Completed)).unwrap();
}

/// Fake host: reads the run request, sends a summary part during the run and then `end`.
/// `after_end` decides what happens next.
fn run_then(
    keep_alive: Option<Duration>,
    after_end: impl FnOnce(UnixStream) + Send + 'static,
) -> (RunHost, futures::channel::mpsc::Receiver<RunEvent>) {
    let (client, mut host) = UnixStream::pair().unwrap();
    thread::spawn(move || {
        read_client_frame(&mut host);
        // A summary part during the run is never a run event and never a violation.
        write_host_frame(&mut host, &summary_part(7, "stray during run")).unwrap();
        write_host_frame(&mut host, &end(EndStatus::Completed)).unwrap();
        after_end(host);
    });
    let (run, events) = supervise(client, None, config(keep_alive)).unwrap();
    run.run().unwrap();
    (run, events)
}

/// Keeps the fake host end open until the client closes its end.
fn hold_open(mut host: UnixStream) {
    let mut byte = [0_u8; 1];
    let _ = host.read(&mut byte);
}

/// Reads run events until the run's own `end`, and returns it.
fn wait_for_end(events: &mut futures::channel::mpsc::Receiver<RunEvent>) -> RunEnd {
    loop {
        match block_on(events.next()) {
            Some(RunEvent::Ended(end)) => return end,
            Some(_) => {}
            None => panic!("event stream closed before the run ended"),
        }
    }
}

#[test]
fn summaries_can_be_asked_after_end_when_kept_open() {
    let (run, mut events) = run_then(Some(Duration::from_secs(30)), |mut host| {
        for _ in 0..2 {
            if read_client_frame(&mut host).is_none() {
                return;
            }
            answer_summary(&mut host);
        }
    });
    let ended = wait_for_end(&mut events);
    assert_eq!(ended.status, EndStatus::Completed);

    let first = run.command_summaries(&request(), TIMEOUT).unwrap();
    assert_eq!(first.commands.len(), 2);
    assert_eq!(first.commands[1].summary, "Cartesian State");
    let second = run.command_summaries(&request(), TIMEOUT).unwrap();
    assert_eq!(second, first);
}

#[test]
fn summaries_are_refused_when_not_kept_open() {
    let (run, mut events) = run_then(None, |_host| {});
    wait_for_end(&mut events);
    match run.command_summaries(&request(), TIMEOUT) {
        Err(SummaryError::HostFailed { reason }) => {
            assert!(reason.contains("not kept open"), "{reason}");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn idle_host_closes_after_the_idle_time() {
    let (run, mut events) = run_then(Some(Duration::from_millis(150)), hold_open);
    wait_for_end(&mut events);
    thread::sleep(Duration::from_millis(1000));
    assert!(matches!(
        run.command_summaries(&request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn stop_after_end_closes_the_kept_host() {
    let (run, mut events) = run_then(Some(Duration::from_secs(30)), hold_open);
    wait_for_end(&mut events);
    run.stop().unwrap();
    assert!(matches!(
        run.command_summaries(&request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn silent_host_times_out_and_is_not_asked_again() {
    let (run, mut events) = run_then(Some(Duration::from_secs(30)), |mut host| {
        // Read the request and never answer; the host end stays open until the client gives up.
        let _ = read_client_frame(&mut host);
        let mut byte = [0_u8; 1];
        let _ = host.read(&mut byte);
    });
    wait_for_end(&mut events);
    assert!(matches!(
        run.command_summaries(&request(), Duration::from_millis(300)),
        Err(SummaryError::TimedOut { .. })
    ));
    assert!(matches!(
        run.command_summaries(&request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn unsolicited_end_after_run_end_closes_quietly() {
    let (run, mut events) = run_then(Some(Duration::from_secs(30)), |mut host| {
        write_host_frame(&mut host, &end(EndStatus::Completed)).unwrap();
        let mut byte = [0_u8; 1];
        let _ = host.read(&mut byte);
    });
    let ended = wait_for_end(&mut events);
    assert_eq!(ended.status, EndStatus::Completed);
    thread::sleep(Duration::from_millis(300));
    // No second run event: the stream ends with the first Ended.
    assert!(!matches!(block_on(events.next()), Some(RunEvent::Ended(_))));
    assert!(matches!(
        run.command_summaries(&request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn socket_closed_under_a_request_fails_at_once() {
    // The host reads the request (so it was already installed as the waiting request), then
    // drops the socket without answering. The request must fail now, not at its timeout.
    let (run, mut events) = run_then(Some(Duration::from_secs(30)), |mut host| {
        let _ = read_client_frame(&mut host);
    });
    wait_for_end(&mut events);
    let started = Instant::now();
    let result = run.command_summaries(&request(), Duration::from_secs(10));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "request waited {:?}",
        started.elapsed()
    );
    match result {
        Err(SummaryError::HostFailed { reason }) => {
            assert!(reason.contains("closed"), "{reason}");
        }
        other => panic!("expected a closed-connection failure, got {other:?}"),
    }
}

#[test]
fn bad_answer_mid_request_closes_the_host() {
    // The host's summary-end announces 5 commands but only 2 parts arrive. The client must
    // fail the request and close the host, so the leftover frames are never read as an answer
    // to the next request.
    let (run, mut events) = run_then(Some(Duration::from_secs(30)), |mut host| {
        let _ = read_client_frame(&mut host);
        let _ = write_host_frame(&mut host, &summary_part(0, "NoOp"));
        let _ = write_host_frame(&mut host, &summary_part(1, "Cartesian State"));
        let _ = write_host_frame(
            &mut host,
            &HostFrame::Summary(SummaryFrame::SummaryEnd(SummaryEndFrame {
                commands: 5,
                commands_truncated: false,
            })),
        );
        let _ = write_host_frame(&mut host, &end(EndStatus::Completed));
        hold_open(host);
    });
    wait_for_end(&mut events);
    assert!(matches!(
        run.command_summaries(&request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
    match run.command_summaries(&request(), TIMEOUT) {
        Err(SummaryError::HostFailed { reason }) => {
            assert!(reason.contains("not kept open"), "{reason}");
        }
        other => panic!("expected the host to be closed, got {other:?}"),
    }
}

#[test]
fn request_in_flight_longer_than_the_idle_time_is_answered() {
    // The idle time is 100 ms and the answer takes 400 ms. The watcher must see the request
    // in flight and keep the socket open.
    let (run, mut events) = run_then(Some(Duration::from_millis(100)), |mut host| {
        let _ = read_client_frame(&mut host);
        thread::sleep(Duration::from_millis(400));
        answer_summary(&mut host);
        hold_open(host);
    });
    wait_for_end(&mut events);
    let answer = run
        .command_summaries(&request(), Duration::from_secs(10))
        .unwrap();
    assert_eq!(answer.commands.len(), 2);
}
