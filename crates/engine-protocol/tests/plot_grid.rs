use std::io::Cursor;

use engine_protocol::{HostFrame, PlotKind, PlotPointsFrame, decode_frame};

fn raw_frame(frame_type: u8, payload: &[u8]) -> Vec<u8> {
    let length = u32::try_from(1 + payload.len()).unwrap();
    let mut out = Vec::with_capacity(4 + 1 + payload.len());
    out.extend_from_slice(&length.to_le_bytes());
    out.push(frame_type);
    out.extend_from_slice(payload);
    out
}

fn decode_one(frame_type: u8, payload: &str) -> HostFrame {
    let bytes = raw_frame(frame_type, payload.as_bytes());
    decode_frame(&mut Cursor::new(bytes))
        .expect("frame decodes")
        .expect("one frame")
}

#[test]
fn decode_ground_track_open_and_end_frames() {
    let open = decode_one(
        engine_protocol::FRAME_TYPE_PLOT_OPEN,
        r#"{"name":"GroundTrack1","kind":"ground-track","satellites":2}"#,
    );
    let HostFrame::PlotOpen(open) = open else {
        panic!("expected plot-open");
    };
    assert_eq!(open.kind, PlotKind::GroundTrack);
    assert_eq!(open.satellites, 2);
    assert_eq!((open.max_rows, open.max_cols), (0, 0));
    assert!(open.objects.is_empty());

    let end = decode_one(
        engine_protocol::FRAME_TYPE_PLOT_END,
        r#"{"name":"GroundTrack1","kind":"ground-track","dropped_points":3,"dropped_satellites":5}"#,
    );
    let HostFrame::PlotEnd(end) = end else {
        panic!("expected plot-end");
    };
    assert_eq!(end.kind, PlotKind::GroundTrack);
    assert_eq!(end.dropped_points, 3);
    assert_eq!(end.dropped_satellites, 5);
    assert_eq!(end.dropped_cells, 0);
}

