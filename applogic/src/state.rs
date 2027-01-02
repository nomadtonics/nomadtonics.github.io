//! Relay endpoints, data model, on-device storage, media
//! sanitising, push tokens, history backup/restore.

use gloo_net::http::Request;
use leptos::prelude::*;
use leptos::task::spawn_local;
use nocturne_coreclient::{
    disappearing_expired, encrypt_to_prekey, seen_expire_at, Identity, PrekeyPublic, PublicBundle,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::JsCast;

pub const RELAY: &str = "https://nocturne-hv4p.onrender.com";

/// Relay base URL: same-origin when served by the relay itself
/// (production Render or a local relay for testing), otherwise the
/// production relay (e.g. the GitHub Pages mirror).
pub fn relay() -> String {
    if let Some(origin) = web_sys::window().and_then(|w| w.location().origin().ok()) {
        if origin.contains("onrender.com")
            || origin.contains("127.0.0.1")
            || origin.contains("localhost")
        {
            return origin;
        }
    }
    RELAY.to_string()
}

/// Signed WebSocket URL: browsers cannot set WS headers, so the
/// same Ed25519 request signature travels as short-lived query
/// parameters (relay enforces a 5-minute window).
pub fn relay_ws(identity: &Identity) -> String {
    let base = relay();
    let ws_base = base
        .replacen("https://", "wss://", 1)
        .replacen("http://", "ws://", 1);
    let id = identity.id();
    let ts = (now_ms() / 1000.0) as u64;
    let path = format!("/v1/ws/{id}");
    let sig = identity.sign_relay_request("GET", &path, ts, &[]);
    format!("{ws_base}{path}?ts={ts}&sig={sig}")
}

/// POST JSON with an Ed25519 request signature (method+path+
/// timestamp+body hash) so the relay can verify ownership.
pub async fn signed_post(
    identity: &Identity,
    path: &str,
    body: &serde_json::Value,
) -> Option<gloo_net::http::Response> {
    let raw = serde_json::to_string(body).ok()?;
    let ts = (now_ms() / 1000.0) as u64;
    let sig = identity.sign_relay_request("POST", path, ts, raw.as_bytes());
    Request::post(&format!("{}{}", relay(), path))
        .header("content-type", "application/json")
        .header("x-nocturne-identity", &identity.id())
        .header("x-nocturne-timestamp", &ts.to_string())
        .header("x-nocturne-signature", &sig)
        .body(wasm_bindgen::JsValue::from_str(&raw))
        .ok()?
        .send()
        .await
        .ok()
}

/// GET with an Ed25519 request signature (empty body).
pub async fn signed_get(identity: &Identity, path: &str) -> Option<gloo_net::http::Response> {
    let ts = (now_ms() / 1000.0) as u64;
    let sig = identity.sign_relay_request("GET", path, ts, &[]);
    Request::get(&format!("{}{}", relay(), path))
        .header("x-nocturne-identity", &identity.id())
        .header("x-nocturne-timestamp", &ts.to_string())
        .header("x-nocturne-signature", &sig)
        .send()
        .await
        .ok()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatMsg {
    pub text: String,
    pub mine: bool,
    #[serde(default)]
    pub ts: f64,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub delivered: f64,
    #[serde(default)]
    pub seen: f64,
    #[serde(default)]
    pub reaction: String,
    #[serde(default)]
    pub reply_to: String,
    #[serde(default)]
    pub pending: bool,
    #[serde(default)]
    pub failed: bool,
    /// Per-message expiry (ms epoch, 0 = clock not started /
    /// never). Since v27 the disappearing clock starts when the
    /// recipient first SEES the message: expire_at stays 0 while
    /// unseen, then is stamped seen+timer_secs on first view and
    /// synced to the sender in the seen receipt so both copies
    /// delete at the same instant. Legacy messages keep their
    /// send-stamped expire_at.
    #[serde(default)]
    pub expire_at: f64,
    /// Disappearing duration (secs) in force for THIS message,
    /// recorded at send/receive so later timer changes can never
    /// alter its life. 0 = no timer / legacy.
    #[serde(default)]
    pub timer_secs: u64,
    /// v54: message was edited after sending (Signal-style).
    #[serde(default)]
    pub edited: bool,
    /// v54: view-once media — recipient sees it once, then the
    /// media is wiped from their copy; sender copy shows Viewed.
    #[serde(default)]
    pub view_once: bool,
    #[serde(default)]
    pub viewed: bool,
    /// Sender identity for received messages (group receipts /
    /// view-once viewed go to the actual sender, not the anchor).
    #[serde(default)]
    pub sender_id: String,
}

pub fn new_msg_id() -> String {
    format!(
        "{}-{}",
        now_ms() as u64,
        (js_sys::Math::random() * 1e9) as u64
    )
}
pub fn fmt_full(ts: f64) -> String {
    if ts <= 0.0 {
        return "—".into();
    }
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ts));
    format!(
        "{}-{:02}-{:02} {:02}:{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date(),
        d.get_hours(),
        d.get_minutes()
    )
}

