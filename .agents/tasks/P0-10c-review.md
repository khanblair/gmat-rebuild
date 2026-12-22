# Task P0-10c review: engine host pause, stop and shutdown (read only)

Worker: agy. Change nothing.

Read `engine-host/PROTOCOL.md`, then the change in `.agents/logs/P0-10c.diff` and the current files in `engine-host/`.

Look for real bugs only:

- flags shared by the control thread, the engine thread and the writer thread that are read without a lock or atomic
- deadlock or a hang between `state_mutex_`, the channel mutex and the waits, including when the caller closes the socket while paused or mid-write
- the lifetime of the hook object the host gives to `Moderator` with `SetUiInterpreter`, and destruction order at exit
- `send_end` racing with `stop`, and any path that ends without an `end` frame or sends a frame after it
- anything in this change that could alter what a mission computes, loads or saves

For each: file and line, the exact sequence that triggers it, what the caller sees, and how sure you are. No style points.

Commands allowed: `ls`, `cat`, `grep`, `rg` only. No `sed`, `head`, `find`, pipes or chained commands. Read files outside the project folder only with `cat`, `grep` or `rg`.
