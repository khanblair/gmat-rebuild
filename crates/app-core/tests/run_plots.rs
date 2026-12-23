//! Plot data kept per run, read through the action session, with a fake launcher (no engine).

#[allow(dead_code)]
mod plot_support;

use std::time::{Duration, Instant};

use app_core::actions::CallOutcome;
use app_core::run_plots::PlotSample;
use engine_client::RunEvent;
use engine_protocol::{OrbitPoint, PlotKind, PlotOpenFrame, PlotPointsFrame, XyPoint};
use plot_support::{
    FakeLauncher, TestEnv, end_run, numbers, open_xy, plot_end, send_event, session, start_run,
    try_plot, wait_for_last_point, wait_until_ended, xs, xy_points,
};

#[test]
fn plot_summary_keeps_the_reported_central_body() {
    let env = TestEnv::new("central-body");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(
        &launcher,
        0,
        RunEvent::PlotOpen(PlotOpenFrame {
            central_body: Some("Moon".to_string()),
            view: None,
            satellites: 0,
            max_rows: 0,
            max_cols: 0,
            name: "OrbitView1".to_string(),
            kind: PlotKind::OrbitView,
            curves: Vec::new(),
            objects: vec!["Sat".to_string()],
            x_axis: String::new(),
            y_axis: String::new(),
        }),
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    let plot = loop {
        if let Some(plot) = try_plot(&session, &run_id, "OrbitView1") {
            break plot;
        }
        assert!(Instant::now() < deadline, "OrbitView1 was not listed");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(plot.central_body.as_deref(), Some("Moon"));
}

#[test]
fn plot_summary_has_no_central_body_when_none_reported() {
    let env = TestEnv::new("no-central-body");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(&launcher, 0, open_xy("XYPlot1"));
    let deadline = Instant::now() + Duration::from_secs(60);
    let plot = loop {
        if let Some(plot) = try_plot(&session, &run_id, "XYPlot1") {
            break plot;
        }
        assert!(Instant::now() < deadline, "XYPlot1 was not listed");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(plot.central_body, None);
}

#[test]
fn points_come_back_in_arrival_order_with_numbers() {
    let env = TestEnv::new("order");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(&launcher, 0, open_xy("XYPlot1"));
    send_event(&launcher, 0, xy_points("XYPlot1", 1, 1, 2));
    send_event(&launcher, 0, xy_points("XYPlot1", 2, 2, 2));
    let plot = wait_for_last_point(&session, &run_id, "XYPlot1", 3);

    let read = session
        .run_plot_points(&run_id, plot.id, 0)
        .expect("read points")
        .expect("plot is held");
    assert_eq!(numbers(&read.points), [1, 2, 3]);
    assert_eq!(xs(&read.points), [1.0, 2.0, 3.0]);
    assert_eq!(read.plot.kind, PlotKind::Xy);
    assert_eq!(read.plot.curves, ["Sat.X", "Sat.Y"]);
    assert_eq!(read.plot.x_axis, "Time");
    assert_eq!(read.plot.y_axis, "Position");
    assert_eq!(read.plot.dropped, 0);
    assert!(!read.plot.ended);
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn poll_after_a_point_number_returns_only_newer_points() {
    let env = TestEnv::new("poll");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(&launcher, 0, open_xy("XYPlot1"));
    send_event(&launcher, 0, xy_points("XYPlot1", 1, 3, 1));
    let plot = wait_for_last_point(&session, &run_id, "XYPlot1", 3);

    let after_first = session
        .run_plot_points(&run_id, plot.id, 1)
        .expect("poll")
        .expect("plot");
    assert_eq!(numbers(&after_first.points), [2, 3]);
    let after_last = session
        .run_plot_points(&run_id, plot.id, 3)
        .expect("poll")
        .expect("plot");
    assert!(after_last.points.is_empty());
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn nan_values_are_kept_as_they_arrive() {
    let env = TestEnv::new("nan");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(&launcher, 0, open_xy("XYPlot1"));
    send_event(
        &launcher,
        0,
        RunEvent::PlotPoints(PlotPointsFrame::Xy {
            name: "XYPlot1".to_string(),
            points: vec![XyPoint {
                x: f64::NAN,
                y: vec![1.5, f64::NAN],
            }],
        }),
    );
    let plot = wait_for_last_point(&session, &run_id, "XYPlot1", 1);

    let read = session
        .run_plot_points(&run_id, plot.id, 0)
        .expect("read")
        .expect("plot");
    let [point] = read.points.as_slice() else {
        panic!("expected one point");
    };
    let PlotSample::Xy(xy) = &point.sample else {
        panic!("expected an XY point");
    };
    assert!(xy.x.is_nan());
    assert_eq!(xy.y[0], 1.5);
    assert!(xy.y[1].is_nan());
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn orbit_points_are_kept_with_their_object_name() {
    let env = TestEnv::new("orbit");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(
        &launcher,
        0,
        RunEvent::PlotOpen(PlotOpenFrame {
            central_body: None,
            view: None,
            satellites: 0,
            max_rows: 0,
            max_cols: 0,
            name: "OrbitView1".to_string(),
            kind: PlotKind::OrbitView,
            curves: Vec::new(),
            objects: vec!["Sat".to_string()],
            x_axis: String::new(),
            y_axis: String::new(),
        }),
    );
    send_event(
        &launcher,
        0,
        RunEvent::PlotPoints(PlotPointsFrame::OrbitView {
            name: "OrbitView1".to_string(),
            points: vec![OrbitPoint {
                epoch: 21545.0,
                object: "Sat".to_string(),
                position: [7000.0, 0.0, f64::NAN],
                velocity: [0.0, 7.5, 0.0],
                reference: None,
            }],
        }),
    );
    let plot = wait_for_last_point(&session, &run_id, "OrbitView1", 1);

    let read = session
        .run_plot_points(&run_id, plot.id, 0)
        .expect("read")
        .expect("plot");
    assert_eq!(read.plot.kind, PlotKind::OrbitView);
    assert_eq!(read.plot.objects, ["Sat"]);
    let [point] = read.points.as_slice() else {
        panic!("expected one point");
    };
    let PlotSample::Orbit(orbit) = &point.sample else {
        panic!("expected an orbit point");
    };
    assert_eq!(orbit.object, "Sat");
    assert_eq!(orbit.position[0], 7000.0);
    assert!(orbit.position[2].is_nan());
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn points_for_a_plot_never_opened_do_not_panic() {
    let env = TestEnv::new("unopened");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(&launcher, 0, xy_points("Ghost", 1, 4, 1));
    send_event(&launcher, 0, plot_end("Ghost"));
    send_event(&launcher, 0, open_xy("Real"));
    send_event(&launcher, 0, xy_points("Real", 1, 1, 0));
    wait_for_last_point(&session, &run_id, "Real", 1);

    let list = session.run_plots(&run_id).expect("list");
    assert_eq!(list.unplaced_points, 4);
    assert_eq!(list.plots.len(), 1);
    assert_eq!(list.plots[0].name, "Real");
    assert_eq!(list.plots[0].dropped, 0);
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn repeated_open_keeps_one_plot_and_points_still_arrive() {
    let env = TestEnv::new("repeat-open");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(&launcher, 0, open_xy("XYPlot1"));
    send_event(&launcher, 0, xy_points("XYPlot1", 1, 1, 0));
    send_event(&launcher, 0, open_xy("XYPlot1"));
    send_event(&launcher, 0, xy_points("XYPlot1", 2, 1, 0));
    let plot = wait_for_last_point(&session, &run_id, "XYPlot1", 2);

    let list = session.run_plots(&run_id).expect("list");
    assert_eq!(list.plots.len(), 1);
    let read = session
        .run_plot_points(&run_id, plot.id, 0)
        .expect("read")
        .expect("plot");
    assert_eq!(xs(&read.points), [1.0, 2.0]);
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn points_after_an_end_are_dropped_and_counted() {
    let env = TestEnv::new("after-end");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(&launcher, 0, open_xy("XYPlot1"));
    send_event(&launcher, 0, xy_points("XYPlot1", 1, 1, 0));
    send_event(&launcher, 0, plot_end("XYPlot1"));
    send_event(&launcher, 0, plot_end("XYPlot1"));
    send_event(&launcher, 0, xy_points("XYPlot1", 2, 2, 0));
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(plot) = try_plot(&session, &run_id, "XYPlot1")
            && plot.dropped == 2
        {
            assert!(plot.ended);
            assert_eq!(plot.last_point, 1);
            break;
        }
        assert!(Instant::now() < deadline, "events did not arrive");
        std::thread::sleep(Duration::from_millis(5));
    }
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn host_drop_count_is_kept_when_the_plot_ends() {
    let env = TestEnv::new("host-dropped");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(&launcher, 0, open_xy("XYPlot1"));
    send_event(&launcher, 0, xy_points("XYPlot1", 1, 2, 0));
    send_event(
        &launcher,
        0,
        RunEvent::PlotEnd(engine_protocol::PlotEndFrame {
            dropped_satellites: 0,
            dropped_cells: 0,
            name: "XYPlot1".to_string(),
            kind: PlotKind::Xy,
            dropped_points: 7,
        }),
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(plot) = try_plot(&session, &run_id, "XYPlot1")
            && plot.ended
        {
            assert_eq!(plot.host_dropped, 7);
            assert_eq!(plot.dropped, 0);
            break;
        }
        assert!(Instant::now() < deadline, "end did not arrive");
        std::thread::sleep(Duration::from_millis(5));
    }
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn unknown_run_id_is_an_error() {
    let env = TestEnv::new("unknown");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);

    assert!(session.run_plots("no-such-run").is_err());
    assert!(session.run_plot_points("no-such-run", 1, 0).is_err());
}

#[test]
fn unknown_plot_id_is_none() {
    let env = TestEnv::new("unknown-plot");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(&launcher, 0, open_xy("XYPlot1"));
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);

    assert!(
        session
            .run_plot_points(&run_id, 0, 0)
            .expect("read")
            .is_none()
    );
    assert!(
        session
            .run_plot_points(&run_id, 2, 0)
            .expect("read")
            .is_none()
    );
}

#[test]
fn plots_stay_readable_after_the_run_ends() {
    let env = TestEnv::new("ended");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(&launcher, 0, open_xy("XYPlot1"));
    send_event(&launcher, 0, xy_points("XYPlot1", 1, 2, 0));
    send_event(&launcher, 0, plot_end("XYPlot1"));
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);

    let list = session.run_plots(&run_id).expect("list after end");
    assert_eq!(list.plots.len(), 1);
    assert!(list.plots[0].ended);
    let read = session
        .run_plot_points(&run_id, list.plots[0].id, 0)
        .expect("read after end")
        .expect("plot");
    assert_eq!(numbers(&read.points), [1, 2]);
    let status = agent
        .call("run.status", serde_json::json!({ "run_id": run_id }))
        .expect("status");
    assert!(matches!(status, CallOutcome::Completed { .. }));
}
