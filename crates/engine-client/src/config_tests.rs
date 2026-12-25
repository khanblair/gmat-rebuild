use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{LaunchConfig, SANDBOX_PROFILE, build_command, data_dir_refusal};

/// A fresh folder with a fake host binary, an engine folder, a mission and a run folder.
struct Fixture {
    root: PathBuf,
    host: PathBuf,
    engine: PathBuf,
    mission: PathBuf,
    run: PathBuf,
}

fn fixture(name: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!(
        "engine-client-config-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    let engine = root.join("engine");
    let run = root.join("run");
    fs::create_dir_all(&engine).expect("engine folder");
    fs::create_dir_all(&run).expect("run folder");
    let host = root.join("engine-host");
    fs::write(&host, "").expect("host file");
    let mission = root.join("mission.script");
    fs::write(&mission, "").expect("mission file");
    Fixture {
        root,
        host,
        engine,
        mission,
        run,
    }
}

/// A data folder that passes the refusal rules: it has the two folders the engine needs.
fn make_data(parent: &Path, name: &str) -> PathBuf {
    let data = parent.join(name);
    fs::create_dir_all(data.join("planetary_ephem")).expect("planetary_ephem");
    fs::create_dir_all(data.join("gravity")).expect("gravity");
    data
}

fn arg_strings(command: &Command) -> Vec<String> {
    command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

fn config(fx: &Fixture, sandbox: bool) -> LaunchConfig {
    LaunchConfig::new(
        fx.host.clone(),
        fx.engine.clone(),
        fx.mission.clone(),
        fx.run.clone(),
        sandbox,
    )
}

#[test]
fn data_folder_is_passed_to_the_host_after_the_run_folder() {
    let fx = fixture("arg-data");
    let data = make_data(&fx.root, "data");
    let command = build_command(&config(&fx, false).with_data_dir(data.clone())).expect("command");
    let args = arg_strings(&command);
    let run = fs::canonicalize(&fx.run).expect("run folder");
    let data = fs::canonicalize(&data).expect("data folder");
    assert_eq!(args.len(), 5, "args: {args:?}");
    assert_eq!(args[3], run.to_string_lossy());
    assert_eq!(args[4], data.to_string_lossy());
}

#[test]
fn without_a_data_folder_the_arguments_are_unchanged() {
    let fx = fixture("arg-none");
    let command = build_command(&config(&fx, false)).expect("command");
    assert_eq!(arg_strings(&command).len(), 4);
}

#[test]
fn a_missing_data_folder_is_refused() {
    let fx = fixture("arg-missing");
    let missing = fx.root.join("no-such-data");
    assert!(build_command(&config(&fx, false).with_data_dir(missing)).is_err());
}

#[test]
fn a_data_folder_without_the_engine_data_is_refused() {
    let fx = fixture("arg-bare");
    let bare = fx.root.join("bare-data");
    fs::create_dir_all(&bare).expect("bare folder");
    assert!(build_command(&config(&fx, false).with_data_dir(bare)).is_err());
}

#[test]
fn the_filesystem_root_is_refused_as_a_data_folder() {
    let fx = fixture("arg-root");
    let result = build_command(&config(&fx, false).with_data_dir(PathBuf::from("/")));
    assert!(result.is_err());
}

#[test]
fn system_folders_are_refused() {
    assert!(data_dir_refusal(Path::new("/"), None).is_some());
    assert!(data_dir_refusal(Path::new("/Users"), None).is_some());
    assert!(data_dir_refusal(Path::new("/Volumes"), None).is_some());
}

#[test]
fn the_home_folder_and_its_parents_are_refused() {
    let home = Path::new("/Users/someone");
    assert!(data_dir_refusal(home, Some(home)).is_some());
    assert!(data_dir_refusal(Path::new("/Users"), Some(home)).is_some());
    assert!(data_dir_refusal(Path::new("/"), Some(home)).is_some());
}

#[test]
fn a_folder_inside_home_with_the_engine_data_is_allowed() {
    let fx = fixture("home-child");
    let home = fx.root.join("home");
    let data = make_data(&home.join("Applications").join("GMAT R2026a"), "data");
    assert_eq!(data_dir_refusal(&data, Some(home.as_path())), None);
}

#[test]
fn a_folder_without_planetary_ephem_or_gravity_is_refused() {
    let fx = fixture("needs-data");
    let no_gravity = fx.root.join("no-gravity");
    fs::create_dir_all(no_gravity.join("planetary_ephem")).expect("ephem only");
    assert!(data_dir_refusal(&no_gravity, None).is_some());
    let good = make_data(&fx.root, "good");
    assert_eq!(data_dir_refusal(&good, None), None);
}

#[test]
fn a_control_character_in_the_data_folder_is_refused() {
    assert!(data_dir_refusal(Path::new("/tmp/data\nPLUGIN = x"), None).is_some());
    assert!(data_dir_refusal(Path::new("/tmp/data\tx"), None).is_some());
}

#[test]
fn sandbox_defines_data_as_the_install_data_folder() {
    let fx = fixture("sandbox-data");
    let data = make_data(&fx.root, "data");
    let command = build_command(&config(&fx, true).with_data_dir(data.clone())).expect("command");
    let data = fs::canonicalize(&data).expect("data folder");
    let wanted = format!("DATA={}", data.display());
    assert!(arg_strings(&command).contains(&wanted), "missing {wanted}");
}

#[test]
fn sandbox_defines_data_as_the_engine_folder_without_an_install() {
    let fx = fixture("sandbox-none");
    let command = build_command(&config(&fx, true)).expect("command");
    let engine = fs::canonicalize(&fx.engine).expect("engine folder");
    let wanted = format!("DATA={}", engine.display());
    assert!(arg_strings(&command).contains(&wanted), "missing {wanted}");
}

#[test]
fn the_install_samples_folder_is_passed_to_the_host_and_may_be_read() {
    let fx = fixture("samples");
    let data = make_data(&fx.root, "data");
    let samples = fx.root.join("samples");
    fs::create_dir_all(&samples).expect("samples folder");
    let samples = fs::canonicalize(&samples).expect("samples folder");

    let plain = build_command(&config(&fx, false).with_data_dir(data.clone())).expect("command");
    let args = arg_strings(&plain);
    assert_eq!(args.len(), 6, "args: {args:?}");
    assert_eq!(args[5], samples.to_string_lossy());

    let sandboxed = build_command(&config(&fx, true).with_data_dir(data)).expect("command");
    let wanted = format!("SAMPLES={}", samples.display());
    assert!(
        arg_strings(&sandboxed).contains(&wanted),
        "missing {wanted}"
    );
}

#[test]
fn a_samples_link_to_a_system_folder_is_refused() {
    let fx = fixture("samples-root");
    let data = make_data(&fx.root, "data");
    std::os::unix::fs::symlink("/", fx.root.join("samples")).expect("samples link");
    assert!(build_command(&config(&fx, false).with_data_dir(data)).is_err());
}

#[test]
fn sandbox_profile_lets_the_host_read_data_and_never_write_it() {
    let rules: Vec<&str> = SANDBOX_PROFILE
        .lines()
        .filter(|line| line.contains("DATA"))
        .collect();
    assert_eq!(
        rules,
        vec!["(allow file-read-data (subpath (param \"DATA\")))"]
    );
    assert!(SANDBOX_PROFILE.contains("(deny file-write*)"));
}

fn plugins_variable(command: &Command) -> Option<String> {
    command
        .get_envs()
        .find(|(name, _)| *name == "GMAT_PLUGINS_OFF")
        .and_then(|(_, value)| value)
        .map(|value| value.to_string_lossy().into_owned())
}

#[test]
fn turned_off_plugins_reach_the_host_in_one_variable() {
    let fx = fixture("plugins-off");
    let mut launch = config(&fx, true);
    launch.plugins_off = vec![
        "libGmatEstimation".to_owned(),
        String::new(),
        "bad,name".to_owned(),
        "bad\nname".to_owned(),
        "libEKF".to_owned(),
    ];
    let command = build_command(&launch).expect("command");
    assert_eq!(
        plugins_variable(&command).as_deref(),
        Some("libGmatEstimation,libEKF")
    );
}

#[test]
fn with_no_plugin_turned_off_the_variable_is_not_set() {
    let fx = fixture("plugins-none");
    let mut launch = config(&fx, true);
    launch.plugins_off = Vec::new();
    let command = build_command(&launch).expect("command");
    assert_eq!(plugins_variable(&command), None);
}
