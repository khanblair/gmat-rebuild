use std::io::Cursor;

use engine_protocol::{HostFrame, ProtocolError, SolverStatus, decode_frame};

fn raw_frame(frame_type: u8, payload: &[u8]) -> Vec<u8> {
    let length = u32::try_from(1 + payload.len()).unwrap();
    let mut out = Vec::with_capacity(4 + 1 + payload.len());
    out.extend_from_slice(&length.to_le_bytes());
    out.push(frame_type);
    out.extend_from_slice(payload);
    out
}

#[test]
fn solver_progress_decodes_special_numbers() {
    let payload = r#"{"name":"DC","type":"DifferentialCorrector","iteration":2,"state":"finished","final":true,"status":"not-converged","variables":[{"name":"x","value":"NaN"}],"goals":[{"name":"g","desired":"Infinity","achieved":"-Infinity","condition":1}],"objective":{"name":"cost","value":3.5},"variables_truncated":false,"goals_truncated":false,"names_truncated":false,"frames_dropped":false}"#;
    let decoded = decode_frame(&mut Cursor::new(raw_frame(14, payload.as_bytes()))).unwrap();
    let Some(HostFrame::SolverProgress(frame)) = decoded else {
        panic!("expected solver progress frame");
    };
    assert!(frame.variables[0].value.is_nan());
    assert!(frame.goals[0].desired.is_infinite());
    assert!(frame.goals[0].achieved.is_sign_negative());
    assert_eq!(frame.status, Some(SolverStatus::NotConverged));
}

#[test]
fn solver_progress_rejects_invalid_special_numbers_and_bounds() {
    let common = r#""name":"DC","type":"DifferentialCorrector","iteration":1,"state":"nominal","final":false,"variables":%s,"goals":[],"variables_truncated":false,"goals_truncated":false,"names_truncated":false,"frames_dropped":false"#;
    let bad = format!(
        "{{{}}}",
        common.replace("%s", r#"[{"name":"x","value":"oops"}]"#)
    );
    assert!(matches!(
        decode_frame(&mut Cursor::new(raw_frame(14, bad.as_bytes()))),
        Err(ProtocolError::BadJson { frame_type: 14, .. })
    ));

    let variables = (0..257)
        .map(|index| format!(r#"{{"name":"x{index}","value":1}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let too_many = format!("{{{}}}", common.replace("%s", &format!("[{variables}]")));
    assert!(matches!(
        decode_frame(&mut Cursor::new(raw_frame(14, too_many.as_bytes()))),
        Err(ProtocolError::BoundExceeded {
            frame_type: 14,
            field: "variables",
            ..
        })
    ));

    let long_name = "x".repeat(257);
    let too_long = format!(
        "{{{}}}",
        common.replace("%s", &format!(r#"[{{"name":"{long_name}","value":1}}]"#),)
    );
    let Some(HostFrame::SolverProgress(frame)) =
        decode_frame(&mut Cursor::new(raw_frame(14, too_long.as_bytes()))).unwrap()
    else {
        panic!("progress");
    };
    assert_eq!(frame.variables[0].name.len(), 256);
    assert!(frame.names_truncated);
    let multibyte = "é".repeat(129);
    let cut = format!(
        "{{{}}}",
        common.replace("%s", &format!(r#"[{{"name":"{multibyte}","value":1}}]"#))
    );
    let Some(HostFrame::SolverProgress(frame)) =
        decode_frame(&mut Cursor::new(raw_frame(14, cut.as_bytes()))).unwrap()
    else {
        panic!("progress");
    };
    assert_eq!(frame.variables[0].name.len(), 256);
    assert!(frame.names_truncated);
}

#[test]
fn solver_progress_bounds_a_name_with_invalid_utf8() {
    // 256 invalid bytes decode to 256 U+FFFD characters, 768 bytes in all. The
    // decoder must cut the name on a character boundary and not fail the frame.
    let mut payload = br#"{"name":"DC","type":"DifferentialCorrector","iteration":1,"state":"nominal","final":false,"variables":[{"name":""#.to_vec();
    payload.extend(std::iter::repeat_n(0xFF_u8, 256));
    payload.extend_from_slice(
        br#"","value":1}],"goals":[],"variables_truncated":false,"goals_truncated":false,"names_truncated":false,"frames_dropped":false}"#,
    );
    let Some(HostFrame::SolverProgress(frame)) =
        decode_frame(&mut Cursor::new(raw_frame(14, &payload))).unwrap()
    else {
        panic!("expected solver progress frame");
    };
    assert_eq!(frame.variables[0].name, "\u{FFFD}".repeat(85));
    assert!(frame.variables[0].name.len() <= 256);
    assert!(frame.names_truncated);
}
