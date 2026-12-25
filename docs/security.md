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

**Known limit:** an engine process started without the sandbox below has the user's own rights, and running an untrusted script in it is as risky as running a program. Every run must start sandboxed. The pre-run check warns; the sandbox is what blocks.

## Authentication and device pairing

- v1 has no accounts and opens no network port.
- The MCP socket has file mode 0600 inside a 0700 folder, and needs a token made at each app start.
- v2: the Mac shows a QR code with its address and a one-time secret. The user confirms on the Mac. Each phone gets its own key. The Mac lists paired devices and can remove them.

## Authorization and permission modes

| Risk class | Covers |
| --- | --- |
| `read` | Read scripts, results, help; inspect objects |
| `edit` | Reversible changes inside the workspace; runs of scripts with no external effect; stopping a run |
| `external` | Writing outside the workspace, Python or MATLAB calls, shell commands, permanent delete, loading a plugin, any network use other than the chosen provider |
| `forbidden` | Reading stored keys, changing the permission mode, approving its own requests, turning off or editing the audit log |

| Mode | `read` | `edit` | `external` |
| --- | --- | --- | --- |
| `plan` | allowed | refused | refused |
| `read-only` | allowed | refused | refused |
| `ask` (default) | allowed | asks; can be allowed for the session | asks every time |
| `auto` | allowed | allowed | asks every time |
| `bypass` (P1-18) | allowed | allowed | allowed |

`forbidden` is refused in every mode.

An agent or MCP run start is `edit` when the pre-run check completes and finds nothing outside, and `external` otherwise. With no engine configured, the start is refused.

Rules:
- An approval shows the exact action, files and diff, and covers that action only.
- Nothing read from a file, result or web page can grant permission.
- The user's own clicks are not gated, but destructive ones ask for confirmation.
- A shell tool for the agent is `external` (decided by the owner on 2026-12-23, P1-19).
- `bypass` asks for nothing, so text that tricks the agent can delete files or send data away. Only the user's own click turns it on, the app remembers it, the mode stays marked in red in the chat box and the status bar, the audit log is still written and `forbidden` stays refused. No file in a workspace can turn it on.

Session allows, saved rules and plan mode (decided by the owner on 2026-12-23). `app-core` decides them in one place, so the agent and MCP clients get the same answer:
- The chat lists what was allowed for the session, one entry per caller, and the user can remove each.
- A saved rule may refuse any action, or make an `edit` action ask or allow. A rule never loosens `external` or `forbidden`, and `read-only` and `plan` ignore rules that loosen.
- Rules live in `~/Library/Application Support/gmat-rebuild/permission-rules.json`. A file inside the open workspace is not used. A file that is broken, over 16 KiB, a link, or names an unknown or repeated action gives no rules at all, and the app says why.
- Only the user's own clicks change the mode, the rules or the session allows.
- Only the user reads or writes `.py` files of the workspace, with `script.read` and `script.edit`. The agent and MCP clients are refused, `results.read` and `results.list` refuse and hide `.py`, a `.py` include is not read by the pre-run check, and a run that would write one is `external`. The owner decided on 2026-12-23 that the agent and MCP clients may write `.py` with an approval for every write (P1-20), and may undo the user's edits with an approval each time (P1-21); neither is built.
- `plan` permits what `read-only` permits. The agent sends a plan with `propose_plan`; approving the shown text moves the mode to `ask`. The plan text grants nothing.

## Secrets and credential storage

- API keys are stored in the macOS Keychain.
- Keys never go into settings files, scripts, logs, transcripts, run folders or crash reports.
- Engine hosts and other child processes get no keys, in arguments or environment.
- Keys are masked in the interface after entry. Logs pass through a redaction step.

## Network exposure and remote access

- v1: outbound HTTPS only, to the provider the user picked and to GitHub releases for the update check (P7-10), or `http` to a loopback address for a local model. A custom base URL shows a warning with the host name.
- A provider's model list is read with the key from that provider, after a key is saved and when the model list is opened with nothing cached. A reply over 8 MB is refused. A provider error on screen is its status and message only, with the key removed and no raw body.
- The provider client follows no redirects, and uses no proxy for a loopback address, so a key stays on the intended host.
- No inbound connections and no telemetry. The update check runs at start unless the user turns it off, and trusts only a release signed with our key. The app installs nothing: it shows the newer version and opens the releases page. A build without a key makes no network call for it. Feedback leaves the Mac only as an email the user sends. Space weather and Earth orientation data are updated by the user.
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

**Form edit check:** before a resource form edit is written, the engine loads a copy of the mission with the edit in it. The copy lives in a private folder under `$TMPDIR` and holds the mission and the files it and the new values name, from inside the workspace only (32 MiB a file, 128 MiB in all). Hidden files are never read and a link that leads out is not followed. The check runs in the sandbox, and the copy is removed when it ends or the app quits. A value the engine refuses is not written.

**Turned-off plugins:** only the user changes them, in Settings. The host is given their names in `GMAT_PLUGINS_OFF` and leaves those `PLUGIN` lines out of its startup file. The choice can only remove plugins, never add one. A switch keeps the open session, so the permission mode, rules and allowances stay for the agent and MCP alike, and it is refused while a run, an agent turn or an approval is open. A run record names the plugins that were off.

**Pre-run check:** before a run, the session host lists Python and MATLAB calls, every output path, included files and needed plugins. A path outside the workspace or any external call makes the run `external`. Paths are resolved through symbolic links first. A value the engine will not report counts as unknown when a scanned script names that field. A failed or cut-off check, an unknown value, an input other than the mission and its includes, or an output outside the workspace, under `.gmat-rebuild` or ending in `.py` also makes the run `external`, and the approval carries the findings.

