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

Worker limits (EAT, 2026-12-22): Codex and `agy` Gemini out until about 17:52, `agy` Claude models until about 18:18. The owner asked to wait for them after the push on 2026-12-22.

## Phase status

| Phase | Status |
| --- | --- |
| P0 | Spikes A, B and C pass; baseline, tolerances and two CI or live proofs still open |
| P1 | Running |
| P2 to P7 | Not started |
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
| P0-07 | Codex, lead | Running | Tool done; the full baseline runs in the `Stock baseline` workflow. Stock GMAT does not repeat 12 of 116 samples (simulated noise with no seed) |
| P0-10 | agy (Gemini), lead | Done | Plots stream; pause holds and stop work; a failed targeter is reported; report matches the console on one targeted mission |
| P0-11 | lead | Done | Run hosts start under a sandbox profile; see `security.md` |
| P0-15 | lead | Done | GMAT's save rewrites hand-written scripts, so form edits change the script text; see `architecture.md` |
| P0-14 | lead | Done | Our build lacks four OpenFrames types that 98 samples create; NASA's prebuilt plugins load only with its window libraries; see `scope/gmat-parity.md` |
| P0-09 | Codex, lead | Done | Native arm64 build; Hohmann report identical to stock GMAT (one mission); see `engine-host/README.md` |
| P0-12 | agy (Sonnet), lead | Done | Editor and 100,000 points hold 60 Hz, no late frames; see `spikes/gpui-view/FINDINGS.md` |
| P0-13 | agy (Gemini), lead | Partly done | Tool loop passes on all five against mock servers; live calls are the owner's (spend) |
| P0-16 | Codex, lead | Done | `release.yml` and `scripts/package-release`; manual dry run passed, nothing published |
| P1-01 | agy (Gemini), Haiku, lead | Done | Host and client tests pass; sandboxed live runs pass; gap: drop count of a deleted plot is untested |
| P1-02 | agy (Gemini), Haiku, lead | Partly done | File actions done and reviewed, 68 tests; run actions follow P1-01 |
| P1-03 | Haiku, lead | Done | Outcomes checked on the real engine for 5 missions; second review to come |
| P1-04 | agy (Gemini), lead | Partly done | Builds, starts and window tests pass; the owner checks the screen and keyboard paths |
| P1-07 | agy (Gemini), lead | Done | Mode table, audit log and undo tested; two reviews fixed; see `security.md` for one limit |
| P1-08 | agy (Gemini), lead | Partly done | Tests pass with an in-memory store; real Keychain and live calls untested; no redirects; loopback skips the proxy |

## Decisions log

Older rows are in [archive/decisions.md](archive/decisions.md).

| Date | Decision | Reason | Docs |
| --- | --- | --- | --- |
| 2026-12-22 | Codex out until 17:52, `agy` Claude models until 18:18; `agy` Gemini takes all tasks | Usage limits | none |
| 2026-12-22 | Start P1-04, P1-07, P1-08 while spike B is fixed | Owner wants speed; none rests on the engine host | build-plan.md |
| 2026-12-22 | Ignore two unmaintained notices (`paste`, `ttf-parser`) | Both come through GPUI with no safe upgrade | deny.toml |

## Standing approvals

Given by the owner on 2026-12-22:

- Git: the repository is public under the owner's personal account. Commit, push, open and merge only when the owner says.
- From SourceForge: `GMAT-src_and_data-R2026a.zip` (322 MB) and `gmat-mac-x64-R2026a-signed.dmg` (455 MB).
- Rust crates listed in [library-docs.md](library-docs.md) and their dependencies, from crates.io.
- Homebrew `swig`, `gcc` and `ninja`.
- `agy` may run `cargo`, `cmake`, `ls`, `cat`, `grep` and `rg` during a task.

- `cspice.tar.Z` (42 MB, NASA NAIF) and `xerces-c-3.2.2.tar.gz` (7 MB, Apache archive).
- Rust 1.100.1 through `rustup`.
- Provider keys: the owner puts them in `.env` (ignored by git), names in `.env.example`.

## For the owner to check

- P0-12: look at the 3D view spike (`cargo run --release` in `spikes/gpui-view`). Drag to rotate, scroll to zoom. Throwaway code: only smoothness and feel matter.
- P1-04: the main window (`cargo run -p app-desktop`): look, light and dark, resizing and keyboard use. Panels hold placeholders.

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

## Security findings

| Date | Finding | Severity | Status |
| --- | --- | --- | --- |
| 2026-12-22 | `agy` shell commands can reach the network and read files outside the work folder (both confirmed) | Medium | Accepted by owner; keys never given to workers |
| 2026-12-22 | Mission scripts can run external code, write anywhere and read private files into their log | High | `engine-client` applies the sandbox (P1-01); every run action must turn it on |

## Session log

| Date | Who | Done | Next |
| --- | --- | --- | --- |
| 2026-12-22 | AI agent with owner | P1-01, P1-03 and P1-07 done; all work pushed to `main` without a pull request, as the owner asked | P1-03 review; P1-10a; P1-06; then P1-02b |
| 2026-12-22 | AI agent with owner | Fix-model rule added; text check in CI; parity list checked against R2026a; OpenFrames gap found | P0-07 baseline; P0-10 engine host; P0-03, P0-05 |
| 2026-12-22 | AI agent with owner | Engine builds natively from checksummed downloads and matches stock on the Hohmann run; release dry run passed | P0-04 review; P0-06 parity list; P0-07 baseline |

## File changes log

| Date | Change | Commit |
| --- | --- | --- |
| 2026-12-22 | Added `docs/` | none yet (no repository) |
| 2026-12-22 | Added `AGENTS.md`, `CLAUDE.md` | none yet (no repository) |

## Doc changes log

| Date | Change |
| --- | --- |
| 2026-12-22 | Parity list checked against R2026a; OpenFrames gap and P1-13 recorded; run host sandbox tightened in `security.md` |
| 2026-12-22 | Release workflow described in `development.md` |
| 2026-12-22 | First version of all documents and the parity list |
| 2026-12-22 | Agent rules moved to `AGENTS.md` and `CLAUDE.md`; code standards points to them |

## Notes for later


- Checked on 2026-12-22 (`codex` 0.179.0, `agy` 1.6.1): both read `AGENTS.md` and refuse writes outside the work folder. Codex's sandbox has no network. `agy` with an allowed shell command does reach the network. `cargo build` works in both for a crate with no dependencies.

- Yukon gave a worse lunar flyby answer than NASA's printed VF13ad one (-0.1446 against -0.0915 km/s). Its own step 5 reached -0.0878 under one more limit, so test starting guesses and tighter settings, then IPOPT, before building the stand-ins (P5-04).

- GMAT-Qt and GMAT-mcp cover parts of this idea; read their code before P1.
- The test runs on 2026-12-22 rewrote `output/GmatLog.txt` in the installed R2025a; use a copy of the install for parity runs.
