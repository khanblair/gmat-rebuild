# Task P1-08 fix: keys must not leave for another host

Worker: fix run on `crates/providers`.

## Files you may edit

`crates/providers/src/**` and `crates/providers/tests/**`. The manifest is done: `reqwest` 0.13 (no default features; the features `genai` enables are shared) is a direct dependency. Add no others. No `unsafe`. Every file stays at 500 lines or fewer.

## Findings

1. A base URL on a loopback address with `http` still goes through a proxy set in the environment, which sends the request and the key off the machine.
2. The HTTP client follows redirects. `reqwest` drops `Authorization` across hosts but not key headers such as `x-api-key` or `x-goog-api-key`, so a redirect can hand a key to another host.

## Choices

Build the `reqwest` client yourself and pass it with `genai`'s `ClientBuilder::with_reqwest` (read `genai` 0.7.7 under the cargo registry with `cat`, `grep` or `rg`). Follow no redirects for any provider. Use no proxy when the base URL host is loopback (reuse the loopback check in `settings.rs`); other hosts keep the system proxy. Check that timeouts or settings `genai` puts on its own default client are not lost.

## Done when

- A test with a local listener shows that a redirect answer is not followed and the second address gets no request.
- A test shows that a loopback base URL reaches the server even when the client builder was given a proxy first, and the proxy gets nothing.
- Do not set environment variables in tests. The earlier tests pass.

## Checks (only these)

`cargo fmt -p providers -- --check`, `cargo test -p providers --offline`, `cargo clippy -p providers --all-targets --offline -- -D warnings`. Never run ignored tests: one of them changes the system Keychain.
