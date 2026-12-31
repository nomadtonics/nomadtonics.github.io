//! Backend auth module (split from relay main, behaviour unchanged).

use crate::*;

pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn client_ip(headers: &HeaderMap, addr: &SocketAddr) -> String {
    // Behind Render's proxy the socket peer is the proxy; the first
    // X-Forwarded-For hop is the client. (Spoofable if the relay is
    // ever exposed directly — rate limiting is abuse control, not
    // authentication, so that trade-off is acceptable here.)
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && v.len() <= 64)
        .unwrap_or_else(|| addr.ip().to_string())
}

/// Fixed-window rate limit. Returns false when over the limit.
pub(crate) fn rate_ok(inner: &mut Inner, key: String, limit: u32, window: Duration) -> bool {
    let now = Instant::now();
    if inner.rate.len() > 10_000 {
        inner
            .rate
            .retain(|_, (_, start)| now.duration_since(*start) < window);
    }
    let entry = inner.rate.entry(key).or_insert((0, now));
    if now.duration_since(entry.1) >= window {
        *entry = (0, now);
    }
    entry.0 += 1;
    entry.0 <= limit
}

pub(crate) fn rate_limited() -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        Json(json!({"error": "rate limited"})),
    )
        .into_response()
}

pub(crate) fn unauthorized(msg: &str) -> Response {
    (StatusCode::UNAUTHORIZED, Json(json!({"error": msg}))).into_response()
}

pub(crate) fn valid_identity_id(id: &str) -> bool {
    // nocturne-xxxx-xxxx-... (8 groups of 4 hex chars)
    let Some(rest) = id.strip_prefix("nocturne-") else {
        return false;
    };
    let groups: Vec<&str> = rest.split('-').collect();
    groups.len() == 8
        && groups
            .iter()
            .all(|g| g.len() == 4 && g.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub(crate) fn parse_bundle(value: &Value) -> Option<PublicBundle> {
    let bundle: PublicBundle = serde_json::from_value(value.clone()).ok()?;
    if bundle.version != 1
        || !valid_identity_id(&bundle.identity_id)
        || bundle.display_name.chars().count() > 80
        || bundle.signing_public_key.len() > 64
        || bundle.x25519_public_key.len() > 64
        || bundle.mlkem_encapsulation_key.len() > 4096
        || bundle.signature.len() > 128
    {
        return None;
    }
    bundle.verify().ok()?;
    Some(bundle)
}

/// Verify the signed-request headers for `expected_id`. The signing
/// bundle comes from `bundle_override` (bundle publish, where the
/// body is the bundle) or from stored state; its fingerprint binds
/// identity_id to the signing key, so ownership is proven, not
/// merely claimed. Timestamp window: 5 minutes.
pub(crate) fn authenticate(
    inner: &Inner,
    headers: &HeaderMap,
    method: &str,
    path: &str,
    body: &[u8],
    expected_id: &str,
    bundle_override: Option<&Value>,
) -> Result<(), Response> {
    let get = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let (Some(id), Some(ts_raw), Some(sig)) = (
        get("x-nocturne-identity"),
        get("x-nocturne-timestamp"),
        get("x-nocturne-signature"),
    ) else {
        return Err(unauthorized("signed request required"));
    };
    if id != expected_id || !valid_identity_id(&id) {
        return Err(unauthorized("identity mismatch"));
    }
    let Ok(ts) = ts_raw.parse::<u64>() else {
        return Err(unauthorized("bad timestamp"));
    };
    if now_secs().abs_diff(ts) > 300 {
        return Err(unauthorized("stale request"));
    }
    let bundle_value = match bundle_override {
        Some(v) => Some(v.clone()),
        None => inner.bundles.get(expected_id).cloned(),
    };
    let Some(bundle_value) = bundle_value else {
        return Err(unauthorized("unknown identity; publish bundle first"));
    };
    let Some(bundle) = parse_bundle(&bundle_value) else {
        return Err(unauthorized("stored bundle invalid"));
    };
    if bundle.identity_id != expected_id {
        return Err(unauthorized("identity mismatch"));
    }
    verify_relay_request(&bundle, method, path, ts, body, &sig)
        .map_err(|_| unauthorized("invalid signature"))
}

pub(crate) fn parse_json_body(body: &Bytes) -> Result<Value, Response> {
    serde_json::from_slice(body).map_err(|_| error("invalid json"))
}
