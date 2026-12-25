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
Resumed by the owner on 2026-12-23 with every open question answered ([owner-questions.md](owner-questions.md)); new tasks are in [build-plan.md](build-plan.md). At most 5 sessions; one build or test at a time (owner).

## Phase status

| Phase | Status |
| --- | --- |
| P0 | Spikes A, B and C pass; baseline and tolerances are in; two CI or live proofs still open |
| P1 | Running: unsaved-text safety in the editor, and live proofs, are open |
| P2 to P7 | Plots, textures, resource panel, mission tree and solver progress are in the window; four event samples, three estimation tutorials and the optional plugins run (P5); P6-01 is started (the solver class passes its 4 checks, the brachistochrone proof does not compile); P7 has the evaluation harness and the notices script, which still needs licence texts |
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
| P0-07 | Codex, lead | Done | Records of all 162 samples from stock R2026a in `tests/parity/baseline` (two arm64 passes, one x86_64): 131 complete, 29 load errors, 2 run errors |
| P0-10, P0-11 | agy (Gemini), lead | Done | Plots stream, pause holds and stop work, a failed targeter is reported, report matches console on one mission; run hosts start under a sandbox profile (`security.md`) |
| P0-15 | lead | Done | GMAT's save rewrites hand-written scripts, so form edits change the script text; see `architecture.md` |
| P0-14 | lead | Done | Our build lacks four OpenFrames types that 98 samples create; NASA's prebuilt plugins load only with its window libraries; see `scope/gmat-parity.md` |
| P0-08 | Haiku, lead | Done | `tests/parity/tolerances.json`, measured from the baseline, with a reason per type and per sensitive sample; reviewed twice |
| P5-03 | Haiku, lead | Done | The build includes the Python and external force model plugins for an installed Python; the Python samples match stock; a missing Python is named before a run and after a failure |
| P7-04 | Haiku, lead | Partly done | Run time budget met; editor model far inside its budget (`architecture.md`). Open: frame, input, app start and click-to-running times in the window |
| P7-01 | Haiku, lead | Partly done | Our arm64 build matches stock on all 162 samples within tolerance; 15 noisy ones are not judged on numbers, 3 checked by hand (`tests/parity/baseline/README.md`). Open: x86_64 pass of our build |
| P0-09 | Codex, lead | Done | Native arm64 build; Hohmann report identical to stock GMAT (one mission); see `engine-host/README.md` |
| P0-12 | agy (Sonnet), lead | Done | Editor and 100,000 points hold 60 Hz, no late frames; see `spikes/gpui-view/FINDINGS.md` |
| P0-13 | agy (Gemini), lead | Partly done | Tool loop passes on all five against mock servers; live calls are the owner's (spend) |
| P0-16 | Codex, lead | Done | `release.yml` and `scripts/package-release`; nothing published. Dry run on `5f6bc5a`: CI checks pass, packaging stops on missing licence texts (A4, O5; GMAT and Xerces texts are not on the runner) |
| P1-01 | agy (Gemini), Haiku, lead | Done | Host and client tests pass; sandboxed live runs pass; gaps: deleted-plot drop count untested; the host stops when the app dies (checked by killing `app-cli` mid run) |
| P1-02 | agy (Gemini), Haiku, lead | Done | Every action of the P1 groups built and tested (mission, script, run, results); run actions checked on the real engine; results reads reviewed |
| P1-03 | Haiku, Codex, lead | Done | Reviewed and fixed; app-core tests and the live run test pass |
| P1-04 | agy (Gemini), Haiku, lead | Partly done | The window opens a mission, runs and stops it and shows state, outcome, messages and engine log lines; window tests and four real engine runs pass; `ui` controls are Tab stops, tested; Enter and Space act once. New and recent missions, Save, Pause and Resume are wired; a folder opens as the workspace with a file list, and you can edit `.py` files (the agent cannot, A13). Open: a quit that skips the app's Quit action has 200 ms to stop the run; the owner checks the screen |
| P1-05 | Haiku, Codex, lead | Partly done | The Script tab opens, saves and runs through audited actions, asks before losing unsaved text, reloads on disk change and keeps text over a system quit. A run's load errors show on their lines; completion offers addable types and their fields, checked against the engine; Show changes diffs the unsaved text; several files stay open in tabs, each with its own unsaved text. Open: highlighting (Q17); the owner checks the screen |
| P1-06 | agy (Gemini), Haiku, lead | Done | Runs, files and reports from real runs, reports cut at 2 MiB; window tests and a real engine run pass; the owner checks the screen |
| P1-07 | agy (Gemini), lead | Done | Mode table, audit log and undo tested; two reviews fixed; see `security.md` for one limit |
| P1-08 | agy (Gemini), Haiku, lead | Partly done | Screen saves, loads and tests real settings, reviewed and fixed; tests use a fake key store. Open: real Keychain and live calls are untested |
| P1-09 | agy (Gemini, Sonnet), Haiku, Codex, lead | Partly done | Panel drives the agent loop with approvals, stop and followed runs; ask tool (P1-14), thinking effort (P1-15), session allow list and saved rules (P1-16), plan mode (P1-17); token use and the provider's name in errors; Undo edit on an agent script edit (each caller undoes only its own); reviewed and fixed. Open: live provider; the owner checks the screen |
| P1-10 | Codex, Haiku, lead | Done | Agent and MCP starts are classed by the check; on the real host clean missions are `edit` and fixtures with outside effects are `external`; second review fixed. The external force model and Python cases run live too |
| P1-11 | Haiku, lead | Done | Server, socket, bridge and the window that serves it and answers approvals, reviewed and fixed; a test client runs a mission in `ask` mode and reads its outcome and report. Known limit: a client that disconnects leaves its card up to 5 s (MCP library drain) |
| P1-12 | Codex, lead | Done | `app-cli run` works under the sandbox; tests and a live run of two missions pass |
| P1-13 | Haiku, lead | Done | Our four OpenFrames types load, run, save and reload; reviewed and fixed; 57 of 76 and 79 of 98 samples load, the rest need plugins not in this build |
| P2-01, P2-03 | Haiku, Codex, lead | Partly done | XY and 3D views show in the window and follow a run; bodies carry GMAT's textures and the ground track its Earth map, centred on the body the engine reports. The script's axes, XY plane and grid are drawn and the view takes its camera direction. Open: Sun line and ecliptic do not appear, camera distance is ignored (fix brief `P2-03-view-fixes`), no stars or ground stations; the owner checks the screen |
| P2-05 | Haiku | Done | The agent opens a plot and reads its real values through `view_open`, `view_arrange` and `view_snapshot`, proven by a window test. Open: the owner checks the screen |
| P2-02, P2-04 | Haiku, Codex, lead | Partly done | `viz` draws the ground track on GMAT's map, data displays, replay and tiling. The host streams ground track and data display plots and the window shows them, proven live, with satellites named. Ground track values match GMAT's latitude and longitude on 3 samples; XY and orbit points equal the report rows. Open: the owner checks the screen |
| P3-01, P3-02 | Haiku, lead | Partly done | The engine's field lists feed the resource panel, and its edits write to the script; designed sections exist for 9 types. Unset fields show the engine's default, a test checks every parity type describes, the add menu offers only resource types, variables' values edit, cut values are read only, enumerated fields offer GMAT's choices and units show where GMAT reports one (about 8 types). The UI rule findings are fixed. Open: the owner checks the screen |
| P3-04 | Haiku | Done | `help.search` and a help panel over GMAT's own help pages; the toolbar, F1 and every panel open it, and it lists GMAT's sample missions, opening a saved copy. Open: the owner checks the screen |
| P3-03 | Haiku, lead | Done | The resource tree and panel add, clone, rename and delete through the audited `resource.*` actions with undo, checked against all 191 sample scripts. Open: the owner checks the screen |
| P4-01, P4-02, P4-04, P4-05 | Haiku, Codex, lead | Partly done | The mission tree and command panels read and write the script through `sequence.*`; new commands come from templates for 33 types that GMAT loads (solver commands inside their blocks), block commands save their opening statement, and a Propagate shows every spacecraft. Solver progress shows above the messages. The agent, MCP clients and a window panel read command summaries of the last run. `Set` has a template; `Breakpoint` (GUI only) and the GMAT and MATLAB function calls (A9) have none. Open: the panels give fields for 34 command types; the owner checks the screen |
| UI redesign | Haiku, lead | In progress | Owner approved `docs/superpowers/specs/2026-12-23-ui-redesign-design.md`; tasks in `docs/superpowers/plans/`. Done: IBM Plex and new corner and height values; line breaks, chat wrap and editor height; menu bar, Cmd+N, Cmd+S, Cmd+comma and F1 help for the focused part; no Open help buttons in any panel header; icon toolbar with Run filled and the mission name centred; status bar with real state only; tree row menus, Edit menu items, Return renames and Space opens; one sidebar outline with foldable sections; no tree button rows, "+" menus on the headers; one row of document tabs; one sidebar search that also opens a folded section with a match; category filter on the Mission header; rows show the type or time at the right; engine logs under one folded row; the command summary is a tab; Cmd+W closes a tab; resource form in label and value columns, a pop-up for more than three choices, Apply and Revert only after a change; editor commands in the Edit and right-click menus and no button rows; tighter Messages panel; chat bubbles and grouped tool rows; a full settings screen with a theme switch; a chat box with mode, model and effort, a title-only header, formatted agent answers that ask before opening a link, and empty views that offer the next step. A model pick is now saved and used, and the saved provider shows from launch. Merged (pull request 14). Left: captures and docs |
| UI prototype | Sonnet, lead | In review | The whole interface follows the owner's prototype: outline, tabs, script, forms, plots, run record, messages, agent panel, Settings. Parallel work in three worktrees, removed after merge (owner, 2026-12-25). Not built from the prototype, for lack of engine data or by choice: running command and percent in the mission tree, block summaries, burn labels and phase legend, Total delta-v, Final ECC and Mission span, "started by you", italic comments, in-app update install. In a 640 px high window an approval card with several changes or long lines can put a change above the view with no note; scrolling the chat reaches it |
| P7-09b | Haiku, lead | Done | The app finds the user's GMAT R2026a, or asks for it in Settings, and runs with its data and samples; 41 samples give the same result from the built app as from the development engine. Open: the owner checks the Settings row and button |
| P7-09 release | lead | Done | `release.yml` builds Xerces, GMAT and the host on macos-26, runs a mission and packages. Every push to `main` now publishes a pre-release with the next patch number (owner, 2026-12-24); `v0.1.0` is published. P7-10 note: the `releases/latest` address skips pre-releases. Open: the updater is not in the app (P7-10), and the `security.md` release checklist is not complete (P7-06) |
| P7-14 | Haiku, lead | In review | App icon (`assets/brand`, `scripts/make-icon`), icon and two links on Settings About, website in `site/` with `pages.yml`; its download section reads the newest release. Checked: icon sizes, packaging test, settings tests, page at 375 px and desktop. Open: Pages deploy on `main` |

