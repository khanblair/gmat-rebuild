# Task P1-02a review (read-only)

Review the new action layer. Change nothing.

Read: `.agents/tasks/P1-02a.md` (what was asked), `docs/security.md` (Authorization and permission modes, Audit log, Sandboxing and blast radius), then `crates/app-core/src/actions.rs`, `action_dispatch.rs`, `action_fs.rs`, `action_types.rs`, `permissions.rs`, `audit.rs`, `undo.rs` and the tests.

Look for ways an agent or MCP client, holding only an `ActionHandle`, could: approve itself or run an action the mode forbids; read or write outside the workspace or under `.gmat-rebuild/`; act without an audit line, or push older lines out of the log; lose or corrupt a user file (also through undo); use unbounded memory or return unbounded output. Also report wrong behaviour against the brief.

For each finding give the file and line, how to trigger it, what happens and how sure you are. Say what you checked and found sound.

Allowed commands: `ls`, `cat`, `grep`, `rg` only. No `sed`, `head`, `find`, pipes or chained commands.
