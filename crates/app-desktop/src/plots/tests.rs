//! Window coverage for the plot workspace with recorded-style batches.

use app_core::run_plots::{PlotPoint, PlotSample, PlotSummary};
use engine_protocol::{OrbitPoint, PlotKind, XyPoint};
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, base::Root, px, size};

use super::{PlotBatch, PlotWorkspace};

fn summary(id: u64, kind: PlotKind, last_point: u64) -> PlotSummary {
    PlotSummary {
        id,
        name: format!("Plot{id}"),
        kind,
        curves: vec!["Value".to_owned()],
        objects: vec!["Sat".to_owned()],
        x_axis: "Time".to_owned(),
        y_axis: "Value".to_owned(),
        ended: false,
        dropped: 0,
        names_dropped: 0,
        host_dropped: 0,
        last_point,
    }
}

fn xy_point(x: f64) -> PlotPoint {
    PlotPoint {
        number: x as u64,
        sample: PlotSample::Xy(XyPoint {
            x,
            y: vec![x * 2.0],
        }),
    }
}

fn orbit_point(number: u64) -> PlotPoint {
    PlotPoint {
        number,
        sample: PlotSample::Orbit(OrbitPoint {
            epoch: number as f64,
            object: "Sat".to_owned(),
            position: [number as f64, 0.0, 0.0],
            velocity: [0.0, 1.0, 0.0],
        }),
    }
}

fn open_workspace(cx: &mut TestAppContext) -> (Entity<PlotWorkspace>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
    });
    let mut workspace = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(PlotWorkspace::new);
        workspace = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual_cx.simulate_resize(size(px(900.0), px(600.0)));
    visual_cx.run_until_parked();
    (workspace.expect("workspace created"), visual_cx)
}

fn update(
    cx: &mut VisualTestContext,
    workspace: &Entity<PlotWorkspace>,
    change: impl FnOnce(&mut PlotWorkspace, &mut gpui_kit::Context<PlotWorkspace>),
) {
    cx.update(|_, app| workspace.update(app, change));
    cx.run_until_parked();
}

fn assert_initial_views(cx: &mut VisualTestContext, workspace: &Entity<PlotWorkspace>) {
    cx.update(|_, app| {
        let workspace = workspace.read(app);
        assert_eq!(workspace.entries.len(), 2);
        assert_eq!(workspace.cursors.get(&1), Some(&1));
        assert_eq!(workspace.cursors.get(&2), Some(&1));
        match &workspace.entries[0].view {
            super::PlotView::Xy(view) => {
                assert_eq!(view.read(app).state().model().unwrap().borrow().len(), 1)
            }
            super::PlotView::Orbit(_) => panic!("XY plot opened as an orbit view"),
        }
        match &workspace.entries[1].view {
            super::PlotView::Orbit(view) => {
                assert_eq!(view.read(app).state().model().unwrap().borrow().len(), 1)
            }
            super::PlotView::Xy(_) => panic!("orbit plot opened as an XY view"),
        }
    });
}

fn assert_incremented_xy(cx: &mut VisualTestContext, workspace: &Entity<PlotWorkspace>) {
    cx.update(|_, app| {
        let workspace = workspace.read(app);
        assert_eq!(workspace.cursors.get(&1), Some(&2));
        let super::PlotView::Xy(view) = &workspace.entries[0].view else {
            panic!("XY plot is missing");
        };
        assert_eq!(view.read(app).state().model().unwrap().borrow().len(), 2);
    });
}

fn assert_cleared(cx: &mut VisualTestContext, workspace: &Entity<PlotWorkspace>) {
    cx.update(|_, app| {
        let workspace = workspace.read(app);
        assert!(workspace.entries.is_empty());
        assert_eq!(workspace.area.read(app).layout().count(), 0);
    });
}

#[gpui_kit::test]
fn fake_run_appends_points_by_batch_and_clears_the_next_run(cx: &mut TestAppContext) {
    let (workspace, cx) = open_workspace(cx);
    update(cx, &workspace, |workspace, cx| {
        workspace.apply_read(
            0,
            Ok((
                vec![
                    PlotBatch {
                        summary: summary(1, PlotKind::Xy, 1),
                        points: vec![xy_point(1.0)],
                    },
                    PlotBatch {
                        summary: summary(2, PlotKind::OrbitView, 1),
                        points: vec![orbit_point(1)],
                    },
                ],
                true,
            )),
            cx,
        );
    });
    assert_initial_views(cx, &workspace);

    update(cx, &workspace, |workspace, cx| {
        workspace.apply_read(
            0,
            Ok((
                vec![PlotBatch {
                    summary: summary(1, PlotKind::Xy, 2),
                    points: vec![xy_point(2.0)],
                }],
                true,
            )),
            cx,
        );
    });
    assert_incremented_xy(cx, &workspace);

    update(cx, &workspace, |workspace, cx| workspace.clear(cx));
    assert_cleared(cx, &workspace);
}
