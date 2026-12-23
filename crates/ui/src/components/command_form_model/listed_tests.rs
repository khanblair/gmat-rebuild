//! Each listed command shows its fields, keeps its statement when nothing changes, and changes
//! only the edited field.

use super::{CommandForm, CommandLayout};

/// Checks the field names, that an unchanged field set keeps the statement, and that one edit
/// changes only its own text.
fn check(command: &str, statement: &str, names: &[&str], edit: (&str, &str), expected: &str) {
    let mut form = CommandForm::new(command, statement);
    let shown: Vec<&str> = form.fields().iter().map(|field| field.name()).collect();
    assert_eq!(shown, names, "fields of {command}");
    for field in form.fields().to_vec() {
        assert!(
            !form.set_field(field.name(), field.value()),
            "{command}: unchanged {}",
            field.name()
        );
    }
    assert_eq!(form.statement(), statement, "{command} round trip");
    assert!(form.set_field(edit.0, edit.1), "{command}: edit {}", edit.0);
    assert_eq!(form.statement(), expected, "{command} after edit");
}

#[test]
fn write_shows_objects_and_options() {
    check(
        "Write",
        "Write mySat { Style = Script, LogFile = false };",
        &["Objects", "Style", "LogFile"],
        ("Style", "Concise"),
        "Write mySat { Style = Concise, LogFile = false };",
    );
}

#[test]
fn begin_file_thrust_shows_history_and_spacecraft() {
    check(
        "BeginFileThrust",
        "BeginFileThrust FiniteBurnModel(SimSat);",
        &["Thrust history", "Spacecraft"],
        ("Spacecraft", "EstSat"),
        "BeginFileThrust FiniteBurnModel(EstSat);",
    );
}

#[test]
fn end_file_thrust_shows_history_and_spacecraft() {
    check(
        "EndFileThrust",
        "EndFileThrust FiniteBurnModel(SimSat);",
        &["Thrust history", "Spacecraft"],
        ("Spacecraft", "EstSat"),
        "EndFileThrust FiniteBurnModel(EstSat);",
    );
}

#[test]
fn clear_plot_shows_its_plots() {
    check(
        "ClearPlot",
        "ClearPlot aPlot1 aPlot2;",
        &["Plots"],
        ("Plots", "aPlot3"),
        "ClearPlot aPlot3;",
    );
}

#[test]
fn mark_point_shows_its_plots() {
    check(
        "MarkPoint",
        "MarkPoint aPlot1 aPlot2;",
        &["Plots"],
        ("Plots", "aPlot1"),
        "MarkPoint aPlot1;",
    );
}

#[test]
fn pen_up_keeps_its_trailing_comment() {
    check(
        "PenUp",
        "PenUp OFI_EarthView    % lift the pen",
        &["Plots"],
        ("Plots", "OFI_SunView"),
        "PenUp OFI_SunView    % lift the pen",
    );
}

#[test]
fn pen_down_shows_its_plots() {
    check(
        "PenDown",
        "PenDown OFI_EarthView OFI_SunView;",
        &["Plots"],
        ("Plots", "OFI_EarthView"),
        "PenDown OFI_EarthView;",
    );
}

#[test]
fn update_dynamic_data_shows_its_display() {
    check(
        "UpdateDynamicData",
        "UpdateDynamicData AngleRateDisplay;",
        &["Dynamic display"],
        ("Dynamic display", "OtherDisplay"),
        "UpdateDynamicData OtherDisplay;",
    );
}

#[test]
fn command_echo_keeps_its_quoted_label() {
    check(
        "CommandEcho",
        "CommandEcho 'Write sequence to message window' On;",
        &["Echo"],
        ("Echo", "Off"),
        "CommandEcho 'Write sequence to message window' Off;",
    );
}

#[test]
fn global_shows_its_objects() {
    check(
        "Global",
        "Global 'make All' MAVEN DefaultDC EarthView;",
        &["Objects"],
        ("Objects", "MAVEN"),
        "Global 'make All' MAVEN;",
    );
}

#[test]
fn find_events_shows_its_locator_and_options() {
    check(
        "FindEvents",
        "FindEvents ec {Append = false};",
        &["Event locator", "Append"],
        ("Append", "true"),
        "FindEvents ec {Append = true};",
    );
}

#[test]
fn run_simulator_shows_its_simulator() {
    check(
        "RunSimulator",
        "RunSimulator sim;",
        &["Simulator"],
        ("Simulator", "Sim2"),
        "RunSimulator Sim2;",
    );
}

#[test]
fn run_estimator_shows_its_estimator_and_options() {
    check(
        "RunEstimator",
        "RunEstimator BLS {SolveMode = RunInitialGuess};",
        &["Estimator", "SolveMode"],
        ("SolveMode", "Solve"),
        "RunEstimator BLS {SolveMode = Solve};",
    );
}

#[test]
fn run_smoother_shows_its_smoother() {
    check(
        "RunSmoother",
        "RunSmoother FPS;",
        &["Smoother"],
        ("Smoother", "RTS"),
        "RunSmoother RTS;",
    );
}

#[test]
fn set_shows_its_object_and_value() {
    check(
        "Set",
        "Set 'Read initial state' sc tvhf",
        &["Object", "Value"],
        ("Value", "tvhf2"),
        "Set 'Read initial state' sc tvhf2",
    );
}

#[test]
fn set_template_statement_edits_its_value() {
    check(
        "Set",
        "Set Sat tvhf;",
        &["Object", "Value"],
        ("Value", "tvhf2"),
        "Set Sat tvhf2;",
    );
}

#[test]
fn call_gmat_function_shows_outputs_function_and_inputs() {
    check(
        "CallGmatFunction",
        "[ric_dr, ric_dv] = Ex_RICdelta(rv1, rv2);",
        &["Outputs", "Function", "Inputs"],
        ("Inputs", "rv1, rv3"),
        "[ric_dr, ric_dv] = Ex_RICdelta(rv1, rv3);",
    );
}

#[test]
fn call_matlab_function_shows_outputs_function_and_inputs() {
    check(
        "CallMatlabFunction",
        "[maxVec] = max(vec);",
        &["Outputs", "Function", "Inputs"],
        ("Outputs", "maxValue"),
        "[maxValue] = max(vec);",
    );
}

#[test]
fn call_python_function_shows_outputs_function_and_inputs() {
    check(
        "CallPythonFunction",
        "[V2, Log] = Python.IODFunctions.ThreePositionIOD(R1, R2, R3);",
        &["Outputs", "Function", "Inputs"],
        ("Inputs", "R1, R2, R4"),
        "[V2, Log] = Python.IODFunctions.ThreePositionIOD(R1, R2, R4);",
    );
}

#[test]
fn an_unusual_statement_falls_back_to_the_statement_box() {
    let mut form = CommandForm::new("RunEstimator", "RunEstimator BLS extra words;");
    assert_eq!(form.layout(), CommandLayout::Statement);
    assert_eq!(form.fields().len(), 1);
    assert!(form.set_field("RunEstimator", "RunEstimator BLS;"));
    assert_eq!(form.statement(), "RunEstimator BLS;");
}
