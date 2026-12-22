# Task P1-01 (host side): review findings and hardening

Worker: agy (fix run). Two sources: the second review of your P0-10c change, and older findings left for P1-01.

## Files you may edit

`engine-host/*.cpp`, `engine-host/*.hpp`, `engine-host/PROTOCOL.md`, the link line in `scripts/build-engine-host`, `scripts/engine_host_tests/**`, `tests/fixtures/**`. Every file stays at 500 lines or fewer (`plot_receiver.cpp` is at 496).

## Findings and choices

1. `enable_solver_progress()` changes the mission's own solvers. With `ShowProgress = false` it creates solver progress files, changes what `Save` writes, and can fail a mission that stock GMAT runs. Never change a configured object: remove it. Instead, after the run walk the mission command sequence, branches included, and for each solver block (`SolverBranchCommand`) read the status of its own solver, `GetClone(0)`. A negative status other than unknown is a failure. Keep the global status and the message history. A solver is `not-converged` if any of the three says so.
   - Test: `repeated-target-hidden.script` still reports `not-converged`, and the run writes no solver progress file.
   - Known gap, to state in `PROTOCOL.md`: a block that runs again in a loop, fails, then converges, with `ShowProgress = false`, is reported as converged.
2. A `log` frame can be queued and sent after `end`. Drop it once `end` is queued.
3. After `wait_if_paused()` the run starts even when the socket has closed. Check the channel as well as the stop flag before `RunMission()`.
4. An error thrown while the host initializes (a GMAT `BaseException` is not a `std::exception`) ends the process with no `load-error` and no `end`. Catch both and send them.
5. `Moderator` keeps the pointer to the hook object after the host destroys it. It cannot be cleared (`SetUiInterpreter(nullptr)` dereferences it), so let the object live until the process ends.
6. A frame length of 0 or over the limit makes the host exit with status 0. It must end the run as it does for a closed socket and exit with a status that is not 0.
7. A part frame from a caller that then sends nothing blocks the control reader for good. The host must still finish, send `end` and exit when the run is over and the caller closes, and `stop` handling must not depend on a later complete frame. State what you chose.
8. A very large control frame is passed to `std::regex`. Refuse control payloads over 1 KiB as a bad frame.
9. A plot the mission deletes loses its dropped point count from `end`. Keep it.
10. The app passes the socket as the host's standard input and the argument `0`. At startup, when the argument is 0, move the socket to another descriptor marked close-on-exec and open `/dev/null` as standard input, so nothing in GMAT can read protocol bytes.

A data race on GMAT's own run state is inherited from its API: leave it.

## Done when

- A test in `scripts/engine_host_tests/` for 1, 2, 4 if it can be triggered, 6, 8, 9 and 10. For 3, 5 and 7 a test or a short proof.
- Existing behaviour stays: pause holds the engine with no points after `paused`, stop works while busy and while paused, plot and report numbers are unchanged.

## Rules for this run

- Allowed commands: `ls`, `cat`, `grep`, `rg`. You cannot run `sh` scripts, so you cannot build: the lead builds and sends errors back. Read the GMAT headers you call and check every signature.
- No `sed`, `head`, `find`, pipes or chained commands. Read files outside the project folder only with `cat`, `grep` or `rg`.
