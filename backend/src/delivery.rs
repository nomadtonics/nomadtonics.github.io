//! Backend delivery module (split from relay main, behaviour unchanged).

use crate::*;

pub(crate) async fn post_envelope(
    State(state): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    raw: Bytes,
) -> Response {
    // Unauthenticated on purpose (sealed sender — see module docs),
    // but strictly validated and rate limited below.
    if raw.len() > 2 * 1024 * 1024 {
        return error("envelope too large");
    }
    let body = match parse_json_body(&raw) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(recipient) = body
        .get("recipient_id")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        return error("envelope needs recipient_id");
    };
    if !valid_identity_id(&recipient) {
        return error("invalid recipient_id");
    }
    // Envelope must be a well-formed ciphertext object for this
    // recipient — not arbitrary JSON queued under someone's ID.
    let envelope_ok = body
        .get("envelope")
        .and_then(Value::as_str)
        .filter(|e| e.len() >= 100 && e.len() <= 1_800_000)
        .and_then(|e| serde_json::from_str::<Value>(e).ok())
        .map(|env| {
            matches!(env.get("version").and_then(Value::as_u64), Some(1 | 2))
                && env.get("recipient_id").and_then(Value::as_str) == Some(recipient.as_str())
                && env
                    .get("prekey_id")
                    .and_then(Value::as_str)
                    .is_some_and(|v| !v.is_empty() && v.len() <= 64)
                && env
                    .get("ciphertext")
                    .and_then(Value::as_str)
                    .is_some_and(|v| v.len() >= 32)
                && env
                    .get("mlkem_ciphertext")
                    .and_then(Value::as_str)
                    .is_some_and(|v| v.len() <= 4096)
                && env
                    .get("ephemeral_x25519_public_key")
                    .and_then(Value::as_str)
                    .is_some_and(|v| v.len() <= 64)
                && env
                    .get("nonce")
                    .and_then(Value::as_str)
                    .is_some_and(|v| v.len() <= 64)
        })
        .unwrap_or(false);
    if !envelope_ok {
        return error("invalid envelope");
    }
    // Push hints sit OUTSIDE the ciphertext. `notify` is false for
    // receipts/reactions/profile sync so they never buzz the phone.
    // `push_token` is an opaque per-contact token the recipient
    // issued to this sender (encrypted, in-band); the relay cannot
    // map it to a name — the recipient's service worker does that
    // locally. Legacy clients send no hints: default to notifying.
    let notify = body.get("notify").and_then(Value::as_bool).unwrap_or(true);
    let push_token = body
        .get("push_token")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty() && t.len() <= 128)
        .map(str::to_owned);
    let msg_id = body
        .get("msg_id")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty() && t.len() <= 128)
        .map(str::to_owned);
    let kind = body
        .get("kind")
        .and_then(Value::as_str)
        .filter(|k| *k == "group")
        .map(str::to_owned);
    let (waiting, sub) = {
        let mut inner = state.lock().unwrap();
        if !rate_ok(
            &mut inner,
            format!("envelope:{}", client_ip(&headers, &addr)),
            180,
            Duration::from_secs(60),
        ) || !rate_ok(
            &mut inner,
            format!("envelope-target:{recipient}"),
            180,
            Duration::from_secs(60),
        ) {
            return rate_limited();
        }
        if !inner.bundles.contains_key(&recipient) {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({"error": "unknown recipient"})),
            )
                .into_response();
        }
        // Always queue AND live-broadcast. A backgrounded phone can
        // hold a zombie WebSocket that looks connected while the app
        // is suspended; queueing means the envelope is still there
        // on the next poll/open, and the one-time prekey makes the
        // duplicate copy harmless (its secret is already consumed).
        let queue = inner.envelopes.entry(recipient.clone()).or_default();
        if queue.len() >= MAX_ENVELOPES_PER_RECIPIENT
            || queue.iter().map(value_bytes).sum::<usize>() + value_bytes(&body)
                > MAX_ENVELOPE_QUEUE_BYTES
        {
            return error("recipient queue full");
        }
        queue.push(body.clone());
        let waiting = queue.len();
        if let Some(tx) = inner.live.get(&recipient) {
            let _ = tx.send(body.to_string());
        }
        let sub = if notify {
            inner.push_subs.get(&recipient).cloned()
        } else {
            None
        };
        persist(&inner);
        (waiting, sub)
    };
    if let Some(sub) = sub {
        let payload = push_payload(push_token.as_deref(), msg_id.as_deref(), kind.as_deref());
        let topic = push_token.as_deref().map(push_topic);
        let state = state.clone();
        let recipient = recipient.clone();
        tokio::spawn(async move {
            send_web_push(&state, &recipient, &sub, &payload, topic.as_deref()).await;
        });
    }
    Json(json!({ "queued_for": recipient, "waiting": waiting })).into_response()
}

