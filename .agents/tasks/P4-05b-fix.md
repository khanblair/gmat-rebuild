# P4-05b fix run: solver progress findings

Task brief: `.agents/tasks/P4-05b.md`. The first version is in place and passed all checks and live tests. An earlier worker started the fixes below and was cut off, so some are partly done and the crates may not compile. Finish them.

1. `run.status` returned the whole `RunRecord` including `solver_progress` with no size limit, and `run.list` loads it for up to 200 runs. `run.status` and `run.list` carry at most a short summary per solver (name, frames kept, iteration and status of the newest frame), never the frames.
2. Progress must be in the agent-visible run results, with the size limits and paging style of the other result reads: registered like the other results actions, same page cap, argument checks and audit behaviour. Only the panel read `ActionSession::run_progress` existed.
3. `RunTracker::solver_progress` cloned the whole `RunProgress` into the record on every frame. Keep one copy and put it in the record only when the record is saved or read.
4. A name the host cut at 256 raw bytes can decode to more than 256 bytes when it held invalid UTF-8 (each bad byte becomes U+FFFD), and the decoder then ended the run with an error. A long name must be cut on a character boundary and set `names_truncated`, not fail the run. Item counts over the bound still fail.
5. When the per-solver frame bound is hit, evict the oldest frame that is not final (keep the first frame), so each pass keeps its outcome while room allows. `solvers_dropped` counts dropped solvers, not dropped frames.

Add a test for each.

## Commands

You have the build slot. Run one command at a time, always with `-j 4` and `-- --test-threads=4`, for `engine-protocol`, `engine-client`, `app-core` and `app-cli` only: `cargo fmt -p <crate>`, `cargo clippy -j 4 -p <crate> --all-targets --offline -- -D warnings`, `cargo test -j 4 -p <crate> --offline -- --test-threads=4`, then `sh scripts/check-file-length`. Do not build other crates: other workers are editing them.
