//! Nocturne relay — a deliberately "dumb" Axum server.
//!
//! It stores only public identity bundles, one-time prekeys (public
//! halves, handed out once) and encrypted envelopes (ciphertext it
//! cannot read). No accounts, no registration: an identity exists the
//! moment a device generates its keys.
//!
//! It also serves the Nocturne web app at `/`, so one URL is the
//! whole system. Live delivery is over WebSocket
//! (`/v1/ws/:recipient_id`); HTTP polling remains as a fallback.
//!
//! Persistence: when `DATABASE_URL` is set, the relay state snapshot
//! (bundles, prekeys, queued envelopes, invites, encrypted history
//! backup, push subscriptions) is stored in Postgres, so it survives
//! host spin-down/redeploys. Without it, state falls back to a local
//! JSON file (`NOCTURNE_STATE_FILE`) for development.
//!
//! Writes that mutate an identity's own resources (bundle, prekeys,
//! invites, history, push subscription) and reads that drain its
//! queue/history require an Ed25519 request signature from that
//! identity (see `nocturne_coreclient::verify_relay_request`). Envelope
//! submission stays unauthenticated on purpose: signing it would
//! reveal the sender to the relay and break sealed sender. It is
//! instead size/type validated, recipient-checked and rate limited;
//! the sender is authenticated inside the ciphertext (envelope v2).

use axum::{
    body::Bytes,
    extract::connect_info::ConnectInfo,
    extract::DefaultBodyLimit,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use nocturne_coreclient::{verify_relay_request, PrekeyPublic, PublicBundle};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::broadcast;
use tower_http::cors::{Any, CorsLayer};

pub mod assets;
pub mod auth;
pub mod delivery;
pub mod gif;
pub mod push;
pub mod queue;
pub mod state;

pub(crate) use assets::*;
pub(crate) use auth::*;
pub(crate) use delivery::*;
pub(crate) use gif::*;
pub(crate) use push::*;
pub(crate) use queue::*;
pub(crate) use state::*;

pub async fn run() {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8787);
    // Load persisted state: Postgres when DATABASE_URL is set (this
    // is what survives Render spin-down/redeploys), otherwise the
    // local JSON file. If the database is empty/unreachable but a
    // local file exists, load the file and seed the database with it.
    let shared = Shared::default();
    let database_url = std::env::var("DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty());
    let mut restored: Option<Persisted> = None;
    if let Some(url) = &database_url {
        let _ = PERSISTENCE_MODE.set("postgres");
        spawn_database_writer(url.clone());
        restored = database_load(url).await;
        if restored.is_some() {
            println!("restored relay state from Postgres (DATABASE_URL)");
        }
    } else {
        let _ = PERSISTENCE_MODE.set("local-file");
    }
    if restored.is_none() {
        if let Ok(raw) = std::fs::read_to_string(state_file()) {
            if let Ok(saved) = serde_json::from_str::<Persisted>(&raw) {
                println!("restored relay state from {}", state_file());
                restored = Some(saved);
            }
        }
    }
    if let Some(saved) = restored {
        {
            let mut inner = shared.lock().unwrap();
            inner.bundles = saved.bundles;
            inner.prekeys = saved.prekeys;
            inner.envelopes = saved.envelopes;
            inner.invites = saved.invites;
            inner.history = saved.history;
            inner.push_subs = saved.push_subs;
            enforce_bounds(&mut inner);
        }
        // Seed/refresh the database with whatever we restored, so a
        // file-only state migrates into Postgres on first deploy.
        if database_url.is_some() {
            let inner = shared.lock().unwrap();
            persist(&inner);
        }
    }
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);
    let app = Router::new()
        .route("/", get(|| async { no_cache_html(RUST_HTML) }))
        .route("/legacy", get(|| async { no_cache_html(APP_HTML) }))
        .route("/index.html", get(|| async { no_cache_html(APP_HTML) }))
        .route(
            "/manifest.webmanifest",
            get(|| async {
                (
                    [
                        (header::CONTENT_TYPE, "application/manifest+json"),
                        (header::CACHE_CONTROL, "no-cache"),
                    ],
                    MANIFEST,
                )
            }),
        )
        .route(
            "/sw.js",
            get(|| async {
                (
                    [
                        (header::CONTENT_TYPE, "text/javascript"),
                        (header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
                        (
                            header::HeaderName::from_static("service-worker-allowed"),
                            "/",
                        ),
                    ],
                    SERVICE_WORKER,
                )
            }),
        )
        .route(
            "/icon-192.png",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/png")],
                    decode_b64(ICON_192_B64),
                )
            }),
        )
        .route(
            "/icon-512.png",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/png")],
                    decode_b64(ICON_512_B64),
                )
            }),
        )
        .route(
            "/icon-180.png",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/png")],
                    decode_b64(ICON_180_B64),
                )
            }),
        )
        .route(
            "/icon.svg",
            get(|| async { ([(header::CONTENT_TYPE, "image/svg+xml")], ICON) }),
        )
        .route("/rust", get(|| async { no_cache_html(RUST_HTML) }))
        .route("/rust/", get(|| async { no_cache_html(RUST_HTML) }))
        .route("/rust/{asset}", get(rust_asset_handler))
        .route("/health", get(health))
        .route("/v1/bundles", post(post_bundle))
        .route("/v1/bundles/{identity_id}", get(get_bundle))
        .route("/v1/invite/{code}", get(get_invite))
        .route("/v1/invites/new", post(post_invite_new))
        .route("/v1/prekeys", post(post_prekeys))
        .route("/v1/prekeys/{identity_id}", get(get_prekey))
        .route("/v1/envelopes", post(post_envelope))
        .route("/v1/envelopes/{recipient_id}", get(collect_envelopes))
        .route("/v1/ws/{recipient_id}", get(ws_handler))
        .route(
            "/v1/history/{identity_id}",
            post(post_history).get(get_history),
        )
        .route("/v1/push/public-key", get(get_vapid_public_key))
        .route("/v1/push/{identity_id}", post(post_push_sub))
        .route("/api/gif/search", get(gif_search))
        .route("/api/gif/trending", get(gif_trending))
        .route("/api/gif/media", get(gif_media))
        .route("/api/sticker/search", get(sticker_search))
        .route("/api/sticker/trending", get(sticker_trending))
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .layer(cors)
        .with_state(shared);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .expect("bind relay port");
    println!("nocturne-relay (axum) listening on http://0.0.0.0:{port}");
    println!("stores: public bundles, one-time prekeys, ciphertext only");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .expect("serve relay");
}

