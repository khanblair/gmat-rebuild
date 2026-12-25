use engine_protocol::{PlotKind, PlotOpenFrame, XyPoint};

use super::{curve_figures, curves_without_figures, split_figure};
use crate::model::XyPlotModel;

fn model(curves: &[&str]) -> XyPlotModel {
    XyPlotModel::from_open(&PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Plot1".to_owned(),
        kind: PlotKind::Xy,
        curves: curves.iter().map(|name| (*name).to_owned()).collect(),
        objects: Vec::new(),
        x_axis: "Sat.ElapsedDays".to_owned(),
        y_axis: String::new(),
    })
}

fn points(values: &[(f64, f64)]) -> Vec<XyPoint> {
    values
        .iter()
        .map(|&(x, y)| XyPoint { x, y: vec![y] })
        .collect()
}

fn text(value: f64) -> String {
    let (whole, decimals) = split_figure(value);
    format!("{whole}{decimals}")
}

#[test]
fn a_figure_has_separators_and_enough_decimals() {
    assert_eq!(text(42_165.856_2), "42,165.86");
    assert_eq!(text(-1_234_567.0), "-1,234,567.00");
    assert_eq!(text(2.417_64), "2.4176");
    assert_eq!(text(0.000_25), "0.000250");
    assert_eq!(text(0.000_001), "1.000000e-6");
    assert_eq!(text(0.0), "0.000000");
    assert_eq!(text(f64::NAN), "no value");
}

#[test]
fn the_figures_are_the_last_and_the_highest_value() {
    let mut model = model(&["Sat.Earth.RMAG"]);
    model.append(points(&[(0.0, 6700.0), (1.0, 50_000.0), (2.0, 42_165.0)]));
    let figures = curve_figures(&model, &[Some("km".to_owned())], false);
    let read: Vec<(&str, &str)> = figures
        .iter()
        .map(|figure| (figure.label.as_str(), figure.whole.as_str()))
        .collect();
    assert_eq!(read, [("Final RMAG", "42,165"), ("Peak RMAG", "50,000")]);
    assert_eq!(figures[0].unit.as_deref(), Some("km"));
}

#[test]
fn a_live_plot_with_an_x_that_goes_back_says_so() {
    let mut model = model(&["Sat.Earth.RMAG"]);
    model.append(points(&[(0.0, 1.0), (2.0, 9.0), (1.0, 3.0)]));
    let labels: Vec<String> = curve_figures(&model, &[], true)
        .into_iter()
        .map(|figure| figure.label)
        .collect();
    assert_eq!(labels, ["RMAG now", "Peak RMAG, all passes"]);
}

#[test]
fn curves_that_end_the_same_keep_their_full_names_and_extra_ones_are_counted() {
    let mut model = model(&["A.RMAG", "B.RMAG", "A.ECC", "B.ECC"]);
    model.append(vec![XyPoint {
        x: 0.0,
        y: vec![1.0, 2.0, 3.0, 4.0],
    }]);
    let labels: Vec<String> = curve_figures(&model, &[], false)
        .into_iter()
        .map(|figure| figure.label)
        .collect();
    assert!(labels.contains(&"Final A.RMAG".to_owned()), "{labels:?}");
    assert_eq!(labels.len(), 6);
    assert_eq!(curves_without_figures(&model), 1);
}
