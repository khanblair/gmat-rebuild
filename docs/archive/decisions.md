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