pub(crate) fn no_cache_html(html: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
        ],
        html,
    )
        .into_response()
}

pub(crate) async fn health(State(state): State<Shared>) -> Json<Value> {
    let counts = {
        let inner = state.lock().unwrap();
        json!({
            "bundles": inner.bundles.len(),
            "prekey_stacks": inner.prekeys.len(),
            "prekeys": inner.prekeys.values().map(Vec::len).sum::<usize>(),
            "queued_recipients": inner.envelopes.len(),
            "queued_envelopes": inner.envelopes.values().map(Vec::len).sum::<usize>(),
            "invites": inner.invites.len(),
            "history_blobs": inner.history.len(),
            "push_subs": inner.push_subs.len(),
            "live_channels": inner.live.len(),
        })
    };
    Json(json!({
        "state_counts": counts,
        "status": "ok",
        "service": "nocturne-relay",
        "framework": "axum",
        "accounts": "none — no phone, no email, no registration",
        "stores": "public bundles, one-time prekeys, ciphertext envelopes only",
        "persistence": PERSISTENCE_MODE.get().copied().unwrap_or("local-file"),
        "database_write_ok": DB_LAST_WRITE_OK.load(std::sync::atomic::Ordering::Relaxed),
        "live": "websocket /v1/ws/:recipient_id",
        "push_v": 2,
        "gif_provider": gif_provider().map(|(name, _)| name).unwrap_or("none"),
        "vapid_configured": vapid_pem().is_some()
    }))
}

// ---------- authenticated relay requests ----------

#[cfg(test)]
mod tests {
    use super::*;

