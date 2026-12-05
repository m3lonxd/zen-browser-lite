#![forbid(unsafe_code)]

use std::sync::{Arc, RwLock};

use blitz_dom::net::Resource;
use blitz_traits::net::{Body, BoxedHandler, NetProvider, Request, SharedCallback};
use bytes::Bytes;
use data_url::DataUrl;
use tracing::{debug, warn};

use crate::ZenNetClient;

/// `blitz_traits::net::NetProvider` implementation backed by `ZenNetClient` (`rustls` + `adblock` + bounded LRU cache).
pub struct ZenNetProvider {
    tab_id: u64,
    source_url: Arc<RwLock<String>>,
    client: ZenNetClient,
    callback: SharedCallback<Resource>,
}

impl ZenNetProvider {
    pub fn new(
        tab_id: u64,
        source_url: impl Into<String>,
        client: ZenNetClient,
        callback: SharedCallback<Resource>,
    ) -> Self {
        Self {
            tab_id,
            source_url: Arc::new(RwLock::new(source_url.into())),
            client,
            callback,
        }
    }

    pub fn set_source_url(&self, url: impl Into<String>) {
        if let Ok(mut guard) = self.source_url.write() {
            *guard = url.into();
        }
    }
}

impl NetProvider<Resource> for ZenNetProvider {
    fn fetch(&self, doc_id: usize, request: Request, handler: BoxedHandler<Resource>) {
        let url_str = request.url.to_string();
        let res_type = infer_resource_type(&request.url);
        let source_url = self
            .source_url
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();

        if self
            .client
            .adblock()
            .should_block(self.tab_id, &url_str, &source_url, res_type)
            .is_blocked()
        {
            debug!(tab_id = self.tab_id, url = %url_str, res_type, "adblock dropped resource request");
            return;
        }

        if request.url.scheme() == "data" {
            if let Ok(parsed) = DataUrl::process(&url_str)
                && let Ok((decoded, _)) = parsed.decode_to_vec()
            {
                handler.bytes(doc_id, Bytes::from(decoded), Arc::clone(&self.callback));
            }
            return;
        }

        if request.url.scheme() == "file" {
            if let Ok(path) = request.url.to_file_path()
                && let Ok(bytes) = std::fs::read(path)
            {
                handler.bytes(doc_id, Bytes::from(bytes), Arc::clone(&self.callback));
            }
            return;
        }

        let is_get = request.method == http::Method::GET;
        if is_get && let Some(cached) = self.client.cache().get(&url_str) {
            handler.bytes(doc_id, cached, Arc::clone(&self.callback));
            return;
        }

        let client = self.client.clone();
        let callback = Arc::clone(&self.callback);
        let method = request.method;
        let headers = request.headers;
        let body_bytes = match request.body {
            Body::Bytes(b) => Some(b),
            Body::Form(form) => {
                let encoded = form
                    .iter()
                    .map(|entry| {
                        format!(
                            "{}={}",
                            url::form_urlencoded::byte_serialize(entry.name.as_bytes())
                                .collect::<String>(),
                            url::form_urlencoded::byte_serialize(entry.value.as_ref().as_bytes())
                                .collect::<String>()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("&");
                Some(Bytes::from(encoded))
            }
            Body::Empty => None,
        };

        self.client.runtime().spawn(async move {
            let mut req = client.http().request(method, &url_str).headers(headers);
            if let Some(b) = body_bytes {
                req = req.body(b);
            }
            match req.send().await {
                Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                    Ok(bytes) => {
                        if is_get {
                            client.cache().insert(url_str, bytes.clone());
                        }
                        handler.bytes(doc_id, bytes, callback);
                    }
                    Err(err) => {
                        warn!(url = %url_str, %err, "failed reading subresource body");
                    }
                },
                Ok(resp) => {
                    debug!(url = %url_str, status = %resp.status(), "subresource non-2xx status");
                }
                Err(err) => {
                    debug!(url = %url_str, %err, "subresource fetch error");
                }
            }
        });
    }
}

fn infer_resource_type(url: &url::Url) -> &'static str {
    let path = url.path().to_ascii_lowercase();
    if path.ends_with(".css") {
        "stylesheet"
    } else if path.ends_with(".png")
        || path.ends_with(".jpg")
        || path.ends_with(".jpeg")
        || path.ends_with(".webp")
        || path.ends_with(".gif")
        || path.ends_with(".svg")
        || path.ends_with(".ico")
        || path.ends_with(".avif")
    {
        "image"
    } else if path.ends_with(".woff2")
        || path.ends_with(".woff")
        || path.ends_with(".ttf")
        || path.ends_with(".otf")
    {
        "font"
    } else if path.ends_with(".js") || path.ends_with(".mjs") {
        "script"
    } else {
        "other"
    }
}
