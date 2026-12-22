//! Tests for how the agent finds its provider. No network and no Keychain: a temp settings
//! folder, a `MemoryKeyStore`, and a provider that is passed in.

use std::sync::Arc;

use providers::Provider;

use crate::{agent_jobs::resolve_provider, provider_settings_store_tests::Fixture};

#[test]
fn no_storage_says_what_to_do_and_gives_no_provider() {
    let err = resolve_provider(None, None).err().expect("no provider");
    assert!(err.contains("not set up"), "unexpected message: {err}");
}

#[test]
fn no_selected_provider_says_to_open_settings() {
    let fixture = Fixture::new("agent-no-selection");
    let err = resolve_provider(Some(fixture.storage.clone()), None)
        .err()
        .expect("no provider");
    assert!(
        err.contains("No provider is selected"),
        "unexpected message: {err}"
    );
    assert!(
        !err.contains("fake"),
        "message must not carry key text: {err}"
    );
}

#[test]
fn injected_provider_is_used_as_given() {
    let injected: Arc<dyn Provider> = Arc::new(NoopProvider);
    let resolved = resolve_provider(None, Some(Arc::clone(&injected)));
    let provider = resolved.expect("injected provider");
    assert!(Arc::ptr_eq(&provider, &injected));
}

/// A provider that is never called. Only its identity matters in these tests.
struct NoopProvider;

impl Provider for NoopProvider {
    fn stream<'a>(
        &'a self,
        _messages: &'a [providers::Message],
        _tools: &'a [providers::ToolDef],
    ) -> futures::future::BoxFuture<'a, Result<providers::EventStream<'a>, providers::ProviderError>>
    {
        Box::pin(async { Err(providers::ProviderError::IncompleteStream) })
    }
}