    fn signed_headers(
        identity: &nocturne_coreclient::Identity,
        method: &str,
        path: &str,
        body: &[u8],
    ) -> HeaderMap {
        let ts = now_secs();
        let mut headers = HeaderMap::new();
        headers.insert("x-nocturne-identity", identity.id().parse().unwrap());
        headers.insert("x-nocturne-timestamp", ts.to_string().parse().unwrap());
        headers.insert(
            "x-nocturne-signature",
            identity
                .sign_relay_request(method, path, ts, body)
                .parse()
                .unwrap(),
        );
        headers
    }

    fn inner_with(identity: &nocturne_coreclient::Identity) -> Inner {
        let mut inner = Inner::default();
        inner.bundles.insert(
            identity.id(),
            serde_json::to_value(identity.public_bundle()).unwrap(),
        );
        inner
    }

    #[test]
    fn unauthorized_and_invalid_signature_writes_rejected() {
        let alice = nocturne_coreclient::Identity::generate("Alice");
        let mallory = nocturne_coreclient::Identity::generate("Mallory");
        let inner = inner_with(&alice);
        let path = format!("/v1/history/{}", alice.id());
        let body = br#"{"blob":"evil"}"#;
        // No headers at all.
        assert!(authenticate(
            &inner,
            &HeaderMap::new(),
            "POST",
            &path,
            body,
            &alice.id(),
            None
        )
        .is_err());
        // Mallory signing for Alice's resource (identity mismatch).
        let headers = signed_headers(&mallory, "POST", &path, body);
        assert!(authenticate(&inner, &headers, "POST", &path, body, &alice.id(), None).is_err());
        // Alice's headers but tampered body after signing.
        let headers = signed_headers(&alice, "POST", &path, body);
        assert!(authenticate(
            &inner,
            &headers,
            "POST",
            &path,
            br#"{"blob":"tampered"}"#,
            &alice.id(),
            None
        )
        .is_err());
        // Stale timestamp.
        let mut headers = signed_headers(&alice, "POST", &path, body);
        headers.insert(
            "x-nocturne-timestamp",
            (now_secs() - 3600).to_string().parse().unwrap(),
        );
        assert!(authenticate(&inner, &headers, "POST", &path, body, &alice.id(), None).is_err());
        // Owner's valid signature passes.
        let headers = signed_headers(&alice, "POST", &path, body);
        assert!(authenticate(&inner, &headers, "POST", &path, body, &alice.id(), None).is_ok());
    }

    #[test]
    fn history_overwrite_and_restore_require_owner() {
        // Identity re-derived from recovery words is the same
        // identity, so restore-after-relogin can sign.
        let (alice, phrase) = nocturne_coreclient::Identity::generate_with_phrase("Alice");
        let restored = nocturne_coreclient::Identity::from_phrase("Alice", &phrase).unwrap();
        assert_eq!(alice.id(), restored.id());
        let mut inner = inner_with(&alice);
        inner.history.insert(alice.id(), "v2.aaa.bbb".into());
        let path = format!("/v1/history/{}", alice.id());
        // Restored owner can read (restore) and overwrite.
        let headers = signed_headers(&restored, "GET", &path, &[]);
        assert!(authenticate(&inner, &headers, "GET", &path, &[], &alice.id(), None).is_ok());
        // A stranger can neither read nor overwrite.
        let mallory = nocturne_coreclient::Identity::generate("Mallory");
        let headers = signed_headers(&mallory, "GET", &path, &[]);
        assert!(authenticate(&inner, &headers, "GET", &path, &[], &alice.id(), None).is_err());
        let body = br#"{"blob":"v2.evil.evil"}"#;
        let headers = signed_headers(&mallory, "POST", &path, body);
        assert!(authenticate(&inner, &headers, "POST", &path, body, &alice.id(), None).is_err());
        assert_eq!(inner.history[&alice.id()], "v2.aaa.bbb");
    }

