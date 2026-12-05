#![forbid(unsafe_code)]

//! Pure Rust HTTP/HTTPS client (`rustls`), URL normalization, bounded LRU cache, and Blitz NetProvider.

pub mod cache;
pub mod provider;

use std::sync::Arc;
use std::time::{Duration, Instant};

use data_url::DataUrl;
use thiserror::Error;
use url::Url;
use zen_adblock::AdblockShield;

pub use cache::{BoundedResourceCache, DEFAULT_CACHE_BYTES};
pub use provider::ZenNetProvider;

pub const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) ZenBrowserLite/0.1 PureRust/1.0";

/// Errors produced during top-level page fetches.
#[derive(Debug, Error)]
pub enum NetError {
    #[error("Engellendi ({rule}): {url}")]
    Blocked { url: String, rule: String },
    #[error("Geçersiz URL: {0}")]
    InvalidUrl(String),
    #[error("Ağ hatası: {0}")]
    Transport(#[from] reqwest::Error),
    #[error("Dosya okunamadı: {0}")]
    Io(#[from] std::io::Error),
    #[error("Veri URL çözümlenemedi: {0}")]
    DataUrl(String),
}

/// Completed top-level HTML page fetch.
#[derive(Debug, Clone)]
pub struct FetchedPage {
    pub final_url: String,
    pub status: u16,
    pub content_type: String,
    pub html: String,
    pub elapsed_ms: u64,
    pub bytes_len: usize,
}

/// Shared pure-Rust networking handle (`reqwest` + `rustls` + `AdblockShield` + `BoundedResourceCache`).
#[derive(Clone)]
pub struct ZenNetClient {
    http: reqwest::Client,
    adblock: Arc<AdblockShield>,
    cache: Arc<BoundedResourceCache>,
    runtime: tokio::runtime::Handle,
}

impl ZenNetClient {
    pub fn new(
        adblock: Arc<AdblockShield>,
        cache: Arc<BoundedResourceCache>,
        runtime: tokio::runtime::Handle,
    ) -> Result<Self, NetError> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .cookie_store(true)
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()?;

        Ok(Self {
            http,
            adblock,
            cache,
            runtime,
        })
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub fn adblock(&self) -> &Arc<AdblockShield> {
        &self.adblock
    }

    pub fn cache(&self) -> &Arc<BoundedResourceCache> {
        &self.cache
    }

    pub fn runtime(&self) -> &tokio::runtime::Handle {
        &self.runtime
    }

    /// Blocking wrapper around [`Self::fetch_page_async`].
    pub fn fetch_page(&self, tab_id: u64, raw_url: &str) -> Result<FetchedPage, NetError> {
        self.runtime
            .block_on(self.fetch_page_async(tab_id, raw_url))
    }

    /// Fetches a top-level document asynchronously using `rustls`.
    pub async fn fetch_page_async(
        &self,
        tab_id: u64,
        raw_url: &str,
    ) -> Result<FetchedPage, NetError> {
        let started = Instant::now();
        let parsed = Url::parse(raw_url).map_err(|e| NetError::InvalidUrl(e.to_string()))?;

        if parsed.scheme() == "data" {
            let du = DataUrl::process(raw_url).map_err(|e| NetError::DataUrl(format!("{e:?}")))?;
            let mime = du.mime_type().to_string();
            let (bytes, _) = du
                .decode_to_vec()
                .map_err(|e| NetError::DataUrl(format!("{e:?}")))?;
            let bytes_len = bytes.len();
            let body = String::from_utf8_lossy(&bytes).into_owned();
            let html = if mime.contains("html") {
                body
            } else {
                wrap_plain_text_html(raw_url, &body)
            };
            return Ok(FetchedPage {
                final_url: raw_url.to_string(),
                status: 200,
                content_type: mime,
                html,
                elapsed_ms: started.elapsed().as_millis() as u64,
                bytes_len,
            });
        }

        if parsed.scheme() == "file" {
            let path = parsed
                .to_file_path()
                .map_err(|()| NetError::InvalidUrl(raw_url.to_string()))?;
            let bytes = std::fs::read(&path)?;
            let bytes_len = bytes.len();
            let body = String::from_utf8_lossy(&bytes).into_owned();
            let is_html = path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm")
                });
            let html = if is_html {
                body
            } else {
                wrap_plain_text_html(raw_url, &body)
            };
            return Ok(FetchedPage {
                final_url: raw_url.to_string(),
                status: 200,
                content_type: if is_html {
                    "text/html".to_string()
                } else {
                    "text/plain".to_string()
                },
                html,
                elapsed_ms: started.elapsed().as_millis() as u64,
                bytes_len,
            });
        }

        if let zen_adblock::BlockDecision::Blocked { rule } = self
            .adblock
            .should_block(tab_id, raw_url, raw_url, "document")
        {
            return Err(NetError::Blocked {
                url: raw_url.to_string(),
                rule,
            });
        }

        let resp = self
            .http
            .get(parsed)
            .header(
                reqwest::header::ACCEPT,
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .send()
            .await?;

        let final_url = resp.url().to_string();
        let status = resp.status().as_u16();
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("text/html")
            .to_string();

        let bytes = resp.bytes().await?;
        let bytes_len = bytes.len();

        let ct_lower = content_type.to_ascii_lowercase();
        let html = if ct_lower.starts_with("image/") {
            format!(
                "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title>\
                 <style>body{{margin:0;background:#111215;display:flex;align-items:center;justify-content:center;min-height:100vh;}}\
                 img{{max-width:95vw;max-height:95vh;border-radius:8px;box-shadow:0 8px 32px rgba(0,0,0,0.5);}}</style>\
                 </head><body><img src=\"{}\" alt=\"image\"></body></html>",
                escape_html(&final_url),
                escape_html(&final_url)
            )
        } else if ct_lower.contains("html") || ct_lower.contains("xhtml") {
            String::from_utf8_lossy(&bytes).into_owned()
        } else {
            let text = String::from_utf8_lossy(&bytes);
            wrap_plain_text_html(&final_url, &text)
        };

        Ok(FetchedPage {
            final_url,
            status,
            content_type,
            html,
            elapsed_ms: started.elapsed().as_millis() as u64,
            bytes_len,
        })
    }
}

/// Normalizes address-bar input into a URL (`zen://`, `https://`, `http://`, or DuckDuckGo HTML search).
pub fn normalize_user_input(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "zen://newtab".to_string();
    }

