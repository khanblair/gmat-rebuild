use std::ffi::OsStr;
use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use engine_client::{
    ClientError, LaunchConfig, RunEvent, RunHost, SANDBOX_EXEC_PATH, SANDBOX_PROFILE, build_command,
};
use engine_protocol::EndStatus;
use futures::StreamExt;
use futures::channel::mpsc::Receiver;
use futures::executor::block_on;

static COUNTER: AtomicU64 = AtomicU64::new(0);

const EXPECTED_SECURITY_PROFILE: &str = "\
(version 1)
(allow default)
(deny network*)
(deny appleevent-send)
(deny mach-lookup)
(deny ipc-posix-shm)
(deny iokit-open)
(deny signal (target others))
(deny file-write*)
(allow file-write* (subpath (param \"RUN\")) (literal \"/dev/null\") (literal \"/dev/dtracehelper\"))
(deny process-fork)
(deny process-exec*)
(allow process-exec* (literal (param \"HOST\")))
(deny file-read-data (subpath \"/Users\") (subpath \"/Volumes\"))
(allow file-read-data (subpath (param \"ENGINE\")) (subpath (param \"MISSION\")) (subpath (param \"RUN\")) (subpath (param \"HOSTDIR\")))
(allow file-read-data (subpath (param \"DATA\")))
(allow file-read-data (subpath (param \"SAMPLES\")))";

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("engine-client-{label}-{nanos}-{seq}"));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write_script(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    fs::set_permissions(path, Permissions::from_mode(0o755)).unwrap();
}

fn pid_alive(pid: u32) -> bool {
    Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

fn wait_until_pid_gone(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if !pid_alive(pid) {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    !pid_alive(pid)
}

fn collect_events(mut rx: Receiver<RunEvent>) -> Vec<RunEvent> {
    block_on(async {
        let mut events = Vec::new();
        while let Some(event) = rx.next().await {
            events.push(event);
        }
        events
    })
}

fn make_layout(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let engine_dir = dir.join("engine");
    let mission_dir = dir.join("mission");
    let run_dir = dir.join("run");
    fs::create_dir_all(&engine_dir).unwrap();
    fs::create_dir_all(&mission_dir).unwrap();
    fs::create_dir_all(&run_dir).unwrap();
    let script = mission_dir.join("demo.script");
    fs::write(&script, "Create Spacecraft Sat;\n").unwrap();
    (engine_dir, script, run_dir)
}

struct SymlinkedFixture {
    config: LaunchConfig,
    host: PathBuf,
    engine: PathBuf,
    script: PathBuf,
    run: PathBuf,
}

fn make_symlinked_fixture(root: &Path) -> SymlinkedFixture {
    let real_host_dir = root.join("real-host-dir");
    let real_engine = root.join("real-engine");
    let real_mission_dir = root.join("real-mission");
    let real_run = root.join("real-run");
    for dir in [&real_host_dir, &real_engine, &real_mission_dir, &real_run] {
        fs::create_dir_all(dir).unwrap();
    }
    let real_host = real_host_dir.join("gmat-host");
    let real_script = real_mission_dir.join("orbit.script");
    fs::write(&real_host, "stub").unwrap();
    fs::write(&real_script, "").unwrap();

    let link_host = root.join("link-host");
    let link_engine = root.join("link-engine");
    let link_mission_dir = root.join("link-mission");
    let link_run = root.join("link-run");
    symlink(&real_host, &link_host).unwrap();
    symlink(&real_engine, &link_engine).unwrap();
    symlink(&real_mission_dir, &link_mission_dir).unwrap();
    symlink(&real_run, &link_run).unwrap();

    let config = LaunchConfig::new(
        link_host,
        link_engine,
        link_mission_dir.join("orbit.script"),
        link_run,
        true,
    );
    SymlinkedFixture {
        config,
        host: fs::canonicalize(&real_host).unwrap(),
        engine: fs::canonicalize(&real_engine).unwrap(),
        script: fs::canonicalize(&real_script).unwrap(),
        run: fs::canonicalize(&real_run).unwrap(),
    }
}

#[test]
fn sandbox_command_line_resolves_symlinks_and_matches_strict_profile() {
    let tmp = TempDir::new("sandbox-cmd");
    let fx = make_symlinked_fixture(tmp.path());
    let command = build_command(&fx.config).unwrap();

    let host_dir = fx.host.parent().unwrap().to_path_buf();
    let mission_dir = fx.script.parent().unwrap().to_path_buf();

    assert_eq!(SANDBOX_PROFILE, EXPECTED_SECURITY_PROFILE);
    assert_eq!(command.get_program(), OsStr::new(SANDBOX_EXEC_PATH));
    assert_eq!(command.get_current_dir(), Some(mission_dir.as_path()));

    let args: Vec<&OsStr> = command.get_args().collect();
    assert_eq!(
        args,
        vec![
            OsStr::new("-p"),
            OsStr::new(SANDBOX_PROFILE),
            OsStr::new("-D"),
            OsStr::new(&format!("ENGINE={}", fx.engine.display())),
            OsStr::new("-D"),
            OsStr::new(&format!("MISSION={}", mission_dir.display())),
            OsStr::new("-D"),
            OsStr::new(&format!("RUN={}", fx.run.display())),
            OsStr::new("-D"),
            OsStr::new(&format!("HOST={}", fx.host.display())),
            OsStr::new("-D"),
            OsStr::new(&format!("HOSTDIR={}", host_dir.display())),
            OsStr::new("-D"),
            OsStr::new(&format!("DATA={}", fx.engine.display())),
            OsStr::new("-D"),
            OsStr::new(&format!("SAMPLES={}", fx.engine.display())),
            fx.host.as_os_str(),
            fx.engine.as_os_str(),
            fx.script.as_os_str(),
            OsStr::new("0"),
            fx.run.as_os_str(),
        ]
    );
    let envs: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
    assert_eq!(envs, vec![(OsStr::new("TMPDIR"), Some(fx.run.as_os_str()))]);
}

#[test]
fn mission_script_symlink_to_other_folder_is_refused() {
    let tmp = TempDir::new("escape-script");
    let (engine_dir, _, run_dir) = make_layout(tmp.path());
    let host_bin = tmp.path().join("host");
    fs::write(&host_bin, "stub").unwrap();

    let other_dir = tmp.path().join("secret-folder");
    fs::create_dir_all(&other_dir).unwrap();
    let target_script = other_dir.join("target.script");
    fs::write(&target_script, "").unwrap();

    let mission_dir = tmp.path().join("mission");
    let escaping_link = mission_dir.join("escape.script");
    symlink(&target_script, &escaping_link).unwrap();

    let config = LaunchConfig::new(host_bin, engine_dir, escaping_link, run_dir, true);
    let err = build_command(&config).unwrap_err();
    assert!(matches!(
        err,
        ClientError::MissionScriptOutsideFolder { .. }
    ));
}

#[test]
fn unsandboxed_command_passes_direct_host_arguments() {
    let tmp = TempDir::new("direct-cmd");
    let (engine_dir, script, run_dir) = make_layout(tmp.path());
    let host_bin = tmp.path().join("host");
    fs::write(&host_bin, "stub").unwrap();

    let config = LaunchConfig::new(
        host_bin.clone(),
        engine_dir.clone(),
        script.clone(),
        run_dir.clone(),
        false,
    );
    let command = build_command(&config).unwrap();

    let c_host = fs::canonicalize(&host_bin).unwrap();
    let c_engine = fs::canonicalize(&engine_dir).unwrap();
    let c_script = fs::canonicalize(&script).unwrap();
    let c_run = fs::canonicalize(&run_dir).unwrap();

    assert_eq!(command.get_program(), c_host.as_os_str());
    let args: Vec<&OsStr> = command.get_args().collect();
    assert_eq!(
        args,
        vec![
            c_engine.as_os_str(),
            c_script.as_os_str(),
            OsStr::new("0"),
            c_run.as_os_str(),
        ]
    );
}

#[test]
fn killing_real_sleep_child_emits_run_error_with_signal() {
    let tmp = TempDir::new("kill-sleep");
    let (engine_dir, script, run_dir) = make_layout(tmp.path());
    let wrapper = tmp.path().join("sleep-host.sh");
    write_script(&wrapper, "#!/bin/sh\nexec /bin/sleep 30\n");

    let config = LaunchConfig::new(wrapper, engine_dir, script, run_dir, false);
    let (host, rx) = RunHost::spawn_unsandboxed_for_tests(&config).unwrap();
    let pid = host.pid().expect("child pid should exist");

    let kill_status = Command::new("/bin/kill")
        .args(["-KILL", &pid.to_string()])
        .status()
        .unwrap();
    assert!(kill_status.success());

    let events = collect_events(rx);
    assert_eq!(events.len(), 1);
    let RunEvent::Ended(end) = &events[0] else {
        panic!("expected Ended");
    };
    assert_eq!(end.status, EndStatus::RunError);
    assert!(end.reason.as_deref().unwrap().contains("signal 9"));
    assert!(matches!(host.pause(), Err(ClientError::HostEnded)));
}

#[test]
fn stop_timeout_kills_unresponsive_child() {
    let tmp = TempDir::new("stop-timeout");
    let (engine_dir, script, run_dir) = make_layout(tmp.path());
    let wrapper = tmp.path().join("hang-host.sh");
    write_script(&wrapper, "#!/bin/sh\nexec /bin/sleep 30\n");

    let config = LaunchConfig::new(wrapper, engine_dir, script, run_dir, false)
        .with_stop_timeout(Duration::from_millis(150));
    let (host, rx) = RunHost::spawn_unsandboxed_for_tests(&config).unwrap();

    host.stop().unwrap();
    let events = collect_events(rx);
    assert_eq!(events.len(), 1);
    let RunEvent::Ended(end) = &events[0] else {
        panic!("expected Ended");
    };
    assert_eq!(end.status, EndStatus::RunError);
    assert!(end.reason.as_deref().unwrap().contains("stop timeout"));
}

#[test]
fn non_reading_host_times_out_send_and_stop_still_arms_watchdog() {
    let tmp = TempDir::new("write-timeout");
    let (engine_dir, script, run_dir) = make_layout(tmp.path());
    let wrapper = tmp.path().join("no-read-host.sh");
    write_script(&wrapper, "#!/bin/sh\nexec /bin/sleep 30\n");

    let config = LaunchConfig::new(wrapper, engine_dir, script, run_dir, false)
        .with_write_timeout(Duration::from_millis(50))
        .with_stop_timeout(Duration::from_millis(120));
    let (host, rx) = RunHost::spawn_unsandboxed_for_tests(&config).unwrap();
    let pid = host.pid().expect("child pid should exist");

    // Fill the socket send buffer until write_timeout triggers SendFailed.
    let mut saw_timeout = false;
    for _ in 0..20_000 {
        if let Err(ClientError::SendFailed(_)) = host.pause() {
            saw_timeout = true;
            break;
        }
    }
    assert!(
        saw_timeout,
        "expected send_action to time out on full buffer"
    );

    // stop fails to write on the full buffer, yet must still arm the watchdog.
    let stop_err = host.stop().unwrap_err();
    assert!(matches!(stop_err, ClientError::SendFailed(_)));

    let events = collect_events(rx);
    assert_eq!(events.len(), 1);
    let RunEvent::Ended(end) = &events[0] else {
        panic!("expected Ended");
    };
    assert_eq!(end.status, EndStatus::RunError);
    assert!(end.reason.as_deref().unwrap().contains("stop timeout"));
    assert!(wait_until_pid_gone(pid, Duration::from_secs(1)));
}

#[test]
fn output_log_replaces_planted_symlink_without_touching_target() {
    let tmp = TempDir::new("log-symlink");
    let (engine_dir, script, run_dir) = make_layout(tmp.path());
    let victim = tmp.path().join("victim.txt");
    fs::write(&victim, "untouched").unwrap();
    symlink(&victim, run_dir.join("host-output.log")).unwrap();

    let wrapper = tmp.path().join("dump-env.sh");
    write_script(&wrapper, "#!/bin/sh\n/usr/bin/env\necho stderr-line >&2\n");

    let config = LaunchConfig::new(wrapper, engine_dir, script, run_dir.clone(), false);
    let (_host, rx) = RunHost::spawn_unsandboxed_for_tests(&config).unwrap();
    let events = collect_events(rx);
    assert!(matches!(events.last(), Some(RunEvent::Ended(_))));

    assert_eq!(fs::read_to_string(&victim).unwrap(), "untouched");
    let log_path = run_dir.join("host-output.log");
    assert!(
        !fs::symlink_metadata(&log_path)
            .unwrap()
            .file_type()
            .is_symlink()
    );

    let c_run = fs::canonicalize(&run_dir).unwrap();
    let log = fs::read_to_string(&log_path).unwrap();
    assert!(log.contains(&format!("TMPDIR={}", c_run.display())));
    assert!(log.contains("stderr-line"));
    assert!(!log.lines().any(|line| line.starts_with("PATH=")));
}

#[test]
fn drop_shuts_connection_flushes_output_and_reaps_without_blocking() {
    let tmp = TempDir::new("drop-graceful");
    let (engine_dir, script, run_dir) = make_layout(tmp.path());
    let wrapper = tmp.path().join("flush-on-eof.sh");
    write_script(
        &wrapper,
        "#!/bin/sh\n/bin/cat >/dev/null\n/bin/sleep 0.08\necho flushed-after-eof\n",
    );

    let config = LaunchConfig::new(wrapper, engine_dir, script, run_dir.clone(), false)
        .with_exit_grace_period(Duration::from_secs(2));
    let (host, rx) = RunHost::spawn_unsandboxed_for_tests(&config).unwrap();
    let pid = host.pid().expect("child pid should exist");

    let start = Instant::now();
    drop(host);
    // Drop must not block waiting for the host to finish its cleanup.
    assert!(start.elapsed() < Duration::from_millis(50));

    let events = collect_events(rx);
    assert_eq!(events.len(), 1);
    assert!(wait_until_pid_gone(pid, Duration::from_secs(2)));
    let log = fs::read_to_string(run_dir.join("host-output.log")).unwrap();
    assert!(log.contains("flushed-after-eof"));
}

#[test]
fn drop_reaps_unresponsive_child_after_grace_period() {
    let tmp = TempDir::new("drop-kill");
    let (engine_dir, script, run_dir) = make_layout(tmp.path());
    let wrapper = tmp.path().join("sleep-drop.sh");
    write_script(&wrapper, "#!/bin/sh\nexec /bin/sleep 30\n");

    let config = LaunchConfig::new(wrapper, engine_dir, script, run_dir, false)
        .with_exit_grace_period(Duration::from_millis(120));
    let (host, rx) = RunHost::spawn_unsandboxed_for_tests(&config).unwrap();
    let pid = host.pid().expect("child pid should exist");

    let start = Instant::now();
    drop(host);
    assert!(start.elapsed() < Duration::from_millis(50));

    let events = collect_events(rx);
    assert_eq!(events.len(), 1);
    assert!(matches!(
        &events[0],
        RunEvent::Ended(end) if end.status == EndStatus::RunError
    ));
    assert!(wait_until_pid_gone(pid, Duration::from_secs(2)));
}

#[test]
fn spawn_refuses_sandbox_off_before_any_launch() {
    let tmp = TempDir::new("spawn-refuse");
    let (engine_dir, script, run_dir) = make_layout(tmp.path());
    let config = LaunchConfig::new(
        tmp.path().join("no-such-host"),
        engine_dir,
        script,
        run_dir.clone(),
        false,
    );

    let err = RunHost::spawn(&config)
        .err()
        .expect("spawn must refuse a launch with the sandbox off");
    assert!(matches!(err, ClientError::SandboxDisabled));
    assert!(!run_dir.join("host-output.log").exists());
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn unsandboxed_entry_point_is_never_called_from_crate_source() {
    const NAME: &str = "spawn_unsandboxed_for_tests";
    let crates_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for entry in fs::read_dir(&crates_dir).unwrap() {
        let src = entry.unwrap().path().join("src");
        if src.is_dir() {
            collect_rs_files(&src, &mut files);
        }
    }
    assert!(!files.is_empty(), "no crate source found");

    let mut offenders = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).unwrap();
        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            if !line.contains(NAME)
                || trimmed.starts_with("//")
                || trimmed.starts_with("pub fn spawn_unsandboxed_for_tests(")
            {
                continue;
            }
            offenders.push(format!("{}:{}", file.display(), index + 1));
        }
    }
    assert!(
        offenders.is_empty(),
        "only tests may call {NAME}; found calls in: {offenders:?}"
    );
}
