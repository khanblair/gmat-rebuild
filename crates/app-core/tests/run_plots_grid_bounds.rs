//! Bounds for the ground track and data display kinds: each frame is cut to the caps,
//! and what is cut is counted in the plot summary.

#[allow(dead_code)]
mod plot_support;

use app_core::run_plots::PlotSample;
use engine_client::RunEvent;
use engine_protocol::{
    DisplayCell, DisplaySnapshot, GroundSatellite, GroundTrackPoint, PlotKind, PlotOpenFrame,
    PlotPointsFrame,
};
use plot_support::{
    FakeLauncher, TestEnv, end_run, find_plot, send_event, session, start_run, wait_for_last_point,
    wait_until_ended,
};

fn open(name: &str, kind: PlotKind, shape: (u64, u64, u64)) -> RunEvent {
    let (satellites, max_rows, max_cols) = shape;
    RunEvent::PlotOpen(PlotOpenFrame {
        satellites,
        max_rows,
        max_cols,
        central_body: None,
        view: None,
        name: name.to_string(),
        kind,
        curves: Vec::new(),
        objects: Vec::new(),
        x_axis: String::new(),
        y_axis: String::new(),
    })
}

fn ground_frame(name: &str, points: usize, satellites: usize) -> RunEvent {
    let points = (1..=points)
        .map(|epoch| GroundTrackPoint {
            epoch: epoch as f64,
            satellites: (0..satellites)
                .map(|index| GroundSatellite {
                    object_index: index as u64,
                    longitude_deg: 1.0,
                    latitude_deg: 2.0,
                })
                .collect(),
            satellites_truncated: false,
        })
        .collect();
    RunEvent::PlotPoints(PlotPointsFrame::GroundTrack {
        name: name.to_string(),
        points,
    })
}

fn display_cell(row: u64, col: u64, label: &str) -> DisplayCell {
    DisplayCell {
        row,
        col,
        label: label.to_string(),
        value: "1".to_string(),
        reading: 1.0,
        warn_limits: [f64::NAN, f64::NAN],
        crit_limits: [f64::NAN, f64::NAN],
        text_color: [0, 0, 0],
        background_color: [255, 255, 255],
    }
}

fn display_frame(name: &str, cells: Vec<DisplayCell>) -> RunEvent {
    RunEvent::PlotPoints(PlotPointsFrame::DataDisplay {
        name: name.to_string(),
        points: vec![DisplaySnapshot {
            cells,
            cells_truncated: false,
            text_truncated: false,
        }],
    })
}

#[test]
fn ground_track_caps_satellites_and_points_per_frame() {
    let env = TestEnv::new("ground-bound");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(
        &launcher,
        0,
        open("Track", PlotKind::GroundTrack, (300, 0, 0)),
    );
    send_event(&launcher, 0, ground_frame("Track", 40, 300));
    let plot = wait_for_last_point(&session, &run_id, "Track", 32);

    assert_eq!(plot.satellites, 256);
    assert_eq!(plot.dropped, 8, "points past the 32 per frame cap");
    assert_eq!(plot.dropped_detail, 32 * 44, "satellites past the 256 cap");
    let read = session
        .run_plot_points(&run_id, plot.id, 0)
        .expect("read")
        .expect("plot");
    assert_eq!(read.points.len(), 32);
    let PlotSample::Ground(point) = &read.points[0].sample else {
        panic!("expected a ground track point");
    };
    assert_eq!(point.satellites.len(), 256);
    assert!(point.satellites_truncated);
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn ground_track_open_count_is_capped_at_the_satellite_limit() {
    let env = TestEnv::new("ground-open-bound");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(
        &launcher,
        0,
        open("Wide", PlotKind::GroundTrack, (u64::MAX, 0, 0)),
    );
    send_event(&launcher, 0, ground_frame("Wide", 1, 2));
    wait_for_last_point(&session, &run_id, "Wide", 1);

    assert_eq!(find_plot(&session, &run_id, "Wide").satellites, 256);
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn data_display_caps_table_size_cells_and_text() {
    let env = TestEnv::new("display-bound");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(
        &launcher,
        0,
        open("DDD1", PlotKind::DataDisplay, (0, 300, 70)),
    );
    // A label of 300 bytes is cut to 256. Then 1100 cells inside the table and one outside it.
    let mut cells = vec![display_cell(0, 0, &"a".repeat(300))];
    cells.extend((0..1100).map(|index| display_cell(index / 64, index % 64, "L")));
    cells.push(display_cell(0, 100, "outside"));
    send_event(&launcher, 0, display_frame("DDD1", cells));
    let plot = wait_for_last_point(&session, &run_id, "DDD1", 1);

    assert_eq!((plot.max_rows, plot.max_cols), (256, 64));
    assert_eq!(
        plot.dropped_detail,
        1102 - 1024,
        "cells past the cell cap or outside"
    );
    let read = session
        .run_plot_points(&run_id, plot.id, 0)
        .expect("read")
        .expect("plot");
    let PlotSample::Display(snapshot) = &read.points[0].sample else {
        panic!("expected a data display snapshot");
    };
    assert_eq!(snapshot.cells.len(), 1024);
    assert_eq!(snapshot.cells[0].label.len(), 256);
    assert!(snapshot.text_truncated);
    assert!(snapshot.cells_truncated);
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn data_display_keeps_only_the_newest_snapshot_of_a_frame() {
    let env = TestEnv::new("display-newest");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(&launcher, 0, open("DDD1", PlotKind::DataDisplay, (0, 2, 2)));
    let older = DisplaySnapshot {
        cells: vec![display_cell(0, 0, "old")],
        cells_truncated: false,
        text_truncated: false,
    };
    let newer = DisplaySnapshot {
        cells: vec![display_cell(0, 0, "new")],
        cells_truncated: false,
        text_truncated: false,
    };
    send_event(
        &launcher,
        0,
        RunEvent::PlotPoints(PlotPointsFrame::DataDisplay {
            name: "DDD1".to_string(),
            points: vec![older, newer],
        }),
    );
    let plot = wait_for_last_point(&session, &run_id, "DDD1", 1);

    assert_eq!(plot.dropped, 1, "the older snapshot of the frame");
    let read = session
        .run_plot_points(&run_id, plot.id, 0)
        .expect("read")
        .expect("plot");
    let PlotSample::Display(snapshot) = &read.points[0].sample else {
        panic!("expected a data display snapshot");
    };
    assert_eq!(snapshot.cells[0].label, "new");
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}