## Decisions log

Older rows are in [archive/decisions.md](archive/decisions.md).

| Date | Decision | Reason | Docs |
| --- | --- | --- | --- |
| 2026-12-23 | Name Periapsis; bypass mode and shell tool; no GMAT data shipped; unsigned releases; updater and feedback in v1; optimal control blocks v1; agent evaluation on OpenRouter and DeepSeek | Owner | owner-questions, build-plan, security.md |
| 2026-12-23 | Ask tool, thinking effort, allow list, per-action rules and plan mode added; two test keys exempted from the secret scan | Owner | build-plan, security.md, .gitleaksignore |
| 2026-12-23 | No full build or test sets until the owner says: check only the changed files; dev builds keep less debug data | Owner, disk space | Cargo.toml |
| 2026-12-25 | Interface follows the prototype; a run started by the user, the agent or MCP waits while a form edit is applied; New chat drops the agent's session allowance | Owner, lead | security.md, ui-registry.md |
| 2026-12-23 | Interface redesign as a native Mac tool: one outline sidebar, one row of document tabs, chat box like Claude or Codex, 6, 10 and 14 px corners, IBM Plex shipped | Owner | superpowers/specs, ui-tokens.md |
| 2026-12-25 | A model is optional. The app fills one from the provider's own list (`openrouter/auto` for OpenRouter), the list is searchable, and Test saves first when something is unsaved. A test stays a click of the owner, since it is a paid request | Owner, lead | security.md, ui-rules.md, ui-registry.md, library-docs.md |