## Sandboxing and blast radius limits

- Engine work happens in separate processes.
- A run writes its output to its own run folder.
- A workspace may not be `/`, the home folder or a parent of it, so neither the agent nor a run host is given all of the user's files.
- At most 16 approvals wait at once, and undo keeps at most 100 steps and 64 MiB.
- Agent file actions stay inside the workspace. Undo, run records and script search open each folder level without following links and recheck it before a file step, so a folder swapped for a link gives an error. Known limit: a folder moved elsewhere between that check and the step is still written through the open handle.
- Agent limits (proposed): 50 tool calls per turn, 10 minutes per agent run, visible token use.
- "Allow edits for this session" covers only the actor on the card (the agent or an MCP client); a mode change drops it, and "New chat" drops the agent's.
- While a form edit is being applied, a run asked for by the user, the agent or an MCP client waits for it, so the permission check reads the applied script. A start that is already in its check when Apply is pressed goes on with the script it checked, or is refused if the file has changed by then.
- Stop ends the reply and the runs it started.
- Run hosts start under the macOS sandbox profile below, and `RunHost::spawn` refuses a configuration that turns it off.

### Run host sandbox (decided in P0-11, 2026-12-22)

The app starts every run host under a macOS sandbox profile, applied with `sandbox-exec` or the `sandbox_init` call it wraps. Apple marks both as deprecated. They work on the tested system. If a macOS release removes them, or once the app is signed, test App Sandbox as the replacement.

```
(version 1)
(allow default)
(deny network*)
(deny appleevent-send)
(deny mach-lookup)
(deny ipc-posix-shm)
(deny iokit-open)
(deny signal (target others))
(deny file-write*)
(allow file-write* (subpath (param "RUN")) (literal "/dev/null") (literal "/dev/dtracehelper"))
(deny process-fork)
(deny process-exec*)
(allow process-exec* (literal (param "HOST")))
(deny file-read-data (subpath "/Users") (subpath "/Volumes"))
(allow file-read-data (subpath (param "ENGINE")) (subpath (param "MISSION")) (subpath (param "RUN")) (subpath (param "HOSTDIR")))
(allow file-read-data (subpath (param "DATA")))
(allow file-read-data (subpath (param "SAMPLES")))
```

Rules for the host:

- Resolve every path through symbolic links first. `bin/GmatConsole` in a GMAT build is a link into the app bundle, and the profile must name the target.
- Point `OUTPUT_PATH` and the log file into the run folder.
- `HOSTDIR` is the folder of the host binary, which may be outside the engine folder. Runs started by `engine-client` complete with this profile.
- `DATA` is the data folder of the user's own GMAT install, read only. It is refused when it is `/`, `/Users`, `/Volumes`, the home folder or a parent of it, when it has no `planetary_ephem` and `gravity` folders, or when its path holds a control character. Without an install it is the engine folder.
- `SAMPLES` is the `samples` folder of the same install, read only, because GMAT opens some files there by relative paths. The same broad folders are refused. Without one it is `DATA`.
- With an install, the host works from `.engine-paths/bin` inside the run folder, where `data` and `samples` link to the install. The links are read only for the host: writes are allowed under `RUN` only, and the sandbox checks the link's target.
- An engine inside an app bundle is reached through `.engine-paths/engine` in the run folder, because GMAT cuts a path at its last `.app`.
- A mission that needs a file outside its folder gets that folder added only after the pre-run check lists it and the user agrees.
- GMAT only warns when an `#Include` file cannot be read ("include file ... was not found"), then runs without it and reports success. Treat that warning as a load failure.

Tested on 2026-12-22 with our native engine build:

| Case | Result |
| --- | --- |
| Mission writes a report in the run folder | Completes |
| Report, XY plot, orbit view and targeter missions with no Mach services, fork, shared memory or IOKit | Complete |
| All 88 sample scripts in the top samples folder, under the whole profile | No outcome differs from a run with only the network denied; 25 complete, 63 need a plugin our build lacks |
| Report path outside the run folder | Refused ("Cannot open report file") |
| `#Include` of a file outside the mission folder | Not read. Without the profile, its line appears in the log |
| Read a file or list a folder under `/Users` outside the three folders | Refused |
| Start another program | Refused |
| Open a TCP connection | Refused |
| Inherited socket pair, the channel to the app | Works |
| Keychain lookup | Fails with a parameter error. Reading a stored item was not tested |

Not covered: CPU, memory and disk use, and reads outside `/Users` and `/Volumes`.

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
- When macOS quits the app while the script editor holds unsaved text, that text is kept in a `recovery/` folder beside the audit log (folder mode 0700, file mode 0600, links refused on both). It is offered when the mission opens again and removed after the next save, Discard or "Use file". A recovery file that cannot be read never stops the mission from opening.
- Sessions and runs stay on disk until the user deletes them. Settings has "Delete this workspace's sessions and runs": it removes the run folders of the open workspace after a confirmation, only while no run is live, and keeps the audit log. A link at `.gmat-rebuild`, `runs` or a run folder refuses the whole delete, and a link inside a run folder is removed without following it. It is not an action, so no agent or MCP client can call it. The audit log gets a line before the delete, one after it, and one when it is refused.
- A settings file that cannot be read is kept aside as `ui-settings.broken*.json`, the page says so, and the cautious values apply: no update check, and "Ask" for new chats.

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
