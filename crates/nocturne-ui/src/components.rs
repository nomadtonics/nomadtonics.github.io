//! Shared components: EditField (contenteditable, no iOS
//! accessory-bar form fields) and Onboarding (sign-up / recovery).

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use futures_util::StreamExt;
use gloo_net::http::Request;
use gloo_net::websocket::{futures::WebSocket, Message};
use leptos::prelude::*;
use leptos::task::spawn_local;
use nocturne_core::{
    decrypt_with_prekey_authenticated, disappearing_expired, encrypt_to_prekey, seen_expire_at, safety_number, Envelope, Identity, PrekeyPublic,
    PrekeySecret, PublicBundle,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use crate::state::*;

/// v18: shared text entry as contenteditable div — NO form
/// controls anywhere in the DOM, so iOS shows no ^ v ✓ form
/// accessory pill on any screen (composer, search, sign-up,
/// recovery, profile, invite, group). Plain-text paste,
/// placeholder, Enter blurs single-line fields.
#[component]
pub(crate) fn EditField(
    value: ReadSignal<String>,
    set_value: WriteSignal<String>,
    placeholder: &'static str,
    #[prop(optional)] class: &'static str,
    #[prop(optional)] multiline: bool,
    #[prop(optional)] autocap: &'static str,
    #[prop(optional)] style: &'static str,
    #[prop(optional)] id: &'static str,
    #[prop(optional)] on_change: Option<Rc<dyn Fn()>>,
) -> impl IntoView {
    let node = NodeRef::<leptos::html::Div>::new();
    // Sync external changes (clear search, prefilled name) into
    // the DOM when the field is not being typed in.
    Effect::new(move |_| {
        let v = value.get();
        if let Some(el) = node.get() {
            let focused = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.active_element())
                .map(|a| a == *el.as_ref())
                .unwrap_or(false);
            if (!focused || v.is_empty()) && el.inner_text() != v {
                el.set_text_content(Some(&v));
            }
        }
    });
    view! {
        <div node_ref=node id=id class=format!("edit-field {class}")
            class:is-empty=move || value.get().is_empty()
            style=style
            contenteditable="true" role="textbox"
            aria-multiline=if multiline { "true" } else { "false" }
            aria-label=placeholder
            data-placeholder=placeholder
            autocapitalize=if autocap.is_empty() { "sentences" } else { autocap }
            spellcheck="false"
            on:input=move |ev| {
                let text = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
                    .map(|e| e.inner_text()).unwrap_or_default();
                let text = if text == "\n" { String::new() } else { text };
                set_value.set(text);
                if let Some(cb) = &on_change { cb(); }
            }
            on:paste=move |ev| {
                ev.prevent_default();
                let _ = js_sys::eval("var t=(event.clipboardData||window.clipboardData).getData('text/plain');document.execCommand('insertText',false,t);");
            }
            on:keydown=move |ev| {
                if ev.key() == "Enter" && !multiline {
                    ev.prevent_default();
                    if let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) {
                        let _ = el.blur();
                    }
                }
            }></div>
    }
}

