//! Backend queue module (split from relay main, behaviour unchanged).

use crate::*;

pub(crate) async fn post_bundle(
    State(state): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    raw: Bytes,
) -> Response {
    if raw.len() > MAX_BUNDLE_BYTES {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({"error": "bundle too large"})),
        )
            .into_response();
    }
    let body = match parse_json_body(&raw) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(bundle) = parse_bundle(&body) else {
        return error("invalid bundle");
    };
    let id = bundle.identity_id.clone();
    let code = {
        let mut inner = state.lock().unwrap();
        if !rate_ok(
            &mut inner,
            format!("write:{}", client_ip(&headers, &addr)),
            120,
            Duration::from_secs(60),
        ) {
            return rate_limited();
        }
        if let Err(r) = authenticate(
            &inner,
            &headers,
            "POST",
            "/v1/bundles",
            &raw,
            &id,
            Some(&body),
        ) {
            return r;
        }
        let changed = inner.bundles.get(&id) != Some(&body);
        inner.bundles.insert(id.clone(), body);
        // Deterministic short invite code from the fingerprint, so the
        // same code comes back even after a relay restart.
        const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
        let mut x: u128 = 0xcbf29ce484222325;
        for b in id.bytes() {
            x ^= b as u128;
            x = x.wrapping_mul(0x100000001b3);
        }
        let mut code = String::new();
        for i in 0..8 {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            code.push(ALPHABET[((x >> 64) as usize) % ALPHABET.len()] as char);
            if i == 3 {
                code.push('-');
            }
        }
        let invite_new = inner.invites.get(&code) != Some(&id);
        inner.invites.insert(code.clone(), id.clone());
        if changed || invite_new {
            persist(&inner);
        }
        code
    };
    Json(json!({"ok": true, "identity_id": id, "invite_code": code})).into_response()
}

pub(crate) async fn post_invite_new(
    State(state): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    raw: Bytes,
) -> Response {
    let body = match parse_json_body(&raw) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(id) = body
        .get("identity_id")
        .and_then(Value::as_str)
        .map(str::to_string)
    else {
        return error("identity_id required");
    };
    if !valid_identity_id(&id) {
        return error("invalid identity_id");
    }
    const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut x: u128 = seed ^ 0x9e3779b97f4a7c15;
    for b in id.bytes() {
        x ^= b as u128;
        x = x.wrapping_mul(0x100000001b3);
    }
    let mut code = String::new();
    for i in 0..8 {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        code.push(ALPHABET[((x >> 64) as usize) % ALPHABET.len()] as char);
        if i == 3 {
            code.push('-');
        }
    }
    let mut inner = state.lock().unwrap();
    if !rate_ok(
        &mut inner,
        format!("write:{}", client_ip(&headers, &addr)),
        120,
        Duration::from_secs(60),
    ) {
        return rate_limited();
    }
    if let Err(r) = authenticate(&inner, &headers, "POST", "/v1/invites/new", &raw, &id, None) {
        return r;
    }
    if !inner.bundles.contains_key(&id) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "publish bundle first"})),
        )
            .into_response();
    }
    // Bound one-time invites per identity (oldest are unknowable, so
    // drop arbitrary excess beyond the cap).
    let mine: Vec<String> = inner
        .invites
        .iter()
        .filter(|(k, v)| k.starts_with("once:") && *v == &id)
        .map(|(k, _)| k.clone())
        .collect();
    if mine.len() >= MAX_ONCE_INVITES_PER_IDENTITY {
        for k in mine
            .iter()
            .take(mine.len() + 1 - MAX_ONCE_INVITES_PER_IDENTITY)
        {
            inner.invites.remove(k);
        }
    }
    inner.invites.insert(format!("once:{code}"), id);
    persist(&inner);
    Json(json!({"ok": true, "invite_code": code, "one_time": true})).into_response()
}

