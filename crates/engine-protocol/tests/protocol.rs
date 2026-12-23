use std::io::Cursor;

use engine_protocol::{
    ControlAction, EndFrame, EndStatus, FRAME_TYPE_CONTROL, FRAME_TYPE_END, FRAME_TYPE_LOG,
    FRAME_TYPE_READY, HostFrame, LoadErrorFrame, LogFrame, MAX_FRAME_LEN, OrbitPoint, PlotEndFrame,
    PlotKind, PlotOpenFrame, PlotPointsFrame, ProtocolError, ReadyFrame, RunState, RunStateFrame,
    SolverProgressFrame, SolverProgressGoal, SolverProgressObjective, SolverProgressState,
    SolverProgressVariable, SolverResultFrame, SolverSource, SolverStatus, XyPoint, decode_frame,
    encode_action, encode_host_frame, read_action, write_action, write_host_frame,
};

fn raw_frame(frame_type: u8, payload: &[u8]) -> Vec<u8> {
    let length = u32::try_from(1 + payload.len()).unwrap();
    let mut out = Vec::with_capacity(4 + 1 + payload.len());
    out.extend_from_slice(&length.to_le_bytes());
    out.push(frame_type);
    out.extend_from_slice(payload);
    out
}

#[test]
fn encode_control_actions_match_protocol_json() {
    let cases = [
        (ControlAction::Run, r#"{"action":"run"}"#),
        (ControlAction::Pause, r#"{"action":"pause"}"#),
        (ControlAction::Resume, r#"{"action":"resume"}"#),
        (ControlAction::Stop, r#"{"action":"stop"}"#),
    ];

    for (action, expected_json) in cases {
        let bytes = encode_action(action).unwrap();
        let expected_len = u32::try_from(1 + expected_json.len()).unwrap();
        assert_eq!(&bytes[..4], &expected_len.to_le_bytes());
        assert_eq!(bytes[4], FRAME_TYPE_CONTROL);
        assert_eq!(&bytes[5..], expected_json.as_bytes());

        let mut cursor = Cursor::new(bytes);
        assert_eq!(read_action(&mut cursor).unwrap(), Some(action));
        assert_eq!(read_action(&mut cursor).unwrap(), None);
    }
}

#[test]
fn write_action_streams_multiple_actions() {
    let mut buf = Vec::new();
    write_action(&mut buf, ControlAction::Run).unwrap();
    write_action(&mut buf, ControlAction::Pause).unwrap();
    write_action(&mut buf, ControlAction::Resume).unwrap();
    write_action(&mut buf, ControlAction::Stop).unwrap();

    let mut cursor = Cursor::new(buf);
    assert_eq!(read_action(&mut cursor).unwrap(), Some(ControlAction::Run));
    assert_eq!(
        read_action(&mut cursor).unwrap(),
        Some(ControlAction::Pause)
    );
    assert_eq!(
        read_action(&mut cursor).unwrap(),
        Some(ControlAction::Resume)
    );
    assert_eq!(read_action(&mut cursor).unwrap(), Some(ControlAction::Stop));
    assert_eq!(read_action(&mut cursor).unwrap(), None);
}

fn sample_core_frames() -> Vec<HostFrame> {
    let mut frames = vec![
        HostFrame::Ready(ReadyFrame {
            version: "R2026a".to_owned(),
        }),
        HostFrame::Log(LogFrame {
            text: "Starting mission\n".to_owned(),
        }),
        HostFrame::LoadError(LoadErrorFrame {
            message: "Missing include".to_owned(),
            lines: vec![12, 18],
        }),
        HostFrame::RunState(RunStateFrame {
            state: RunState::Loading,
        }),
        HostFrame::RunState(RunStateFrame {
            state: RunState::Running,
        }),
        HostFrame::RunState(RunStateFrame {
            state: RunState::Paused,
        }),
        HostFrame::SolverResult(SolverResultFrame {
            name: "DC1".to_owned(),
            status: SolverStatus::Converged,
            source: SolverSource::EngineStatus,
        }),
        HostFrame::SolverResult(SolverResultFrame {
            name: "DC2".to_owned(),
            status: SolverStatus::NotConverged,
            source: SolverSource::MessageHistory,
        }),
        HostFrame::SolverResult(SolverResultFrame {
            name: "DC3".to_owned(),
            status: SolverStatus::Converged,
            source: SolverSource::EngineObject,
        }),
    ];
    frames.push(HostFrame::SolverProgress(sample_progress_frame()));
    frames
}

fn sample_progress_frame() -> SolverProgressFrame {
    SolverProgressFrame {
        name: "DC".to_owned(),
        solver_type: "DifferentialCorrector".to_owned(),
        iteration: 1,
        state: SolverProgressState::CheckingRun,
        is_final: false,
        status: None,
        variables: vec![SolverProgressVariable {
            name: "TOI.Element1".to_owned(),
            value: 0.5,
        }],
        goals: vec![SolverProgressGoal {
            name: "Sat.Earth.RMAG".to_owned(),
            desired: 42165.0,
            achieved: 42164.9,
            condition: 0,
        }],
        objective: Some(SolverProgressObjective {
            name: "Cost".to_owned(),
            value: 1.25,
        }),
        variables_truncated: false,
        goals_truncated: false,
        names_truncated: false,
        frames_dropped: false,
    }
}

fn sample_plot_and_end_frames() -> Vec<HostFrame> {
    vec![
        HostFrame::PlotOpen(PlotOpenFrame {
            satellites: 0,
            max_rows: 0,
            max_cols: 0,
            central_body: None,
            view: None,
            name: "XYPlot1".to_owned(),
            kind: PlotKind::Xy,
            curves: vec!["Sat.Earth.Altitude".to_owned()],
            objects: vec![],
            x_axis: "Sat.A1ModJulian".to_owned(),
            y_axis: "Sat.Earth.Altitude".to_owned(),
        }),
        HostFrame::PlotPoints(PlotPointsFrame::Xy {
            name: "XYPlot1".to_owned(),
            points: vec![XyPoint {
                x: 21545.0,
                y: vec![100.0, 200.5],
            }],
        }),
        HostFrame::PlotPoints(PlotPointsFrame::OrbitView {
            name: "Orbit".to_owned(),
            points: vec![OrbitPoint {
                epoch: 21545.0,
                object: "Sat".to_owned(),
                position: [7000.0, 0.0, 0.0],
                velocity: [0.0, 7.5, 0.0],
                reference: Some(engine_protocol::OrbitReference {
                    sun: Some([1.0, 2.0, 3.0]),
                    ecliptic_normal: Some([0.0, 0.4, 0.9]),
                }),
            }],
        }),
        HostFrame::PlotEnd(PlotEndFrame {
            dropped_satellites: 0,
            dropped_cells: 0,
            name: "XYPlot1".to_owned(),
            kind: PlotKind::Xy,
            dropped_points: 3,
        }),
        HostFrame::End(EndFrame {
            status: EndStatus::Completed,
            engine_status: 1,
            plot_points_dropped: 0,
        }),
    ]
}

fn sample_host_frames() -> Vec<HostFrame> {
    let mut frames = sample_core_frames();
    frames.extend(sample_plot_and_end_frames());
    frames
}

#[test]
fn round_trip_every_host_frame() {
    let frames = sample_host_frames();
    let mut stream = Vec::new();
    for frame in &frames {
        write_host_frame(&mut stream, frame).unwrap();
    }

    let mut cursor = Cursor::new(stream);
    for expected in frames {
        let decoded = decode_frame(&mut cursor).unwrap();
        assert_eq!(decoded, Some(expected));
    }
    assert_eq!(decode_frame(&mut cursor).unwrap(), None);
}

#[test]
fn round_trip_plot_open_view_block() {
    let view = engine_protocol::ViewOptions {
        axes: true,
        sun_line: true,
        use_initial_view: true,
        camera: Some(engine_protocol::ViewCamera {
            eye: [1.0, 2.0, 3.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
        }),
        ..engine_protocol::ViewOptions::default()
    };
    let open = HostFrame::PlotOpen(PlotOpenFrame {
        name: "Orbit".to_owned(),
        kind: PlotKind::OrbitView,
        curves: vec![],
        objects: vec!["Sat".to_owned()],
        x_axis: String::new(),
        y_axis: String::new(),
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        central_body: Some("Earth".to_owned()),
        view: Some(view),
    });
    let mut stream = Vec::new();
    write_host_frame(&mut stream, &open).unwrap();

    let decoded = decode_frame(&mut Cursor::new(stream)).unwrap();
    assert_eq!(decoded, Some(open));
}

#[test]
fn round_trip_plot_open_central_body() {
    let open = HostFrame::PlotOpen(PlotOpenFrame {
        name: "Orbit".to_owned(),
        kind: PlotKind::OrbitView,
        curves: vec![],
        objects: vec!["Sat".to_owned()],
        x_axis: String::new(),
        y_axis: String::new(),
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        central_body: Some("Moon".to_owned()),
        view: None,
    });
    let mut stream = Vec::new();
    write_host_frame(&mut stream, &open).unwrap();

    let decoded = decode_frame(&mut Cursor::new(stream)).unwrap();
    assert_eq!(decoded, Some(open));
}

fn assert_decodes(frame_type: u8, payload: &str, expected: HostFrame) {
    let bytes = raw_frame(frame_type, payload.as_bytes());
    let decoded = decode_frame(&mut Cursor::new(bytes)).unwrap();
    assert_eq!(decoded, Some(expected));
}

#[test]
fn decode_exact_protocol_examples() {
    assert_decodes(
        1,
        r#"{"version":"R2026a"}"#,
        HostFrame::Ready(ReadyFrame {
            version: "R2026a".to_owned(),
        }),
    );
    assert_decodes(
        3,
        r#"{"message":"bad line","lines":[12]}"#,
        HostFrame::LoadError(LoadErrorFrame {
            message: "bad line".to_owned(),
            lines: vec![12],
        }),
    );
    assert_decodes(
        4,
        r#"{"state":"paused"}"#,
        HostFrame::RunState(RunStateFrame {
            state: RunState::Paused,
        }),
    );
    assert_decodes(
        9,
        r#"{"name":"Orbit","kind":"orbit-view","dropped_points":2}"#,
        HostFrame::PlotEnd(PlotEndFrame {
            dropped_satellites: 0,
            dropped_cells: 0,
            name: "Orbit".to_owned(),
            kind: PlotKind::OrbitView,
            dropped_points: 2,
        }),
    );
}

#[test]
fn decode_exact_end_status_examples() {
    assert_decodes(
        6,
        r#"{"status":"load-error","engine_status":0,"plot_points_dropped":4}"#,
        HostFrame::End(EndFrame {
            status: EndStatus::LoadError,
            engine_status: 0,
            plot_points_dropped: 4,
        }),
    );
    assert_decodes(
        6,
        r#"{"status":"run-error","engine_status":-1,"plot_points_dropped":0}"#,
        HostFrame::End(EndFrame {
            status: EndStatus::RunError,
            engine_status: -1,
            plot_points_dropped: 0,
        }),
    );
    assert_decodes(
        6,
        r#"{"status":"stopped","engine_status":0,"plot_points_dropped":9}"#,
        HostFrame::End(EndFrame {
            status: EndStatus::Stopped,
            engine_status: 0,
            plot_points_dropped: 9,
        }),
    );
}

#[test]
fn decode_zero_length_returns_typed_error() {
    let mut cursor = Cursor::new(0u32.to_le_bytes());
    let err = decode_frame(&mut cursor).unwrap_err();
    assert!(matches!(err, ProtocolError::ZeroLength));
}

#[test]
fn decode_over_max_length_fails_before_reading_payload() {
    let too_large = u32::try_from(MAX_FRAME_LEN + 1).unwrap();
    // Only the 4-byte header is present; if decode attempted to read or
    // allocate the full payload, this test would fail with UnexpectedEof.
    let mut cursor = Cursor::new(too_large.to_le_bytes());
    let err = decode_frame(&mut cursor).unwrap_err();
    assert!(matches!(err, ProtocolError::FrameTooLarge { length } if length == too_large));
}

#[test]
fn decode_unknown_type_returns_typed_error() {
    let bytes = raw_frame(99, br#"{"x":1}"#);
    let err = decode_frame(&mut Cursor::new(bytes)).unwrap_err();
    assert!(matches!(
        err,
        ProtocolError::UnknownFrameType { frame_type: 99 }
    ));

    // Control frames are app-to-host only and must be rejected by decode_frame.
    let control_bytes = raw_frame(FRAME_TYPE_CONTROL, br#"{"action":"run"}"#);
    let err = decode_frame(&mut Cursor::new(control_bytes)).unwrap_err();
    assert!(matches!(
        err,
        ProtocolError::UnknownFrameType { frame_type: 16 }
    ));
}

#[test]
fn decode_bad_json_returns_typed_error() {
    let bytes = raw_frame(FRAME_TYPE_LOG, b"{not json");
    let err = decode_frame(&mut Cursor::new(bytes)).unwrap_err();
    assert!(matches!(
        err,
        ProtocolError::BadJson {
            frame_type: FRAME_TYPE_LOG,
            ..
        }
    ));

    // Length 1 means an empty JSON payload.
    let empty_payload = raw_frame(FRAME_TYPE_READY, b"");
    let err = decode_frame(&mut Cursor::new(empty_payload)).unwrap_err();
    assert!(matches!(
        err,
        ProtocolError::BadJson {
            frame_type: FRAME_TYPE_READY,
            ..
        }
    ));
}

#[test]
fn decode_eof_inside_frame_returns_unexpected_eof() {
    // Truncated length header (2 of 4 bytes).
    let mut cursor = Cursor::new(vec![10u8, 0]);
    assert!(matches!(
        decode_frame(&mut cursor).unwrap_err(),
        ProtocolError::UnexpectedEof
    ));

    // Header present, missing type byte.
    let mut cursor = Cursor::new(5u32.to_le_bytes());
    assert!(matches!(
        decode_frame(&mut cursor).unwrap_err(),
        ProtocolError::UnexpectedEof
    ));

    // Header and type present, payload truncated.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&10u32.to_le_bytes());
    bytes.push(FRAME_TYPE_END);
    bytes.extend_from_slice(b"{\"s");
    let mut cursor = Cursor::new(bytes);
    assert!(matches!(
        decode_frame(&mut cursor).unwrap_err(),
        ProtocolError::UnexpectedEof
    ));
}

#[test]
fn decode_eof_between_frames_returns_none() {
    let mut cursor = Cursor::new(Vec::<u8>::new());
    assert_eq!(decode_frame(&mut cursor).unwrap(), None);

    let frame = encode_host_frame(&HostFrame::Ready(ReadyFrame {
        version: "R2026a".to_owned(),
    }))
    .unwrap();
    let mut cursor = Cursor::new(frame);
    assert!(decode_frame(&mut cursor).unwrap().is_some());
    assert_eq!(decode_frame(&mut cursor).unwrap(), None);
}

#[test]
fn decode_null_xy_plot_numbers_as_nan() {
    let payload = r#"{"name":"XYPlot1","kind":"xy","points":[{"x":21545.0,"y":[null,100.5,null]},{"x":null,"y":[null]}]}"#;
    let bytes = raw_frame(8, payload.as_bytes());
    let decoded = decode_frame(&mut Cursor::new(bytes)).unwrap();

    let Some(HostFrame::PlotPoints(PlotPointsFrame::Xy { name, points })) = decoded else {
        panic!("expected XY plot-points frame");
    };
    assert_eq!(name, "XYPlot1");
    assert_eq!(points.len(), 2);
    assert_eq!(points[0].x, 21545.0);
    assert!(points[0].y[0].is_nan());
    assert_eq!(points[0].y[1], 100.5);
    assert!(points[0].y[2].is_nan());
    assert!(points[1].x.is_nan());
    assert!(points[1].y[0].is_nan());
}

#[test]
fn decode_null_orbit_plot_numbers_as_nan() {
    let payload = r#"{"name":"Orbit","kind":"orbit-view","points":[{"epoch":null,"object":"Sat","position":[7000.0,null,0.0],"velocity":[null,7.5,null]}]}"#;
    let bytes = raw_frame(8, payload.as_bytes());
    let decoded = decode_frame(&mut Cursor::new(bytes)).unwrap();

    let Some(HostFrame::PlotPoints(PlotPointsFrame::OrbitView { name, points })) = decoded else {
        panic!("expected OrbitView plot-points frame");
    };
    assert_eq!(name, "Orbit");
    assert_eq!(points.len(), 1);
    assert!(points[0].epoch.is_nan());
    assert_eq!(points[0].position[0], 7000.0);
    assert!(points[0].position[1].is_nan());
    assert_eq!(points[0].position[2], 0.0);
    assert!(points[0].velocity[0].is_nan());
    assert_eq!(points[0].velocity[1], 7.5);
    assert!(points[0].velocity[2].is_nan());
    assert_eq!(points[0].reference, None);
}

#[test]
fn encode_non_finite_plot_numbers_as_null_and_reject_strings() {
    let frame = HostFrame::PlotPoints(PlotPointsFrame::Xy {
        name: "XYPlot1".to_owned(),
        points: vec![XyPoint {
            x: f64::INFINITY,
            y: vec![f64::NAN, 42.0],
        }],
    });
    let bytes = encode_host_frame(&frame).unwrap();
    let json = std::str::from_utf8(&bytes[5..]).unwrap();
    assert!(json.contains(r#""x":null"#));
    assert!(json.contains(r#""y":[null,42.0]"#));

    let bad = raw_frame(
        8,
        br#"{"name":"XYPlot1","kind":"xy","points":[{"x":"oops","y":[1.0]}]}"#,
    );
    let err = decode_frame(&mut Cursor::new(bad)).unwrap_err();
    assert!(matches!(err, ProtocolError::BadJson { frame_type: 8, .. }));
}
