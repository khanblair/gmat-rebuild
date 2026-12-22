# Security

Status: design. Nothing is built. Items marked v2 apply to the phone remote.

## Threat model

**Protected:** API keys; mission files and data; the correctness of results; the user's Mac; (v2) control of the app from another device.

| Threat | Example | Main defense |
| --- | --- | --- |
| Malicious script or mission folder | A script calls Python that deletes files | Pre-run check and approval |
| Prompt injection | A script comment tells the agent to copy keys or files | File and tool content is data; external actions ask |
| Model mistake | The agent overwrites a good mission | Diffs, undo, workspace boundary |
| Hostile local program | Another process drives the app over MCP | Local socket, token, same permission rules |
| Compromised dependency | A bad crate or native library | Pinning, checks, review |
| Network attacker (v2) | Someone on the same Wi-Fi | Pairing and encryption |

**Trust boundaries:** app and engine host (the host never gets secrets); app and AI providers; app and MCP clients; app and files from elsewhere; (v2) app and phone.

**Known limit:** the engine runs with the user's own rights. The pre-run check warns; it is not a sandbox. Until task P0-11 decides on an operating system sandbox, running an untrusted script is as risky as running a program.

## Authentication and device pairing

- v1 has no accounts and opens no network port.
- The MCP socket has file mode 0600 inside a 0700 folder, and needs a token made at each app start.
- v2: the Mac shows a QR code with its address and a one-time secret. The user confirms on the Mac. Each phone gets its own key. The Mac lists paired devices and can remove them.

## Authorization and permission modes

| Risk class | Covers |
| --- | --- |
| `read` | Read scripts, results, help; inspect objects |
| `edit` | Reversible changes inside the workspace; runs of scripts with no external effect |
| `external` | Writing outside the workspace, Python or MATLAB calls, shell commands, permanent delete, loading a plugin, any network use other than the chosen provider |
| `forbidden` | Reading stored keys, changing the permission mode, approving its own requests, turning off or editing the audit log |

| Mode | `read` | `edit` | `external` |
| --- | --- | --- | --- |
| `read-only` | allowed | refused | refused |
| `ask` (default) | allowed | asks; can be allowed for the session | asks every time |
| `auto` | allowed | allowed | asks every time |

`forbidden` is refused in every mode.

Rules:
- An approval shows the exact action, files and diff, and covers that action only.
- Nothing read from a file, result or web page can grant permission.
- The user's own clicks are not gated, but destructive ones ask for confirmation.
- A shell tool for the agent is `external`. Whether v1 has one is question Q9.

## Secrets and credential storage

- API keys are stored in the macOS Keychain.
- Keys never go into settings files, scripts, logs, transcripts, run folders or crash reports.
- Engine hosts and other child processes get no keys, in arguments or environment.
- Keys are masked in the interface after entry. Logs pass through a redaction step.

## Network exposure and remote access

- v1: outbound HTTPS only, to the provider the user picked. A custom base URL shows a warning with the host name.
- No inbound connections, telemetry or automatic update check (proposed default). Space weather and Earth orientation data are updated by the user.
- v2: the listener is off by default, encrypted, limited to the local network, and never exposed to the internet by the app.

## Webhook verification

Not applicable: the app receives no webhooks.

## Handling untrusted input

| Input | Risk | Handling |
| --- | --- | --- |
| Agent output | Wrong or harmful tool call | Schema check, risk class, approval |
| Scripts and `#Include` files | Code execution, writes anywhere | Pre-run check (below) |
| Data files (ephemeris, kernels, gravity) | Parser bugs in C++ | Parsed only in engine hosts, so a crash is contained |
| Links and web pages | Injection | The agent has no web tool in v1 (proposed) |
| Imported skills | Hidden instructions or code | None in v1 |
| GMAT plugins | Native code | Only shipped plugins load by default; adding one is `external` with a warning |
| MCP servers | Untrusted tools | The app is not an MCP client in v1 (proposed) |
| MCP clients | Misuse of actions | Same permission modes as the agent |

**Pre-run check:** before a run, the session host lists Python and MATLAB calls, every output path, included files and needed plugins. A path outside the workspace or any external call makes the run `external`. Paths are resolved through symbolic links first.

## Sandboxing and blast radius limits

- Engine work happens in separate processes.
- A run writes its output to its own run folder.
- Agent file actions stay inside the workspace.
- Agent limits (proposed): 50 tool calls per turn, 10 minutes per agent run, visible token use.
- Stop ends the reply and the runs it started.
- P0-11 evaluates a macOS sandbox profile for run hosts.

## Supply chain rules

- `Cargo.lock` is committed. `cargo deny` checks licences, advisories and sources in CI.
- Before adding a dependency, confirm it exists, is the intended project (beware look-alike and invented names), has a suitable licence and is maintained. Record it in [library-docs.md](library-docs.md).
- Native downloads (GMAT source, Xerces, CSPICE, SWIG, IPOPT and its linear solver) are pinned by version and checked by SHA-256. GMAT's `depends/configure.py` downloads with `curl`, and no checksum step was seen in the lines checked, so our fetch script verifies.
- No installer is piped from the network into a shell.
- Releases are signed with a Developer ID, notarized and published with checksums. Signing keys live only in the CI secret store.

## Data privacy and retention

- Sent to the chosen AI provider: the conversation, and the script and result text the agent reads. The provider's terms apply. The app says this when a key is added.
- Anthropic requires 30-day data retention for `claude-opus-5-6`. Organizations with zero data retention use `claude-opus-5-5`.
- Nothing else leaves the Mac.
- Sessions and runs stay on disk until the user deletes them. Settings has "delete all sessions and runs".

## Audit log

- Logged: each action by the agent or MCP (and remote in v2), approvals and refusals, permission mode changes, plugin loads.
- Fields: time (UTC), actor, action, argument digest, decision, result.
- Not logged: keys or file contents.
- Append-only JSON lines, rotated by size. The user can export it. Clearing it is a settings action for the user only, recorded as the first line of the new log.

## Secure defaults

Mode `ask`. No network port. No shipped plugin that runs external code is called without approval. No telemetry. Only one provider receives data, the one the user picked.

## Release security checklist

- [ ] Dependency and licence check clean
- [ ] Native download checksums verified
- [ ] Secret scan of the repository and the app bundle
- [ ] Permission mode tests pass, including `forbidden` cases
- [ ] Pre-run check tests pass with hostile sample scripts
- [ ] Logs from a full session contain no key
- [ ] App signed, notarized and checksums published
- [ ] Licence and notice files for GMAT and third-party data included

## Incident response

1. Contain: pull the release or disable the feature; tell users to rotate provider keys if keys could be exposed.
2. Assess with the audit log and the report.
3. Fix and add a test that fails without the fix.
4. Publish an advisory with affected versions.
5. Record it in the security findings table in [progress-tracker.md](progress-tracker.md).

## Reporting a vulnerability

Use GitHub private vulnerability reporting once the repository exists. Do not open a public issue. Contact address: {{TODO: security contact (Q10)}}.
