# Task P1-01 (Rust side): engine protocol and host supervision

Worker: agy. The C++ host is another task: change nothing in `engine-host/`.

## Files you may edit

`crates/engine-protocol/src/**`, `crates/engine-protocol/tests/**`, `crates/engine-client/src/**`, `crates/engine-client/tests/**`. The two `Cargo.toml` files and the empty `lib.rs` files are there.

## Read

`engine-host/PROTOCOL.md` (the source of truth for frames), `docs/architecture.md` (internal communication, run a mission), `docs/security.md` ("Sandboxing and blast radius limits" and "Run host sandbox"), `docs/code-standards.md`.

## Build

`engine-protocol`:
- Types for every host frame and control action in `PROTOCOL.md`.
- Encode actions. Decode frames from any `std::io::Read`.
- A typed error for each of: length 0, length over 16 MiB (checked before any allocation), unknown type, bad JSON, end of stream inside a frame. End of stream between frames is not an error.

`engine-client`:
- Launch settings: host binary, engine folder, mission script, run folder, sandbox on or off.
- The socket: `UnixStream::pair()`, give the child end to the child as its standard input (`Stdio::from(OwnedFd::from(end))`), and pass `0` as the descriptor argument. Arguments are `<engine> <script> 0 <run folder>`. No `unsafe`, no new dependency.
- Child output goes to `host-output.log` in the run folder. Clear the child's environment (it may hold API keys); set `TMPDIR` to the run folder.
- Sandbox on: run `/usr/bin/sandbox-exec` with the profile copied exactly from `security.md` and its `-D` parameters. Resolve every path through symbolic links first. `MISSION` is the script's folder. Add a `HOSTDIR` parameter for the host binary's folder to the allowed reads, and say so in your report.
- Events arrive on a bounded `futures` channel fed by a reader thread, so any async executor can read it. A slow reader makes the host wait; nothing is dropped here.
- Exactly one final event. An `end` frame gives its status. A host that dies, closes the socket or sends a bad frame first gives `run-error` with the reason. No retry, no panic.
- Run, pause, resume and stop can be sent while events are being read. After the host is gone they return a typed error.
- Stop with no `end` within a set time (longer than the host's 5 seconds) kills the host.
- Dropping the handle kills and reaps the child.

## Done when

- Tests drive the protocol paths with a fake host on a `UnixStream::pair()`.
- A test kills a real child (`/bin/sleep` with the socket as standard input will do) and gets `run-error`.
- A test checks the sandbox command line. Do not start `sandbox-exec` in a normal test: it fails inside your sandbox.
- One `#[ignore]` test takes `GMAT_HOST`, `GMAT_ENGINE` and `GMAT_MISSION` from the environment, runs the mission with the sandbox on and expects `completed`. The lead runs it.

## Check

`cargo test -p engine-protocol -p engine-client --offline`, `cargo fmt -p engine-protocol -p engine-client --check`, `cargo clippy -p engine-protocol -p engine-client --all-targets --offline -- -D warnings`.

## Rules for this run

- Read `AGENTS.md` (Workers section). Every file stays at 500 lines or fewer. Comments and messages in simple English, no em-dashes.
- Allowed commands: `cargo`, `ls`, `cat`, `grep`, `rg`. No `sed`, `head`, `find`, pipes or chained commands. Read files outside the project folder only with `cat`, `grep` or `rg`.
- Other workers are editing other crates now. `cargo` may wait for the build lock: let it wait. A failure outside your files is theirs: report it and leave it.
