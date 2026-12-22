use std::io::Read;
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::{Duration, Instant};

use engine_protocol::{
    CommandSummaryFrame, CommandSummaryRequest, EndFrame, EndStatus, HostFrame, LogFrame,
    SummaryEndFrame, SummaryErrorFrame, SummaryFrame, write_host_frame,
};

use crate::summary::{MAX_COMMAND_TEXT, SummaryError, request_command_summaries};

const TIMEOUT: Duration = Duration::from_secs(5);

fn request() -> CommandSummaryRequest {
    CommandSummaryRequest {
        coordinate_system: "EarthMJ2000Eq".to_owned(),
        command: None,
    }
}

fn single(index: usize) -> CommandSummaryRequest {
    CommandSummaryRequest {
        coordinate_system: "EarthMJ2000Eq".to_owned(),
        command: Some(index),
    }
}

fn command(index: usize, command_type: &str, text: &str) -> HostFrame {
    HostFrame::Summary(SummaryFrame::Command(CommandSummaryFrame {
        index,
        command_type: command_type.to_owned(),
        summary: text.to_owned(),
        summary_truncated: false,
    }))
}

fn summary_end(commands: usize) -> HostFrame {
    HostFrame::Summary(SummaryFrame::SummaryEnd(SummaryEndFrame {
        commands,
        commands_truncated: false,
    }))
}

fn end(status: EndStatus) -> HostFrame {
    HostFrame::End(EndFrame {
        status,
        engine_status: 1,
        plot_points_dropped: 0,
    })
}

/// Runs a fake host that reads the request, writes `parts`, then closes its end.
fn answer_with(parts: Vec<HostFrame>) -> UnixStream {
    let (client, mut host) = UnixStream::pair().unwrap();
    thread::spawn(move || {
        read_request(&mut host);
        for part in &parts {
            write_host_frame(&mut host, part).unwrap();
        }
        wait_for_client_close(&mut host);
    });
    client
}

/// Keeps the host end open until the client drops its end, so the client never sees a closed peer mid-setup.
fn wait_for_client_close(host: &mut UnixStream) {
    let mut byte = [0_u8; 1];
    let _ = host.read(&mut byte);
}

fn read_request(host: &mut UnixStream) -> Vec<u8> {
    let mut header = [0_u8; 4];
    host.read_exact(&mut header).unwrap();
    let mut body = vec![0_u8; u32::from_le_bytes(header) as usize];
    host.read_exact(&mut body).unwrap();
    body
}

#[test]
fn request_frame_is_a_control_frame_with_the_summary_payload() {
    let (mut client, mut host) = UnixStream::pair().unwrap();
    let host_side = thread::spawn(move || {
        let body = read_request(&mut host);
        write_host_frame(&mut host, &summary_end(0)).unwrap();
        write_host_frame(&mut host, &end(EndStatus::Completed)).unwrap();
        wait_for_client_close(&mut host);
        body
    });
    let answer = request_command_summaries(&mut client, &request(), TIMEOUT).unwrap();
    assert_eq!(answer.command_count, 0);
    drop(client);
    let body = host_side.join().unwrap();
    assert_eq!(body[0], 16, "control frame type");
    assert_eq!(
        String::from_utf8(body[1..].to_vec()).unwrap(),
        "{\"action\":\"summary\",\"coordinate_system\":\"EarthMJ2000Eq\"}"
    );
}

#[test]
fn commands_come_back_in_order_with_their_text() {
    let mut stream = answer_with(vec![
        command(0, "NoOp", ""),
        command(1, "Propagate", "X = 1.0 km"),
        summary_end(2),
        end(EndStatus::Completed),
    ]);
    let answer = request_command_summaries(&mut stream, &request(), TIMEOUT).unwrap();
    assert_eq!(answer.command_count, 2);
    assert!(!answer.commands_truncated);
    assert_eq!(answer.commands.len(), 2);
    assert_eq!(answer.commands[1].command_type, "Propagate");
    assert_eq!(answer.commands[1].summary, "X = 1.0 km");
}

#[test]
fn single_command_answer_holds_the_requested_part() {
    let mut stream = answer_with(vec![
        command(1, "Propagate", "X = 1.0 km"),
        summary_end(2),
        end(EndStatus::Completed),
    ]);
    let answer = request_command_summaries(&mut stream, &single(1), TIMEOUT).unwrap();
    assert_eq!(answer.commands.len(), 1);
    assert_eq!(answer.commands[0].index, 1);
    assert_eq!(answer.command_count, 2);
}

