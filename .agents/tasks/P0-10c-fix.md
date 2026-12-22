# Task P0-10c fix: review findings on the engine host

Worker: agy (fix run). Read `AGENTS.md` (Workers section), `engine-host/PROTOCOL.md` and `engine-host/README.md`.

## Files you may edit

- `engine-host/*.cpp`, `engine-host/*.hpp`, `engine-host/PROTOCOL.md`; a new `engine-host/ui_hook.cpp` and `.hpp` if you need them.
- `scripts/build-engine-host`: only the link line, for a new object file.
- `scripts/engine_host_tests/`, `tests/fixtures/`.

Every file stays at 500 lines or fewer. `main.py` is at 500 and `plot_receiver.cpp` at 496, so move code out before adding to them.

## Findings (the lead reproduced 1 to 3 on the built host)

1. **Early pause is lost.** `pause` sent right after `run-state: running`: the host answers `paused`, then 1472 more points arrive (5 of 5 tries). `Moderator::RunMission` sets `runState = RUNNING` after sandbox setup and overwrites the pause.
2. **A failed targeter is reported as converged.** `tests/fixtures/repeated-target.script` plus `DC.ShowProgress = false;`: the host sends `DC converged` and `end: completed`, although the first `Target` block failed.
3. **Engine start failure sends nothing.** With a missing engine folder the caller gets neither `load-error` nor `end` (20 of 20). `~Channel` closes before the writer thread drains the queue.
4. `run-state` frames are sent by the control thread for a state the engine thread may not have reached: they can follow `end`, can be dropped when the queue is full, and `paused` can be followed by more points.
5. `stop_plot_writes` sets `stopping_` before `stop_deadline_`, which the writer reads without the lock. It can close the channel at once.
6. `mark_closed` changes `open_` without `mutex_`, so a wake-up can be lost and the host hangs.
7. `stop` after `end` is queued still discards plot frames, while `end` already says 0 dropped. `stop` that arrives before `RunMission` returns can end as `completed` with plot frames discarded.

## Required behaviour

- Pause (1, 4): no `plot-points` after `paused`, also for a pause sent before the engine is really running, and inside a `Target` block. No `run-state` after `end`.
  - While paused the host uses about 100% CPU. `Moderator::GetUserInterrupt` calls `theUiInterpreter->SetInputFocus()` on the mission thread (`Moderator.cpp` about line 7573; `theUiInterpreter` is a `ScriptInterpreter*`). Check whether the host can register its own subclass with no side effect on script loading or numbers. If it can, block there on a condition variable until resume or stop and send `run-state` from there.
  - If it cannot, say why, repeat the pause request from the control loop the way stop is repeated, and state in `PROTOCOL.md` what may follow `paused`.
  - Keep the repeated stop.
- Targeter (2): after loading the script, turn `ShowProgress` on for every configured solver, and confirm in the engine source that it changes only log text. Match the engine's real failure messages, including the optimizer ones (read them in `third_party/gmat`), without regard to case. A failure seen with no configured solver still yields a `not-converged` result.
- Final frames (3): drain the queue before shutdown, with a deadline, so a caller that never reads still lets the host exit.
- Races (5, 6, 7): fix the cause. Once `end` is queued, stop discards nothing.

Keep the existing behaviour: stop with a busy caller still delivers `end`; a silent caller is dropped after 5 seconds; a hang-up exits at once; plot and report values still match.

## Tests to add

Early pause; pause with `DataCollectFrequency = 1` in a plain run and inside a `Target` block; the hidden targeter; the engine start failure.

## Commands you may run

`ls`, `cat`, `grep`, `rg` only. No `sed`, `head`, `find`, pipes or chained commands. You cannot build or run the tests here: the lead does both and sends you the errors. Check signatures and includes carefully in `third_party/gmat/src` before you use them.
