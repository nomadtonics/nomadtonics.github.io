//! Nocturne UI — pure Rust, reactive (Leptos), responsive, PQE.
//!
//! Identity, prekeys and message encryption are `nocturne-core`
//! running on-device: hybrid X25519 + ML-KEM-768 envelopes through
//! the Axum relay (WebSocket live delivery, polling fallback).
//! No phone, no email, sealed sender.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use futures_util::StreamExt;
use gloo_net::http::Request;
use gloo_net::websocket::{futures::WebSocket, Message};
use leptos::prelude::*;
use leptos::task::spawn_local;
use nocturne_core::{
    decrypt_with_prekey, encrypt_to_prekey, Envelope, Identity, PrekeyPublic, PrekeySecret,
    PublicBundle,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::rc::Rc;

const RELAY: &str = "https://nocturne-hv4p.onrender.com";

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ChatMsg {
    text: String,
    mine: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Contact {
    bundle: PublicBundle,
    messages: Vec<ChatMsg>,
    unread: usize,
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}
fn get(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}
fn set(key: &str, value: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, value);
    }
}

fn load_identity() -> Rc<Identity> {
    if let Some(saved) = get("nocturne.rust.identity") {
        if let Ok(identity) = Identity::import_secret(&saved) {
            return Rc::new(identity);
        }
    }
    let identity = Identity::generate("Popeye");
    set("nocturne.rust.identity", &identity.export_secret());
    Rc::new(identity)
}

fn load_prekeys() -> HashMap<String, String> {
    get("nocturne.rust.prekeys")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}
fn save_prekeys(map: &HashMap<String, String>) {
    if let Ok(raw) = serde_json::to_string(map) {
        set("nocturne.rust.prekeys", &raw);
    }
}

fn load_contacts() -> Vec<Contact> {
    get("nocturne.rust.contacts")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}
fn save_contacts(list: &[Contact]) {
    if let Ok(raw) = serde_json::to_string(list) {
        set("nocturne.rust.contacts", &raw);
    }
}

async fn publish(identity: &Identity) {
    let bundle = identity.public_bundle();
    let _ = Request::post(&format!("{RELAY}/v1/bundles"))
        .json(&bundle)
        .map(|r| r.send());
    // Top up one-time prekeys so people can message us offline.
    let mut secrets = load_prekeys();
    if secrets.len() < 10 {
        let mut publics = Vec::new();
        for _ in 0..10 {
            let (secret, public) = identity.generate_prekey();
            secrets.insert(secret.prekey_id().to_string(), secret.export_secret());
            publics.push(public);
        }
        save_prekeys(&secrets);
        if let Ok(req) = Request::post(&format!("{RELAY}/v1/prekeys")).json(
            &serde_json::json!({"identity_id": identity.id(), "prekeys": publics}),
        ) {
            let _ = req.send().await;
        }
    }
    if let Ok(req) = Request::post(&format!("{RELAY}/v1/bundles")).json(&bundle) {
        let _ = req.send().await;
    }
}