## Standing approvals

Given by the owner on 2026-12-22:

- Git: the repository is public under the owner's personal account. Commit, push, open and merge only when the owner says. From 2026-12-23, while the owner is away: commit verified progress on the feature branch; push only when v1 is complete and tested, or when the owner says (no pull request, no merge).
- From SourceForge: `GMAT-src_and_data-R2026a.zip` (322 MB) and `gmat-mac-x64-R2026a-signed.dmg` (455 MB).
- Rust crates listed in [library-docs.md](library-docs.md) and their dependencies, from crates.io.
- Homebrew `swig`, `gcc` and `ninja`.
- `agy` may run `cargo`, `cmake`, `ls`, `cat`, `grep` and `rg` during a task.
- `cspice.tar.Z` (42 MB, NASA NAIF), `xerces-c-3.2.2.tar.gz` (7 MB, Apache archive) and Rust 1.100.1 through `rustup`.
- Provider keys: the owner puts them in `.env` (ignored by git), names in `.env.example`.
- On 2026-12-23: Homebrew `ipopt` and `numpy`; `tree-sitter-cli` 0.27 from crates.io; live provider tests on OpenRouter and DeepSeek up to 2 US dollars in total; the real Keychain test.

## For the owner to check

- P0-12: look at the 3D view spike (`cargo run --release` in `spikes/gpui-view`). Drag to rotate, scroll to zoom. Throwaway code: only smoothness and feel matter.
- P1-04, P1-05, P1-06: the main window (`cargo run -p app-desktop -- <mission.script>`, with `GMAT_HOST` and `GMAT_ENGINE` set): look, light and dark, resizing and keyboard use; open, edit, save and run a mission; open a report from Output; the Messages panel, agent panel, mode menu and provider settings. Other panels hold placeholders. Also: the agent question card, solver progress above Messages, ground track and data display plots; the command summary panel (select a command in the mission tree, press `s` or Show summary). New, Recent and Save in the toolbar, Show changes in the Script tab, Samples in help, Pause and Resume, the Files panel with Open folder, and Undo edit on an agent edit.
- P2-05, P3-04: help (toolbar, F1, the panel Help buttons), and ask the agent to open a plot and describe it: panels must not jump or take focus from what you type.
- UI redesign: the fonts, chat line breaks and wrapping, and the script editor filling its pane, in light and dark. Then the menu bar, its Edit items in text fields, F1 in each part, the headers without Open help buttons, the new toolbar (icon buttons, split Open) and status bar, the right-click menus in the sidebar, the foldable sidebar outline at small and large window sizes, the sidebar search box and the Mission filter menu, the run, type and Logs rows, the summary tab, the resource form (also at a narrow width), and the document tabs (preview tab, close, two groups from 1600 px). Then the editor without its button rows, the Messages header and filter, the chat bubbles and tool rows, the approval card (Refuse stays before Allow so the keyboard reaches it first; the design had Allow first), and the settings screen: every page, the theme switch (the title bar may keep the system look) and Providers in a small window. Last, the chat box (Return sends, Shift+Return adds a line), its model menu, a formatted answer and its link prompt (Return means Open), the empty views and their buttons, and the side panels between 960 and 1099 px wide. The app now reads saved keys at launch, so macOS may ask for Keychain access after a rebuild.