    for scheme in ["zen://", "https://", "http://", "file://", "data:"] {
        if trimmed.starts_with(scheme) {
            return trimmed.to_string();
        }
    }

    if !trimmed.contains(char::is_whitespace) {
        let lower = trimmed.to_ascii_lowercase();
        let host_part = lower.split('/').next().unwrap_or("");
        if host_part == "localhost"
            || host_part.starts_with("localhost:")
            || host_part.starts_with("127.0.0.1")
            || host_part.starts_with("[::1]")
        {
            return format!("http://{trimmed}");
        }

        if host_part.contains('.') || host_part.contains(':') {
            return format!("https://{trimmed}");
        }
    }

    let query: String = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect();
    format!("https://html.duckduckgo.com/html/?q={query}")
}

fn wrap_plain_text_html(title: &str, body: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title>\
         <style>body{{background:#14161b;color:#e5e7eb;font-family:monospace;padding:24px;margin:0;}}\
         pre{{white-space:pre-wrap;word-break:break-word;line-height:1.5;font-size:14px;}}</style>\
         </head><body><pre>{}</pre></body></html>",
        escape_html(title),
        escape_html(body)
    )
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_traits::net::{BoxedHandler, NetCallback, NetHandler, NetProvider, Request};
    use bytes::Bytes;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn normalizes_urls_localhost_and_search_queries() {
        assert_eq!(normalize_user_input("zen://memory"), "zen://memory");
        assert_eq!(
            normalize_user_input("https://rust-lang.org"),
            "https://rust-lang.org"
        );
        assert_eq!(normalize_user_input("example.com"), "https://example.com");
        assert_eq!(
            normalize_user_input("localhost:8080/api"),
            "http://localhost:8080/api"
        );
        assert_eq!(
            normalize_user_input("127.0.0.1:3000"),
            "http://127.0.0.1:3000"
        );
        assert_eq!(
            normalize_user_input("rust web engine"),
            "https://html.duckduckgo.com/html/?q=rust+web+engine"
        );
        assert_eq!(normalize_user_input("   "), "zen://newtab");
    }

    #[test]
    fn bounded_lru_cache_enforces_budget_and_evicts() {
        let cache = BoundedResourceCache::new(100);
        // max single item = 25 bytes
        cache.insert("too-big".to_string(), Bytes::from(vec![b'x'; 26]));
        assert_eq!(cache.entry_count(), 0);

        cache.insert("a".to_string(), Bytes::from(vec![b'a'; 25]));
        cache.insert("b".to_string(), Bytes::from(vec![b'b'; 25]));
        cache.insert("c".to_string(), Bytes::from(vec![b'c'; 25]));
        cache.insert("d".to_string(), Bytes::from(vec![b'd'; 25]));
        assert_eq!(cache.current_bytes(), 100);

        // Touch "a" so "b" becomes LRU
        assert!(cache.get("a").is_some());
        cache.insert("e".to_string(), Bytes::from(vec![b'e'; 25]));
        assert_eq!(cache.current_bytes(), 100);
        assert!(cache.get("a").is_some());
        assert!(cache.get("b").is_none());
    }

    #[test]
    fn data_url_page_fetch_decodes_cleanly() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let shield = Arc::new(AdblockShield::new());
        let cache = Arc::new(BoundedResourceCache::default());
        let client = ZenNetClient::new(shield, cache, rt.handle().clone()).unwrap();

        let page = client
            .fetch_page(1, "data:text/html,<h1>Selam%20Rust</h1>")
            .unwrap();
        assert_eq!(page.status, 200);
        assert!(page.html.contains("<h1>Selam Rust</h1>"));
    }

    struct CountingHandler(Arc<AtomicUsize>);
    impl NetHandler<blitz_dom::net::Resource> for CountingHandler {
        fn bytes(
            self: Box<Self>,
            doc_id: usize,
            bytes: Bytes,
            callback: blitz_traits::net::SharedCallback<blitz_dom::net::Resource>,
        ) {
            self.0.fetch_add(bytes.len(), Ordering::Relaxed);
            callback.call(doc_id, Ok(blitz_dom::net::Resource::None));
        }
    }

    struct DummyCb;
    impl NetCallback<blitz_dom::net::Resource> for DummyCb {
        fn call(&self, _doc_id: usize, _res: Result<blitz_dom::net::Resource, Option<String>>) {}
    }

    #[test]
    fn provider_blocks_ad_urls_before_network() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let shield = Arc::new(AdblockShield::new());
        let cache = Arc::new(BoundedResourceCache::default());
        let client = ZenNetClient::new(Arc::clone(&shield), cache, rt.handle().clone()).unwrap();

        let provider = ZenNetProvider::new(42, "https://example.com/", client, Arc::new(DummyCb));
        let received = Arc::new(AtomicUsize::new(0));
        let req = Request::get(Url::parse("https://doubleclick.net/ad.js").unwrap());
        let handler: BoxedHandler<blitz_dom::net::Resource> =
            Box::new(CountingHandler(Arc::clone(&received)));

        provider.fetch(1, req, handler);
        assert_eq!(received.load(Ordering::Relaxed), 0);
        assert_eq!(shield.tab_stats(42).blocked_count, 1);
    }
}
