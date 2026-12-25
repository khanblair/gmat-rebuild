# Libraries

Versions and licences were read from the registries on 2026-12-22. The lockfile will hold exact pins.

## Rules for adding a library

Check this file first. A new library needs a clear need, an active project, a licence compatible with ours (MIT, Apache-2.0, BSD, MPL-2.0; EPL-2.0 also for native libraries such as IPOPT, and NASA's `IPOPTWrapper.cpp` is EPL), acceptable size and no overlap with an approved one. Add the entry in the same change as the install, and ask the owner before adding an unlisted one. Fetch current docs before relying on memory of an API.

## Approved

| Area | Library | Version | Use and reason |
| --- | --- | --- | --- |
| Interface | `gpui-kit` | 1 | GPUI plus components, code editor, dock, tree. Apache-2.0 |
| Async | `tokio` | 1 | Processes, sockets, HTTP |
| Data | `serde`, `serde_json` | 1 | Protocol and settings |
| Errors | `thiserror`, `anyhow` | 2, 1 | Typed errors in libraries; context in binaries |
| Logging | `tracing` | 0.1 | Structured logs with redaction |
| Database | `rusqlite` | 0.44 | Sessions and run index, no server |
| Secrets | `security-framework` | 3 | macOS Keychain. Already in the build, so no wrapper crate is added |
| Digests | `sha2` | 0.10 | Argument digests in the audit log. MIT or Apache-2.0 |
| MCP | `rmcp` | 3 | Official Rust MCP SDK |
| HTTP | `reqwest` | 0.13 | Provider calls if written by hand |
| Parsing | `tree-sitter` | 0.27 | GMAT script highlighting and outline |
| Solvers | Yukon (in GMAT), IPOPT | R2026a, 3.14 | Open optimizers for stand-ins and optimal control. IPOPT is EPL-2.0; confirm the licence of its linear solver (MUMPS or SPRAL) before shipping |
| Optimal control | CSALT (in GMAT source) | R2026a | Apache-2.0 |
| Testing | `insta`, `criterion` | 1, 0.8 | Snapshots, benchmarks |
| Dev tools | `cargo-nextest`, `cargo-deny`, `cargo-llvm-cov` | 0.9, 0.22, 0.9 | Tests, dependency rules, coverage |
| Native | GMAT, Xerces-C, CSPICE, SWIG | R2026a, 3.2.2, N0067, 4.4.1 | Versions from GMAT's build script. SWIG only for its API |
| Phone (v2) | Expo, React Native, `expo-secure-store`, `expo-camera`, `expo-local-authentication`, `expo-notifications`, `react-native-zeroconf` | 58, 0.89, 58, 58, 58, 58, 0.17 | All MIT |

## Usage notes and gotchas

- **`gpui-kit`:** needs Rust 1.100 or newer (`gpui-macros` uses `str::trim_prefix`). Depend on it alone. It pins and re-exports the matching GPUI (0.3.0). Do not add `gpui` directly. GPUI is before 1.0, so upgrades can break. It caps a window at one frame per 33 ms in Low Power Mode and when unfocused (`WindowOptions::low_power_frame_interval`, `inactive_frame_interval`): the app keeps those caps, benchmarks set them to `None`.
- **Code editor:** the `Editor` element sets `readonly` on every render, so pass `.readonly(..)` each time; `set_readonly` alone is undone. The widget also binds Cmd+F and the indent keys, so take them with `capture_action`.
- **Claude:** use Anthropic's own Messages API, not an OpenAI-compatible endpoint. Set effort explicitly. Return thinking blocks unchanged and keep history append-only. Do not force `tool_choice`. Ask for server-side refusal fallbacks and check `stop_reason` before reading content.
- **OpenAI:** use the [Responses API](https://developers.openai.com/api/docs/guides/migrate-to-responses).
- **DeepSeek:** in requests with tools, send `reasoning_content` back on later turns or the API returns 400 ([thinking mode](https://api-docs.deepseek.com/guides/thinking_mode/)).
- **Gemini:** its [OpenAI-compatible endpoint](https://aistudio.google.com/docs/openai) is labelled beta. Thought blocks must be sent back unchanged on the native API.
- **OpenRouter:** keep every returned item, in order, including reasoning items ([best practices](https://openrouter.ai/docs/guides/features/tool-calling-best-practices)).
- **All providers:** store each reply's provider data as received. Never rebuild history from plain text. Model IDs come from settings or from the provider's own model list, not from code. The exceptions are the aliases `openrouter/auto` and `gemini-flash-latest`, and the name rules in `providers/src/model_list.rs` that pick a default.
- **`rmcp`:** tools are generated from the action registry, never written twice.
- **`security-framework`:** read a key only when making a request.
- **GMAT:** one engine state per process. The startup file uses paths relative to the working folder.

## Open library decisions

| Need | Candidates | Blocks | Owner |
| --- | --- | --- | --- |
| Provider layer (Q3) | `genai` 0.7.7 behind our `Provider` trait (spike D, mock servers only). Gaps: no `is_error` on tool results; OpenAI replay drops reasoning item `id` and `summary`; streaming HTTP errors need unwrapping; repeats made-up Gemini call IDs | P1-08 | Maintainer, after live calls |
| 3D rendering (Q4) | Metal or `wgpu` 31 into a pixel buffer; `gpui-webview` with a web 3D library; separate window | P2-03 | Maintainer, spike C |
| Host connection | Unix sockets from `tokio`; `interprocess` 2 | P1-01 | Maintainer |

## Banned

| Library | Why | Use instead |
| --- | --- | --- |
| `nyx-space` (Nyx) | AGPL-3.0 | The GMAT engine |
| HSL solvers (VF13, MA27 and others) in our builds | [HSL licence](https://www.hsl.rl.ac.uk/licensing.html) forbids redistribution | Yukon; IPOPT with MUMPS or SPRAL |
| SNOPT in our builds | Commercial | Yukon, IPOPT |
| Any GPL-only crate, including Slint under GPL | Licence obligations | A permissive crate |
| Direct `gpui` dependency | Version clash with `gpui-kit` | `gpui-kit` |
| A second interface toolkit on desktop | Two designs, two bugs | GPUI Kit |
| OpenAI-compatible shim for Claude | Loses features | The Messages API |