#[test]
fn single_command_answer_for_another_index_is_a_failure() {
    let mut stream = answer_with(vec![
        command(0, "NoOp", ""),
        summary_end(2),
        end(EndStatus::Completed),
    ]);
    assert!(matches!(
        request_command_summaries(&mut stream, &single(1), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn list_with_fewer_parts_than_summary_end_is_a_failure() {
    let mut stream = answer_with(vec![
        command(0, "NoOp", ""),
        summary_end(3),
        end(EndStatus::Completed),
    ]);
    assert!(matches!(
        request_command_summaries(&mut stream, &request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn index_beyond_the_count_is_a_failure() {
    let mut stream = answer_with(vec![
        command(0, "NoOp", ""),
        command(5, "Propagate", ""),
        summary_end(2),
        end(EndStatus::Completed),
    ]);
    assert!(matches!(
        request_command_summaries(&mut stream, &request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn text_over_the_per_command_cap_is_a_failure() {
    let big = "x".repeat(MAX_COMMAND_TEXT + 1);
    let mut stream = answer_with(vec![
        command(0, "Propagate", &big),
        summary_end(1),
        end(EndStatus::Completed),
    ]);
    assert!(matches!(
        request_command_summaries(&mut stream, &request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn error_part_is_a_refusal() {
    let mut stream = answer_with(vec![HostFrame::Summary(SummaryFrame::Error(
        SummaryErrorFrame {
            message: "No finished run to summarize.".to_owned(),
        },
    ))]);
    match request_command_summaries(&mut stream, &request(), TIMEOUT) {
        Err(SummaryError::Refused { message }) => {
            assert_eq!(message, "No finished run to summarize.");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn unknown_coordinate_system_is_a_refusal_with_gmat_text() {
    let mut stream = answer_with(vec![HostFrame::Summary(SummaryFrame::Error(
        SummaryErrorFrame {
            message: "Unknown coordinate system: NoSuchSystem.".to_owned(),
        },
    ))]);
    let error = request_command_summaries(&mut stream, &request(), TIMEOUT).unwrap_err();
    assert!(error.to_string().contains("NoSuchSystem"), "{error}");
}

#[test]
fn end_before_summary_end_is_a_failure() {
    let mut stream = answer_with(vec![command(0, "NoOp", ""), end(EndStatus::Completed)]);
    assert!(matches!(
        request_command_summaries(&mut stream, &request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn failed_end_status_is_a_failure() {
    let mut stream = answer_with(vec![summary_end(0), end(EndStatus::RunError)]);
    assert!(matches!(
        request_command_summaries(&mut stream, &request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn part_after_summary_end_is_a_failure() {
    let mut stream = answer_with(vec![
        summary_end(0),
        command(0, "NoOp", ""),
        end(EndStatus::Completed),
    ]);
    assert!(matches!(
        request_command_summaries(&mut stream, &request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn out_of_order_indexes_are_a_failure() {
    let mut stream = answer_with(vec![
        command(2, "Propagate", ""),
        command(1, "Maneuver", ""),
        summary_end(3),
        end(EndStatus::Completed),
    ]);
    assert!(matches!(
        request_command_summaries(&mut stream, &request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn other_frame_types_are_a_failure() {
    let mut stream = answer_with(vec![HostFrame::Log(LogFrame {
        text: "stray".to_owned(),
    })]);
    assert!(matches!(
        request_command_summaries(&mut stream, &request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn closed_socket_before_end_is_a_failure() {
    let (mut stream, mut host) = UnixStream::pair().unwrap();
    thread::spawn(move || {
        read_request(&mut host);
        write_host_frame(&mut host, &command(0, "NoOp", "")).unwrap();
        // Dropping the host end here closes the socket before any end part.
    });
    assert!(matches!(
        request_command_summaries(&mut stream, &request(), TIMEOUT),
        Err(SummaryError::HostFailed { .. })
    ));
}

#[test]
fn silent_host_hits_the_deadline() {
    let (mut client, mut host) = UnixStream::pair().unwrap();
    // The host reads the request and then says nothing; it stays open until the test ends.
    let silent = thread::spawn(move || {
        read_request(&mut host);
        thread::sleep(Duration::from_secs(3));
    });
    let started = Instant::now();
    let limit = Duration::from_millis(300);
    let result = request_command_summaries(&mut client, &request(), limit);
    assert!(
        matches!(result, Err(SummaryError::TimedOut { .. })),
        "{result:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    drop(client);
    silent.join().unwrap();
}
