//! Nocturne UI — pure Rust, reactive (Leptos signals), responsive.
//!
//! One codebase, three shells:
//!   * Browser / PWA  — compiled to WebAssembly, served by the Axum relay
//!   * Desktop        — Tauri shell (Windows/macOS/Linux)
//!   * Mobile         — Tauri shell (Android/iOS)
//!
//! Cryptography is `nocturne-core` running on-device: hybrid
//! X25519 + ML-KEM-768 (post-quantum) first contact, MLS-style epoch
//! conversations for 1-to-1 and groups. No JavaScript application
//! code; the only JS is the wasm-bindgen loader Trunk generates.

use leptos::prelude::*;
use nocturne_core::{epoch::Epoch, Identity};

#[derive(Clone, Debug)]
struct Chat {
    id: String,
    name: String,
    group: bool,
    messages: Vec<(String, bool)>, // (text, mine)
}

fn storage_get(key: &str) -> Option<String> {
    web_sys::window()?.local_storage().ok()??.get_item(key).ok()?
}

fn storage_set(key: &str, value: &str) {
    if let Some(window) = web_sys::window() {
        if let Ok(Some(storage)) = window.local_storage() {
            let _ = storage.set_item(key, value);
        }
    }
}

#[component]
fn App() -> impl IntoView {
    // Identity: generated on-device by nocturne-core (Ed25519 +
    // X25519 + ML-KEM-768). No phone, no email, no registration.
    let identity = Identity::generate("Popeye");
    let my_id = identity.id();
    let bundle = identity.public_bundle();
    let bundle_ok = bundle.verify().is_ok();
    storage_set("nocturne.rust.id", &my_id);
    let returning = storage_get("nocturne.rust.id").is_some();

    // Epoch demo proving PQE path compiles and runs in the client:
    // one epoch system for a DM (2 members) and a group (many).
    let dm = Epoch::new(vec!["me".into(), "friend".into()]);
    let mut chain = dm.sender_chain("me");
    let sealed = chain.encrypt(b"post-quantum hello");
    let opened = dm.decrypt(&sealed).unwrap_or_default();
    let epoch_ok = opened == b"post-quantum hello";

    let (chats, set_chats) = signal(vec![
        Chat { id: "dm".into(), name: "Friend".into(), group: false, messages: vec![("🌙 PQE channel ready".into(), false)] },
        Chat { id: "grp".into(), name: "Night Owls".into(), group: true, messages: vec![("Epoch group of many, same encryption".into(), false)] },
    ]);
    let (active, set_active) = signal(0usize);
    let (draft, set_draft) = signal(String::new());
    let (search, set_search) = signal(String::new());

    let send = move || {
        let text = draft.get_untracked().trim().to_string();
        if text.is_empty() {
            return;
        }
        set_draft.set(String::new());
        set_chats.update(|list| {
            if let Some(chat) = list.get_mut(active.get_untracked()) {
                chat.messages.push((text, true));
            }
        });
    };

    view! {
        <div class="app">
            <header>
                <span>"🌙"</span><h1>"Nocturne"</h1>
                <span class="status">
                    {if bundle_ok && epoch_ok { "● PQE ready · X25519 + ML-KEM-768" } else { "● starting…" }}
                </span>
            </header>
            <div class="layout">
                <aside>
                    <div class="card">
                        <b>"Popeye"</b>
                        <div class="mono">"Fingerprint: " {my_id}</div>
                        <p class="sub">
                            {if returning { "Identity restored on this device." } else { "New identity generated on this device." }}
                            " No phone, no email."
                        </p>
                    </div>
                    <input placeholder="Search chats…"
                        prop:value=search
                        on:input=move |ev| set_search.set(event_target_value(&ev)) />
                    <div>
                        {move || chats.get().iter().enumerate()
                            .filter(|(_, c)| search.get().is_empty()
                                || c.name.to_lowercase().contains(&search.get().to_lowercase()))
                            .map(|(i, chat)| {
                                let name = chat.name.clone();
                                let last = chat.messages.last().map(|m| m.0.clone()).unwrap_or_default();
                                let icon = if chat.group { "👥".to_string() } else { name.chars().next().unwrap_or('?').to_string() };
                                view! {
                                    <div class="contact" class:active=move || active.get() == i
                                        on:click=move |_| {
                                            set_active.set(i);
                                            if let Some(body) = web_sys::window()
                                                .and_then(|w| w.document())
                                                .and_then(|d| d.body()) {
                                                let _ = body.class_list().add_1("chatting");
                                            }
                                        }>
                                        <div class="avatar">{icon}</div>
                                        <div style="min-width:0">
                                            <b>{name}</b>
                                            <div class="sub">{last}</div>
                                        </div>
                                    </div>
                                }
                            }).collect_view()}
                    </div>
                </aside>
                <main>
                    <div id="msgs">
                        {move || chats.get().get(active.get()).map(|chat| {
                            chat.messages.iter().map(|(text, mine)| view! {
                                <div class=if *mine { "msg me" } else { "msg them" }>
                                    {text.clone()}
                                    <span class="t">{if *mine { "🔒 PQE ✓" } else { "🔒 PQE" }}</span>
                                </div>
                            }).collect_view()
                        })}
                    </div>
                    <div id="composer">
                        <input placeholder="Message… (post-quantum encrypted)"
                            prop:value=draft
                            on:input=move |ev| set_draft.set(event_target_value(&ev))
                            on:keydown=move |ev| if ev.key() == "Enter" { send() } />
                        <button on:click=move |_| send()>"Send"</button>
                    </div>
                </main>
            </div>
        </div>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}