#[test]
fn decode_ground_track_points_keeps_null_as_nan_and_over_limit_counts() {
    let payload = r#"{"name":"GroundTrack1","kind":"ground-track","points":[{"epoch":null,"satellites":[{"object_index":0,"longitude_deg":-75.2,"latitude_deg":null},{"object_index":1,"longitude_deg":null,"latitude_deg":-3.5}],"satellites_truncated":true}]}"#;
    let HostFrame::PlotPoints(PlotPointsFrame::GroundTrack { name, points }) =
        decode_one(engine_protocol::FRAME_TYPE_PLOT_POINTS, payload)
    else {
        panic!("expected ground-track plot-points");
    };
    assert_eq!(name, "GroundTrack1");
    assert!(points[0].epoch.is_nan());
    assert_eq!(points[0].satellites[0].longitude_deg, -75.2);
    assert!(points[0].satellites[0].latitude_deg.is_nan());
    assert!(points[0].satellites[1].longitude_deg.is_nan());
    assert_eq!(points[0].satellites[1].latitude_deg, -3.5);
    assert!(points[0].satellites_truncated);

    // A point over the host cap decodes in full. The app store applies the cap.
    let satellites: Vec<String> = (0..300)
        .map(|index| {
            format!(r#"{{"object_index":{index},"longitude_deg":1.0,"latitude_deg":2.0}}"#)
        })
        .collect();
    let payload = format!(
        r#"{{"name":"GroundTrack1","kind":"ground-track","points":[{{"epoch":1.0,"satellites":[{}],"satellites_truncated":false}}]}}"#,
        satellites.join(",")
    );
    let HostFrame::PlotPoints(PlotPointsFrame::GroundTrack { points, .. }) =
        decode_one(engine_protocol::FRAME_TYPE_PLOT_POINTS, &payload)
    else {
        panic!("expected ground-track plot-points");
    };
    assert_eq!(points[0].satellites.len(), 300);
}

#[test]
fn decode_data_display_open_and_snapshot_with_nulls() {
    let open = decode_one(
        engine_protocol::FRAME_TYPE_PLOT_OPEN,
        r#"{"name":"DDD1","kind":"data-display","max_rows":3,"max_cols":2}"#,
    );
    let HostFrame::PlotOpen(open) = open else {
        panic!("expected plot-open");
    };
    assert_eq!(open.kind, PlotKind::DataDisplay);
    assert_eq!((open.max_rows, open.max_cols), (3, 2));

    let payload = r#"{"name":"DDD1","kind":"data-display","points":[{"cells":[{"row":0,"col":0,"label":"Sat.SMA","value":"7000.0","reading":7000.0,"warn_limits":[null,null],"crit_limits":[6000.0,null],"text_color":[0,0,0],"background_color":[255,255,255]},{"row":0,"col":1,"label":"Sat.Status","value":"Bad","reading":null,"warn_limits":[1.0,2.0],"crit_limits":[null,null],"text_color":[300,0,0],"background_color":[255,255,255]}],"cells_truncated":true,"text_truncated":false}]}"#;
    let HostFrame::PlotPoints(PlotPointsFrame::DataDisplay { name, points }) =
        decode_one(engine_protocol::FRAME_TYPE_PLOT_POINTS, payload)
    else {
        panic!("expected data-display plot-points");
    };
    assert_eq!(name, "DDD1");
    let cells = &points[0].cells;
    assert_eq!(cells[0].reading, 7000.0);
    assert!(cells[0].warn_limits[0].is_nan());
    assert_eq!(cells[0].crit_limits[0], 6000.0);
    assert!(cells[0].crit_limits[1].is_nan());
    assert!(cells[1].reading.is_nan());
    assert_eq!(cells[1].warn_limits, [1.0, 2.0]);
    // A channel above 255 is cut to 255 rather than ending the run.
    assert_eq!(cells[1].text_color, [255, 0, 0]);
    assert!(points[0].cells_truncated);
}

#[test]
fn decode_data_display_snapshot_over_cell_count_keeps_every_cell() {
    let cells: Vec<String> = (0..1100)
        .map(|index| format!(r#"{{"row":0,"col":{index},"label":"L","value":"1","reading":1.0,"warn_limits":[null,null],"crit_limits":[null,null],"text_color":[0,0,0],"background_color":[0,0,0]}}"#))
        .collect();
    let payload = format!(
        r#"{{"name":"DDD1","kind":"data-display","points":[{{"cells":[{}],"cells_truncated":false,"text_truncated":false}}]}}"#,
        cells.join(",")
    );
    let HostFrame::PlotPoints(PlotPointsFrame::DataDisplay { points, .. }) =
        decode_one(engine_protocol::FRAME_TYPE_PLOT_POINTS, &payload)
    else {
        panic!("expected data-display plot-points");
    };
    assert_eq!(points[0].cells.len(), 1100);
}

#[test]
fn decode_data_display_end_frame() {
    let payload = r#"{"name":"DDD1","kind":"data-display","dropped_points":0,"dropped_cells":7}"#;
    let HostFrame::PlotEnd(end) = decode_one(engine_protocol::FRAME_TYPE_PLOT_END, payload) else {
        panic!("expected plot-end");
    };
    assert_eq!(end.kind, PlotKind::DataDisplay);
    assert_eq!(end.dropped_points, 0);
    assert_eq!(end.dropped_cells, 7);
    assert_eq!(end.dropped_satellites, 0);
}

#[test]
fn decode_plot_open_without_central_body() {
    // Older hosts and non-orbit kinds send no central_body.
    let open = decode_one(
        engine_protocol::FRAME_TYPE_PLOT_OPEN,
        r#"{"name":"Orbit","kind":"orbit-view","curves":[],"objects":["Sat"],"x_axis":"","y_axis":""}"#,
    );
    let HostFrame::PlotOpen(open) = open else {
        panic!("expected plot-open");
    };
    assert_eq!(open.central_body, None);
}

#[test]
fn decode_plot_open_without_view_block() {
    // Older hosts, and plot kinds other than orbit views, send no view block.
    let open = decode_one(
        engine_protocol::FRAME_TYPE_PLOT_OPEN,
        r#"{"name":"Orbit","kind":"orbit-view","curves":[],"objects":["Sat"],"x_axis":"","y_axis":""}"#,
    );
    let HostFrame::PlotOpen(open) = open else {
        panic!("expected plot-open");
    };
    assert_eq!(open.view, None);
}

#[test]
fn decode_plot_open_with_view_block() {
    // A block with only some switches still reads: the missing ones are off.
    let open = decode_one(
        engine_protocol::FRAME_TYPE_PLOT_OPEN,
        r#"{"name":"Orbit","kind":"orbit-view","curves":[],"objects":["Sat"],"x_axis":"","y_axis":"","view":{"axes":true,"grid":true,"camera":{"eye":[1.0,2.0,3.0],"target":[0.0,0.0,0.0],"up":[0.0,0.0,1.0]}}}"#,
    );
    let HostFrame::PlotOpen(open) = open else {
        panic!("expected plot-open");
    };
    let view = open.view.expect("view block");
    assert!(view.axes && view.grid);
    assert!(!view.xy_plane && !view.ecliptic_plane && !view.sun_line && !view.use_initial_view);
    let camera = view.camera.expect("camera");
    assert_eq!(camera.eye, [1.0, 2.0, 3.0]);
    assert_eq!(camera.target, [0.0, 0.0, 0.0]);
}

#[test]
fn decode_plot_open_with_central_body() {
    let open = decode_one(
        engine_protocol::FRAME_TYPE_PLOT_OPEN,
        r#"{"name":"Orbit","kind":"orbit-view","curves":[],"objects":["Sat"],"x_axis":"","y_axis":"","central_body":"Sun"}"#,
    );
    let HostFrame::PlotOpen(open) = open else {
        panic!("expected plot-open");
    };
    assert_eq!(open.central_body.as_deref(), Some("Sun"));
}
