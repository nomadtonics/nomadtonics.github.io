//! Backend gif module (split from relay main, behaviour unchanged).

use crate::*;

// ---------- GIF/sticker provider proxy (v23, Giphy-only tray v24) ----------
// Free third-party GIF search (Tenor or Giphy) with the API key
// held server-side only (TENOR_API_KEY / GIPHY_API_KEY env). The
// client never sees the key and never hotlinks the provider:
// previews and the chosen GIF are fetched through /api/gif/media
// (host-allowlisted, size-capped), then the client embeds the
// bytes in the encrypted message like any other media. Without a
// key configured the endpoints report configured:false and the
// client shows a graceful not-set-up state (Create sticker /
// recents / favourites / upload still work). See docs/GIFS.md.

pub(crate) fn gif_provider() -> Option<(&'static str, String)> {
    if let Ok(k) = std::env::var("TENOR_API_KEY") {
        if !k.trim().is_empty() {
            return Some(("tenor", k.trim().to_string()));
        }
    }
    if let Ok(k) = std::env::var("GIPHY_API_KEY") {
        if !k.trim().is_empty() {
            return Some(("giphy", k.trim().to_string()));
        }
    }
    None
}

pub(crate) fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub(crate) fn gif_http() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        let mut builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(8))
            .user_agent("nocturne-relay/0.1");
        // Honour an egress proxy when the host provides one
        // (local dev VM); Render connects directly.
        if let Ok(proxy) = std::env::var("HTTPS_PROXY").or_else(|_| std::env::var("https_proxy")) {
            if let Ok(proxy) = reqwest::Proxy::all(&proxy) {
                builder = builder.proxy(proxy);
            }
        }
        builder.build().expect("gif http client")
    })
}

/// Small response cache so repeated chip taps don't burn the free
/// quota or relay memory: 64 entries, 10-minute TTL.
pub(crate) fn gif_cache() -> &'static Mutex<HashMap<String, (std::time::Instant, Value)>> {
    static CACHE: std::sync::OnceLock<Mutex<HashMap<String, (std::time::Instant, Value)>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn media_proxy_url(original: &str) -> String {
    format!("/api/gif/media?u={}", pct_encode(original))
}

pub(crate) fn parse_tenor(v: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(results) = v.get("results").and_then(Value::as_array) {
        for r in results {
            let formats = r.get("media_formats");
            let tiny = formats.and_then(|f| f.get("tinygif"));
            let full = formats.and_then(|f| f.get("gif"));
            let (Some(tiny_url), Some(full_url)) = (
                tiny.and_then(|t| t.get("url")).and_then(Value::as_str),
                full.and_then(|t| t.get("url")).and_then(Value::as_str),
            ) else {
                continue;
            };
            let dims = tiny.and_then(|t| t.get("dims")).and_then(Value::as_array);
            out.push(json!({
                "id": r.get("id").and_then(Value::as_str).unwrap_or_default(),
                "title": r.get("content_description").and_then(Value::as_str).unwrap_or_default(),
                "preview": media_proxy_url(tiny_url),
                "url": media_proxy_url(full_url),
                "width": dims.and_then(|d| d.first()).and_then(Value::as_u64).unwrap_or(200),
                "height": dims.and_then(|d| d.get(1)).and_then(Value::as_u64).unwrap_or(200),
            }));
        }
    }
    out
}

