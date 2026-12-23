//! Plot bounds: points, curve values, plots and names are kept within their limits, and the counts are reported.

#[allow(dead_code)]
mod plot_support;

use std::time::{Duration, Instant};

use app_core::run_plots::{MAX_PLOT_NAMES, MAX_PLOT_POINTS, MAX_PLOT_VALUES, MAX_PLOTS};
use engine_client::RunEvent;
use engine_protocol::{PlotKind, PlotOpenFrame};
use plot_support::{
    FakeLauncher, TestEnv, end_run, find_plot, open_xy, send_event, session, start_run,
    wait_for_last_point, wait_until_ended, xy_points,
};

#[test]
fn point_bound_drops_the_oldest_and_counts_them() {
    let env = TestEnv::new("point-bound");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_event(&launcher, 0, open_xy("XYPlot1"));
    let batch = 1000;
    let sent = MAX_PLOT_POINTS + 5;
    let mut next = 1;
    while next <= sent {
        let count = batch.min(sent + 1 - next);
        send_event(&launcher, 0, xy_points("XYPlot1", next, count, 0));
        next += count;
    }
    let plot = wait_for_last_point(&session, &run_id, "XYPlot1", sent as u64);

    assert_eq!(plot.dropped, 5);
    let read = session
        .run_plot_points(&run_id, plot.id, 0)
        .expect("read")
        .expect("plot");
    assert_eq!(read.points.len(), MAX_PLOT_POINTS);
    assert_eq!(read.points[0].number, 6);
    assert_eq!(read.plot.dropped, 5);
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn value_bound_counts_all_plots_together_and_drops_the_oldest() {
    let env = TestEnv::new("value-bound");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    // Each point has 1 x value and 99 y values: 100 values. Plot A is sent
    // first, so its points are the oldest when the value bound is reached.
    let per_point = 100;
    let fits = MAX_PLOT_VALUES / per_point;
    let a_count = 5000;
    let b_count = fits - a_count + 3;

    send_event(&launcher, 0, open_xy("PlotA"));
    send_event(&launcher, 0, open_xy("PlotB"));
    for (name, count) in [("PlotA", a_count), ("PlotB", b_count)] {
        let mut sent = 0;
        while sent < count {
            let batch = 500.min(count - sent);
            send_event(&launcher, 0, xy_points(name, sent + 1, batch, 99));
            sent += batch;
        }
    }
    let plot_b = wait_for_last_point(&session, &run_id, "PlotB", b_count as u64);

    let plot_a = find_plot(&session, &run_id, "PlotA");
    assert_eq!(plot_a.dropped, 3);
    assert_eq!(plot_b.dropped, 0);
    let read_a = session
        .run_plot_points(&run_id, plot_a.id, 0)
        .expect("read A")
        .expect("plot A");
    assert_eq!(read_a.points.len(), a_count - 3);
    assert_eq!(read_a.points[0].number, 4);
    let read_b = session
        .run_plot_points(&run_id, plot_b.id, 0)
        .expect("read B")
        .expect("plot B");
    assert_eq!(read_b.points.len(), b_count);
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn plot_bound_refuses_extra_opens_and_counts_them() {
    let env = TestEnv::new("plot-bound");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    for index in 0..MAX_PLOTS + 2 {
        send_event(&launcher, 0, open_xy(&format!("Plot{index}")));
    }
    // Points sent to a refused plot are unplaced.
    send_event(
        &launcher,
        0,
        xy_points(&format!("Plot{MAX_PLOTS}"), 1, 2, 0),
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let list = session.run_plots(&run_id).expect("list");
        if list.unplaced_points == 2 {
            assert_eq!(list.plots.len(), MAX_PLOTS);
            assert_eq!(list.refused_plots, 2);
            let ids: Vec<u64> = list.plots.iter().map(|plot| plot.id).collect();
            assert_eq!(ids.first(), Some(&1));
            assert_eq!(ids.last(), Some(&(MAX_PLOTS as u64)));
            break;
        }
        assert!(Instant::now() < deadline, "events did not arrive");
        std::thread::sleep(Duration::from_millis(5));
    }
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn name_bound_keeps_the_first_names_and_counts_the_rest() {
    let env = TestEnv::new("name-bound");
    env.write_mission();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    let curves: Vec<String> = (0..MAX_PLOT_NAMES + 3).map(|i| format!("C{i}")).collect();
    send_event(
        &launcher,
        0,
        RunEvent::PlotOpen(PlotOpenFrame {
            central_body: None,
            view: None,
            satellites: 0,
            max_rows: 0,
            max_cols: 0,
            name: "Wide".to_string(),
            kind: PlotKind::Xy,
            curves,
            objects: Vec::new(),
            x_axis: String::new(),
            y_axis: String::new(),
        }),
    );
    send_event(&launcher, 0, xy_points("Wide", 1, 1, 0));
    wait_for_last_point(&session, &run_id, "Wide", 1);

    let plot = find_plot(&session, &run_id, "Wide");
    assert_eq!(plot.curves.len(), MAX_PLOT_NAMES);
    assert_eq!(plot.curves[0], "C0");
    assert_eq!(plot.names_dropped, 3);
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}
