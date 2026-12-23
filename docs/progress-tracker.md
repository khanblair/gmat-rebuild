# Progress tracker

The live status of the project. Read it at the start of every session.

## How to update

At the end of every session that changed code or docs:
1. Update the status of each task touched.
2. Add a session log entry: what was done, what is next.
3. Add decisions with the reason; update the locked decisions in [project-overview.md](project-overview.md) if one changed.
4. Add new questions or blockers.
5. If a task split, add the parts to [build-plan.md](build-plan.md) and here.
6. If a file moved or was deleted, update [project-structure.md](project-structure.md) and add a file change row.
7. If a doc changed, add a doc change row.
8. Keep 10 rows per log; move older rows to `docs/archive/`.

Status values: `Not started`, `In progress`, `In review`, `Blocked`, `Done` (the "done when" checks pass).

## Current phase

P0 Foundations and spikes: `In progress`. The owner gave the start on 2026-12-22 for all phases.
Worker limits (EAT): Codex hit its usage limit 2026-12-23 01:20, resets 05:04, Haiku takes its tasks; `agy` is out, its Claude models return 2026-12-29 13:15. At most 5 sessions at once; only one build or test runs at a time, code may be written in parallel (owner).

## Phase status

| Phase | Status |
| --- | --- |
| P0 | Spikes A, B and C pass; baseline, tolerances and two CI or live proofs still open |
| P1 | Running: unsaved-text safety in the editor, and live proofs, are open |
| P2 to P7 | Plots in the window, textures, command panels and solver progress are built; the rest of the wiring is open; four event samples and three estimation tutorials run (P5); P6 not started; P7 has the evaluation harness and the notices script, which still needs licence texts |
| P8, P9 (v2) | Not started |

## Tasks

Full list in [build-plan.md](build-plan.md). A row is added here when a task starts.

| ID | Owner | Status | Note |
| --- | --- | --- | --- |
| P0-01 | lead, Codex | Done | Public repository, workspace, 15-file hook; both workers build offline |
| P0-02 | Codex, lead | Done | CI: format, lint, tests, dependencies, commit size; each check proven to fail on a fault |
| P0-03, P0-05 | agy (Gemini), lead | Partly done | Long function, unused function, long file and fake key each fail `test-ci-checks`; CI proof waits for a push |
| P0-04 | Codex, lead | Done | `scripts/lint-text` and its test run in CI; a seeded em-dash and banned word each fail |
| P0-06 | agy (Gemini), lead | Done | Mac package verified (NASA signed, notarized, universal); parity list checked against R2026a |
| P0-07 | Codex, lead | Blocked | Tool done; the `Stock baseline` run on 2026-12-22 never got a macOS runner, so there is no baseline yet. Stock GMAT does not repeat 12 of 116 samples (simulated noise with no seed) |
| P0-10, P0-11 | agy (Gemini), lead | Done | Plots stream, pause holds and stop work, a failed targeter is reported, report matches console on one mission; run hosts start under a sandbox profile (`security.md`) |
| P0-15 | lead | Done | GMAT's save rewrites hand-written scripts, so form edits change the script text; see `architecture.md` |
| P0-14 | lead | Done | Our build lacks four OpenFrames types that 98 samples create; NASA's prebuilt plugins load only with its window libraries; see `scope/gmat-parity.md` |
| P0-09 | Codex, lead | Done | Native arm64 build; Hohmann report identical to stock GMAT (one mission); see `engine-host/README.md` |
| P0-12 | agy (Sonnet), lead | Done | Editor and 100,000 points hold 60 Hz, no late frames; see `spikes/gpui-view/FINDINGS.md` |
| P0-13 | agy (Gemini), lead | Partly done | Tool loop passes on all five against mock servers; live calls are the owner's (spend) |
| P0-16 | Codex, lead | Done | `release.yml` and `scripts/package-release`; manual dry run passed, nothing published |
| P1-01 | agy (Gemini), Haiku, lead | Done | Host and client tests pass; sandboxed live runs pass; gaps: deleted-plot drop count untested; the host stops when the app dies (checked by killing `app-cli` mid run) |
| P1-02 | agy (Gemini), Haiku, lead | Done | Every action of the P1 groups built and tested (mission, script, run, results); run actions checked on the real engine; results reads reviewed |
| P1-03 | Haiku, Codex, lead | Done | Reviewed and fixed; app-core tests and the live run test pass |
| P1-04 | agy (Gemini), Haiku, lead | Partly done | The window opens a mission, runs and stops it and shows state, outcome, messages and engine log lines; window tests and four real engine runs pass; `ui` controls are Tab stops, tested; Enter and Space act once. Open: a quit that skips the app's Quit action has 200 ms to stop the run; the owner checks the screen |
| P1-05 | Haiku, Codex, lead | Partly done | The Script tab opens, saves and runs through audited actions, asks before losing unsaved text, reloads on disk change and keeps text over a system quit. Open: load errors, completion, highlighting (Q17) |
| P1-06 | agy (Gemini), Haiku, lead | Done | Runs, files and reports from real runs, reports cut at 2 MiB; window tests and a real engine run pass; the owner checks the screen |
| P1-07 | agy (Gemini), lead | Done | Mode table, audit log and undo tested; two reviews fixed; see `security.md` for one limit |
| P1-08 | agy (Gemini), Haiku, lead | Partly done | Screen saves, loads and tests real settings, reviewed and fixed; tests use a fake key store. Open: real Keychain and live calls are untested |
| P1-09 | agy (Gemini, Sonnet), Haiku, lead | Partly done | Panel drives the agent loop with approvals, stop and followed runs, and a test repairs a broken script; reviewed and fixed. The agent can ask a question with choices and use the answer (P1-14). Thinking effort and a collapsed thinking row are built (P1-15). Open: live provider, permission additions (P1-16, P1-17) |
| P1-10 | Codex, Haiku, lead | Done | Agent and MCP starts are classed by the check; on the real host clean missions are `edit` and fixtures with outside effects are `external`; second review fixed. External force model and Python command cases cannot run here (those plugins are not built) |
| P1-11 | Haiku, lead | Partly done | Server, socket, bridge and the window that serves it and answers approvals, reviewed and fixed. Open: a test where the client reads run results; a client that disconnects leaves its card up to 5 s (MCP library drain) |
| P1-12 | Codex, lead | Done | `app-cli run` works under the sandbox; tests and a live run of two missions pass |
| P1-13 | Haiku, lead | Done | Our four OpenFrames types load, run, save and reload; reviewed and fixed; 57 of 76 and 79 of 98 samples load, the rest need plugins not in this build |
| P2-01, P2-03 | Haiku, Codex, lead | Partly done | XY and 3D views show in the window and follow a run; bodies are drawn as textured spheres. Open: the owner checks the screen |
| P2-02, P2-04 | Haiku, Codex, lead | Partly done | `viz` draws the ground track on GMAT's map, data displays, replay and tiling. The host streams ground track and data display plots and the window shows them, proven live; satellites are numbered, not named. Open: the owner checks the screen, match against stock GMAT |
| P3-01, P3-02 | Haiku, lead | Partly done | `app-core` keeps the engine field lists; `ui` has the generic form and designed sections for 8 types. Open: feeding it, writing edits to the script |
| P3-03 | Haiku, lead | Partly done | `ui` has the resource tree with add, clone, rename and delete events; `app-core` has the `resource.*` actions on the script, with undo, checked against all 191 sample scripts; review findings on them are being fixed. Open: connecting the tree and panels (P3-03c) |
| P4-01, P4-02, P4-04, P4-05 | Haiku, Codex, lead | Partly done | Sequence, command summaries and solver progress reach `app-core`; `ui` has the views and command panels. A solver progress panel shows iterations above the messages; values carry no units, the engine sends none. Open: feeding the views, editing the script; a Propagate with several spacecraft shows only the first |