#[component]
fn App() -> impl IntoView {
    let identity = load_identity();
    let (show_settings, set_show_settings) = signal(false);
    let (name_in, set_name_in) = signal(identity.display_name().to_string());
    let (my_name, set_my_name) = signal(identity.display_name().to_string());
    let my_id = identity.id();
    let invite = format!(
        "nocturne-pq1.{}",
        URL_SAFE_NO_PAD.encode(serde_json::to_string(&identity.public_bundle()).unwrap_or_default())
    );

    let (contacts, set_contacts) = signal(load_contacts());
    let (active, set_active) = signal(0usize);
    let (draft, set_draft) = signal(String::new());
    let (invite_in, set_invite_in) = signal(String::new());
    let (status, set_status) = signal("connecting…".to_string());
    let (notice, set_notice) = signal(String::new());

    // Publish bundle + prekeys, then listen live over WebSocket.
    {
        let identity = identity.clone();
        let my_id = my_id.clone();
        spawn_local(async move {
            publish(&identity).await;
            set_status.set("● PQE ready · relay connected".into());
            let ws_url = format!(
                "wss://nocturne-hv4p.onrender.com/v1/ws/{}",
                my_id
            );
            if let Ok(mut ws) = WebSocket::open(&ws_url) {
                while let Some(Ok(Message::Text(text))) = ws.next().await {
                    handle_incoming(&text, &my_id, set_contacts);
                }
            }
            set_status.set("● reconnecting…".into());
        });
    }
    // Polling fallback every 15s (also collects queued envelopes).
    {
        let my_id = my_id.clone();
        spawn_local(async move {
            loop {
                if let Ok(resp) =
                    Request::get(&format!("{RELAY}/v1/envelopes/{my_id}")).send().await
                {
                    if let Ok(data) = resp.json::<serde_json::Value>().await {
                        if let Some(items) = data.get("envelopes").and_then(|v| v.as_array()) {
                            for item in items {
                                handle_incoming(&item.to_string(), &my_id, set_contacts);
                            }
                        }
                    }
                }
                gloo_timers_sleep().await;
            }
        });
    }

    let add_contact = move |_| {
        let raw = invite_in.get_untracked();
        let Some(encoded) = raw.trim().strip_prefix("nocturne-pq1.") else {
            set_notice.set("That invite code does not look valid.".into());
            return;
        };
        let Ok(bytes) = URL_SAFE_NO_PAD.decode(encoded) else {
            set_notice.set("That invite code does not look valid.".into());
            return;
        };
        let Ok(bundle) = serde_json::from_slice::<PublicBundle>(&bytes) else {
            set_notice.set("That invite code does not look valid.".into());
            return;
        };
        if bundle.verify().is_err() {
            set_notice.set("Invite signature check failed — do not trust it.".into());
            return;
        }
        set_contacts.update(|list| {
            if !list.iter().any(|c| c.bundle.identity_id == bundle.identity_id) {
                list.push(Contact { bundle, messages: vec![], unread: 0 });
            }
            save_contacts(list);
        });
        set_invite_in.set(String::new());
        set_notice.set("Contact added ✓".into());
    };

    let send = {
        let identity = identity.clone();
        move || {
            let text = draft.get_untracked().trim().to_string();
            if text.is_empty() {
                return;
            }
            let Some(contact) = contacts.get_untracked().get(active.get_untracked()).cloned()
            else {
                set_notice.set("Add a contact first.".into());
                return;
            };
            set_draft.set(String::new());
            let identity = identity.clone();
            spawn_local(async move {
                // Fetch one of their one-time prekeys from the relay.
                let url = format!("{RELAY}/v1/prekeys/{}", contact.bundle.identity_id);
                let prekey: Option<PrekeyPublic> = match Request::get(&url).send().await {
                    Ok(resp) => resp
                        .json::<serde_json::Value>()
                        .await
                        .ok()
                        .and_then(|v| serde_json::from_value(v.get("prekey")?.clone()).ok()),
                    Err(_) => None,
                };
                let Some(prekey) = prekey else {
                    set_notice.set("No prekeys left for them — ask them to open Nocturne.".into());
                    return;
                };
                match encrypt_to_prekey(&identity, &contact.bundle, &prekey, &text) {
                    Ok(envelope) => {
                        let body = serde_json::json!({
                            "recipient_id": contact.bundle.identity_id,
                            "envelope": serde_json::to_string(&envelope).unwrap_or_default(),
                        });
                        if let Ok(req) = Request::post(&format!("{RELAY}/v1/envelopes")).json(&body)
                        {
                            let _ = req.send().await;
                        }
                        set_contacts.update(|list| {
                            if let Some(c) = list
                                .iter_mut()
                                .find(|c| c.bundle.identity_id == contact.bundle.identity_id)
                            {
                                c.messages.push(ChatMsg { text, mine: true });
                            }
                            save_contacts(list);
                        });
                    }
                    Err(_) => set_notice.set("Encryption failed.".into()),
                }
            });
        }
    };

    view! {
        <div class="app">
            <header>
                <span>"🌙"</span><h1>"Nocturne"</h1>
                <span class="status">{move || status.get()}</span>
                <button class="ghost" on:click=move |_| set_show_settings.update(|v| *v = !*v)>"⚙️ Profile & settings"</button>
            </header>
            
            {let secret = identity.export_secret(); let my_id = my_id.clone(); let invite = invite.clone(); move || show_settings.get().then(|| {
                let secret = secret.clone();
                let save_name = move |_| {
                    let name = name_in.get_untracked().trim().to_string();
                    if name.is_empty() { return; }
                    // Re-sign bundle under the new name, same keys/fingerprint.
                    let mut updated = Identity::import_secret(&secret).unwrap();
                    updated.set_display_name(name.clone());
                    set("nocturne.rust.identity", &updated.export_secret());
                    set_my_name.set(name);
                    set_notice.set("Name saved. Reload to republish your bundle.".into());
                    spawn_local(async move { publish(&updated).await; });
                };
                view! {
                    <div class="card" style="margin:12px">
                        <h3 style="margin:4px 0">"👤 Profile"</h3>
                        <label class="sub">"Display name"</label>
                        <div style="display:flex;gap:8px">
                            <input prop:value=name_in on:input=move |ev| set_name_in.set(event_target_value(&ev)) />
                            <button on:click=save_name>"Save"</button>
                        </div>
                        <p class="mono">"Fingerprint: " {my_id.clone()}</p>
                        <label class="sub">"Your PQE invite code"</label>
                        <textarea rows="3" readonly prop:value=invite.clone() />
                        <h3 style="margin:14px 0 4px">"⚙️ Settings"</h3>
                        <p class="sub">"Encryption: hybrid X25519 + ML-KEM-768 (PQE), sealed sender, one-time prekeys."</p>
                        <p class="sub">"Relay: nocturne-hv4p.onrender.com (Axum) — ciphertext only, no accounts, no phone/email."</p>
                        <p class="sub">"Storage: identity, contacts and chats live only on this device."</p>
                        <div style="display:flex;gap:8px;flex-wrap:wrap">
                            <button class="ghost" on:click=move |_| {
                                set_contacts.set(vec![]); save_contacts(&[]);
                                set_notice.set("All chats cleared on this device.".into());
                            }>"Clear all chats"</button>
                            <button class="ghost" on:click=move |_| {
                                if let Some(s) = storage() {
                                    let _ = s.remove_item("nocturne.rust.identity");
                                    let _ = s.remove_item("nocturne.rust.prekeys");
                                    let _ = s.remove_item("nocturne.rust.contacts");
                                }
                                if let Some(w) = web_sys::window() { let _ = w.location().reload(); }
                            }>"Reset identity"</button>
                        </div>
                        <p class="sub">"Reset creates a brand-new fingerprint — friends will need your new invite."</p>
                    </div>
                }
            })}
            <div class="layout">
                <aside>
                    <div class="card">
                        <b>{move || my_name.get()}</b>
                        <div class="mono">"Fingerprint: " {my_id.clone()}</div>
                        <p class="sub">"Pure Rust · PQE (X25519 + ML-KEM-768). No phone, no email."</p>
                        <label class="sub">"Your invite code"</label>
                        <textarea rows="3" readonly prop:value=invite />
                    </div>
                    <div class="card">
                        <textarea rows="3" placeholder="Paste their nocturne-pq1.… invite"
                            prop:value=invite_in
                            on:input=move |ev| set_invite_in.set(event_target_value(&ev)) />
                        <button style="width:100%" on:click=add_contact>"Start encrypted chat"</button>
                        <p class="sub">{move || notice.get()}</p>
                    </div>
                    <div>
                        {move || {
                            let list = contacts.get();
                            if list.is_empty() {
                                view! { <div class="card"><p class="sub">"No chats yet. Share your invite, paste theirs."</p></div> }.into_any()
                            } else {
                                list.iter().enumerate().map(|(i, contact)| {
                                    let name = contact.bundle.display_name.clone();
                                    let last = contact.messages.last().map(|m| m.text.clone()).unwrap_or_else(|| "No messages yet".into());
                                    let icon = name.chars().next().unwrap_or('?').to_string();
                                    view! {
                                        <div class="contact" class:active=move || active.get() == i
                                            on:click=move |_| {
                                                set_active.set(i);
                                                if let Some(body) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.body()) {
                                                    let _ = body.class_list().add_1("chatting");
                                                }
                                            }>
                                            <div class="avatar">{icon}</div>
                                            <div style="min-width:0"><b>{name}</b><div class="sub">{last}</div></div>
                                        </div>
                                    }
                                }).collect_view().into_any()
                            }
                        }}
                    </div>
                </aside>
                <main>
                    <div id="msgs">
                        {move || contacts.get().get(active.get()).map(|contact| {
                            contact.messages.iter().map(|m| view! {
                                <div class=if m.mine { "msg me" } else { "msg them" }>
                                    {m.text.clone()}
                                    <span class="t">"🔒 PQE"</span>
                                </div>
                            }).collect_view()
                        })}
                    </div>
                    <div id="composer">
                        <input placeholder="Message… (post-quantum encrypted)"
                            prop:value=draft
                            on:input=move |ev| set_draft.set(event_target_value(&ev))
                            on:keydown={
                                let send = send.clone();
                                move |ev| if ev.key() == "Enter" { send() }
                            } />
                        <button on:click=move |_| send()>"Send"</button>
                    </div>
                </main>
            </div>
        </div>
    }
}

fn handle_incoming(
    raw: &str,
    my_id: &str,
    set_contacts: WriteSignal<Vec<Contact>>,
) {
    let Ok(item) = serde_json::from_str::<serde_json::Value>(raw) else { return };
    let Some(env_raw) = item.get("envelope").and_then(|v| v.as_str()) else { return };
    let Ok(envelope) = serde_json::from_str::<Envelope>(env_raw) else { return };
    let mut secrets = load_prekeys();
    let Some(secret_json) = secrets.remove(&envelope.prekey_id) else { return };
    save_prekeys(&secrets);
    let Ok(secret) = PrekeySecret::import_secret(&secret_json) else { return };
    if let Ok((sender, text)) = decrypt_with_prekey(my_id, secret, &envelope) {
        set_contacts.update(|list| {
            if let Some(c) = list
                .iter_mut()
                .find(|c| c.bundle.identity_id == sender.identity_id)
            {
                c.messages.push(ChatMsg { text, mine: false });
                c.unread += 1;
            } else {
                list.push(Contact {
                    bundle: sender,
                    messages: vec![ChatMsg { text, mine: false }],
                    unread: 1,
                });
            }
            save_contacts(list);
        });
    }
}

async fn gloo_timers_sleep() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 15000);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}