pub fn now_ms() -> f64 {
    js_sys::Date::now()
}
pub fn fmt_time(ts: f64) -> String {
    if ts <= 0.0 {
        return String::new();
    }
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ts));
    format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
}

pub fn fmt_day(ts: f64) -> String {
    if ts <= 0.0 {
        return String::new();
    }
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ts));
    let today = js_sys::Date::new_0();
    let same = |a: &js_sys::Date, b: &js_sys::Date| {
        a.get_full_year() == b.get_full_year()
            && a.get_month() == b.get_month()
            && a.get_date() == b.get_date()
    };
    if same(&d, &today) {
        return "Today".into();
    }
    let y = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(
        today.get_time() - 86_400_000.0,
    ));
    if same(&d, &y) {
        return "Yesterday".into();
    }
    const M: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{} {} {}",
        d.get_date(),
        M[d.get_month() as usize],
        d.get_full_year()
    )
}

/// THE Nocturne default profile image — one unique design, the
/// same for every new account and every contact without their own
/// photo (Popeye, 29 Dec 2026). Uploaded photos (data:) always
/// win and are never overridden by this. Generated locally as an
/// SVG data URI: crescent moon over a night ridge, gold on deep
/// indigo — recognisably Nocturne at any size.
pub fn default_avatar(_seed: &str) -> String {
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'>\
         <defs><linearGradient id='g' x1='0' y1='0' x2='0' y2='1'>\
         <stop offset='0' stop-color='#232a63'/>\
         <stop offset='.55' stop-color='#141a42'/>\
         <stop offset='1' stop-color='#0a0d24'/></linearGradient>\
         <radialGradient id='halo' cx='.5' cy='.5' r='.5'>\
         <stop offset='0' stop-color='#f5d97e' stop-opacity='.55'/>\
         <stop offset='1' stop-color='#f5d97e' stop-opacity='0'/></radialGradient></defs>\
         <rect width='100' height='100' fill='url(#g)'/>\
         <circle cx='18' cy='20' r='1.6' fill='white' opacity='.9'/>\
         <circle cx='34' cy='12' r='1.1' fill='white' opacity='.7'/>\
         <circle cx='82' cy='16' r='1.5' fill='white' opacity='.9'/>\
         <circle cx='90' cy='34' r='1.1' fill='white' opacity='.65'/>\
         <circle cx='12' cy='42' r='1.2' fill='white' opacity='.6'/>\
         <circle cx='70' cy='8' r='1' fill='white' opacity='.7'/>\
         <circle cx='50' cy='40' r='30' fill='url(#halo)'/>\
         <path d='M62 22 a20 20 0 1 0 10 34 a16 16 0 1 1 -10 -34z' fill='#f5d97e'/>\
         <path d='M0 100 L0 82 Q22 70 42 80 T78 78 Q92 74 100 80 L100 100 Z' fill='#070918'/>\
         <path d='M0 100 L0 90 Q28 80 52 88 T100 88 L100 100 Z' fill='#04050f'/></svg>";
    format!(
        "data:image/svg+xml;utf8,{}",
        svg.replace('#', "%23").replace(' ', "%20")
    )
}

