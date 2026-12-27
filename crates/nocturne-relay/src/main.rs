//! Nocturne relay — a deliberately "dumb" server.
//!
//! It stores only:
//!   * public identity bundles   (public keys + signature)
//!   * one-time prekeys          (public halves, handed out once)
//!   * encrypted envelopes       (ciphertext it cannot read)
//!
//! It never sees a private key, a plaintext, a phone number, or an
//! email address. There are no accounts and no registration endpoint:
//! an identity exists the moment a device generates its keys.
//!
//! Run:  cargo run -p nocturne-relay        (listens on 127.0.0.1:8787)
//!
//! Prototype notes: state is in-memory and there is no TLS, rate
//! limiting, or persistence yet. A production relay needs all three,
//! plus abuse controls — see the README roadmap.

use serde_json::{json, Value};

/// The Nocturne web app, embedded so one URL serves app + relay.
const APP_HTML: &str = include_str!("../../../index.html");
const MANIFEST: &str = include_str!("../../../manifest.webmanifest");
const SERVICE_WORKER: &str = include_str!("../../../sw.js");
const ICON: &str = include_str!("../../../icon.svg");
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct State {
    /// identity_id -> public bundle JSON
    bundles: HashMap<String, Value>,
    /// identity_id -> stack of one-time prekey JSON values
    prekeys: HashMap<String, Vec<Value>>,
    /// recipient_id -> queued envelope JSON values
    envelopes: HashMap<String, Vec<Value>>,
}

fn main() {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8787);
    let listener = TcpListener::bind(("0.0.0.0", port)).expect("bind relay port");
    println!("nocturne-relay listening on http://0.0.0.0:{port}");
    println!("stores: public bundles, one-time prekeys, ciphertext only");

    let state = Arc::new(Mutex::new(State::default()));
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let state = Arc::clone(&state);
                std::thread::spawn(move || handle(stream, state));
            }
            Err(err) => eprintln!("accept error: {err}"),
        }
    }
}

fn handle(mut stream: TcpStream, state: Arc<Mutex<State>>) {
    let Some((method, path, body)) = read_request(&mut stream) else {
        return respond(&mut stream, 400, json!({"error": "bad request"}));
    };
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    if method == "GET" {
        match path.as_str() {
            "/" | "/index.html" => return respond_html(&mut stream, APP_HTML),
            "/manifest.webmanifest" => {
                return respond_text(&mut stream, "application/manifest+json", MANIFEST)
            }
            "/sw.js" => return respond_text(&mut stream, "text/javascript", SERVICE_WORKER),
            "/icon.svg" => return respond_text(&mut stream, "image/svg+xml", ICON),
            _ => {}
        }
    }
    let mut state = state.lock().expect("state lock");

    let (status, payload) = match (method.as_str(), segments.as_slice()) {
        ("OPTIONS", _) => (200, json!({"ok": true})),
        ("GET", ["health"]) => (
            200,
            json!({
                "status": "ok",
                "service": "nocturne-relay",
                "stores": "public bundles, one-time prekeys, ciphertext envelopes only",
                "accounts": "none — no phone, no email, no registration"
            }),
        ),

        // Publish / fetch a public identity bundle.
        ("POST", ["v1", "bundles"]) => match parse_body(&body) {
            Some(bundle) => match bundle.get("identity_id").and_then(Value::as_str) {
                Some(id) => {
                    let id = id.to_string();
                    state.bundles.insert(id.clone(), bundle);
                    (201, json!({"stored": "bundle", "identity_id": id}))
                }
                None => (400, json!({"error": "bundle needs identity_id"})),
            },
            None => (400, json!({"error": "invalid JSON"})),
        },
        ("GET", ["v1", "bundles", id]) => match state.bundles.get(*id) {
            Some(bundle) => (200, bundle.clone()),
            None => (404, json!({"error": "unknown identity_id"})),
        },

        // Publish one-time prekeys; fetching pops exactly one, so a
        // prekey can never be handed to two senders.
        ("POST", ["v1", "prekeys"]) => match parse_body(&body) {
            Some(prekey) => match prekey.get("identity_id").and_then(Value::as_str) {
                Some(id) => {
                    let id = id.to_string();
                    let queue = state.prekeys.entry(id.clone()).or_default();
                    queue.push(prekey);
                    (201, json!({"stored": "prekey", "identity_id": id, "available": queue.len()}))
                }
                None => (400, json!({"error": "prekey needs identity_id"})),
            },
            None => (400, json!({"error": "invalid JSON"})),
        },
        ("GET", ["v1", "prekeys", id]) => {
            match state.prekeys.get_mut(*id).and_then(Vec::pop) {
                Some(prekey) => (200, prekey),
                None => (404, json!({"error": "no prekeys available for this identity"})),
            }
        }

        // Drop off / collect encrypted envelopes. The relay cannot read
        // these: no sender field, no plaintext, only ciphertext.
        ("POST", ["v1", "envelopes"]) => match parse_body(&body) {
            Some(envelope) => match envelope.get("recipient_id").and_then(Value::as_str) {
                Some(id) => {
                    let id = id.to_string();
                    let queue = state.envelopes.entry(id.clone()).or_default();
                    queue.push(envelope);
                    (202, json!({"queued_for": id, "waiting": queue.len()}))
                }
                None => (400, json!({"error": "envelope needs recipient_id"})),
            },
            None => (400, json!({"error": "invalid JSON"})),
        },
        ("GET", ["v1", "envelopes", id]) => {
            let waiting = state.envelopes.remove(*id).unwrap_or_default();
            (200, json!({"recipient_id": id, "envelopes": waiting}))
        }

        _ => (404, json!({"error": "not found"})),
    };

    respond(&mut stream, status, payload);
}

fn parse_body(body: &[u8]) -> Option<Value> {
    serde_json::from_slice(body).ok()
}

/// Minimal HTTP/1.1 request reader — enough for JSON APIs, no framework.
/// (A production relay would use axum/tokio + TLS instead.)
fn read_request(stream: &mut TcpStream) -> Option<(String, String, Vec<u8>)> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(pos) = find(&buffer, b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buffer.len() > 64 * 1024 {
            return None;
        }
    }

    let headers = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = headers.lines();
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.split('?').next()?.to_string();

    let content_length: usize = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse().ok())
        .unwrap_or(0);

    let mut body = buffer[header_end..].to_vec();
    while body.len() < content_length {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(content_length);
    Some((method, path, body))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn respond_html(stream: &mut TcpStream, html: &str) {
    respond_text(stream, "text/html; charset=utf-8", html);
}

fn respond_text(stream: &mut TcpStream, content_type: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: {content_type}\r\ncache-control: no-cache\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
}

fn respond(stream: &mut TcpStream, status: u16, payload: Value) {
    let body = payload.to_string();
    let reason = match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Error",
    };
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\naccess-control-allow-origin: *\r\naccess-control-allow-methods: GET, POST, OPTIONS\r\naccess-control-allow-headers: content-type\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
}