#[component]
pub(crate) fn Onboarding() -> impl IntoView {
    let (mode, set_mode) = signal("welcome".to_string());
    let (name, set_name) = signal(String::new());
    let (recovery, set_recovery) = signal(String::new());
    let (new_key, set_new_key) = signal(String::new());
    let (check_words, set_check_words) = signal(String::new());
    let (error, set_error) = signal(String::new());
    view! {
        <div class="app onboarding">
            <div class="onboard-card">
                <div style="font-size:64px;text-align:center">"🌙"</div>
                <h1 style="text-align:center;margin:6px 0">"Nocturne"</h1>
                <p class="sub" style="text-align:center;white-space:normal">"Privacy-first, post-quantum messaging. No phone, no email."</p>
                {move || match mode.get().as_str() {
                    "signup" => view! { <div>
                        <label class="sub">"Display name"</label>
                        <EditField value=name set_value=set_name placeholder="Your name" />
                        <button style="width:100%;margin-top:12px" on:click=move |_| {
                            let display = name.get_untracked();
                            if display.trim().is_empty() {
                                set_error.set("Please enter a display name so contacts know who is messaging them.".into());
                                return;
                            }
                            let display = display.trim().to_string();
                            let (identity, phrase) = Identity::generate_with_phrase(&display);
                            set("nocturne.rust.identity", &identity.export_secret());
                            set("nocturne.rust.phrase", &phrase);
                            set_new_key.set(phrase);
                            set_mode.set("saved".into());
                        }>"Create my account"</button>
                        <button class="ghost" style="width:100%;margin-top:8px" on:click=move |_| set_mode.set("welcome".into())>"‹ Back"</button>
                        <p class="sub" style="white-space:normal;color:#ff9a9a">{move || error.get()}</p>
                    </div> }.into_any(),
                    "saved" => view! { <div>
                        <h3>"🔑 Save your 24 recovery words"</h3>
                        <p class="sub" style="white-space:normal">"Write these 24 words in order, offline. They are the only way to log back in — anyone with them IS you."</p>
                        <div class="word-grid">
                            {move || new_key.get().split_whitespace().enumerate().map(|(i,w)| view! {
                                <div class="word"><span>{i+1}</span>{w.to_string()}</div>
                            }).collect_view()}
                        </div>
                        <button class="ghost" style="width:100%;margin-top:8px" on:click=move |_| {
                            let key = new_key.get_untracked();
                            let _ = js_sys::eval(&format!("navigator.clipboard&&navigator.clipboard.writeText({key:?})"));
                        }>"📋 Copy 24 words"</button>
                        <button style="width:100%;margin-top:8px" on:click=move |_| set_mode.set("verify".into())>"I've saved them — verify"</button>
                    </div> }.into_any(),
                    "verify" => view! { <div>
                        <h3>"Confirm your words"</h3>
                        <p class="sub" style="white-space:normal">"Type words number 3, 11 and 24 from your list, separated by spaces."</p>
                        <EditField value=check_words set_value=set_check_words placeholder="word3 word11 word24" autocap="none" />
                        <button style="width:100%;margin-top:12px" on:click=move |_| {
                            let words: Vec<String> = new_key.get_untracked().split_whitespace().map(|w| w.to_string()).collect();
                            let given: Vec<String> = check_words.get_untracked().split_whitespace().map(|w| w.to_lowercase()).collect();
                            if given.len() == 3 && words.len() == 24
                                && given[0] == words[2] && given[1] == words[10] && given[2] == words[23] {
                                if let Some(w) = web_sys::window() { let _ = w.location().reload(); }
                            } else {
                                set_error.set("Those words don't match — check your list and try again.".into());
                            }
                        }>"Verify & enter Nocturne"</button>
                        <button class="ghost" style="width:100%;margin-top:8px" on:click=move |_| set_mode.set("saved".into())>"‹ See words again"</button>
                        <p class="sub" style="white-space:normal">{move || error.get()}</p>
                    </div> }.into_any(),
                    "login" => view! { <div>
                        <label class="sub">"Your 24 recovery words"</label>
                        <EditField value=recovery set_value=set_recovery placeholder="word1 word2 word3 … word24" multiline=true autocap="none" class="edit-multiline" />
                        <EditField value=name set_value=set_name placeholder="Display name" style="margin-top:8px" />
                        <button style="width:100%;margin-top:12px" on:click=move |_| {
                            let raw = recovery.get_untracked();
                            {
                                let display = name.get_untracked();
                                let display = if display.trim().is_empty() { "Nocturne user".to_string() } else { display.trim().to_string() };
                                match Identity::from_phrase(&display, raw.trim()) {
                                    Ok(restored) => {
                                        set("nocturne.rust.identity", &restored.export_secret());
                                        set("nocturne.rust.phrase", &raw.trim().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase());
                                        if let Some(w) = web_sys::window() { let _ = w.location().reload(); }
                                    }
                                    Err(_) => set_error.set("Those 24 words don't check out — verify spelling and order.".into()),
                                }
                                return;
                            }
                        }>"Log in"</button>
                        <button class="ghost" style="width:100%;margin-top:8px" on:click=move |_| set_mode.set("welcome".into())>"‹ Back"</button>
                        <p class="sub" style="white-space:normal">{move || error.get()}</p>
                    </div> }.into_any(),
                    _ => view! { <div>
                        <button style="width:100%;margin-top:16px" on:click=move |_| set_mode.set("signup".into())>"Sign up"</button>
                        <button class="ghost" style="width:100%;margin-top:10px" on:click=move |_| set_mode.set("login".into())>"Log in with 24 words"</button>
                    </div> }.into_any(),
                }}
            </div>
        </div>
    }
}