// Media payloads travel as data: URIs inside the encrypted text.
// NEVER show that raw code anywhere a message is previewed, quoted,
// copied or searched — always a clean label. Sanitizing at render
// also cleans quotes stored before this fix.
pub fn media_payload(text: &str) -> Option<(&'static str, &str, bool)> {
    let (body, forwarded) = match text.strip_prefix("↪ Forwarded\n") {
        Some(rest) => (rest, true),
        None => (text, false),
    };
    // Group messages are stored "Name: <payload>".
    let body = match body.split_once(": ") {
        Some((name, rest))
            if name.len() <= 40
                && (rest.starts_with("sticker:")
                    || rest.starts_with("gif:")
                    || rest.starts_with("data:")) =>
        {
            rest
        }
        _ => body,
    };
    if let Some(src) = body.strip_prefix("sticker:") {
        Some(("sticker", src, forwarded))
    } else if let Some(src) = body.strip_prefix("gif:") {
        Some(("gif", src, forwarded))
    } else if body.starts_with("data:audio") {
        Some(("audio", body, forwarded))
    } else if body.starts_with("data:image/gif") {
        Some(("gif", body, forwarded))
    } else if body.starts_with("data:image") {
        Some(("image", body, forwarded))
    } else if body.starts_with("data:") {
        Some(("file", body, forwarded))
    } else {
        None
    }
}
pub fn preview_text(text: &str) -> String {
    if let Some((kind, _, forwarded)) = media_payload(text) {
        let label = match kind {
            "audio" => "Voice message",
            "image" => "Photo",
            "sticker" => "Sticker",
            "gif" => "GIF",
            _ => "Attachment",
        };
        return if forwarded {
            format!("Forwarded · {label}")
        } else {
            label.to_string()
        };
    }
    // Legacy/embedded data URI inside otherwise normal text: cut it.
    if let Some(i) = text
        .find("data:")
        .filter(|&i| text[i..].contains(";base64,"))
    {
        let head = text[..i].trim_end();
        let label = if text[i..].starts_with("data:audio") {
            "Voice message"
        } else if text[i..].starts_with("data:image/gif") {
            "GIF"
        } else if text[i..].starts_with("data:image") {
            "Photo"
        } else {
            "Attachment"
        };
        return if head.is_empty() {
            label.to_string()
        } else {
            format!("{head} {label}")
        };
    }
    text.to_string()
}
pub fn searchable_text(text: &str) -> Option<String> {
    if media_payload(text).is_some()
        || text.contains(";base64,")
        || text.contains("sticker:data:")
        || text.contains("gif:data:")
    {
        None
    } else {
        Some(text.to_lowercase())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Contact {
    pub bundle: PublicBundle,
    pub messages: Vec<ChatMsg>,
    pub unread: usize,
    #[serde(default)]
    pub group_name: Option<String>,
    #[serde(default)]
    pub members: Vec<PublicBundle>,
    #[serde(default)]
    pub note_to_self: bool,
    #[serde(default)]
    pub blocked: bool,
    #[serde(default)]
    pub disappear_secs: u64,
    #[serde(default)]
    pub avatar: String,
    #[serde(default)]
    pub name_override: String,
    #[serde(default)]
    pub disappear_from: f64,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub wallpaper: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(skip)]
    pub typing_until: f64,
}

pub fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}
pub fn get(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}
pub fn set(key: &str, value: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, value);
    }
}
pub fn remove(key: &str) {
    if let Some(s) = storage() {
        let _ = s.remove_item(key);
    }
}

/// Persisted string lists (sticker recents/favourites/custom).
pub fn load_string_list(key: &str) -> Vec<String> {
    get(key)
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}
pub fn save_string_list(key: &str, list: &[String]) {
    if let Ok(raw) = serde_json::to_string(list) {
        set(key, &raw);
    }
}

/// One GIF from the relay proxy (preview/url are relay-relative
/// /api/gif/media paths — never provider hotlinks).
#[derive(Clone, Debug, Deserialize)]
pub struct GifItem {
    #[serde(default)]
    pub title: String,
    pub preview: String,
    pub url: String,
    #[serde(default)]
    pub width: u64,
    #[serde(default)]
    pub height: u64,
}

