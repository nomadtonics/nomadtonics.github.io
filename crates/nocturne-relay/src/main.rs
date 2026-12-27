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
//! Prototype notes: state is in-memory; persistence, rate limiting
//! and abuse controls are roadmap items.

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, State,
    },
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::sync::broadcast;
use tower_http::cors::{Any, CorsLayer};

const APP_HTML: &str = include_str!("../../../index.html");
const MANIFEST: &str = include_str!("../../../manifest.webmanifest");
const SERVICE_WORKER: &str = include_str!("../../../sw.js");
const ICON: &str = include_str!("../../../icon.svg");

#[derive(Default)]
struct Inner {
    bundles: HashMap<String, Value>,
    prekeys: HashMap<String, Vec<Value>>,
    envelopes: HashMap<String, Vec<Value>>,
    /// recipient_id -> live delivery channel
    live: HashMap<String, broadcast::Sender<String>>,
}

type Shared = Arc<Mutex<Inner>>;

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8787);
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);
    let app = Router::new()
        .route("/", get(|| async { Html(APP_HTML) }))
        .route("/index.html", get(|| async { Html(APP_HTML) }))
        .route(
            "/manifest.webmanifest",
            get(|| async { ([(header::CONTENT_TYPE, "application/manifest+json")], MANIFEST) }),
        )
        .route(
            "/sw.js",
            get(|| async { ([(header::CONTENT_TYPE, "text/javascript")], SERVICE_WORKER) }),
        )
        .route(
            "/icon.svg",
            get(|| async { ([(header::CONTENT_TYPE, "image/svg+xml")], ICON) }),
        )
        .route("/health", get(health))
        .route("/v1/bundles", post(post_bundle))
        .route("/v1/bundles/{identity_id}", get(get_bundle))
        .route("/v1/prekeys", post(post_prekeys))
        .route("/v1/prekeys/{identity_id}", get(get_prekey))
        .route("/v1/envelopes", post(post_envelope))
        .route("/v1/envelopes/{recipient_id}", get(collect_envelopes))
        .route("/v1/ws/{recipient_id}", get(ws_handler))
        .layer(cors)
        .with_state(Shared::default());
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .expect("bind relay port");
    println!("nocturne-relay (axum) listening on http://0.0.0.0:{port}");
    println!("stores: public bundles, one-time prekeys, ciphertext only");
    axum::serve(listener, app).await.expect("serve relay");
}

async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "service": "nocturne-relay",
        "framework": "axum",
        "accounts": "none — no phone, no email, no registration",
        "stores": "public bundles, one-time prekeys, ciphertext envelopes only",
        "live": "websocket /v1/ws/:recipient_id"
    }))
}

async fn post_bundle(State(state): State<Shared>, Json(body): Json<Value>) -> Response {
    let Some(id) = body.get("identity_id").and_then(Value::as_str).map(str::to_owned) else {
        return error("bundle needs identity_id");
    };
    state.lock().unwrap().bundles.insert(id.clone(), body);
    Json(json!({ "stored_bundle_for": id })).into_response()
}

async fn get_bundle(State(state): State<Shared>, Path(id): Path<String>) -> Response {
    match state.lock().unwrap().bundles.get(&id) {
        Some(bundle) => Json(bundle.clone()).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "no bundle" }))).into_response(),
    }
}

async fn post_prekeys(State(state): State<Shared>, Json(body): Json<Value>) -> Response {
    let (Some(id), Some(keys)) = (
        body.get("identity_id").and_then(Value::as_str).map(str::to_owned),
        body.get("prekeys").and_then(Value::as_array).cloned(),
    ) else {
        return error("needs identity_id and prekeys[]");
    };
    let mut inner = state.lock().unwrap();
    let stack = inner.prekeys.entry(id.clone()).or_default();
    stack.extend(keys);
    Json(json!({ "prekeys_waiting_for": id, "count": stack.len() })).into_response()
}

async fn get_prekey(State(state): State<Shared>, Path(id): Path<String>) -> Response {
    let mut inner = state.lock().unwrap();
    match inner.prekeys.get_mut(&id).and_then(Vec::pop) {
        Some(key) => Json(json!({ "identity_id": id, "prekey": key })).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "no prekeys left" }))).into_response(),
    }
}

async fn post_envelope(State(state): State<Shared>, Json(body): Json<Value>) -> Response {
    let Some(recipient) = body.get("recipient_id").and_then(Value::as_str).map(str::to_owned)
    else {
        return error("envelope needs recipient_id");
    };
    let mut inner = state.lock().unwrap();
    // Live delivery first: if the recipient is connected, push now and
    // don't queue. Otherwise queue for their next poll/connect.
    if let Some(tx) = inner.live.get(&recipient) {
        if tx.receiver_count() > 0 && tx.send(body.to_string()).is_ok() {
            return Json(json!({ "delivered_live_to": recipient })).into_response();
        }
    }
    let queue = inner.envelopes.entry(recipient.clone()).or_default();
    queue.push(body);
    Json(json!({ "queued_for": recipient, "waiting": queue.len() })).into_response()
}

async fn collect_envelopes(State(state): State<Shared>, Path(id): Path<String>) -> Json<Value> {
    let envelopes = state
        .lock()
        .unwrap()
        .envelopes
        .remove(&id)
        .unwrap_or_default();
    Json(json!({ "recipient_id": id, "envelopes": envelopes }))
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Shared>,
    Path(recipient): Path<String>,
) -> Response {
    ws.on_upgrade(move |socket| ws_session(socket, state, recipient))
}

async fn ws_session(socket: WebSocket, state: Shared, recipient: String) {
    let (mut sender, mut receiver) = socket.split();
    let (queued, mut rx) = {
        let mut inner = state.lock().unwrap();
        let queued = inner.envelopes.remove(&recipient).unwrap_or_default();
        let tx = inner
            .live
            .entry(recipient.clone())
            .or_insert_with(|| broadcast::channel(64).0);
        (queued, tx.subscribe())
    };
    for envelope in queued {
        if sender.send(Message::Text(envelope.to_string().into())).await.is_err() {
            return;
        }
    }
    loop {
        tokio::select! {
            pushed = rx.recv() => match pushed {
                Ok(text) => {
                    if sender.send(Message::Text(text.into())).await.is_err() { break; }
                }
                Err(_) => break,
            },
            incoming = receiver.next() => match incoming {
                Some(Ok(Message::Ping(payload))) => {
                    if sender.send(Message::Pong(payload)).await.is_err() { break; }
                }
                Some(Ok(_)) => {}
                _ => break,
            },
        }
    }
}

fn error(message: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response()
}
