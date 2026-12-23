//! Window coverage for the plot workspace with recorded-style batches.

use app_core::run_plots::{PlotPoint, PlotSample, PlotSummary};
use engine_protocol::{
    DisplayCell, DisplaySnapshot, GroundSatellite, GroundTrackPoint, OrbitPoint, PlotKind, XyPoint,
};
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, base::Root, px, size};

use super::{PlotBatch, PlotWorkspace, ReadStep};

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
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        central_body: None,
        view: None,
        dropped_detail: 0,
    }
}

fn grid_summary(id: u64, kind: PlotKind, last_point: u64) -> PlotSummary {
    PlotSummary {
        satellites: 2,
        max_rows: 2,
        max_cols: 2,
        ..summary(id, kind, last_point)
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
            reference: None,
        }),
    }
}

fn open_workspace(cx: &mut TestAppContext) -> (Entity<PlotWorkspace>, &mut VisualTestContext) {
    cx.executor().allow_parking();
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
            super::PlotView::Orbit(_)
            | super::PlotView::Ground(_)
            | super::PlotView::Display(_) => panic!("XY plot opened as another view"),
        }
        match &workspace.entries[1].view {
            super::PlotView::Orbit(view) => {
                assert_eq!(view.read(app).state().model().unwrap().borrow().len(), 1)
            }
            super::PlotView::Xy(_) | super::PlotView::Ground(_) | super::PlotView::Display(_) => {
                panic!("orbit plot opened as another view")
            }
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

fn ground_point(number: u64) -> PlotPoint {
    PlotPoint {
        number,
        sample: PlotSample::Ground(GroundTrackPoint {
            epoch: number as f64,
            satellites: vec![
                GroundSatellite {
                    object_index: 0,
                    longitude_deg: -75.0,
                    latitude_deg: 12.0,
                },
                GroundSatellite {
                    object_index: 1,
                    longitude_deg: f64::NAN,
                    latitude_deg: -3.5,
                },
            ],
            satellites_truncated: false,
        }),
    }
}

fn display_point(number: u64) -> PlotPoint {
    PlotPoint {
        number,
        sample: PlotSample::Display(DisplaySnapshot {
            cells: vec![DisplayCell {
                row: 0,
                col: 1,
                label: "Sat.SMA".to_owned(),
                value: "7000.0".to_owned(),
                reading: 7000.0,
                warn_limits: [f64::NAN, 7500.0],
                crit_limits: [6000.0, f64::NAN],
                text_color: [0, 0, 0],
                background_color: [255, 255, 255],
            }],
            cells_truncated: false,
            text_truncated: false,
        }),
    }
}

#[gpui_kit::test]
fn ground_track_batch_fills_the_ground_view(cx: &mut TestAppContext) {
    let (workspace, cx) = open_workspace(cx);
    update(cx, &workspace, |workspace, cx| {
        let batch = PlotBatch {
            summary: grid_summary(1, PlotKind::GroundTrack, 1),
            points: vec![ground_point(1)],
        };
        workspace.apply_read(0, Ok((vec![batch], true)), cx);
    });
    cx.update(|_, app| {
        let workspace = workspace.read(app);
        assert_eq!(workspace.entries.len(), 1);
        let super::PlotView::Ground(view) = &workspace.entries[0].view else {
            panic!("ground track is missing");
        };
        let view = view.read(app);
        let model = view.state().model().expect("track opened").borrow();
        assert_eq!(model.len(), 2);
        assert_eq!(
            model.rows().iter().filter(|row| !row.is_finite()).count(),
            1
        );
    });
}

#[gpui_kit::test]
fn data_display_batch_fills_the_grid_view(cx: &mut TestAppContext) {
    let (workspace, cx) = open_workspace(cx);
    update(cx, &workspace, |workspace, cx| {
        let batch = PlotBatch {
            summary: grid_summary(1, PlotKind::DataDisplay, 1),
            points: vec![display_point(1)],
        };
        workspace.apply_read(0, Ok((vec![batch], true)), cx);
    });
    cx.update(|_, app| {
        let workspace = workspace.read(app);
        assert_eq!(workspace.entries.len(), 1);
        let super::PlotView::Display(view) = &workspace.entries[0].view else {
            panic!("data display is missing");
        };
        let view = view.read(app);
        let grid = view.state().grid().expect("display opened");
        assert_eq!((grid.rows(), grid.cols()), (2, 2));
        let cell = grid.cell(0, 1).expect("listed cell");
        assert_eq!(cell.label, "Sat.SMA");
        assert_eq!(cell.reading, Some(7000.0));
        assert_eq!(grid.cell(1, 1).expect("unlisted cell").label, "");
    });
}

#[gpui_kit::test]
fn failed_reads_retry_then_give_up_and_mark_the_plots_stale(cx: &mut TestAppContext) {
    let (workspace, cx) = open_workspace(cx);
    let batch = PlotBatch {
        summary: summary(1, PlotKind::Xy, 1),
        points: vec![xy_point(1.0)],
    };
    update(cx, &workspace, |plots, cx| {
        plots.apply_read(0, Ok((vec![batch], true)), cx);
    });

    // Five failures are retried; the sixth gives up.
    let mut steps = Vec::new();
    for _ in 0..6 {
        update(cx, &workspace, |plots, cx| {
            steps.push(plots.apply_read(0, Err("run not found".to_owned()), cx));
        });
    }
    assert!(
        steps[..5]
            .iter()
            .all(|step| matches!(step, ReadStep::Retry))
    );
    assert!(matches!(steps[5], ReadStep::Finished));
    let reason = cx.update(|_, app| workspace.read(app).stale_reason());
    assert!(
        reason.is_some_and(|text| text.contains("run not found")),
        "the stale reason names the read error"
    );

    // A good read again clears the stale mark and keeps the reader going.
    let mut after = None;
    update(cx, &workspace, |plots, cx| {
        after = Some(plots.apply_read(0, Ok((Vec::new(), true)), cx));
    });
    assert!(matches!(after, Some(ReadStep::Continue)));
    assert!(cx.update(|_, app| workspace.read(app).stale_reason().is_none()));
}

#[gpui_kit::test]
fn an_ended_run_stops_the_reader_even_after_a_failure(cx: &mut TestAppContext) {
    let (workspace, cx) = open_workspace(cx);
    let mut steps = Vec::new();
    update(cx, &workspace, |plots, cx| {
        steps.push(plots.apply_read(0, Err("read failed".to_owned()), cx));
        steps.push(plots.apply_read(0, Ok((Vec::new(), false)), cx));
    });
    assert!(matches!(steps[0], ReadStep::Retry));
    assert!(matches!(steps[1], ReadStep::Finished));
}

#[gpui_kit::test]
fn views_opened_with_a_texture_folder_keep_working_without_its_files(cx: &mut TestAppContext) {
    let (workspace, cx) = open_workspace(cx);
    // A temporary folder with no texture files: the views must fall back, not fail.
    let folder =
        std::env::temp_dir().join(format!("gmat-plot-textures-empty-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("temporary texture folder");
    update(cx, &workspace, |plots, cx| {
        plots.set_texture_folder(Some(folder.clone()));
        plots.inject_batch_for_test(summary(1, PlotKind::OrbitView, 1), vec![orbit_point(1)], cx);
        plots.inject_batch_for_test(
            grid_summary(2, PlotKind::GroundTrack, 1),
            vec![ground_point(1)],
            cx,
        );
    });
    cx.run_until_parked();
    cx.update(|_, app| {
        let plots = workspace.read(app);
        assert_eq!(plots.entries.len(), 2, "both views are open");
        let super::PlotView::Orbit(orbit) = &plots.entries[0].view else {
            panic!("orbit view is missing");
        };
        assert!(
            !orbit.read(app).body_texture_loaded(),
            "no texture file, no texture"
        );
        let super::PlotView::Ground(ground) = &plots.entries[1].view else {
            panic!("ground track is missing");
        };
        assert!(!ground.read(app).map_image_loaded(), "no map file, no map");
        assert!(
            plots.stale_reason().is_none(),
            "a missing file is not a stale read"
        );
    });
    let _ = std::fs::remove_dir_all(&folder);
}