- P7-09b: Settings, GMAT engine: the GMAT install row and the Choose GMAT folder button; a run with and without a folder chosen. An empty GMAT data folder is now refused. P7-14: the icon in Finder and the Dock, Settings About, and the website in light and dark.
- UI prototype: every screen in light and dark, compact width, the approval card with a long diff, the keyboard focus ring, and the website with its screenshots after the deploy.

## Open questions

| # | Question | Owner | Date | Status |
| --- | --- | --- | --- | --- |
| Q8 | What the phone may do (assumed list in [mobile.md](mobile.md)) | Owner | 2026-12-22 | Open, v2 |
| Q12 | Phone alerts when the app is closed need push services | Owner | 2026-12-22 | Open, v2 |
| Q19 | Add `chrono` (MIT or Apache-2.0, already on disk) so run times show in local time? They show as UTC until then | Owner | 2026-12-23 | Open |

Answered questions: [archive/questions.md](archive/questions.md).

## Security findings

| Date | Finding | Severity | Status |
| --- | --- | --- | --- |
| 2026-12-22 | `agy` shell commands can reach the network and read files outside the work folder (both confirmed) | Medium | Accepted by owner; keys never given to workers |
| 2026-12-22 | Mission scripts can run external code, write anywhere and read private files into their log | High | `engine-client` applies the sandbox (P1-01); every run action must turn it on. A mission changed between approval and load still runs and is only marked `unverified` after |
| 2026-12-22 | P1-03 review: a folder swapped for a link mid-operation can send undo, run records or search outside the workspace; it needs another program running as the user. `RunStore::save` also takes any record, and refused oversize arguments share one audit digest | Medium (reviewer said High for the link swaps) | Fixed and reviewed 2026-12-22; a folder moved between check and write stays a known limit, see security.md |
| 2026-12-23 | `security.md` checklist audit: a tag could publish without CI (fixed); `RunHost::spawn` did not refuse an unsandboxed start (fixed); no full-session key leak test (added, no leak found); signing is not built (P7-05) | Medium | Open for P7-06 |
| 2026-12-25 | Older than the interface work: an agent run whose pre-run check outlasts Stop by 15 s can still start, unfollowed; an external run card lists 5 findings and counts the rest while Allow stays on; agent Stop leaves an MCP card up, and Allow on it can still grant the MCP session allowance | Medium | Open |