pub(crate) fn parse_giphy(v: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(results) = v.get("data").and_then(Value::as_array) {
        for r in results {
            let images = r.get("images");
            // Preview: small rendition under the 1.2MB proxy cap
            // (fixed_width 200w often exceeds it -> 413 broken tiles).
            let mut preview = None;
            for key in [
                "fixed_width_small",
                "preview_gif",
                "fixed_height_small",
                "fixed_width",
            ] {
                if let Some(img) = images.and_then(|i| i.get(key)) {
                    let size = img
                        .get("size")
                        .and_then(Value::as_str)
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(u64::MAX);
                    if img.get("url").and_then(Value::as_str).is_some() && size <= 1_000_000 {
                        preview = Some(img);
                        break;
                    }
                }
            }
            let preview = preview
                .or_else(|| images.and_then(|i| i.get("fixed_width_small")))
                .or_else(|| images.and_then(|i| i.get("fixed_width")));
            let Some(preview_url) = preview.and_then(|p| p.get("url")).and_then(Value::as_str)
            else {
                continue;
            };
            // Send rendition: smallest of downsized/fixed_width that
            // fits the client's 900 KB envelope cap, else smallest.
            let mut candidates: Vec<(u64, &str)> = Vec::new();
            for key in ["downsized", "fixed_width", "fixed_height"] {
                if let Some(img) = images.and_then(|i| i.get(key)) {
                    if let Some(url) = img.get("url").and_then(Value::as_str) {
                        let size = img
                            .get("size")
                            .and_then(Value::as_str)
                            .and_then(|s| s.parse::<u64>().ok())
                            .unwrap_or(u64::MAX);
                        candidates.push((size, url));
                    }
                }
            }
            candidates.sort_by_key(|(size, _)| *size);
            let send_url = candidates
                .iter()
                .find(|(size, _)| *size <= 900_000)
                .or_else(|| candidates.first())
                .map(|(_, url)| *url)
                .unwrap_or(preview_url);
            out.push(json!({
                "id": r.get("id").and_then(Value::as_str).unwrap_or_default(),
                "title": r.get("title").and_then(Value::as_str).unwrap_or_default(),
                "preview": media_proxy_url(preview_url),
                "url": media_proxy_url(send_url),
                "width": preview.and_then(|p| p.get("width")).and_then(Value::as_str)
                    .and_then(|s| s.parse::<u64>().ok()).unwrap_or(200),
                "height": preview.and_then(|p| p.get("height")).and_then(Value::as_str)
                    .and_then(|s| s.parse::<u64>().ok()).unwrap_or(200),
            }));
        }
    }
    out
}

pub(crate) async fn media_fetch(kind: &str, query: Option<&str>) -> Response {
    let Some((provider, key)) = gif_provider() else {
        return Json(json!({"configured": false, "provider": null, "results": []})).into_response();
    };
    let cache_key = format!("{kind}:{provider}:{}", query.unwrap_or(""));
    if let Ok(cache) = gif_cache().lock() {
        if let Some((at, value)) = cache.get(&cache_key) {
            if at.elapsed() < std::time::Duration::from_secs(600) {
                return Json(value.clone()).into_response();
            }
        }
    }
    // Giphy stickers are a separate endpoint family; Tenor has no
    // sticker API, so sticker search reports not-configured there
    // and the client keeps its local packs.
    if kind == "sticker" && provider != "giphy" {
        return Json(json!({"configured": false, "provider": provider, "results": []}))
            .into_response();
    }
    let url = match (provider, kind, query) {
        ("tenor", _, Some(q)) => format!(
            "https://tenor.googleapis.com/v2/search?q={}&key={}&client_key=nocturne&limit=24&media_filter=tinygif,gif&contentfilter=medium",
            pct_encode(q), pct_encode(&key)),
        ("tenor", _, None) => format!(
            "https://tenor.googleapis.com/v2/featured?key={}&client_key=nocturne&limit=24&media_filter=tinygif,gif&contentfilter=medium",
            pct_encode(&key)),
        (_, "sticker", Some(q)) => format!(
            "https://api.giphy.com/v1/stickers/search?api_key={}&q={}&limit=24&rating=pg-13",
            pct_encode(&key), pct_encode(q)),
        (_, "sticker", None) => format!(
            "https://api.giphy.com/v1/stickers/trending?api_key={}&limit=24&rating=pg-13",
            pct_encode(&key)),
        (_, _, Some(q)) => format!(
            "https://api.giphy.com/v1/gifs/search?api_key={}&q={}&limit=24&rating=pg-13",
            pct_encode(&key), pct_encode(q)),
        (_, _, None) => format!(
            "https://api.giphy.com/v1/gifs/trending?api_key={}&limit=24&rating=pg-13",
            pct_encode(&key)),
    };
    let body = match gif_http().get(&url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.text().await {
            Ok(t) if t.len() <= 2_000_000 => t,
            _ => return (StatusCode::BAD_GATEWAY,
                Json(json!({"configured": true, "provider": provider, "error": "provider response too large", "results": []}))).into_response(),
        },
        Ok(resp) => {
            // Status only — never log the URL, it carries the key.
            eprintln!("gif provider {provider} HTTP {}", resp.status());
            return (StatusCode::BAD_GATEWAY,
                Json(json!({"configured": true, "provider": provider, "error": "provider request failed", "results": []}))).into_response();
        }
        Err(e) => {
            // Sanitized: strip the key (and any proxy creds in
            // env-derived text) before logging the error chain.
            let mut msg = format!("{e:?}");
            msg = msg.replace(&key, "<key>");
            if let Ok(proxy) = std::env::var("HTTPS_PROXY") {
                msg = msg.replace(&proxy, "<proxy>");
            }
            eprintln!("gif provider {provider} request error: {msg}");
            return (StatusCode::BAD_GATEWAY,
                Json(json!({"configured": true, "provider": provider, "error": "provider request failed", "results": []}))).into_response();
        }
    };
    let parsed: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
    let results = if provider == "tenor" {
        parse_tenor(&parsed)
    } else {
        parse_giphy(&parsed)
    };
    let value = json!({"configured": true, "provider": provider, "results": results});
    if let Ok(mut cache) = gif_cache().lock() {
        if cache.len() >= 64 {
            cache.clear();
        }
        cache.insert(cache_key, (std::time::Instant::now(), value.clone()));
    }
    Json(value).into_response()
}