    #[test]
    fn push_subscription_access_requires_owner() {
        let alice = nocturne_coreclient::Identity::generate("Alice");
        let mallory = nocturne_coreclient::Identity::generate("Mallory");
        let inner = inner_with(&alice);
        let path = format!("/v1/push/{}", alice.id());
        let body = br#"{"endpoint":"https://push.example/x","keys":{"p256dh":"a","auth":"b"}}"#;
        let headers = signed_headers(&mallory, "POST", &path, body);
        assert!(authenticate(&inner, &headers, "POST", &path, body, &alice.id(), None).is_err());
        assert!(authenticate(
            &inner,
            &HeaderMap::new(),
            "POST",
            &path,
            body,
            &alice.id(),
            None
        )
        .is_err());
        let headers = signed_headers(&alice, "POST", &path, body);
        assert!(authenticate(&inner, &headers, "POST", &path, body, &alice.id(), None).is_ok());
    }

    #[test]
    fn bundle_publish_requires_possession_and_rate_limit_bounds() {
        let alice = nocturne_coreclient::Identity::generate("Alice");
        let mallory = nocturne_coreclient::Identity::generate("Mallory");
        let inner = Inner::default();
        let body = serde_json::to_vec(&alice.public_bundle()).unwrap();
        let value: Value = serde_json::from_slice(&body).unwrap();
        // Mallory cannot publish/overwrite Alice's bundle.
        let headers = signed_headers(&mallory, "POST", "/v1/bundles", &body);
        assert!(authenticate(
            &inner,
            &headers,
            "POST",
            "/v1/bundles",
            &body,
            &alice.id(),
            Some(&value)
        )
        .is_err());
        let headers = signed_headers(&alice, "POST", "/v1/bundles", &body);
        assert!(authenticate(
            &inner,
            &headers,
            "POST",
            "/v1/bundles",
            &body,
            &alice.id(),
            Some(&value)
        )
        .is_ok());
        // Rate limiter allows up to the limit, then blocks.
        let mut inner = Inner::default();
        for _ in 0..3 {
            assert!(rate_ok(&mut inner, "k".into(), 3, Duration::from_secs(60)));
        }
        assert!(!rate_ok(&mut inner, "k".into(), 3, Duration::from_secs(60)));
        assert!(valid_identity_id(&alice.id()));
        assert!(!valid_identity_id("nocturne-../../etc"));
    }

    #[test]
    fn tls_decision() {
        // External hosted databases require TLS.
        assert!(database_use_tls(
            "postgres://user:pass@ep-example.aws.neon.tech/db?sslmode=require"
        ));
        assert!(database_use_tls(
            "postgresql://user:pass@dpg-example.oregon-postgres.render.com/db"
        ));
        // Local and Render-internal databases do not offer TLS.
        assert!(!database_use_tls("postgres://user:pass@localhost:5432/db"));
        assert!(!database_use_tls("postgres://user:pass@127.0.0.1/db"));
        assert!(!database_use_tls(
            "postgres://user:pass@dpg-example.internal/db"
        ));
        assert!(!database_use_tls(
            "postgres://user:pass@db.example.com/db?sslmode=disable"
        ));
    }

    #[test]
    fn bounds_trim_prekeys_and_envelope_bytes() {
        let mut inner = Inner::default();
        inner.prekeys.insert(
            "a".into(),
            (0..500)
                .map(|i| json!({"prekey_id": i.to_string()}))
                .collect(),
        );
        inner.envelopes.insert(
            "b".into(),
            (0..50)
                .map(|_| json!({"ciphertext": "x".repeat(500_000)}))
                .collect(),
        );
        enforce_bounds(&mut inner);
        assert_eq!(inner.prekeys["a"].len(), MAX_PREKEYS_PER_IDENTITY);
        // Newest prekeys kept (pops take from the end).
        assert_eq!(inner.prekeys["a"].last().unwrap()["prekey_id"], "499");
        let bytes: usize = inner.envelopes["b"].iter().map(value_bytes).sum();
        assert!(bytes <= MAX_ENVELOPE_QUEUE_BYTES, "queue bytes {bytes}");
    }