pub(crate) async fn get_invite(
    State(state): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Response {
    if code.len() > 64 {
        return error("invalid code");
    }
    let mut inner = state.lock().unwrap();
    if !rate_ok(
        &mut inner,
        format!("read:{}", client_ip(&headers, &addr)),
        300,
        Duration::from_secs(60),
    ) {
        return rate_limited();
    }
    let normalized = code.trim().to_uppercase().replace("NOCTURNE-", "");
    // Resolving does NOT consume a one-time invite (v57): the
    // inviter tapping their own link, a link preview, or a failed
    // add used to burn the code before the friend could join. The
    // friend's app acks via POST /v1/invite/{code}/ack once the
    // contact is actually added, and only then is it consumed.
    if let Some(id) = inner.invites.get(&format!("once:{normalized}")) {
        return match inner.bundles.get(id) {
            Some(bundle) => Json(json!({"bundle": bundle})).into_response(),
            None => (
                StatusCode::NOT_FOUND,
                Json(json!({"error": "invite not found"})),
            )
                .into_response(),
        };
    }
    match inner
        .invites
        .get(&normalized)
        .and_then(|id| inner.bundles.get(id))
    {
        Some(bundle) => Json(json!({"bundle": bundle})).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "invite not found"})),
        )
            .into_response(),
    }
}

pub(crate) async fn post_invite_ack(
    State(state): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Response {
    if code.len() > 64 {
        return error("invalid code");
    }
    let mut inner = state.lock().unwrap();
    if !rate_ok(
        &mut inner,
        format!("write:{}", client_ip(&headers, &addr)),
        120,
        Duration::from_secs(60),
    ) {
        return rate_limited();
    }
    let normalized = code.trim().to_uppercase().replace("NOCTURNE-", "");
    // Consume the one-time invite now that the friend has joined.
    // Idempotent: acking an unknown/consumed code is still ok.
    if inner
        .invites
        .remove(&format!("once:{normalized}"))
        .is_some()
    {
        persist(&inner);
    }
    Json(json!({"ok": true})).into_response()
}

pub(crate) async fn get_bundle(
    State(state): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if !valid_identity_id(&id) {
        return error("invalid identity_id");
    }
    let mut inner = state.lock().unwrap();
    if !rate_ok(
        &mut inner,
        format!("read:{}", client_ip(&headers, &addr)),
        300,
        Duration::from_secs(60),
    ) {
        return rate_limited();
    }
    match inner.bundles.get(&id) {
        Some(bundle) => Json(bundle.clone()).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "no bundle" }))).into_response(),
    }
}

pub(crate) async fn post_prekeys(
    State(state): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    raw: Bytes,
) -> Response {
    let body = match parse_json_body(&raw) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (Some(id), Some(keys)) = (
        body.get("identity_id")
            .and_then(Value::as_str)
            .map(str::to_owned),
        body.get("prekeys").and_then(Value::as_array).cloned(),
    ) else {
        return error("needs identity_id and prekeys[]");
    };
    if !valid_identity_id(&id) || keys.is_empty() || keys.len() > MAX_PREKEYS_PER_IDENTITY {
        return error("invalid prekeys");
    }
    let mut inner = state.lock().unwrap();
    if !rate_ok(
        &mut inner,
        format!("write:{}", client_ip(&headers, &addr)),
        120,
        Duration::from_secs(60),
    ) {
        return rate_limited();
    }
    if let Err(r) = authenticate(&inner, &headers, "POST", "/v1/prekeys", &raw, &id, None) {
        return r;
    }
    // Every prekey must be signed by the owner's identity key, so a
    // relay (or anyone else) cannot swap in keys it controls.
    let Some(owner) = inner.bundles.get(&id).and_then(parse_bundle) else {
        return unauthorized("unknown identity; publish bundle first");
    };
    for key in &keys {
        let Ok(prekey) = serde_json::from_value::<PrekeyPublic>(key.clone()) else {
            return error("invalid prekey");
        };
        if prekey.version != 1 || prekey.prekey_id.len() > 64 || prekey.verify(&owner).is_err() {
            return error("invalid prekey signature");
        }
    }
    let stack = inner.prekeys.entry(id.clone()).or_default();
    // Clients upload a fresh batch on every open; without a cap this
    // stack grew forever (a key contributor to the 29 Dec OOM).
    for key in keys {
        let kid = key
            .get("prekey_id")
            .and_then(Value::as_str)
            .map(str::to_owned);
        if let Some(kid) = &kid {
            if stack
                .iter()
                .any(|k| k.get("prekey_id").and_then(Value::as_str) == Some(kid))
            {
                continue;
            }
        }
        stack.push(key);
    }
    if stack.len() > MAX_PREKEYS_PER_IDENTITY {
        stack.drain(..stack.len() - MAX_PREKEYS_PER_IDENTITY);
    }
    let count = stack.len();
    persist(&inner);
    Json(json!({ "prekeys_waiting_for": id, "count": count })).into_response()
}