pub(crate) async fn gif_trending() -> Response {
    media_fetch("gif", None).await
}

pub(crate) async fn sticker_trending() -> Response {
    media_fetch("sticker", None).await
}

pub(crate) async fn sticker_search(Query(params): Query<HashMap<String, String>>) -> Response {
    let q = params
        .get("q")
        .map(|s| s.trim().chars().take(80).collect::<String>())
        .unwrap_or_default();
    if q.is_empty() {
        return media_fetch("sticker", None).await;
    }
    media_fetch("sticker", Some(&q)).await
}

pub(crate) async fn gif_search(Query(params): Query<HashMap<String, String>>) -> Response {
    let q = params
        .get("q")
        .map(|s| s.trim().chars().take(80).collect::<String>())
        .unwrap_or_default();
    if q.is_empty() {
        return media_fetch("gif", None).await;
    }
    media_fetch("gif", Some(&q)).await
}

/// Only provider media hosts may be proxied — this endpoint must
/// never become an open fetch/SSRF relay.
pub(crate) fn gif_media_host_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest
        .split('/')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    host == "media.tenor.com"
        || host.ends_with(".tenor.com")
        || host == "i.giphy.com"
        || (host.starts_with("media") && host.ends_with(".giphy.com"))
}

pub(crate) async fn gif_media(Query(params): Query<HashMap<String, String>>) -> Response {
    let Some(url) = params.get("u") else {
        return (StatusCode::BAD_REQUEST, "missing u").into_response();
    };
    if url.len() > 600 || !gif_media_host_allowed(url) {
        return (StatusCode::FORBIDDEN, "host not allowed").into_response();
    }
    let resp = match gif_http().get(url).send().await {
        Ok(r) if r.status().is_success() => r,
        _ => return (StatusCode::BAD_GATEWAY, "fetch failed").into_response(),
    };
    let content_type = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/gif")
        .to_string();
    if !content_type.starts_with("image/") {
        return (StatusCode::UNSUPPORTED_MEDIA_TYPE, "not an image").into_response();
    }
    // Stream with a hard cap so a huge GIF can't blow relay memory.
    let mut stream = resp.bytes_stream();
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(bytes) => {
                if buf.len() + bytes.len() > 1_200_000 {
                    return (StatusCode::PAYLOAD_TOO_LARGE, "gif too large").into_response();
                }
                buf.extend_from_slice(&bytes);
            }
            Err(_) => return (StatusCode::BAD_GATEWAY, "fetch failed").into_response(),
        }
    }
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=86400".to_string()),
        ],
        buf,
    )
        .into_response()
}
