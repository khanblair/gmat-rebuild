#![forbid(unsafe_code)]

mod terminal;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use app_core::run_store::{RunStore, follow};
use app_core::runs::{RunOutcome, RunRecord, RunTracker};
use engine_client::{LaunchConfig, RunHost};
use terminal::{format_error, strip_control_chars};

const USAGE: &str = "Usage: app-cli run <mission.script> [--workspace DIR] [--host PATH] [--engine DIR] [--timeout SECONDS] [--json]";

#[derive(Debug, PartialEq, Eq)]
struct RunOptions {
    mission: PathBuf,
    workspace: Option<PathBuf>,
    host: Option<PathBuf>,
    engine: Option<PathBuf>,
    timeout: Option<Duration>,
    json: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Help,
    Version,
    Run(RunOptions),
}

struct RunResult {
    record: RunRecord,
    output_dir: PathBuf,
    json: bool,
}

fn parse_args<I>(args: I) -> Result<Command>
where
    I: IntoIterator<Item = String>,
{
    let args: Vec<String> = args.into_iter().collect();
    match args.as_slice() {
        [argument] if argument == "--version" => Ok(Command::Version),
        [argument] if argument == "--help" => Ok(Command::Help),
        [command, mission, rest @ ..] if command == "run" => parse_run(mission, rest),
        [] => bail!("missing command\n{USAGE}"),
        [argument] => bail!("unknown argument: {argument}\n{USAGE}"),
        _ => bail!("unknown arguments: {}\n{USAGE}", args.join(" ")),
    }
}

fn parse_run(mission: &str, rest: &[String]) -> Result<Command> {
    if mission.starts_with('-') {
        bail!("mission path is missing\n{USAGE}");
    }
    let mut options = RunOptions {
        mission: PathBuf::from(mission),
        workspace: None,
        host: None,
        engine: None,
        timeout: None,
        json: false,
    };
    let mut index = 0;
    while index < rest.len() {
        match rest[index].as_str() {
            "--workspace" => {
                options.workspace = Some(option_path(rest, &mut index, "--workspace")?)
            }
            "--host" => options.host = Some(option_path(rest, &mut index, "--host")?),
            "--engine" => options.engine = Some(option_path(rest, &mut index, "--engine")?),
            "--timeout" => {
                let value = option_value(rest, &mut index, "--timeout")?;
                let seconds = value
                    .parse::<u64>()
                    .with_context(|| format!("--timeout must be whole seconds: {value}"))?;
                let timeout = Duration::from_secs(seconds);
                if Instant::now().checked_add(timeout).is_none() {
                    bail!("--timeout is too large");
                }
                options.timeout = Some(timeout);
            }
            "--json" => options.json = true,
            "--help" => return Ok(Command::Help),
            argument => bail!("unknown argument: {argument}\n{USAGE}"),
        }
        index += 1;
    }
    Ok(Command::Run(options))
}

fn option_path(args: &[String], index: &mut usize, option: &str) -> Result<PathBuf> {
    Ok(PathBuf::from(option_value(args, index, option)?))
}

fn option_value(args: &[String], index: &mut usize, option: &str) -> Result<String> {
    let value_index = *index + 1;
    let Some(value) = args.get(value_index) else {
        bail!("{option} needs a value\n{USAGE}");
    };
    if value.starts_with('-') {
        bail!("{option} needs a value\n{USAGE}");
    }
    *index = value_index;
    Ok(value.clone())
}

fn execute_run(options: RunOptions) -> Result<RunResult> {
    let (workspace, mission) = resolve_mission(&options.mission, options.workspace.as_deref())?;
    let host = configured_path(options.host, "GMAT_HOST")?;
    let engine = configured_path(options.engine, "GMAT_ENGINE")?;
    let store = RunStore::open(&workspace).context("could not open the workspace")?;
    let mission_text = mission
        .to_str()
        .context("mission path is not valid UTF-8")?;
    let prepared = store
        .create(mission_text)
        .context("could not create the run record")?;
    let config = LaunchConfig::new(
        host,
        engine,
        prepared.mission_path.clone(),
        prepared.output_dir.clone(),
        true,
    );
    let (run_host, receiver) = match RunHost::spawn(&config) {
        Ok(pair) => pair,
        Err(error) => {
            let error = anyhow::Error::new(error);
            let mut record = prepared.record;
            record.state = app_core::runs::RunState::Ended;
            record.outcome = Some(RunOutcome::RunError);
            record.ended = Some(record.started.clone());
            record.reason = Some(format_error(&error));
            store
                .save(&record)
                .context("could not save the failed run record")?;
            return Err(error).context("could not start the engine host");
        }
    };
    let tracker = Mutex::new(RunTracker::new(prepared.record, prepared.facts));
    let run_host = run_host.run().ok().map(|()| run_host);
    let record = match (run_host.as_ref(), options.timeout) {
        (None, _) | (_, None) => follow(receiver, &tracker, &store),
        (Some(run_host), Some(timeout)) => {
            let finished = Arc::new(AtomicBool::new(false));
            let timer_finished = Arc::clone(&finished);
            thread::scope(|scope| {
                scope.spawn(|| stop_at_deadline(run_host, timeout, timer_finished));
                let result = follow(receiver, &tracker, &store);
                finished.store(true, Ordering::Release);
                result
            })
        }
    }
    .context("could not save the run record")?;
    Ok(RunResult {
        record,
        output_dir: prepared.output_dir,
        json: options.json,
    })
}