## Decisions log

Older rows are in [archive/decisions.md](archive/decisions.md).

| Date | Decision | Reason | Docs |
| --- | --- | --- | --- |
| 2026-12-23 | Ask tool, thinking effort, allow list, per-action rules and plan mode added; two test keys exempted from the secret scan | Owner | build-plan, security.md, .gitleaksignore |

## Standing approvals

Given by the owner on 2026-12-22:

- Git: the repository is public under the owner's personal account. Commit, push, open and merge only when the owner says. From 2026-12-23, while the owner is away: commit and push verified progress to the feature branch (no pull request, no merge); questions go to [owner-questions.md](owner-questions.md).
- From SourceForge: `GMAT-src_and_data-R2026a.zip` (322 MB) and `gmat-mac-x64-R2026a-signed.dmg` (455 MB).
- Rust crates listed in [library-docs.md](library-docs.md) and their dependencies, from crates.io.
- Homebrew `swig`, `gcc` and `ninja`.
- `agy` may run `cargo`, `cmake`, `ls`, `cat`, `grep` and `rg` during a task.
- `cspice.tar.Z` (42 MB, NASA NAIF), `xerces-c-3.2.2.tar.gz` (7 MB, Apache archive) and Rust 1.100.1 through `rustup`.
- Provider keys: the owner puts them in `.env` (ignored by git), names in `.env.example`.

## For the owner to check

- P0-12: look at the 3D view spike (`cargo run --release` in `spikes/gpui-view`). Drag to rotate, scroll to zoom. Throwaway code: only smoothness and feel matter.
- P1-04, P1-05, P1-06: the main window (`cargo run -p app-desktop -- <mission.script>`, with `GMAT_HOST` and `GMAT_ENGINE` set): look, light and dark, resizing and keyboard use; open, edit, save and run a mission; open a report from Output; the Messages panel, agent panel, mode menu and provider settings. Other panels hold placeholders. Also: the agent question card, solver progress above Messages, ground track and data display plots.