    #[test]
    fn snapshot_roundtrips_all_state() {
        let mut inner = Inner::default();
        inner
            .bundles
            .insert("nocturne-a".into(), json!({"identity_id": "nocturne-a"}));
        inner
            .prekeys
            .insert("nocturne-a".into(), vec![json!({"id": 1})]);
        inner
            .envelopes
            .insert("nocturne-b".into(), vec![json!({"ciphertext": "x"})]);
        inner
            .invites
            .insert("once:ABCD-EFGH".into(), "nocturne-a".into());
        inner
            .history
            .insert("nocturne-a".into(), "encrypted-blob".into());
        inner.push_subs.insert(
            "nocturne-a".into(),
            json!({"endpoint": "https://push.example"}),
        );
        let raw = snapshot_json(&inner).expect("snapshot serializes");
        let saved: Persisted = serde_json::from_str(&raw).expect("snapshot parses");
        assert_eq!(saved.bundles.len(), 1);
        assert_eq!(saved.prekeys["nocturne-a"].len(), 1);
        assert_eq!(saved.envelopes["nocturne-b"].len(), 1);
        assert_eq!(saved.invites["once:ABCD-EFGH"], "nocturne-a");
        assert_eq!(saved.history["nocturne-a"], "encrypted-blob");
        assert!(saved.push_subs.contains_key("nocturne-a"));
    }

    #[test]
    fn push_payload_carries_token_only_no_names() {
        let payload = push_payload(Some("tok-abc"), Some("123-456"), None);
        let v: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(v["token"], "tok-abc");
        assert_eq!(v["msg"], "123-456");
        assert!(v.get("title").is_none());
        assert!(v.get("body").is_none());
        let bare: Value = serde_json::from_str(&push_payload(None, None, None)).unwrap();
        assert_eq!(bare, json!({}));
        let group: Value =
            serde_json::from_str(&push_payload(Some("t"), None, Some("group"))).unwrap();
        assert_eq!(group["kind"], "group");
    }

    #[test]
    fn push_topic_is_url_safe_and_capped() {
        assert_eq!(push_topic("abc-DEF_123"), "abc-DEF_123");
        assert_eq!(push_topic("a b/c+d=e"), "abcde");
        assert_eq!(push_topic(&"x".repeat(64)).len(), 32);
    }

    #[test]
    fn old_state_file_without_newer_fields_still_parses() {
        let raw = r#"{"bundles":{},"prekeys":{},"envelopes":{}}"#;
        let saved: Persisted = serde_json::from_str(raw).expect("legacy state parses");
        assert!(saved.invites.is_empty());
        assert!(saved.history.is_empty());
        assert!(saved.push_subs.is_empty());
    }
    #[test]
    fn gif_media_proxy_only_allows_provider_hosts() {
        assert!(gif_media_host_allowed("https://media.tenor.com/abc/x.gif"));
        assert!(gif_media_host_allowed(
            "https://media1.giphy.com/media/x/giphy.gif"
        ));
        assert!(gif_media_host_allowed("https://i.giphy.com/x.gif"));
        assert!(!gif_media_host_allowed("https://evil.example.com/x.gif"));
        assert!(!gif_media_host_allowed("http://media.tenor.com/x.gif"));
        assert!(!gif_media_host_allowed(
            "https://media.tenor.com.evil.com/x.gif"
        ));
        assert!(!gif_media_host_allowed(
            "https://169.254.169.254/latest/meta-data"
        ));
    }

    #[test]
    fn tenor_and_giphy_results_parse_to_proxied_urls() {
        let tenor = json!({"results": [{
        "id": "1", "content_description": "cat wave",
        "media_formats": {
            "tinygif": {"url": "https://media.tenor.com/a/tiny.gif", "dims": [220, 164]},
            "gif": {"url": "https://media.tenor.com/a/full.gif", "dims": [480, 358]}
        }}]});
        let out = parse_tenor(&tenor);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["width"], 220);
        assert!(out[0]["preview"]
            .as_str()
            .unwrap()
            .starts_with("/api/gif/media?u=https%3A%2F%2Fmedia.tenor.com"));
        let giphy = json!({"data": [{
        "id": "2", "title": "dog",
        "images": {
            "fixed_width": {"url": "https://media2.giphy.com/fw.gif", "width": "200", "height": "150", "size": "300000"},
            "downsized": {"url": "https://media2.giphy.com/ds.gif", "size": "5000000"}
        }}]});
        let out = parse_giphy(&giphy);
        assert_eq!(out.len(), 1);
        // Oversized downsized skipped in favour of fixed_width.
        assert!(out[0]["url"].as_str().unwrap().contains("fw.gif"));
    }
}
