# Task P1-01 fix: review findings on the engine client

Worker: agy (fix run). Same rules, files and check commands as `.agents/tasks/P1-01-client.md`. `engine-host/` is another worker's right now: change nothing there.

## Findings and choices

Decoding
1. The host sends `null` for a plot number that is not finite, and for the other curves of a multi-curve XY point. The types use `f64`, so the run ends with a protocol error. Decode `null` as NaN for every plot number.

Host lifetime
2. The host stays alive after `end` until its connection closes, and the client holds it open until the handle is dropped. After `end`, shut the connection down, reap the host in the background and kill it only if it is still there after a short grace period (5 seconds).
3. `drop` kills at once, which loses the host's buffered output and skips its cleanup. Shut the connection down and use the same background reap. `drop` does not block, and no zombie is left. Shutting down also ends the reader thread.
4. After a protocol error, or when the event receiver is dropped, the host keeps running and `stop` says it has ended. Close the connection, kill and reap.
5. `supervise` leaks the child when cloning the socket fails. Kill and reap on every error path after the spawn.
6. The stop watchdog shuts the socket down, which discards an `end` frame the reader has not read yet (its event channel may be full). The watchdog only kills the child.
7. When the host dies or is killed, a half frame is reported as "protocol error", and the exit status is often not ready yet. Wait briefly for the exit status, and report the kill reason or the exit code or signal.
8. A host that stops reading can block `send_action` for good, and then `stop` never arms the watchdog. Set a write timeout on the control socket, and arm the watchdog even when the send fails.

Files and sandbox
9. `host-output.log` is opened with `File::create`, which follows a link a run could have planted in its folder. Remove what is there and create it with `create_new`.
10. A mission script that is a link to a file in another folder gives the sandbox read access to that whole folder. Refuse it with a typed error: the resolved script must sit in the resolved folder of the path given.
11. The profile in `security.md` is now stricter (no Mach lookups, fork, shared memory or IOKit; signals only to itself). Copy it exactly, keeping the parameters.

## Done when

A test for each finding, except 5 (a short proof will do). The earlier tests pass.