## Open questions

| # | Question | Owner | Date | Status |
| --- | --- | --- | --- | --- |
| Q1 | Product name (`gmat-rebuild` is a working name) | Owner | 2026-12-22 | Open |
| Q2 | Project licence | Owner | 2026-12-22 | Answered: Apache 2.0 |
| Q3 | Provider layer: `genai` or separate clients | Maintainer | 2026-12-22 | Open, spike D |
| Q4 | How to draw 3D inside GPUI | Maintainer | 2026-12-22 | Answered: CPU image buffer first; GPU texture later, with its own spike |
| Q5 | Stock plugins with no public source (OpenFrames, proprietary ones): which scripts need them, and do OrbitView scripts load without them | Maintainer | 2026-12-22 | Answered in [gmat-parity.md](scope/gmat-parity.md): OpenFrames scripts need our own resources (Q16); OrbitView scripts load |
| Q6 | Numeric tolerances per value type | Maintainer | 2026-12-22 | Open, P0-08 |
| Q7 | Must G3 pass on every provider, or only the default model (proposed) | Owner | 2026-12-22 | Open |
| Q8 | What the phone may do (assumed list in [mobile.md](mobile.md)) | Owner | 2026-12-22 | Open, v2 |
| Q9 | Does the agent get a shell tool in v1 (planned as `external`, always asks) | Owner | 2026-12-22 | Open |
| Q10 | Security contact address | Owner | 2026-12-22 | Open |
| Q11 | Minimum macOS version (14.5 proposed) | Maintainer | 2026-12-22 | Open |
| Q12 | Phone alerts when the app is closed need push services | Owner | 2026-12-22 | Open, v2 |
| Q13 | Is NASA's R2026a Mac package Intel only | Maintainer | 2026-12-22 | Answered: universal, x86_64 and arm64 |
| Q14 | How much GMAT's save reformats a script | Maintainer | 2026-12-22 | Answered: heavily; form edits change the text instead |
| Q15 | Does optimal control block v1.0 if it is not proven when the rest passes | Owner | 2026-12-22 | Open |
| Q16 | Scope addition P1-13: our own OpenFrames resources so 98 samples load (proposed, planned unless you say otherwise) | Owner | 2026-12-22 | Open |
| Q17 | Install `tree-sitter-cli` 0.27 from crates.io (build tool only) for editor highlighting | Owner | 2026-12-22 | Open |

## Security findings

| Date | Finding | Severity | Status |
| --- | --- | --- | --- |
| 2026-12-22 | `agy` shell commands can reach the network and read files outside the work folder (both confirmed) | Medium | Accepted by owner; keys never given to workers |
| 2026-12-22 | Mission scripts can run external code, write anywhere and read private files into their log | High | `engine-client` applies the sandbox (P1-01); every run action must turn it on. A mission changed between approval and load still runs and is only marked `unverified` after |
| 2026-12-22 | P1-03 review: a folder swapped for a link mid-operation can send undo, run records or search outside the workspace; it needs another program running as the user. `RunStore::save` also takes any record, and refused oversize arguments share one audit digest | Medium (reviewer said High for the link swaps) | Fixed and reviewed 2026-12-22; a folder moved between check and write stays a known limit, see security.md |

## Session log

| Date | Who | Done | Next |
| --- | --- | --- | --- |
| 2026-12-23 | AI agent with owner | On `feat/p1-actions-agent-run-wiring`: editor safety, plots in the window, textures, command panels, solver progress, evaluation harness (harness findings fixed and reviewed again), ask tool, progress panel, ground track and data display; all checks pass, pushed, not committed. P1-01 and P1-03 are on `main` | Thinking effort, thinking effort, permission additions, wire the trees |

## File changes log

| Date | Change | Commit |
| --- | --- | --- |
| 2026-12-22 | Added `docs/`, `AGENTS.md`, `CLAUDE.md` | before the repository existed |

## Doc changes log

| Date | Change |
| --- | --- |
| 2026-12-23 | Script recovery file added to `security.md` |
| 2026-12-22 | Parity list checked against R2026a; OpenFrames gap and P1-13 recorded; run host sandbox tightened in `security.md`; release workflow described in `development.md` |

## Notes for later

- Checked on 2026-12-22 (`codex` 0.179.0, `agy` 1.6.1): both read `AGENTS.md` and refuse writes outside the work folder. Codex's sandbox has no network. `agy` with an allowed shell command does reach the network. `cargo build` works in both for a crate with no dependencies.
- Yukon gave a worse lunar flyby answer than NASA's printed VF13ad one (-0.1446 against -0.0915 km/s). Its own step 5 reached -0.0878 under one more limit, so test starting guesses and tighter settings, then IPOPT, before building the stand-ins (P5-04).
- GMAT-Qt and GMAT-mcp cover parts of this idea; read their code before P1.
- The test runs on 2026-12-22 rewrote `output/GmatLog.txt` in the installed R2025a; use a copy of the install for parity runs.