/// Push payload: opaque token + message id only. No names, no
/// message content — the service worker resolves the sender name
/// from its on-device map.
pub(crate) async fn collect_envelopes(
    State(state): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if !valid_identity_id(&id) {
        return error("invalid identity_id");
    }
    let envelopes = {
        let mut inner = state.lock().unwrap();
        if !rate_ok(
            &mut inner,
            format!("read:{}", client_ip(&headers, &addr)),
            300,
            Duration::from_secs(60),
        ) {
            return rate_limited();
        }
        // Collecting drains the queue: only the recipient, proven by
        // signature, may do it.
        let path = format!("/v1/envelopes/{id}");
        if let Err(r) = authenticate(&inner, &headers, "GET", &path, &[], &id, None) {
            return r;
        }
        let taken = inner.envelopes.remove(&id).unwrap_or_default();
        // Polling clients collect every few seconds; persisting the
        // whole state on every empty poll was pure memory churn.
        if !taken.is_empty() {
            persist(&inner);
        }
        taken
    };
    Json(json!({ "recipient_id": id, "envelopes": envelopes })).into_response()
}

#[derive(serde::Deserialize)]
pub(crate) struct WsAuth {
    pub(crate) ts: Option<u64>,
    pub(crate) sig: Option<String>,
}

pub(crate) async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Shared>,
    Path(recipient): Path<String>,
    Query(auth): Query<WsAuth>,
) -> Response {
    if !valid_identity_id(&recipient) {
        return error("invalid recipient_id");
    }
    // Browsers cannot set WebSocket headers, so the same signed
    // request travels as short-lived query parameters. The socket
    // drains the queue, so it must prove recipient ownership.
    let (Some(ts), Some(sig)) = (auth.ts, auth.sig) else {
        return unauthorized("signed request required");
    };
    if now_secs().abs_diff(ts) > 300 {
        return unauthorized("stale request");
    }
    {
        let inner = state.lock().unwrap();
        let Some(bundle) = inner.bundles.get(&recipient).and_then(parse_bundle) else {
            return unauthorized("unknown identity; publish bundle first");
        };
        let path = format!("/v1/ws/{recipient}");
        if verify_relay_request(&bundle, "GET", &path, ts, &[], &sig).is_err() {
            return unauthorized("invalid signature");
        }
    }
    ws.on_upgrade(move |socket| ws_session(socket, state, recipient))
}

pub(crate) async fn ws_session(socket: WebSocket, state: Shared, recipient: String) {
    let (mut sender, mut receiver) = socket.split();
    let (queued, mut rx) = {
        let mut inner = state.lock().unwrap();
        let queued = inner.envelopes.remove(&recipient).unwrap_or_default();
        let rx = inner
            .live
            .entry(recipient.clone())
            .or_insert_with(|| broadcast::channel(64).0)
            .subscribe();
        if !queued.is_empty() {
            persist(&inner);
        }
        (queued, rx)
    };
    for envelope in queued {
        if sender
            .send(Message::Text(envelope.to_string().into()))
            .await
            .is_err()
        {
            return;
        }
    }
    'session: loop {
        tokio::select! {
            pushed = rx.recv() => match pushed {
                Ok(text) => {
                    if sender.send(Message::Text(text.into())).await.is_err() { break 'session; }
                }
                Err(_) => break 'session,
            },
            incoming = receiver.next() => match incoming {
                Some(Ok(Message::Ping(payload))) => {
                    if sender.send(Message::Pong(payload)).await.is_err() { break 'session; }
                }
                Some(Ok(_)) => {}
                _ => break 'session,
            },
        }
    }
    // Drop the live channel when nobody is listening so the map does
    // not accumulate a channel (and its buffered strings) per identity.
    let mut inner = state.lock().unwrap();
    if let Some(tx) = inner.live.get(&recipient) {
        if tx.receiver_count() == 0 {
            inner.live.remove(&recipient);
        }
    }
}

pub(crate) fn error(message: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response()
}

/// Minimal base64 decoder for the embedded PNG icons (the repo push
/// path is text-only, so icons travel as base64 in source).
pub(crate) fn decode_b64(input: &str) -> Vec<u8> {
    fn val(c: u8) -> u32 {
        match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            _ => 0,
        }
    }
    let bytes: Vec<u8> = input
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
        .collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c) << (18 - 6 * i);
        }
        let take = chunk.len().saturating_sub(1);
        for i in 0..take {
            out.push((n >> (16 - 8 * i)) as u8);
        }
    }
    out
}

pub(crate) async fn rust_asset_handler(Path(asset): Path<String>) -> Response {
    match rust_asset(&asset) {
        Some((content_type, bytes)) => (
            [
                (header::CONTENT_TYPE, content_type),
                // Asset filenames are content-hashed by Trunk.
                (
                    header::CACHE_CONTROL,
                    "public, max-age=31536000, immutable".to_string(),
                ),
            ],
            bytes,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}