pub fn pct_encode(s: &str) -> String {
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

pub async fn fetch_media(
    kind: &'static str,
    term: String,
    set_results: WriteSignal<Vec<GifItem>>,
    set_configured: WriteSignal<bool>,
    set_status: WriteSignal<String>,
    set_loaded: WriteSignal<bool>,
) {
    set_status.set("loading".into());
    let path = if term.trim().is_empty() {
        format!("/api/{kind}/trending")
    } else {
        format!("/api/{kind}/search?q={}", pct_encode(term.trim()))
    };
    let outcome = async {
        let resp = Request::get(&format!("{}{}", relay(), path))
            .send()
            .await
            .ok()?;
        resp.json::<serde_json::Value>().await.ok()
    }
    .await;
    match outcome {
        Some(v) => {
            let configured = v
                .get("configured")
                .and_then(|c| c.as_bool())
                .unwrap_or(false);
            set_configured.set(configured);
            let results: Vec<GifItem> = v
                .get("results")
                .and_then(|r| serde_json::from_value(r.clone()).ok())
                .unwrap_or_default();
            set_results.set(results);
            if !configured {
                set_status.set("not-configured".into());
            } else if v.get("error").is_some() {
                set_status.set("Service hiccup — try again in a moment.".into());
            } else {
                set_status.set(String::new());
            }
        }
        None => {
            set_configured.set(false);
            set_results.set(Vec::new());
            set_status
                .set("Couldn't reach the service — check your connection and try again.".into());
        }
    }
    set_loaded.set(true);
}

pub fn load_identity() -> Rc<Identity> {
    if let Some(saved) = get("nocturne.rust.identity") {
        if let Ok(identity) = Identity::import_secret(&saved) {
            return Rc::new(identity);
        }
    }
    let identity = Identity::generate("Popeye");
    set("nocturne.rust.identity", &identity.export_secret());
    Rc::new(identity)
}

pub fn load_prekeys() -> HashMap<String, String> {
    get("nocturne.rust.prekeys")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}
pub fn save_prekeys(map: &HashMap<String, String>) {
    if let Ok(raw) = serde_json::to_string(map) {
        set("nocturne.rust.prekeys", &raw);
    }
}

pub fn load_contacts() -> Vec<Contact> {
    // Parse failure must never read as "no contacts": the next save
    // would overwrite storage with an empty list (data loss). Fall
    // back to the backup copy written by save_contacts.
    if let Some(raw) = get("nocturne.rust.contacts") {
        if let Ok(list) = serde_json::from_str::<Vec<Contact>>(&raw) {
            return list;
        }
        // Corrupt/unparseable main copy: recover from backup.
        if let Some(list) = get("nocturne.rust.contacts.bak")
            .and_then(|raw| serde_json::from_str::<Vec<Contact>>(&raw).ok())
        {
            return list;
        }
    }
    Vec::new()
}
pub fn timer_label(secs: u64) -> &'static str {
    match secs {
        300 => "5 min",
        3600 => "1 hour",
        86400 => "1 day",
        604800 => "1 week",
        _ => "off",
    }
}

