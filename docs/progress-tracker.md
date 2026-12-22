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

Worker limits: the Claude models in `agy` are out of usage until about 18:14 EAT on 2026-12-22. Codex and `agy` Gemini are available.

## Phase status

| Phase | Status |
| --- | --- |
| P0 | In progress |
| P1 to P7 | Not started |
| P8, P9 (v2) | Not started |

## Tasks

Full list in [build-plan.md](build-plan.md). A row is added here when a task starts.

| ID | Owner | Status | Note |
| --- | --- | --- | --- |
| P0-01 | lead, Codex | Done | Public repository, workspace, 15-file hook; both workers build offline |
| P0-02 | Codex, lead | Done | CI: format, lint, tests, dependencies, commit size; each check proven to fail on a fault |
| P0-04 | Codex, lead | Done | `scripts/lint-text` and its test run in CI; a seeded em-dash and banned word each fail |
| P0-06 | agy (Gemini), lead | Done | Mac package verified (NASA signed, notarized, universal); parity list checked against R2026a |
| P0-14 | lead | Done | Our build lacks four OpenFrames types that 98 samples create; NASA's prebuilt plugins load only with its window libraries; see `scope/gmat-parity.md` |
| P0-09 | Codex, lead | Done | Native arm64 build; Hohmann report identical to stock GMAT (one mission); see `engine-host/README.md` |
| P0-12 | agy (Sonnet), lead | Done | Editor and 100,000 points hold 60 Hz, no late frames; see `spikes/gpui-view/FINDINGS.md` |
| P0-16 | Codex, lead | Done | `release.yml` and `scripts/package-release`; manual dry run passed, nothing published |

## Decisions log

| Date | Decision | Reason | Docs |
| --- | --- | --- | --- |
| 2026-12-22 | Keep GMAT's C++ engine for good | Same maths, no rewrite to prove | overview, architecture |
| 2026-12-22 | Rust with GPUI and GPUI Kit; macOS first; open source | Smooth native interface; owner's platform | overview, architecture |
| 2026-12-22 | v1 is all GMAT features plus the agent; phone app and tweaks move to v2 | Owner's scope | overview, scope, build plan, mobile |
| 2026-12-22 | Providers: Claude, OpenAI, OpenRouter, DeepSeek, Gemini; own agent loop | Owner's list | overview, architecture, libraries |
| 2026-12-22 | Base and reference: GMAT R2026a | Latest release | overview, development |
| 2026-12-22 | GMAT-like layout, cleaner | Familiar to users | overview, UI docs |
| 2026-12-22 | No fixed date; phone app in Expo (v2) | Owner's choice | build plan, mobile |
| 2026-12-22 | Parts NASA does not publish: use open code, else build our own matching NASA's script interface | Owner; no private or licensed part needed | overview, scope, parity, build plan |
| 2026-12-22 | Claude leads and reviews; Codex (`gpt-5.6-luna`) and `agy` (Gemini Helium) write the code, phase by phase, until the owner says stop | Owner's subscriptions | AGENTS.md, CLAUDE.md |
| 2026-12-22 | Licence: Apache 2.0 | Owner; same as GMAT | CLAUDE.md, project structure |
| 2026-12-22 | Public GitHub repository; one pull request per task, merged by the lead; at most 15 files a commit | Owner | CLAUDE.md, code standards, build plan |
| 2026-12-22 | Subagents are Codex, `agy` or Haiku only, at most 5 at once; a tool out of usage hands over to the other, then Haiku | Owner | CLAUDE.md |
| 2026-12-22 | `agy` may run Claude Sonnet 5.5 for hard tasks; Claude Code subagents stay Haiku only | Owner | CLAUDE.md |
| 2026-12-22 | `gpt-5.6-luna` and Gemini Helium write the first version; findings are fixed by `gpt-6-sol` and Gemini Neon | Owner | CLAUDE.md, AGENTS.md |
| 2026-12-22 | A release workflow publishes downloads; the README and repository About describe the project with topics | Owner | build plan |
| 2026-12-22 | Rust 1.100.1 | GPUI Kit does not compile on 1.99 | development, library docs |
| 2026-12-22 | At most three worktrees at once, removed after merge | Owner: they use disk | CLAUDE.md |
| 2026-12-22 | Frame budget counts late frames (over 25 ms, at most 1 in 100) and paint time (8 ms) | Owner; a 16.7 ms p99 cannot be met on a 60 Hz screen | overview, architecture, build plan |
| 2026-12-22 | Build the engine with floating-point contraction on (compiler default) | Stock arm64 uses fused multiply-add; with it off, results differ | engine host |
| 2026-12-22 | App operations are called "actions" | "Command" already means a GMAT mission step | all |

## Standing approvals

Given by the owner on 2026-12-22:

- Git: create the repository, commit and merge. Create the public GitHub repository with `gh` under the owner's personal account, push task branches, open and merge pull requests.
- From SourceForge: `GMAT-src_and_data-R2026a.zip` (322 MB) and `gmat-mac-x64-R2026a-signed.dmg` (455 MB).
- Rust crates listed in [library-docs.md](library-docs.md) and their dependencies, from crates.io.
- Homebrew `swig`, `gcc` and `ninja`.
- `agy` may run `cargo`, `cmake`, `ls`, `cat`, `grep` and `rg` during a task.

- `cspice.tar.Z` (42 MB, NASA NAIF) and `xerces-c-3.2.2.tar.gz` (7 MB, Apache archive).
- Rust 1.100.1 through `rustup`.
- Provider keys: the owner puts them in `.env` (ignored by git), names in `.env.example`.

## For the owner to check

- P0-12: look at the 3D view spike (`cargo run --release` in `spikes/gpui-view`). Drag to rotate, scroll to zoom. Throwaway code: only smoothness and feel matter.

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
| Q14 | How much GMAT's save reformats a script | Maintainer | 2026-12-22 | Open, P0-15 |
| Q15 | Does optimal control block v1.0 if it is not proven when the rest passes | Owner | 2026-12-22 | Open |
| Q16 | Scope addition P1-13: our own OpenFrames resources so 98 samples load (proposed, planned unless you say otherwise) | Owner | 2026-12-22 | Open |

## Security findings

| Date | Finding | Severity | Status |
| --- | --- | --- | --- |
| 2026-12-22 | `agy` shell commands can reach the network and read files outside the work folder (both confirmed) | Medium | Accepted by owner; keys never given to workers |
| 2026-12-22 | Mission scripts can run external code and write anywhere; no sandbox decided | High | Open, P0-11 |
| 2026-12-22 | GMAT's dependency download script: no checksum step seen | Medium | Closed: not used; `scripts/fetch-deps` checks SHA-256 |

## Session log

| Date | Who | Done | Next |
| --- | --- | --- | --- |
| 2026-12-22 | AI agent with owner | Fix-model rule added; text check in CI; parity list checked against R2026a; OpenFrames gap found | P0-07 baseline; P0-10 engine host; P0-03, P0-05 |
| 2026-12-22 | AI agent with owner | Engine builds natively from checksummed downloads and matches stock on the Hohmann run; release dry run passed | P0-04 review; P0-06 parity list; P0-07 baseline |
| 2026-12-22 | AI agent with owner | CI merged and green on GitHub; 3D spike passed under a new frame budget; release workflow written; engine builds natively (in review) | Merge P0-09; P0-06 parity list; P0-03 to P0-05 |
| 2026-12-22 | AI agent with owner | Owner said start. Public repository, workspace skeleton, hook; GMAT source, Xerces and CSPICE fetched | Spikes P0-12 and P0-09, checks P0-02 to P0-05 |
| 2026-12-22 | AI agent with owner | Research; 15 documents written; open stand-ins for private solvers tried on R2025a; no code | Owner reviews docs and answers Q1, Q2; then P0-01 |
| 2026-12-22 | AI agent with owner | Added `AGENTS.md` and `CLAUDE.md`; trial runs of Codex and `agy` commands passed; Q2 answered | Owner reads the agent files, then says start; P0-01 |

## File changes log

| Date | Change | Commit |
| --- | --- | --- |
| 2026-12-22 | Added `docs/` | none yet (no repository) |
| 2026-12-22 | Added `AGENTS.md`, `CLAUDE.md` | none yet (no repository) |

## Doc changes log

| Date | Change |
| --- | --- |
| 2026-12-22 | Parity list checked against R2026a; OpenFrames gap and P1-13 recorded |
| 2026-12-22 | Release workflow described in `development.md` |
| 2026-12-22 | First version of all documents and the parity list |
| 2026-12-22 | Agent rules moved to `AGENTS.md` and `CLAUDE.md`; code standards points to them |

## Notes for later


- Checked on 2026-12-22 (`codex` 0.179.0, `agy` 1.6.1): both read `AGENTS.md` and refuse writes outside the work folder. Codex's sandbox has no network. `agy` with an allowed shell command does reach the network. `cargo build` works in both for a crate with no dependencies.

- Yukon gave a worse lunar flyby answer than NASA's printed VF13ad one (-0.1446 against -0.0915 km/s). Its own step 5 reached -0.0878 under one more limit, so test starting guesses and tighter settings, then IPOPT, before building the stand-ins (P5-04).

- GMAT-Qt and GMAT-mcp cover parts of this idea; read their code before P1.
- The test runs on 2026-12-22 rewrote `output/GmatLog.txt` in the installed R2025a; use a copy of the install for parity runs.
