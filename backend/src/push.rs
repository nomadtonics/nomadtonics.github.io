//! Backend push module (split from relay main, behaviour unchanged).

use crate::*;

pub(crate) fn push_payload(
    token: Option<&str>,
    msg_id: Option<&str>,
    kind: Option<&str>,
) -> String {
    let mut payload = serde_json::Map::new();
    if let Some(token) = token {
        payload.insert("token".into(), json!(token));
    }
    if let Some(msg_id) = msg_id {
        payload.insert("msg".into(), json!(msg_id));
    }
    if let Some(kind) = kind {
        payload.insert("kind".into(), json!(kind));
    }
    Value::Object(payload).to_string()
}

/// Web-push Topic header (max 32 URL-safe chars): collapses
/// undelivered pushes for the same chat into the latest one.
pub(crate) fn push_topic(token: &str) -> String {
    token
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect()
}

pub(crate) fn vapid_pem() -> Option<String> {
    std::env::var("VAPID_PRIVATE_KEY_PEM")
        .ok()
        .map(|v| v.replace("\\n", "\n"))
        .filter(|v| v.contains("PRIVATE KEY"))
}

pub(crate) fn vapid_public_key_b64() -> Option<String> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    let pem = vapid_pem()?;
    let builder = web_push::VapidSignatureBuilder::from_pem_no_sub(pem.as_bytes()).ok()?;
    Some(URL_SAFE_NO_PAD.encode(builder.get_public_key()))
}

pub(crate) async fn get_vapid_public_key() -> Response {
    match vapid_public_key_b64() {
        Some(key) => Json(json!({"configured": true, "public_key": key})).into_response(),
        None => Json(json!({"configured": false, "public_key": null})).into_response(),
    }
}

pub(crate) async fn post_push_sub(
    State(shared): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(identity_id): Path<String>,
    raw: Bytes,
) -> Response {
    if !valid_identity_id(&identity_id) {
        return error("invalid identity_id");
    }
    if raw.len() > 8192 {
        return error("subscription too large");
    }
    let body = match parse_json_body(&raw) {
        Ok(v) => v,
        Err(r) => return r,
    };
    // Validate shape: https endpoint + p256dh/auth keys, bounded.
    let endpoint = body.get("endpoint").and_then(Value::as_str).unwrap_or("");
    let p256dh = body
        .pointer("/keys/p256dh")
        .and_then(Value::as_str)
        .unwrap_or("");
    let auth = body
        .pointer("/keys/auth")
        .and_then(Value::as_str)
        .unwrap_or("");
    if !endpoint.starts_with("https://")
        || endpoint.len() > 2048
        || !(80..=120).contains(&p256dh.len())
        || !(16..=64).contains(&auth.len())
        || !p256dh
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'='))
        || !auth
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'='))
    {
        return error("invalid push subscription");
    }
    let mut inner = shared.lock().unwrap();
    if !rate_ok(
        &mut inner,
        format!("write:{}", client_ip(&headers, &addr)),
        120,
        Duration::from_secs(60),
    ) {
        return rate_limited();
    }
    let path = format!("/v1/push/{identity_id}");
    if let Err(r) = authenticate(&inner, &headers, "POST", &path, &raw, &identity_id, None) {
        return r;
    }
    inner.push_subs.insert(identity_id, body);
    persist(&inner);
    Json(json!({"ok": true})).into_response()
}

pub(crate) async fn send_web_push(
    state: &Shared,
    recipient: &str,
    sub: &Value,
    payload: &str,
    topic: Option<&str>,
) {
    use web_push::{
        ContentEncoding, IsahcWebPushClient, SubscriptionInfo, Urgency, VapidSignatureBuilder,
        WebPushClient, WebPushMessageBuilder,
    };
    let Some(pem) = vapid_pem() else {
        eprintln!("nocturne-relay: VAPID_PRIVATE_KEY_PEM not configured; push disabled");
        return;
    };
    let endpoint = sub
        .get("endpoint")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let p256dh = sub
        .pointer("/keys/p256dh")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let auth = sub
        .pointer("/keys/auth")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    if endpoint.is_empty() || p256dh.is_empty() || auth.is_empty() {
        return;
    }
    let info = SubscriptionInfo::new(endpoint, p256dh, auth);
    let Ok(sig) = VapidSignatureBuilder::from_pem(pem.as_bytes(), &info).and_then(|b| b.build())
    else {
        eprintln!("nocturne-relay: push VAPID signature failed");
        return;
    };
    let mut builder = WebPushMessageBuilder::new(&info);
    builder.set_payload(ContentEncoding::Aes128Gcm, payload.as_bytes());
    builder.set_vapid_signature(sig);
    // High urgency: ask Apple/Google to deliver now, not in a later
    // batch. TTL 12h: long enough for a phone that was off, short
    // enough not to buzz about a stale message tomorrow.
    builder.set_urgency(Urgency::High);
    builder.set_ttl(43_200);
    if let Some(topic) = topic.filter(|t| !t.is_empty()) {
        builder.set_topic(topic.to_string());
    }
    let client = match IsahcWebPushClient::new() {
        Ok(client) => client,
        Err(e) => {
            eprintln!("nocturne-relay: push client init failed: {e:?}");
            return;
        }
    };
    let msg = match builder.build() {
        Ok(msg) => msg,
        Err(e) => {
            eprintln!("nocturne-relay: push build failed: {e:?}");
            return;
        }
    };
    if let Err(e) = client.send(msg).await {
        eprintln!("nocturne-relay: push send failed: {e:?}");
        // A gone/expired subscription (404/410) will never work
        // again; drop it so we stop trying. The app re-registers
        // its subscription on open.
        let text = format!("{e:?}");
        if text.contains("404") || text.contains("410") || text.contains("Gone") {
            let mut inner = state.lock().unwrap();
            if inner.push_subs.remove(recipient).is_some() {
                persist(&inner);
                eprintln!("nocturne-relay: dropped dead push subscription");
            }
        }
    }
}