/// Timer duration applying to a message sent at `ts` under the
/// chat timer (prospective: only messages sent at/after the timer
/// was set). 0 = no disappearing timer for this message.
pub fn timer_secs_for(ts: f64, secs: u64, from: f64) -> u64 {
    if secs > 0 && ts >= from {
        secs
    } else {
        0
    }
}
pub fn msg_expired(m: &ChatMsg, c: &Contact, now: f64) -> bool {
    disappearing_expired(
        m.expire_at,
        m.timer_secs,
        m.ts,
        c.disappear_from,
        c.disappear_secs,
        now,
    )
}
/// Stamp first-view expiry on a received message. Returns the
/// expire_at to sync to the sender (0 if no timer / already seen).
pub fn stamp_seen(m: &mut ChatMsg, seen_ms: f64) -> f64 {
    if m.seen == 0.0 {
        m.seen = seen_ms;
        if m.timer_secs > 0 && m.expire_at == 0.0 {
            m.expire_at = seen_expire_at(seen_ms, m.timer_secs);
            return m.expire_at;
        }
    }
    0.0
}
pub fn default_disappear() -> u64 {
    get("nocturne.rust.default_disappear")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

pub fn save_contacts(list: &[Contact]) {
    // Guard: never let an empty list silently wipe stored contacts
    // (e.g. after a parse failure). Explicit clear-all uses
    // save_contacts_force. Non-empty saves refresh the backup.
    if list.is_empty() {
        if let Some(existing) = get("nocturne.rust.contacts")
            .and_then(|raw| serde_json::from_str::<Vec<Contact>>(&raw).ok())
        {
            if !existing.is_empty() {
                return;
            }
        }
    }
    save_contacts_force(list);
}
pub fn save_contacts_force(list: &[Contact]) {
    if let Ok(raw) = serde_json::to_string(list) {
        set("nocturne.rust.contacts", &raw);
        if !list.is_empty() {
            set("nocturne.rust.contacts.bak", &raw);
        } else if let Some(st) = storage() {
            let _ = st.remove_item("nocturne.rust.contacts.bak");
        }
    }
}

// ---- Push-notification tokens (sender names without leaking them) ----
// The relay is sealed-sender: it must not learn who sent a message
// or anyone's display name. So each device issues every contact an
// opaque random token, shared inside the encrypted channel. The
// sender attaches that token to the envelope; the relay forwards
// it in the push payload; the recipient's service worker maps it
// to the sender's name from an on-device table only.
pub fn random_token() -> String {
    let v = js_sys::eval(
        "(()=>{const a=new Uint8Array(18);crypto.getRandomValues(a);return Array.from(a,b=>b.toString(16).padStart(2,'0')).join('')})()",
    )
    .ok()
    .and_then(|v| v.as_string())
    .unwrap_or_default();
    if v.len() >= 16 {
        v
    } else {
        format!("{}{}", new_msg_id(), new_msg_id())
    }
}

pub fn load_json_map(key: &str) -> serde_json::Map<String, serde_json::Value> {
    get(key)
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// Token this device issued to `contact_id` (rotated weekly; the
/// previous token stays valid in the worker map for in-flight mail).
pub fn my_push_token(contact_id: &str) -> String {
    let mut map = load_json_map("nocturne.push_tokens_mine");
    let now = now_ms();
    let entry = map.get(contact_id).cloned().unwrap_or_default();
    let token = entry
        .get("token")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let ts = entry.get("ts").and_then(|v| v.as_f64()).unwrap_or(0.0);
    if !token.is_empty() && now - ts < 7.0 * 24.0 * 3600.0 * 1000.0 {
        return token;
    }
    let fresh = random_token();
    map.insert(
        contact_id.to_string(),
        serde_json::json!({"token": fresh, "prev": token, "ts": now}),
    );
    set(
        "nocturne.push_tokens_mine",
        &serde_json::Value::Object(map).to_string(),
    );
    fresh
}

/// Token a contact issued to us, to attach when messaging them.
pub fn their_push_token(contact_id: &str) -> Option<String> {
    load_json_map("nocturne.push_tokens_theirs")
        .get(contact_id)
        .and_then(|v| v.as_str())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

pub fn remember_their_push_token(contact_id: &str, token: &str) {
    if token.is_empty() || token.len() > 128 {
        return;
    }
    let mut map = load_json_map("nocturne.push_tokens_theirs");
    map.insert(contact_id.to_string(), serde_json::json!(token));
    set(
        "nocturne.push_tokens_theirs",
        &serde_json::Value::Object(map).to_string(),
    );
}

/// Sync token -> (display name, chat id) into the service worker's
/// IndexedDB. Names never leave this device.
pub fn sync_push_contacts(my_id: &str) {
    let mut entries: Vec<serde_json::Value> = Vec::new();
    for c in load_contacts()
        .iter()
        .filter(|c| !c.note_to_self && c.group_name.is_none())
    {
        let name = if !c.name_override.is_empty() {
            c.name_override.clone()
        } else {
            c.bundle.display_name.clone()
        };
        let token = my_push_token(&c.bundle.identity_id);
        entries.push(serde_json::json!([token, name, c.bundle.identity_id]));
        if let Some(prev) = load_json_map("nocturne.push_tokens_mine")
            .get(&c.bundle.identity_id)
            .and_then(|e| e.get("prev"))
            .and_then(|v| v.as_str())
            .filter(|t| !t.is_empty())
        {
            entries.push(serde_json::json!([prev, name, c.bundle.identity_id]));
        }
    }
    let payload = serde_json::json!({
        "type": "nocturne-contacts",
        "entries": entries,
    })
    .to_string();
    let identity_payload = serde_json::json!({
        "type": "nocturne-identity",
        "identityId": my_id,
    })
    .to_string();
    let _ = js_sys::eval(&format!(
        "if('serviceWorker' in navigator){{navigator.serviceWorker.ready.then(r=>{{const w=r.active||navigator.serviceWorker.controller;if(w){{w.postMessage({payload});w.postMessage({identity_payload});}}}}).catch(()=>{{}});}}"
    ));
}

/// Ask the browser for a push subscription using the relay's
/// current VAPID public key (fetched from the relay, never baked
/// into the client). If an existing subscription was made with a
/// different (rotated/revoked) key, it is dropped and re-created.
/// Returns the subscription JSON for the caller to register with a
/// signed request, or None when push is unavailable/not granted.
async fn browser_push_subscription(request_permission: bool) -> Option<serde_json::Value> {
    let resp = Request::get(&format!("{}/v1/push/public-key", relay()))
        .send()
        .await
        .ok()?;
    let data = resp.json::<serde_json::Value>().await.ok()?;
    let public_key = data.get("public_key")?.as_str()?.to_string();
    if public_key.is_empty() {
        return None;
    }
    let js = r#"(async()=>{
  try{
    if(!('serviceWorker' in navigator)||!window.Notification)return '';
    if(Notification.permission!=='granted'){
      if(!__ASK__)return '';
      const perm=await Notification.requestPermission();
      if(perm!=='granted')return '';
    }
    const reg=await navigator.serviceWorker.ready;
    const keyBytes=Uint8Array.from(atob('__KEY__'.replace(/-/g,'+').replace(/_/g,'/')),c=>c.charCodeAt(0));
    let sub=await reg.pushManager.getSubscription();
    if(sub){
      const cur=sub.options&&sub.options.applicationServerKey
        ?Array.from(new Uint8Array(sub.options.applicationServerKey)):null;
      const same=cur&&cur.length===keyBytes.length&&cur.every((b,i)=>b===keyBytes[i]);
      if(!same){await sub.unsubscribe();sub=null;}
    }
    if(!sub)sub=await reg.pushManager.subscribe({userVisibleOnly:true,applicationServerKey:keyBytes});
    return sub?JSON.stringify(sub):'';
  }catch(_){return '';}
})()"#
        .replace("__KEY__", &public_key)
        .replace("__ASK__", if request_permission { "true" } else { "false" });
    let promise = js_sys::eval(&js).ok()?.dyn_into::<js_sys::Promise>().ok()?;
    let value = wasm_bindgen_futures::JsFuture::from(promise).await.ok()?;
    let raw = value.as_string()?;
    if raw.is_empty() {
        return None;
    }
    serde_json::from_str(&raw).ok()
}

/// Re-register the push subscription with the relay on open
/// (subscriptions rotate/expire silently; VAPID key rotation is
/// handled by re-subscribing with the relay's current key).
pub fn refresh_push_subscription(identity: &Identity) {
    let identity = Identity::import_secret(&identity.export_secret())
        .unwrap_or_else(|_| Identity::generate(""));
    spawn_local(async move {
        // Retry: relay may be cold-starting (Render free) or the
        // VAPID key just rotated — a single silent failure used to
        // leave push dead until the next cold open.
        for attempt in 0..4 {
            if attempt > 0 {
                crate::incoming::sleep_ms(4000 * attempt).await;
            }
            if let Some(sub) = browser_push_subscription(false).await {
                let path = format!("/v1/push/{}", identity.id());
                if signed_post(&identity, &path, &sub)
                    .await
                    .map(|r| r.ok())
                    .unwrap_or(false)
                {
                    return;
                }
            }
        }
    });
}

/// Enable push from the settings row: request permission, subscribe
/// with the relay's current VAPID key, register signed.
pub fn enable_push(identity: &Identity) {
    let identity = Identity::import_secret(&identity.export_secret())
        .unwrap_or_else(|_| Identity::generate(""));
    spawn_local(async move {
        match browser_push_subscription(true).await {
            Some(sub) => {
                let path = format!("/v1/push/{}", identity.id());
                let ok = signed_post(&identity, &path, &sub)
                    .await
                    .map(|r| r.ok())
                    .unwrap_or(false);
                let msg = if ok {
                    "Push notifications on ✓"
                } else {
                    "Push failed: relay rejected the subscription"
                };
                let _ = js_sys::eval(&format!(
                    "window.__nocturneToast&&window.__nocturneToast({msg:?})"
                ));
            }
            None => {
                let _ = js_sys::eval(
                    "window.__nocturneToast&&window.__nocturneToast('Push failed: not allowed or unavailable (on iPhone, install Nocturne to Home Screen first)')",
                );
            }
        }
    });
}

pub async fn publish(identity: &Identity) -> Option<String> {
    let bundle = identity.public_bundle();
    // Bundle first: signed prekey/history/push requests are verified
    // against the stored bundle, so it must exist before they fly.
    let mut invite_code = None;
    if let Ok(body) = serde_json::to_value(&bundle) {
        if let Some(resp) = signed_post(identity, "/v1/bundles", &body).await {
            if let Ok(data) = resp.json::<serde_json::Value>().await {
                invite_code = data
                    .get("invite_code")
                    .and_then(|v| v.as_str())
                    .map(|c| format!("nocturne-{c}"));
            }
        }
    }
    // Top up one-time prekeys so people can message us offline.
    let mut secrets = load_prekeys();
    {
        // Always upload a fresh batch: relay state can be wiped by
        // redeploys while local secrets remain, which used to leave
        // the relay with zero prekeys for this identity.
        let mut publics = Vec::new();
        for _ in 0..20 {
            let (secret, public) = identity.generate_prekey();
            secrets.insert(secret.prekey_id().to_string(), secret.export_secret());
            publics.push(public);
        }
        if secrets.len() > 240 {
            let excess: Vec<String> = secrets.keys().take(secrets.len() - 200).cloned().collect();
            for k in excess {
                secrets.remove(&k);
            }
        }
        save_prekeys(&secrets);
        let _ = signed_post(
            identity,
            "/v1/prekeys",
            &serde_json::json!({"identity_id": identity.id(), "prekeys": publics}),
        )
        .await;
    }
    invite_code
}

pub async fn upload_history(identity: &Identity) {
    let mut contacts = load_contacts();
    // View-once media never enters the history backup.
    for c in contacts.iter_mut() {
        for m in c.messages.iter_mut() {
            if m.view_once {
                m.text = String::new();
                m.viewed = true;
            }
        }
    }
    if contacts.is_empty() {
        return;
    }
    if let Ok(json) = serde_json::to_string(&contacts) {
        let blob = identity.encrypt_history(&json);
        let path = format!("/v1/history/{}", identity.id());
        let _ = signed_post(identity, &path, &serde_json::json!({"blob": blob})).await;
    }
}

pub async fn restore_history(identity: &Identity, set_contacts: WriteSignal<Vec<Contact>>) {
    if !load_contacts().is_empty() {
        return;
    }
    let path = format!("/v1/history/{}", identity.id());
    if let Some(resp) = signed_get(identity, &path).await {
        if let Ok(data) = resp.json::<serde_json::Value>().await {
            if let Some(blob) = data.get("blob").and_then(|b| b.as_str()) {
                if let Some(json) = identity.decrypt_history(blob) {
                    if let Ok(mut list) = serde_json::from_str::<Vec<Contact>>(&json) {
                        let now = now_ms();
                        for c in list.iter_mut() {
                            let (secs, from) = (c.disappear_secs, c.disappear_from);
                            c.messages.retain(|m| {
                                !disappearing_expired(
                                    m.expire_at,
                                    m.timer_secs,
                                    m.ts,
                                    from,
                                    secs,
                                    now,
                                )
                            });
                            c.unread = 0;
                        }
                        save_contacts(&list);
                        set_contacts.set(list);
                    }
                }
            }
        }
    }
}

// ---- sending (prekey fetch + sealed envelope POST) ----
pub async fn send_one(identity: &Identity, member: &PublicBundle, payload: &str) -> bool {
    // Receipts, reactions and profile sync: never buzz the phone.
    send_one_hints(identity, member, payload, false, "", false).await
}

pub async fn send_one_notify(
    identity: &Identity,
    member: &PublicBundle,
    payload: &str,
    mid: &str,
    group: bool,
) -> bool {
    send_one_hints(identity, member, payload, true, mid, group).await
}

pub async fn send_one_hints(
    identity: &Identity,
    member: &PublicBundle,
    payload: &str,
    notify: bool,
    mid: &str,
    group: bool,
) -> bool {
    let url = format!("{}/v1/prekeys/{}", relay(), member.identity_id);
    let prekey: Option<PrekeyPublic> = match Request::get(&url).send().await {
        Ok(resp) => resp
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|v| serde_json::from_value(v.get("prekey")?.clone()).ok()),
        Err(_) => None,
    };
    let Some(prekey) = prekey else { return false };
    match encrypt_to_prekey(identity, member, &prekey, payload) {
        Ok(envelope) => {
            let body = serde_json::json!({
                "recipient_id": member.identity_id,
                "envelope": serde_json::to_string(&envelope).unwrap_or_default(),
                "notify": notify,
                "push_token": if notify { their_push_token(&member.identity_id) } else { None },
                "msg_id": if mid.is_empty() { None } else { Some(mid) },
                "kind": if group { Some("group") } else { None },
            });
            if let Ok(req) = Request::post(&format!("{}/v1/envelopes", relay())).json(&body) {
                let _ = req.send().await;
            }
            true
        }
        Err(_) => false,
    }
}
