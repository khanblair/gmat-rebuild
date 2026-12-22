# Check P1-09 adapter against its brief and the docs

Worker: read-only. Change nothing.

## Read

`.agents/tasks/P1-09-adapter.md`, `docs/security.md` (permission modes, risk classes, rules), `docs/architecture.md` (Agent turn, Run a mission), then `crates/agent/src/{approval.rs,approval_desk.rs,lib.rs}`, `crates/agent/src/action_tools/`, `crates/agent/src/session/`, `crates/agent/tests/{action_tools,action_runs}.rs` and `crates/app-core/src/{actions,action_types}.rs`.

## Question

Where does the code differ from the brief, from the documented permission rules, or from its own doc comments? Which "done when" lines have no test that would fail if the behaviour broke?

Report each finding with file and line, the expected behaviour, the actual behaviour and the ordinary user steps that show it. Leave style out. Say "none" if there is none.

Shell commands: `cat`, `rg`, `grep`, `ls`, one per call. Never open `.env`.
