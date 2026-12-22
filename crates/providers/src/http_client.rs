//! HTTP client handed to `genai` for every provider.
//!
//! Two rules keep API keys on the intended host:
//! - Redirects are never followed. `reqwest` drops `Authorization` on a
//!   cross-host redirect but not key headers such as `x-api-key`.
//! - A loopback base URL never uses a proxy, so the request and its key stay
//!   on the machine. Other hosts keep the proxy settings from the builder.

use genai::WebConfig;

use crate::ProviderError;
use crate::settings::base_url_is_loopback;

/// Build the `reqwest` client for one provider.
///
/// `builder` may already carry settings such as a proxy. The loopback rule
/// overrides them for a loopback `base_url`. `genai`'s default `WebConfig` is
/// applied first so its timeouts, pooling and HTTP/2 settings are kept.
pub(crate) fn build_http_client(
    builder: reqwest::ClientBuilder,
    base_url: Option<&str>,
) -> Result<reqwest::Client, ProviderError> {
    let mut builder = WebConfig::default()
        .apply_to_builder(builder)
        .redirect(reqwest::redirect::Policy::none());
    if base_url.is_some_and(base_url_is_loopback) {
        builder = builder.no_proxy();
    }
    builder.build().map_err(|err| ProviderError::Request {
        status: None,
        message: err.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use super::*;

    /// Answer every connection on a local listener with `response` and count them.
    fn serve(response: &'static str) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local listener");
        let addr = listener.local_addr().expect("local addr");
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                counter.fetch_add(1, Ordering::SeqCst);
                answer(stream, response);
            }
        });
        (format!("http://{addr}"), hits)
    }

    fn answer(mut stream: TcpStream, response: &str) {
        let mut buf = [0u8; 4096];
        let _ = stream.read(&mut buf);
        let _ = stream.write_all(response.as_bytes());
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime")
    }

    const OK: &str = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
    const BAD_GATEWAY: &str =
        "HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

    #[test]
    fn loopback_base_url_bypasses_proxy_set_on_builder() {
        let (origin, origin_hits) = serve(OK);
        let (proxy, proxy_hits) = serve(BAD_GATEWAY);
        let builder = reqwest::Client::builder()
            .proxy(reqwest::Proxy::all(proxy.as_str()).expect("proxy url"));
        let client = build_http_client(builder, Some(&origin)).expect("client");

        let resp = runtime()
            .block_on(client.get(format!("{origin}/v1/models")).send())
            .expect("request reaches origin");

        assert_eq!(resp.status(), 200);
        assert_eq!(origin_hits.load(Ordering::SeqCst), 1);
        assert_eq!(proxy_hits.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn non_loopback_base_url_keeps_proxy_from_builder() {
        let (proxy, proxy_hits) = serve(BAD_GATEWAY);
        let builder = reqwest::Client::builder()
            .proxy(reqwest::Proxy::all(proxy.as_str()).expect("proxy url"));
        let client = build_http_client(builder, Some("https://api.example.test")).expect("client");

        // The request goes to the local proxy only; the target name is never resolved.
        let resp = runtime()
            .block_on(client.get("http://api.example.test/v1/models").send())
            .expect("proxy answers");

        assert_eq!(resp.status(), 502);
        assert_eq!(proxy_hits.load(Ordering::SeqCst), 1);
    }
}