fn stop_at_deadline(host: &RunHost, timeout: Duration, finished: Arc<AtomicBool>) {
    let Some(deadline) = Instant::now().checked_add(timeout) else {
        return;
    };
    while !finished.load(Ordering::Acquire) {
        let now = Instant::now();
        if now >= deadline {
            let _ = host.stop();
            return;
        }
        let remaining = deadline.saturating_duration_since(now);
        thread::sleep(remaining.min(Duration::from_millis(25)));
    }
}

fn configured_path(cli_value: Option<PathBuf>, variable: &str) -> Result<PathBuf> {
    if let Some(path) = cli_value {
        return Ok(path);
    }
    if let Some(path) = env::var_os(variable).filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let option = variable
        .strip_prefix("GMAT_")
        .unwrap_or(variable)
        .to_ascii_lowercase();
    bail!("missing {option} path: pass --{option} PATH or set {variable}");
}

fn resolve_mission(mission: &Path, workspace: Option<&Path>) -> Result<(PathBuf, PathBuf)> {
    let absolute_mission = absolute_path(mission)?;
    let workspace_input = workspace.map(Path::to_path_buf).unwrap_or_else(|| {
        absolute_mission
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    });
    let workspace = fs::canonicalize(&workspace_input).with_context(|| {
        format!(
            "could not resolve workspace {}",
            display_path(&workspace_input)
        )
    })?;
    let mission = fs::canonicalize(&absolute_mission).with_context(|| {
        format!(
            "could not resolve mission {}",
            display_path(&absolute_mission)
        )
    })?;
    let relative = mission.strip_prefix(&workspace).map_err(|_| {
        anyhow::anyhow!(
            "mission {} is outside workspace {}",
            display_path(&mission),
            display_path(&workspace)
        )
    })?;
    if relative.as_os_str().is_empty() {
        bail!("mission path is a workspace folder, not a file");
    }
    Ok((workspace, relative.to_path_buf()))
}

fn absolute_path(path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(env::current_dir()?.join(path))
    }
}

fn print_result(result: &RunResult) -> Result<()> {
    if result.json {
        let record = sanitized_record(&result.record);
        println!("{}", serde_json::to_string_pretty(&record)?);
    } else {
        println!("{}", render_text(&result.record, &result.output_dir));
    }
    Ok(())
}

fn render_text(record: &RunRecord, output_dir: &Path) -> String {
    let mut lines = vec![
        format!("run id: {}", strip_control_chars(&record.id)),
        format!(
            "outcome: {}",
            record.outcome.map(outcome_label).unwrap_or("unknown")
        ),
    ];
    for solver in &record.solver_results {
        lines.push(format!(
            "solver: {}: {} ({})",
            strip_control_chars(&solver.name),
            debug_label(solver.status),
            debug_label(solver.source)
        ));
    }
    for error in &record.load_errors {
        let locations = error
            .lines
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let location = if locations.is_empty() {
            String::new()
        } else {
            format!(" (line {locations})")
        };
        lines.push(format!(
            "load error{location}: {}",
            strip_control_chars(&error.message)
        ));
    }
    if let Some(reason) = &record.reason {
        lines.push(format!("reason: {}", strip_control_chars(reason)));
    }
    lines.push(format!(
        "output folder: {}",
        strip_control_chars(&display_path(output_dir))
    ));
    lines.join("\n")
}

fn sanitized_record(record: &RunRecord) -> RunRecord {
    let mut sanitized = record.clone();
    sanitized.id = strip_control_chars(&sanitized.id);
    sanitized.mission = strip_control_chars(&sanitized.mission);
    sanitized.engine_version = sanitized.engine_version.as_deref().map(strip_control_chars);
    sanitized.solver_results = sanitized
        .solver_results
        .iter()
        .map(|solver| {
            let mut solver = solver.clone();
            solver.name = strip_control_chars(&solver.name);
            solver
        })
        .collect();
    sanitized.load_errors = sanitized
        .load_errors
        .iter()
        .map(|error| {
            let mut error = error.clone();
            error.message = strip_control_chars(&error.message);
            error
        })
        .collect();
    sanitized.reason = sanitized.reason.as_deref().map(strip_control_chars);
    sanitized
}

fn display_path(path: &Path) -> String {
    strip_control_chars(&path.to_string_lossy())
}

