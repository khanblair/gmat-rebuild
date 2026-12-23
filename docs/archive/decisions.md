# Older decisions

Moved out of [progress-tracker.md](../progress-tracker.md), which keeps the newest ten.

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
| 2026-12-22 | At most three worktrees at once, removed after merge | Owner: they use disk | CLAUDE.md |
| 2026-12-22 | Rust 1.100.1 | GPUI Kit does not compile on 1.99 | development, library docs |
| 2026-12-22 | No worktrees: workers edit the project folder, each task on its own files | Owner: replaces the three-worktree limit | CLAUDE.md |
| 2026-12-22 | Frame budget counts late frames (over 25 ms, at most 1 in 100) and paint time (8 ms) | Owner; a 16.7 ms p99 cannot be met on a 60 Hz screen | overview, architecture, build plan |
| 2026-12-22 | Build the engine with floating-point contraction on (compiler default) | Stock arm64 uses fused multiply-add; with it off, results differ | engine host |
| 2026-12-22 | App operations are called "actions" | "Command" already means a GMAT mission step | all |
| 2026-12-22 | Form edits change the script text; GMAT's save is only an export | Its save rewrites hand-written scripts and loses Keplerian input | architecture |
| 2026-12-22 | Workers check only what they change; the lead and CI run the full set | Owner | AGENTS.md, CLAUDE.md |
| 2026-12-22 | Run hosts start under a macOS sandbox profile; a missing include fails the load | Lead (P0-11) | security.md, architecture.md |
| 2026-12-22 | Long builds and runs go to GitHub; push, open or merge only when the owner says | Owner | development.md, stock-baseline.yml |
| 2026-12-22 | Codex out until 17:52, `agy` Claude models until 18:18; `agy` Gemini takes all tasks | Usage limits | none |
| 2026-12-22 | Start P1-04, P1-07, P1-08 while spike B is fixed | Owner wants speed; none rests on the engine host | build-plan.md |
| 2026-12-22 | Ignore two unmaintained notices (`paste`, `ttf-parser`) | Both come through GPUI with no safe upgrade | deny.toml |

- Checked on 2026-12-22 (`codex` 0.179.0, `agy` 1.6.1): both read `AGENTS.md` and refuse writes outside the work folder. Codex's sandbox has no network. `agy` with an allowed shell command does reach the network. `cargo build` works in both for a crate with no dependencies.
- GMAT-Qt and GMAT-mcp cover parts of this idea; read their code before P1.