## Session log

| Date | Who | Done | Next |
| --- | --- | --- | --- |
| 2026-12-23 | AI agent, owner away | On `feat/p1-actions-agent-run-wiring`, committed and pushed: ask tool, thinking effort, permission rules and plan mode, resource panel, mission tree, progress and ground track, stock baseline and tolerances, plugin check, release gate; then our build against the baseline (P7-01), help panel, agent view tools, command templates, Python samples, run time budgets and editor load errors; then field defaults, the command summary panel and ground track names, reviewed; then field units, UI rule fixes, completion by addable types and proof tests (nested edit, script sync, host kill, plot values) | Check the P2 to P4 done-when lines (ground track values, command panels, unsaved text, all resource fields, view controls); questions in [owner-questions.md](owner-questions.md) |
| 2026-12-24 | lead, Haiku | Fixed why the installed app could not run missions (data folder not passed on, `../data` paths, GMAT cutting paths at `.app`); release workflow builds the engine; package test repaired and added to CI | Merged; releases now publish on each merge. Then P7-14, and the unfinished P6-01 files committed at the owner's word; next fix the P6-01 include path, and the IPOPT build targets a newer macOS than 14.5 |
| 2026-12-25 | lead, Sonnet | Interface rebuilt to the prototype on `feat/redesign-interface`; README and website rewritten with 13 screenshots | Release from `main`, install, owner checks. Flaky: `run_kill_live_tests` kills every child of the test process, so ignored engine tests must not run in parallel. Releases publish no `update.json`, so the app cannot check for updates (P7-10) |
| 2026-12-25 | lead, Sonnet | Owner tried the branch build: searchable model list, optional model, Save and Test order, plain provider errors, orbit view clipped, focused tab scrolled into view, empty model hidden in the status bar, Bypass banner removed | Owner test against a real provider. Earlier test runs likely sent model-list requests with fake keys to real provider hosts; the tests now use loopback |

## File changes log

| Date | Change | Commit |
| --- | --- | --- |
| 2026-12-22 | Added `docs/`, `AGENTS.md`, `CLAUDE.md` | before the repository existed |
| 2026-12-25 | Added `site/screenshots/` (also shown in `README.md`), `crates/mcp/tests/run_hold.rs`, `app-core/src/session_engine.rs` | `feat/redesign-interface` |

## Doc changes log

| Date | Change |
| --- | --- |
| 2026-12-25 | `README.md` and the website rewritten; `security.md`, `ui-rules.md`, `ui-registry.md` updated for the new interface |
| 2026-12-24 | `security.md`: the SAMPLES sandbox rule and the host's link folder. `development.md`: the release build and GMAT lookup, then the website and icon; new paths in `project-structure.md`, P7-14 in `build-plan.md`, About in `ui-registry.md` |