fn debug_label(value: impl std::fmt::Debug) -> String {
    let mut label = String::new();
    for character in format!("{value:?}").chars() {
        if character.is_ascii_uppercase() && !label.is_empty() {
            label.push('-');
        }
        label.push(character.to_ascii_lowercase());
    }
    label
}

fn outcome_label(outcome: RunOutcome) -> &'static str {
    match outcome {
        RunOutcome::Completed => "completed",
        RunOutcome::Unverified => "unverified",
        RunOutcome::NotConverged => "not-converged",
        RunOutcome::LoadError => "load-error",
        RunOutcome::RunError => "run-error",
        RunOutcome::Stopped => "stopped",
    }
}

fn exit_code(outcome: Option<RunOutcome>) -> i32 {
    match outcome {
        Some(RunOutcome::Completed) => 0,
        Some(RunOutcome::Unverified) => 3,
        Some(RunOutcome::NotConverged) => 4,
        Some(RunOutcome::LoadError) => 5,
        Some(RunOutcome::RunError) | None => 6,
        Some(RunOutcome::Stopped) => 7,
    }
}

fn main() {
    let command = match parse_args(env::args().skip(1)) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("{}", format_error(&error));
            std::process::exit(2);
        }
    };
    match command {
        Command::Help => println!("{USAGE}"),
        Command::Version => println!("app-cli {}", env!("CARGO_PKG_VERSION")),
        Command::Run(options) => match execute_run(options) {
            Ok(result) => {
                let code = exit_code(result.record.outcome);
                if let Err(error) = print_result(&result) {
                    eprintln!("{}", format_error(&error));
                    std::process::exit(2);
                }
                if code != 0 {
                    std::process::exit(code);
                }
            }
            Err(error) => {
                eprintln!("{}", format_error(&error));
                std::process::exit(2);
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_run_options() {
        let command = parse_args([
            "run".to_string(),
            "mission.script".to_string(),
            "--workspace".to_string(),
            "workspace".to_string(),
            "--host".to_string(),
            "host".to_string(),
            "--engine".to_string(),
            "engine".to_string(),
            "--timeout".to_string(),
            "12".to_string(),
            "--json".to_string(),
        ])
        .expect("arguments should parse");
        assert_eq!(
            command,
            Command::Run(RunOptions {
                mission: PathBuf::from("mission.script"),
                workspace: Some(PathBuf::from("workspace")),
                host: Some(PathBuf::from("host")),
                engine: Some(PathBuf::from("engine")),
                timeout: Some(Duration::from_secs(12)),
                json: true,
            })
        );
    }

    #[test]
    fn every_outcome_has_the_documented_exit_code() {
        let cases = [
            (RunOutcome::Completed, 0),
            (RunOutcome::Unverified, 3),
            (RunOutcome::NotConverged, 4),
            (RunOutcome::LoadError, 5),
            (RunOutcome::RunError, 6),
            (RunOutcome::Stopped, 7),
        ];
        for (outcome, expected) in cases {
            assert_eq!(exit_code(Some(outcome)), expected, "{outcome:?}");
        }
        assert_eq!(exit_code(None), 6);
    }

    #[test]
    fn oversized_timeout_is_a_usage_error() {
        let error = parse_args(
            ["run", "mission.script", "--timeout", "18446744073709551615"].map(String::from),
        )
        .expect_err("timeout must be refused");
        assert!(error.to_string().contains("--timeout is too large"));
    }

    #[test]
    fn refuses_a_mission_outside_the_workspace() {
        let root = test_directory("outside");
        let workspace = root.join("workspace");
        let outside = root.join("outside.script");
        fs::create_dir_all(&workspace).expect("create workspace");
        fs::write(&outside, "BeginMissionSequence;\n").expect("create mission");

        let error =
            resolve_mission(&outside, Some(&workspace)).expect_err("must refuse outside mission");
        assert!(error.to_string().contains("outside workspace"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn renders_solver_results_and_load_error_lines() {
        let mut record = RunRecord::queued(
            "run-1".to_string(),
            "mission.script".to_string(),
            "hash".to_string(),
            "started".to_string(),
        );
        record.outcome = Some(RunOutcome::LoadError);
        record.solver_results = serde_json::from_str(
            r#"[{"name":"DC\u001b","status":"not-converged","source":"engine-status"}]"#,
        )
        .expect("solver result JSON should decode");
        record.load_errors = serde_json::from_str(r#"[{"message":"bad\nscript","lines":[2,4]}]"#)
            .expect("load error JSON should decode");
        record.reason = Some("why\u{1b}".to_string());
        let rendered = render_text(&record, Path::new("output"));
        assert!(rendered.contains("solver: DC : not-converged (engine-status)"));
        assert!(rendered.contains("load error (line 2, 4): bad script"));
        assert!(rendered.contains("reason: why"));
        assert!(!rendered.contains('\u{1b}'));
    }

    fn test_directory(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock is after 1970")
            .as_nanos();
        env::temp_dir().join(format!("app-cli-{label}-{}-{nanos}", std::process::id()))
    }
}