pub(crate) async fn get_prekey(
    State(state): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if !valid_identity_id(&id) {
        return error("invalid identity_id");
    }
    let mut inner = state.lock().unwrap();
    // Public by design (authenticating the fetcher would reveal who
    // is about to message whom), so draining is bounded by rate
    // limits per IP and per target identity instead.
    if !rate_ok(
        &mut inner,
        format!("prekey:{}", client_ip(&headers, &addr)),
        60,
        Duration::from_secs(60),
    ) || !rate_ok(
        &mut inner,
        format!("prekey-target:{id}"),
        120,
        Duration::from_secs(60),
    ) {
        return rate_limited();
    }
    match inner.prekeys.get_mut(&id).and_then(Vec::pop) {
        Some(key) => {
            // A handed-out one-time prekey must stay handed out
            // across restarts, so persist the pop.
            persist(&inner);
            Json(json!({ "identity_id": id, "prekey": key })).into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "no prekeys left" })),
        )
            .into_response(),
    }
}

pub(crate) async fn post_history(
    State(shared): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(identity_id): Path<String>,
    raw: Bytes,
) -> Response {
    if !valid_identity_id(&identity_id) {
        return error("invalid identity_id");
    }
    let body = match parse_json_body(&raw) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(blob) = body.get("blob").and_then(|b| b.as_str()) else {
        return error("blob required");
    };
    if blob.is_empty()
        || blob.len() > MAX_HISTORY_BYTES
        || !blob
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return error("invalid blob");
    }
    let blob = blob.to_string();
    let mut inner = shared.lock().unwrap();
    if !rate_ok(
        &mut inner,
        format!("write:{}", client_ip(&headers, &addr)),
        120,
        Duration::from_secs(60),
    ) {
        return rate_limited();
    }
    let path = format!("/v1/history/{identity_id}");
    if let Err(r) = authenticate(&inner, &headers, "POST", &path, &raw, &identity_id, None) {
        return r;
    }
    inner.history.insert(identity_id, blob);
    persist(&inner);
    Json(json!({"ok": true})).into_response()
}

pub(crate) async fn get_history(
    State(shared): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(identity_id): Path<String>,
) -> Response {
    if !valid_identity_id(&identity_id) {
        return error("invalid identity_id");
    }
    let inner = shared.lock().unwrap();
    // The blob is encrypted, but it is still the owner's data:
    // only a signed request from that identity may read it. After
    // re-login the identity is re-derived from the recovery words
    // and the bundle is re-published first, so restore still works.
    let path = format!("/v1/history/{identity_id}");
    if let Err(r) = authenticate(&inner, &headers, "GET", &path, &[], &identity_id, None) {
        return r;
    }
    drop(inner);
    let mut inner = shared.lock().unwrap();
    if !rate_ok(
        &mut inner,
        format!("read:{}", client_ip(&headers, &addr)),
        300,
        Duration::from_secs(60),
    ) {
        return rate_limited();
    }
    Json(json!({"blob": inner.history.get(&identity_id)})).into_response()
}
