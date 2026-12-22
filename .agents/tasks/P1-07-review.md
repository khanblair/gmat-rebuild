# Task P1-07 review: permissions, audit log and undo (read only)

Worker: agy. Change nothing.

Read `docs/security.md` ("Authorization and permission modes", "Audit log"), then every file in `crates/app-core/`.

Look for real bugs: a way past the permission table, a way to write or delete outside the workspace folder through `undo.rs`, lost or unreadable audit entries (crash mid-write, rotation, clear), lost user data, and undo states the caller cannot get out of. No style points.

For each: file and line, the exact sequence that triggers it, what the user sees, and how sure you are.

Commands allowed: `ls`, `cat`, `grep`, `rg` only. No `sed`, `head`, `find`, pipes or chained commands.
