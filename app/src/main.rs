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
use nocturne_applogic::stickers;
use nocturne_coreclient::{
    disappearing_expired, encrypt_to_prekey, safety_number, seen_expire_at, Identity, PrekeyPublic,
    PublicBundle,
};
use std::rc::Rc;
use wasm_bindgen::JsCast;

mod components;

use components::*;
use nocturne_applogic::incoming::*;
use nocturne_applogic::state::*;

#[component]
fn App() -> impl IntoView {
    // First launch: sign up or log in before entering the app.
    let has_identity = get("nocturne.rust.identity")
        .map(|saved| Identity::import_secret(&saved).is_ok())
        .unwrap_or(false);
    if !has_identity {
        return view! { <Onboarding/> }.into_any();
    }
    let identity = load_identity();
    let _ = &identity;
    let (name_in, set_name_in) = signal(identity.display_name().to_string());
    let (my_name, set_my_name) = signal(identity.display_name().to_string());
    let my_id = identity.id();
    let invite = format!(
        "nocturne-pq1.{}",
        URL_SAFE_NO_PAD
            .encode(serde_json::to_string(&identity.public_bundle()).unwrap_or_default())
    );

    let (contacts, set_contacts) = signal({
        let mut list = load_contacts();
        let now = now_ms();
        for c in list.iter_mut() {
            let (secs, from) = (c.disappear_secs, c.disappear_from);
            c.messages.retain(|m| {
                !disappearing_expired(m.expire_at, m.timer_secs, m.ts, from, secs, now)
            });
        }
        save_contacts(&list);
        list
    });
    let (active, set_active) = signal(0usize);
    let (draft, set_draft) = signal(String::new());
    let (invite_in, set_invite_in) = signal(String::new());
    if let Some(search) = web_sys::window().and_then(|w| w.location().search().ok()) {
        if let Some(code) = search
            .trim_start_matches('?')
            .split('&')
            .find_map(|kv| kv.strip_prefix("invite="))
        {
            set_invite_in.set(code.to_string());
        }
    }
    let (status, set_status) = signal("connecting…".to_string());
    let (notice, set_notice) = signal(String::new());
    let (avatar, set_avatar) = signal(
        get("nocturne.rust.avatar")
            .filter(|a| a.starts_with("data:"))
            .unwrap_or_default(),
    );
    let (_short_invite, set_short_invite) = signal("…".to_string());
    let (show_recovery, set_show_recovery) = signal(false);
    let (_recovery_in, _set_recovery_in) = signal(String::new());
    let (group_name_in, set_group_name_in) = signal(String::new());
    let (tab, set_tab) = signal("chats".to_string());
    let (show_new, set_show_new) = signal(false);
    let (in_chat, set_in_chat) = signal(false);
    let (search, set_search) = signal(String::new());
    let (show_options, set_show_options) = signal(false);
    let (show_attach, set_show_attach) = signal(false);
    let (_recording, set_recording) = signal(false);
    // v21 Signal-style voice: idle | holding | locked | preview
    let (voice_state, set_voice_state) = signal("idle".to_string());
    let (voice_secs, set_voice_secs) = signal(0u32);
    // v23 WA-style sticker/GIF tray (replaces keyboard area);
    // v24: Giphy-only — local packs/built-in GIFs removed.
    let (tray_open, set_tray_open) = signal(false);
    let (tray_tab, set_tray_tab) = signal("sticker".to_string());
    let (tray_query, set_tray_query) = signal(String::new());
    let (tray_chip, set_tray_chip) = signal(String::new());
    let (sticker_view, set_sticker_view) = signal("giphy".to_string());
    let (sticker_recents, set_sticker_recents) =
        signal(load_string_list("nocturne.rust.sticker.recents"));
    let (sticker_favs, set_sticker_favs) = signal(load_string_list("nocturne.rust.sticker.favs"));
    let (custom_stickers, set_custom_stickers) =
        signal(load_string_list("nocturne.rust.sticker.custom"));
    let (show_create, set_show_create) = signal(false);
    let (create_text, set_create_text) = signal(String::new());
    let (create_style, set_create_style) = signal(0usize);
    let (create_colour, set_create_colour) = signal(0usize);
    let (create_bg, set_create_bg) = signal(0usize);
    let (gif_results, set_gif_results) = signal(Vec::<GifItem>::new());
    let (_gif_configured, set_gif_configured) = signal(false);
    let (gif_status, set_gif_status) = signal(String::new());
    let (gif_loaded, set_gif_loaded) = signal(false);
    let (tray_drag_y, set_tray_drag_y) = signal(0.0f64);
    let (gsticker_results, set_gsticker_results) = signal(Vec::<GifItem>::new());
    let (gsticker_status, set_gsticker_status) = signal(String::new());
    let (gsticker_loaded, set_gsticker_loaded) = signal(false);
    let (mic_touch, set_mic_touch) = signal((0.0f64, 0.0f64, 0.0f64));
    let (show_chat_search, set_show_chat_search) = signal(false);
    let (chat_search, set_chat_search) = signal(String::new());
    let (chat_search_idx, set_chat_search_idx) = signal(0usize);
    let (last_typing_sent, set_last_typing_sent) = signal(0.0f64);
    let (show_msg_info, set_show_msg_info) = signal(false);
    let (profile_page, set_profile_page) = signal("main".to_string());
    let (fresh_invite, set_fresh_invite) = signal(String::new());
    let (theme, set_theme) = signal(get("nocturne.rust.theme").unwrap_or_else(|| "dark".into()));
    let (default_timer, set_default_timer) = signal(default_disappear());
    let (push_perm, set_push_perm) = signal(
        js_sys::eval("('Notification' in window)?Notification.permission:'unsupported'")
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_else(|| "unsupported".into()),
    );
    {
        // keep push row state fresh (permission can change in OS settings)
        spawn_local(async move {
            loop {
                sleep_ms(2000).await;
                if let Some(v) =
                    js_sys::eval("('Notification' in window)?Notification.permission:'unsupported'")
                        .ok()
                        .and_then(|v| v.as_string())
                {
                    set_push_perm.set(v);
                }
            }
        });
    }
    let (selected_msg, set_selected_msg) = signal(Option::<usize>::None);
    let (msg_menu_pos, set_msg_menu_pos) = signal((0i32, 0i32));
    let (reply_quote, set_reply_quote) = signal(String::new());
    let (reply_author, set_reply_author) = signal(String::new());
    let (forward_text, set_forward_text) = signal(String::new());
    let (touch_x, set_touch_x) = signal(0.0f64);
    let (touch_y, set_touch_y) = signal(0.0f64);
    let (row_touch, set_row_touch) = signal((0.0f64, 0.0f64));
    let (press_ts, set_press_ts) = signal(0.0f64);
    let (press_pos, set_press_pos) = signal((0i32, 0i32));
    let (press_idx, set_press_idx) = signal(usize::MAX);
    let (sending_guard, set_sending_guard) = signal((String::new(), 0.0f64));
    let os_class = {
        let ua = web_sys::window()
            .map(|w| w.navigator().user_agent().unwrap_or_default())
            .unwrap_or_default();
        if ua.contains("iPhone") || ua.contains("iPad") || ua.contains("Macintosh") {
            "ios"
        } else if ua.contains("Android") {
            "android"
        } else {
            "desktop"
        }
    };

    // Publish bundle + prekeys, then listen live over WebSocket.
    {
        let identity = identity.clone();
        let my_id = my_id.clone();
        spawn_local(async move {
            if let Some(code) = publish(&identity).await {
                set_short_invite.set(code);
            }
            set_status.set("● PQE ready · relay connected".into());
            sync_push_contacts(&my_id);
            refresh_push_subscription(&identity);
            {
                let av = get("nocturne.rust.avatar")
                    .filter(|a| a.starts_with("data:"))
                    .unwrap_or_default();
                for c in load_contacts()
                    .iter()
                    .filter(|c| !c.note_to_self && c.group_name.is_none())
                {
                    let payload = serde_json::json!({"profile": {"avatar": av, "name": identity.display_name(), "push_token": my_push_token(&c.bundle.identity_id), "timer_secs": c.disappear_secs, "timer_from": c.disappear_from}}).to_string();
                    send_one(&identity, &c.bundle, &payload).await;
                }
            }
            restore_history(&identity, set_contacts).await;
            upload_history(&identity).await;
            // Live socket with reconnect + backoff. A dropped or
            // zombie socket must never mean "no new messages until
            // refresh" again.
            let mut backoff_ms = 1000u32;
            loop {
                let mut got_any = false;
                // Fresh signed URL per attempt (5-minute window).
                let ws_url = relay_ws(&identity);
                if let Ok(mut ws) = WebSocket::open(&ws_url) {
                    set_status.set("● PQE ready · relay connected".into());
                    while let Some(Ok(Message::Text(text))) = ws.next().await {
                        got_any = true;
                        backoff_ms = 1000;
                        handle_incoming(&text, &my_id, set_contacts, &identity);
                    }
                }
                set_status.set("● reconnecting…".into());
                if got_any {
                    backoff_ms = 1000;
                }
                sleep_ms(backoff_ms).await;
                backoff_ms = (backoff_ms * 2).min(30_000);
            }
        });
    }
    // Re-publish bundle+prekeys every 60s: free-tier relay restarts
    // lose state, and your invite code must keep resolving.
    {
        let identity = identity.clone();
        spawn_local(async move {
            loop {
                gloo_timers_sleep().await;
                gloo_timers_sleep().await;
                gloo_timers_sleep().await;
                gloo_timers_sleep().await;
                if let Some(code) = publish(&identity).await {
                    set_short_invite.set(code);
                }
                upload_history(&identity).await;
            }
        });
    }
    // Polling fallback every 4s (also collects queued envelopes);
    // returning to the app sets a wake flag for an immediate poll.
    {
        let my_id = my_id.clone();
        let identity = identity.clone();
        spawn_local(async move {
            loop {
                // Sweep FIRST: expiry must not wait on a sleeping
                // relay fetch. Only touch the signal when something
                // actually expires (no 4s rebuild/flicker).
                let sweep_needed = contacts
                    .get_untracked()
                    .iter()
                    .any(|c| c.messages.iter().any(|m| msg_expired(m, c, now_ms())));
                if sweep_needed {
                    set_contacts.update(|list| {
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
                        }
                        save_contacts(list);
                    });
                }
                if let Some(resp) = signed_get(&identity, &format!("/v1/envelopes/{my_id}")).await {
                    if let Ok(data) = resp.json::<serde_json::Value>().await {
                        if let Some(items) = data.get("envelopes").and_then(|v| v.as_array()) {
                            for item in items {
                                handle_incoming(&item.to_string(), &my_id, set_contacts, &identity);
                            }
                        }
                    }
                }
                // Sleep in short slices so a wake flag (focus /
                // visibility / push refresh) polls immediately.
                let wake_at_start = get("nocturne.wake").unwrap_or_default();
                for _ in 0..8 {
                    sleep_ms(500).await;
                    if get("nocturne.wake").unwrap_or_default() != wake_at_start {
                        break;
                    }
                }
            }
        });
    }

    // Deep links: notification tap (warm: pending_chat in storage;
    // cold start: ?chat=&msg= in the URL) opens that exact chat and
    // flashes the message.
    {
        spawn_local(async move {
            // Cold start from notification URL.
            if let Some(search) = web_sys::window().and_then(|w| w.location().search().ok()) {
                let mut chat = String::new();
                let mut msg = String::new();
                let mut group = false;
                for kv in search.trim_start_matches('?').split('&') {
                    if let Some(v) = kv.strip_prefix("chat=") {
                        chat = v.to_string();
                    }
                    if let Some(v) = kv.strip_prefix("msg=") {
                        msg = v.to_string();
                    }
                    if kv == "group=1" {
                        group = true;
                    }
                }
                if !chat.is_empty() {
                    set(
                        "nocturne.pending_chat",
                        &serde_json::json!({"chat": chat, "msg": msg, "kind": if group { "group" } else { "chat" }}).to_string(),
                    );
                    let _ = js_sys::eval("history.replaceState(null,'','/')");
                }
            }
            loop {
                if let Some(raw) = get("nocturne.pending_chat") {
                    if let Some(s) = storage() {
                        let _ = s.remove_item("nocturne.pending_chat");
                    }
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                        let chat = v
                            .get("chat")
                            .and_then(|x| x.as_str())
                            .unwrap_or_default()
                            .to_string();
                        let msg = v
                            .get("msg")
                            .and_then(|x| x.as_str())
                            .unwrap_or_default()
                            .to_string();
                        let kind = v
                            .get("kind")
                            .and_then(|x| x.as_str())
                            .unwrap_or_default()
                            .to_string();
                        if !chat.is_empty() {
                            // The message may still be in flight to
                            // local storage; retry briefly.
                            for _ in 0..20 {
                                let list = load_contacts();
                                let pos = if kind == "group" {
                                    list.iter()
                                        .enumerate()
                                        .filter(|(_, c)| {
                                            c.group_name.is_some()
                                                && c.members.iter().any(|m| m.identity_id == chat)
                                        })
                                        .max_by_key(|(_, c)| c.unread)
                                        .map(|(i, _)| i)
                                        .or_else(|| {
                                            list.iter().position(|c| {
                                                c.bundle.identity_id == chat
                                                    && c.group_name.is_none()
                                            })
                                        })
                                } else {
                                    list.iter().position(|c| {
                                        c.bundle.identity_id == chat && c.group_name.is_none()
                                    })
                                };
                                if let Some(i) = pos {
                                    set_tab.set("chats".into());
                                    set_active.set(i);
                                    set_in_chat.set(true);
                                    let mut seen_ids: Vec<(String, f64)> = vec![];
                                    let mut seen_bundle = None;
                                    set_contacts.update(|list| {
                                        if let Some(c) = list.get_mut(i) {
                                            c.unread = 0;
                                            seen_bundle = Some(c.bundle.clone());
                                            for m in c.messages.iter_mut() {
                                                if !m.mine && !m.id.is_empty() && m.seen == 0.0 {
                                                    let expire_at = stamp_seen(m, now_ms());
                                                    seen_ids.push((m.id.clone(), expire_at));
                                                }
                                            }
                                        }
                                        save_contacts(list);
                                    });
                                    if let Some(bundle) = seen_bundle {
                                        if !seen_ids.is_empty() {
                                            spawn_local(async move {
                                                if let Ok(id) = Identity::import_secret(
                                                    &get("nocturne.rust.identity")
                                                        .unwrap_or_default(),
                                                ) {
                                                    for (mid, expire_at) in seen_ids {
                                                        let payload = serde_json::json!({"receipt": {"mid": mid, "kind": "seen", "expire_at": expire_at}}).to_string();
                                                        send_one(&id, &bundle, &payload).await;
                                                    }
                                                }
                                            });
                                        }
                                    }
                                    if !msg.is_empty() {
                                        let list = load_contacts();
                                        if let Some(idx) = list.get(i).and_then(|c| {
                                            c.messages.iter().position(|m| m.id == msg)
                                        }) {
                                            let _ = js_sys::eval(&format!(
                                                "[100,400,900].forEach(t=>setTimeout(()=>{{var e=document.getElementById('msg-{idx}');if(e){{e.scrollIntoView({{behavior:'auto',block:'center'}});e.classList.add('flash');setTimeout(()=>e.classList.remove('flash'),2000);}}}},t))"
                                            ));
                                        }
                                    }
                                    break;
                                }
                                sleep_ms(500).await;
                            }
                        }
                    }
                }
                sleep_ms(700).await;
            }
        });
    }

    let add_contact = move |_| {
        let my_id = load_identity().id();
        let raw = invite_in.get_untracked();
        let trimmed = raw.trim().to_string();
        if !trimmed.starts_with("nocturne-pq1.") {
            // Short invite: nocturne-XXXX-XXXX resolved via relay.
            let code = trimmed.trim_start_matches("nocturne-").to_uppercase();
            spawn_local(async move {
                let url = format!("{}/v1/invite/{code}", relay());
                match Request::get(&url).send().await {
                    Ok(resp) => {
                        let bundle = resp.json::<serde_json::Value>().await.ok().and_then(|v| {
                            serde_json::from_value::<PublicBundle>(v.get("bundle")?.clone()).ok()
                        });
                        match bundle {
                            Some(bundle) if bundle.identity_id == my_id => {
                                set_notice.set("That is your own invite — this browser is already logged in as that account. Open Nocturne in a different browser/profile (or log out) for the friend side.".into());
                            }
                            Some(bundle) if bundle.verify().is_ok() => {
                                set_contacts.update(|list| {
                                    if let Some(pos) = list.iter().position(|c| {
                                        c.bundle.identity_id == bundle.identity_id
                                            && c.group_name.is_none()
                                    }) {
                                        let existing = list.remove(pos);
                                        list.insert(0, existing);
                                    } else {
                                        list.insert(
                                            0,
                                            Contact {
                                                bundle,
                                                messages: vec![],
                                                unread: 0,
                                                group_name: None,
                                                members: vec![],
                                                note_to_self: false,
                                                blocked: false,
                                                disappear_secs: default_disappear(),
                                                avatar: String::new(),
                                                name_override: String::new(),
                                                disappear_from: 0.0,
                                                verified: false,
                                                wallpaper: String::new(),
                                                typing_until: 0.0,
                                            },
                                        );
                                    }
                                    save_contacts(list);
                                });
                                set_active.set(0);
                                set_search.set(String::new());
                                set_invite_in.set(String::new());
                                set_notice.set("Contact added ✓".into());
                                set_show_new.set(false);
                                set_tab.set("chats".into());
                                set_in_chat.set(true);
                            }
                            _ => set_notice.set("Invite not found or signature invalid.".into()),
                        }
                    }
                    Err(_) => set_notice.set("Could not reach relay.".into()),
                }
            });
            return;
        }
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
            if let Some(pos) = list
                .iter()
                .position(|c| c.bundle.identity_id == bundle.identity_id && c.group_name.is_none())
            {
                let existing = list.remove(pos);
                list.insert(0, existing);
            } else {
                list.insert(
                    0,
                    Contact {
                        bundle,
                        messages: vec![],
                        unread: 0,
                        group_name: None,
                        members: vec![],
                        note_to_self: false,
                        blocked: false,
                        disappear_secs: default_disappear(),
                        avatar: String::new(),
                        name_override: String::new(),
                        disappear_from: 0.0,
                        verified: false,
                        wallpaper: String::new(),
                        typing_until: 0.0,
                    },
                );
            }
            save_contacts(list);
        });
        set_active.set(0);
        set_search.set(String::new());
        set_invite_in.set(String::new());
        set_notice.set("Contact added ✓".into());
        set_show_new.set(false);
        set_tab.set("chats".into());
        set_in_chat.set(true);
    };

    let send = {
        let identity = identity.clone();
        move || {
            let text = draft.get_untracked().trim().to_string();
            if text.is_empty() {
                return;
            }
            // Guard against double-tap / Enter+click duplicates.
            let (last_text, last_ts) = sending_guard.get_untracked();
            if media_payload(&text).is_none() && last_text == text && now_ms() - last_ts < 900.0 {
                return;
            }
            set_sending_guard.set((text.clone(), now_ms()));
            let Some(contact) = contacts
                .get_untracked()
                .get(active.get_untracked())
                .cloned()
            else {
                set_notice.set("Add a contact first.".into());
                return;
            };
            set_draft.set(String::new());
            let _ = js_sys::eval("var e=document.getElementById('composer-input');if(e){e.textContent='';e.focus();}");
            let mid = new_msg_id();
            let reply_to = preview_text(&reply_quote.get_untracked());
            set_reply_quote.set(String::new());
            set_reply_author.set(String::new());
            // Optimistic bubble immediately; network work happens
            // behind it. On failure the bubble is removed and the
            // draft restored, so a message is never silently lost.
            let send_ts = now_ms();
            // v27: clock starts when recipient sees it, so our copy
            // has no expiry until their seen receipt syncs one.
            // Note-to-self is seen immediately.
            let msg_timer_secs =
                timer_secs_for(send_ts, contact.disappear_secs, contact.disappear_from);
            let optimistic = ChatMsg {
                timer_secs: msg_timer_secs,
                expire_at: if contact.note_to_self {
                    seen_expire_at(send_ts, msg_timer_secs)
                } else {
                    0.0
                },
                text: text.clone(),
                mine: true,
                ts: send_ts,
                id: mid.clone(),
                delivered: 0.0,
                seen: if contact.note_to_self { send_ts } else { 0.0 },
                reaction: String::new(),
                reply_to: reply_to.clone(),
                pending: !contact.note_to_self,
                failed: false,
            };
            {
                let mid2 = mid.clone();
                set_contacts.update(|list| {
                    if let Some(c) = list.iter_mut().find(|c| {
                        c.bundle.identity_id == contact.bundle.identity_id
                            && c.group_name == contact.group_name
                            && c.note_to_self == contact.note_to_self
                    }) {
                        if !c.messages.iter().any(|m| m.id == mid2) {
                            c.messages.push(optimistic);
                        }
                    }
                    save_contacts(list);
                });
            }
            // Own send always lands pinned above composer/tray.
            let _ = js_sys::eval("if(window.__nocturnePinForce)window.__nocturnePinForce();");
            if contact.note_to_self {
                return;
            }
            let identity = identity.clone();
            spawn_local(async move {
                let fail = |notice: String| {
                    set_contacts.update(|list| {
                        for c in list.iter_mut() {
                            c.messages.retain(|m| m.id != mid);
                        }
                        save_contacts(list);
                    });
                    if draft.get_untracked().is_empty() && media_payload(&text).is_none() {
                        set_draft.set(text.clone());
                        let t = text
                            .replace('\\', "\\\\")
                            .replace('`', "\\`")
                            .replace('$', "\\$");
                        let _ = js_sys::eval(&format!("var e=document.getElementById('composer-input');if(e)e.textContent=`{t}`;"));
                    }
                    set_notice.set(notice);
                };
                let done = |mid: &str| {
                    let mid = mid.to_string();
                    set_contacts.update(|list| {
                        for c in list.iter_mut() {
                            for m in c.messages.iter_mut() {
                                if m.id == mid {
                                    m.pending = false;
                                }
                            }
                        }
                        save_contacts(list);
                    });
                };
                if contact.group_name.is_some() {
                    let payload = serde_json::json!({
                        "group": {"name": contact.group_name, "members": contact.members},
                        "text": text,
                        "mid": mid,
                        "sent_ts": now_ms(),
                        "timer_secs": contact.disappear_secs,
                        "timer_from": contact.disappear_from,
                        "timer_mode": "seen",
                    })
                    .to_string();
                    // Members concurrently, not one-after-another.
                    for member in &contact.members {
                        let identity = identity.clone();
                        let member = member.clone();
                        let payload = payload.clone();
                        let mid = mid.clone();
                        spawn_local(async move {
                            send_one_notify(&identity, &member, &payload, &mid, true).await;
                        });
                    }
                    done(&mid);
                    return;
                }
                let url = format!("{}/v1/prekeys/{}", relay(), contact.bundle.identity_id);
                let prekey: Option<PrekeyPublic> = match Request::get(&url).send().await {
                    Ok(resp) => resp
                        .json::<serde_json::Value>()
                        .await
                        .ok()
                        .and_then(|v| serde_json::from_value(v.get("prekey")?.clone()).ok()),
                    Err(_) => None,
                };
                let Some(prekey) = prekey else {
                    fail("No prekeys left for them — ask them to open Nocturne. Your message is back in the box.".into());
                    return;
                };
                let payload = serde_json::json!({"mid": mid, "text": text, "reply_to": reply_to, "sent_ts": now_ms(), "timer_secs": contact.disappear_secs, "timer_from": contact.disappear_from, "timer_mode": "seen"}).to_string();
                let mut bundle = contact.bundle.clone();
                if encrypt_to_prekey(&identity, &bundle, &prekey, &payload).is_err() {
                    if let Ok(resp) = Request::get(&format!(
                        "{}/v1/bundles/{}",
                        relay(),
                        contact.bundle.identity_id
                    ))
                    .send()
                    .await
                    {
                        if let Ok(data) = resp.json::<serde_json::Value>().await {
                            if let Some(b) = serde_json::from_value::<PublicBundle>(data.clone())
                                .ok()
                                .or_else(|| {
                                    data.get("bundle").cloned().and_then(|b| {
                                        serde_json::from_value::<PublicBundle>(b).ok()
                                    })
                                })
                            {
                                bundle = b.clone();
                                set_contacts.update(|list| {
                                    for c in list.iter_mut() {
                                        if c.bundle.identity_id == b.identity_id {
                                            c.bundle = b.clone();
                                        }
                                    }
                                    save_contacts(list);
                                });
                            }
                        }
                    }
                }
                match encrypt_to_prekey(&identity, &bundle, &prekey, &payload) {
                    Ok(envelope) => {
                        let body = serde_json::json!({
                            "recipient_id": contact.bundle.identity_id,
                            "envelope": serde_json::to_string(&envelope).unwrap_or_default(),
                            "notify": true,
                            "push_token": their_push_token(&contact.bundle.identity_id),
                            "msg_id": mid,
                        });
                        let posted =
                            match Request::post(&format!("{}/v1/envelopes", relay())).json(&body) {
                                Ok(req) => req.send().await.is_ok(),
                                Err(_) => false,
                            };
                        if posted {
                            done(&mid);
                        } else {
                            fail(
                                "Could not reach the relay — your message is back in the box."
                                    .into(),
                            );
                        }
                    }
                    Err(e) => fail(format!(
                        "Encryption failed: {e:?} — your message is back in the box."
                    )),
                }
            });
        }
    };

    let send_store = StoredValue::new_local(send.clone());
    let load_gifs = StoredValue::new_local(Rc::new(move |term: String| {
        spawn_local(fetch_media(
            "gif",
            term,
            set_gif_results,
            set_gif_configured,
            set_gif_status,
            set_gif_loaded,
        ));
    }));
    // Send a sticker/GIF payload + remember sticker recents.
    let send_media = StoredValue::new_local(Rc::new(move |payload: String| {
        if payload.starts_with("sticker:") {
            set_sticker_recents.update(|list| {
                list.retain(|p| p != &payload);
                list.insert(0, payload.clone());
                list.truncate(30);
                save_string_list("nocturne.rust.sticker.recents", list);
            });
        }
        set_draft.set(payload);
        send_store.with_value(|send| send());
    }));
    let save_custom = StoredValue::new_local(Rc::new(move |payload: String| {
        set_custom_stickers.update(|list| {
            list.retain(|p| p != &payload);
            list.insert(0, payload);
            list.truncate(24);
            save_string_list("nocturne.rust.sticker.custom", list);
        });
    }));
    let load_gifs_attach = load_gifs;
    let load_gstickers = StoredValue::new_local(Rc::new(move |term: String| {
        // Giphy stickers are the sticker tray (v24): trending by
        // default, search/chips query the provider.
        spawn_local(fetch_media(
            "sticker",
            term,
            set_gsticker_results,
            set_gif_configured,
            set_gsticker_status,
            set_gsticker_loaded,
        ));
    }));
    let load_gstickers_composer = load_gstickers;
    let secret = identity.export_secret();
    let _recovery_secret = secret.clone();
    let save_name = move |_| {
        let name = name_in.get_untracked().trim().to_string();
        if name.is_empty() {
            return;
        }
        let mut updated = Identity::import_secret(&secret).unwrap();
        updated.set_display_name(name.clone());
        set("nocturne.rust.identity", &updated.export_secret());
        set_my_name.set(name);
        set_notice.set("Name saved ✓".into());
        spawn_local(async move {
            publish(&updated).await;
            let av = get("nocturne.rust.avatar")
                .filter(|a| a.starts_with("data:"))
                .unwrap_or_default();
            for c in load_contacts()
                .iter()
                .filter(|c| !c.note_to_self && c.group_name.is_none())
            {
                let payload = serde_json::json!({"profile": {"avatar": av, "name": updated.display_name(), "push_token": my_push_token(&c.bundle.identity_id)}}).to_string();
                send_one(&updated, &c.bundle, &payload).await;
            }
            sync_push_contacts(&updated.id());
        });
    };
    // Scroll: jump to latest when a chat opens; afterwards only
    // follow new messages if the user is already near the bottom,
    // so reading history is never yanked away.
    Effect::new(move |prev: Option<(bool, usize, usize)>| {
        let now_in = in_chat.get();
        let now_active = active.get();
        let count = contacts
            .get()
            .get(now_active)
            .map(|c| c.messages.len())
            .unwrap_or(0);
        let opened = prev
            .map(|(pi, pa, _)| !pi || pa != now_active)
            .unwrap_or(true);
        if now_in {
            if opened {
                let _ = js_sys::eval("[0,80,300].forEach(t=>setTimeout(()=>{var e=document.getElementById('msgs');if(e)e.scrollTop=e.scrollHeight;},t))");
            } else if prev.map(|(_, _, pc)| count > pc).unwrap_or(false) {
                let _ = js_sys::eval("var e=document.getElementById('msgs');if(e&&(e.scrollHeight-e.scrollTop-e.clientHeight)<280){requestAnimationFrame(()=>{e.scrollTop=e.scrollHeight;});}");
            }
        }
        (now_in, now_active, count)
    });
    // Publish UI state for handle_incoming (unread suppression).
    Effect::new(move |_| {
        let active_id = contacts
            .get()
            .get(active.get())
            .map(|c| c.bundle.identity_id.clone())
            .unwrap_or_default();
        let group = contacts
            .get()
            .get(active.get())
            .and_then(|c| c.group_name.clone())
            .unwrap_or_default();
        set(
            "nocturne.ui_state",
            &serde_json::json!({
                "in_chat": in_chat.get(), "tab": tab.get(),
                "active_id": active_id, "group": group,
            })
            .to_string(),
        );
    });
    // Notices auto-expire instead of shifting layout forever.
    Effect::new(move |_| {
        let current = notice.get();
        if !current.is_empty() {
            spawn_local(async move {
                sleep_ms(4000).await;
                if notice.get_untracked() == current {
                    set_notice.set(String::new());
                }
            });
        }
    });
    // Profile/subpage top spacing: retained scrollTop from the main
    // profile list left subpage titles ~240px down with empty space
    // above, and first entry after reload landed inconsistently.
    // Every profile page/tab change starts at the top.
    Effect::new(move |_| {
        let _page = profile_page.get();
        let _tab = tab.get();
        let _ = js_sys::eval("[0,60].forEach(t=>setTimeout(()=>{var e=document.getElementById('profile-scroll');if(e)e.scrollTop=0;},t))");
    });
    // Browser/Android back + profile first-entry scroll fix.
    {
        spawn_local(async move {
            // History trap ONLY outside standalone: on iOS home-screen PWA the
            // edge swipe is a browser history gesture and the trap made it
            // reload the document (splash screen) instead of in-app back.
            // Standalone uses the in-app swipe handlers only.
            let _ = js_sys::eval("try{var standalone=(window.matchMedia&&matchMedia('(display-mode: standalone)').matches)||navigator.standalone===true;if(!standalone){history.pushState({nocturne:1},'');window.addEventListener('popstate',function(){try{localStorage.setItem('nocturne.back',String(Date.now()));history.pushState({nocturne:1},'');}catch(_){}});}}catch(_){}");
            let mut last_back = get("nocturne.back").unwrap_or_default();
            loop {
                sleep_ms(350).await;
                let cur = get("nocturne.back").unwrap_or_default();
                if cur != last_back {
                    last_back = cur;
                    if selected_msg.get_untracked().is_some() {
                        set_selected_msg.set(None);
                    } else if show_new.get_untracked() {
                        set_show_new.set(false);
                    } else if show_options.get_untracked() {
                        set_show_options.set(false);
                    } else if !forward_text.get_untracked().is_empty() {
                        set_forward_text.set(String::new());
                    } else if in_chat.get_untracked() {
                        set_in_chat.set(false);
                    } else if tab.get_untracked() == "profile"
                        && profile_page.get_untracked() != "main"
                    {
                        set_profile_page.set("main".into());
                    } else if tab.get_untracked() == "profile" {
                        set_tab.set("chats".into());
                    }
                }
            }
        });
    }
    let note_bundle = invite.clone();

    let identity_secret = identity.export_secret();
    view! {
        <div class=move || format!("app {os_class} tab-{} theme-{}", tab.get(), theme.get())>
            // ---------- Chats home: list only ----------
            <section class="screen chats-screen" class:hidden=move || tab.get() != "chats" || in_chat.get()>
                <div class="topbar" style="gap:10px">
                    <div class="search-wrap">
                        <EditField value=search set_value=set_search placeholder="Search chats" autocap="none" />
                        {move || (!search.get().is_empty()).then(|| view! {
                            <button class="search-clear" aria-label="Clear search" on:click=move |_| set_search.set(String::new())>"✕"</button>
                        })}
                    </div>
                    <button class="newchat" aria-label="New chat" on:click=move |_| set_show_new.set(true)>"＋"</button>
                </div>
                {move || status.get().contains("reconnecting").then(|| view! {
                    <div class="conn-banner">"● Reconnecting to relay… messages will arrive when it wakes"</div>
                })}
                <div class="chatlist">
                    {move || {
                        let query = search.get().to_lowercase();
                        let list: Vec<(usize, Contact)> = contacts.get().into_iter().enumerate()
                            .filter(|(_, c)| query.is_empty()
                                || c.bundle.display_name.to_lowercase().contains(&query)
                                || c.group_name.as_deref().unwrap_or_default().to_lowercase().contains(&query))
                            .collect();
                        if list.is_empty() && !query.is_empty() {
                            view! { <div class="empty"><div style="font-size:52px">"🔍"</div>
                                <p>"No chats match your search."</p>
                                <button class="ghost" on:click=move |_| set_search.set(String::new())>"Clear search"</button>
                            </div> }.into_any()
                        } else if list.is_empty() {
                            view! { <div class="empty"><div style="font-size:52px">"🌙"</div>
                                <p>"No chats yet."</p>
                                <button on:click=move |_| set_show_new.set(true)>"＋ Start a chat"</button>
                            </div> }.into_any()
                        } else {
                            list.iter().map(|(i, contact)| { let i = *i;
                                let name = if contact.note_to_self { "Note to self".to_string() }
                                    else if let Some(g) = &contact.group_name { format!("👥 {g}") }
                                    else if !contact.name_override.is_empty() { contact.name_override.clone() } else { contact.bundle.display_name.clone() };
                                let last = contact.messages.last().map(|m| preview_text(&m.text)).unwrap_or_else(|| "No messages yet".into());
                                let _icon = if contact.note_to_self { "📝".to_string() }
                                    else if contact.group_name.is_some() { "👥".to_string() }
                                    else { name.chars().next().unwrap_or('?').to_string() };
                                let unread = contact.unread;
                                let last_ts = contact.messages.last().map(|m| fmt_time(m.ts)).unwrap_or_default();
                                let contact_avatar = if contact.avatar.starts_with("data:") { contact.avatar.clone() }
                                    else if contact.note_to_self { default_avatar(&format!("self-{}", contact.bundle.identity_id)) }
                                    else if let Some(g) = &contact.group_name { default_avatar(&format!("group-{g}")) }
                                    else { default_avatar(&contact.bundle.identity_id) };
                                view! {
                                    <div class="contact"
                                        on:pointerdown=move |ev| set_row_touch.set((ev.client_x() as f64, ev.client_y() as f64))
                                        on:pointercancel=move |_| set_row_touch.set((-9999.0, -9999.0))
                                        on:pointerup={
                                        let secret_json = identity_secret.clone();
                                        move |ev| {
                                        let (sx, sy) = row_touch.get_untracked();
                                        if (ev.client_x() as f64 - sx).abs() > 12.0 || (ev.client_y() as f64 - sy).abs() > 12.0 {
                                            return;
                                        }
                                        set_active.set(i);
                                        set_in_chat.set(true);
                                        let mut seen_ids: Vec<(String, f64)> = vec![];
                                        let mut bundle = None;
                                        set_contacts.update(|list| {
                                            if let Some(c) = list.get_mut(i) {
                                                c.unread = 0;
                                                bundle = Some(c.bundle.clone());
                                                for m in c.messages.iter_mut() {
                                                    if !m.mine && !m.id.is_empty() && m.seen == 0.0 {
                                                        // First view starts the
                                                        // disappearing clock.
                                                        let expire_at = stamp_seen(m, now_ms());
                                                        seen_ids.push((m.id.clone(), expire_at));
                                                    }
                                                }
                                            }
                                            save_contacts(list);
                                        });
                                        if let Some(bundle) = bundle {
                                            if !seen_ids.is_empty() {
                                                let secret_json = secret_json.clone();
                                                spawn_local(async move {
                                                    if let Ok(id) = Identity::import_secret(&secret_json) {
                                                        for (mid, expire_at) in seen_ids {
                                                            let payload = serde_json::json!({"receipt": {"mid": mid, "kind": "seen", "expire_at": expire_at}}).to_string();
                                                            send_one(&id, &bundle, &payload).await;
                                                        }
                                                    }
                                                });
                                            }
                                        }
                                    }}>
                                        <div class="avatar"><img src=contact_avatar.clone() alt="" style="width:100%;height:100%;object-fit:cover;border-radius:50%"/></div>
                                        <div style="min-width:0;flex:1"><b>{name}</b><div class="sub">{last}</div></div>
                                        <div class="row-meta"><span class="row-time">{last_ts}</span>
                                        {(unread > 0).then(|| view! { <span class="badge">{unread}</span> })}</div>
                                    </div>
                                }
                            }).collect_view().into_any()
                        }
                    }}
                </div>
            </section>

            // ---------- Chat ----------
            <section class="screen chat-screen" class:hidden=move || !in_chat.get() || show_options.get()
                style=move || contacts.get().get(active.get()).map(|c| wallpaper_style(&c.wallpaper)).unwrap_or_default()
                on:pointerdown=move |ev| { set_touch_x.set(ev.client_x() as f64); set_touch_y.set(ev.client_y() as f64); }
                on:pointercancel=move |_| set_touch_x.set(-9999.0)
                on:pointerup=move |ev| {
                    let start = touch_x.get_untracked();
                    let dy = (ev.client_y() as f64 - touch_y.get_untracked()).abs();
                    if (0.0..40.0).contains(&start) && (ev.client_x() as f64) - start > 80.0 && dy < 60.0 { set_in_chat.set(false); }
                }>
                <div class="topbar chat-topbar">
                    <button class="glass-btn back" aria-label="Back" on:click=move |_| set_in_chat.set(false)>"‹"</button>
                    <button class="identity-pill" aria-label="Chat profile and options" on:click=move |_| set_show_options.set(true)>
                        <span class="identity-avatar">{move || {
                            let src = contacts.get().get(active.get()).map(|c| {
                                if c.avatar.starts_with("data:") { c.avatar.clone() }
                                else if c.note_to_self { avatar.get() }
                                else { String::new() }
                            }).unwrap_or_default();
                            let src = if src.starts_with("data:") { src } else { default_avatar("") };
                            view! { <img src=src alt="" /> }
                        }}</span>
                        <span class="identity-text">
                            <b>{move || contacts.get().get(active.get()).map(|c| {
                                if c.note_to_self { "Note to self".to_string() }
                                else if let Some(g) = &c.group_name { g.clone() }
                                else if !c.name_override.is_empty() { c.name_override.clone() } else { c.bundle.display_name.clone() }
                            }).unwrap_or_default()}</b>
                            <span class="identity-sub">{move || {
                                if status.get().contains("reconnecting") { return "● reconnecting…".to_string(); }
                                if contacts.get().get(active.get()).map(|c| c.typing_until > now_ms()).unwrap_or(false) { return "typing…".to_string(); }
                                let secs = contacts.get().get(active.get()).map(|c| c.disappear_secs).unwrap_or(0);
                                if secs > 0 { format!("🔒 · ⏳ {}", timer_label(secs)) } else { "🔒 encrypted".to_string() }
                            }}</span>
                        </span>
                    </button>
                </div>
                {move || contacts.get().is_empty().then(|| view! {
                        <div class="empty"><div style="font-size:64px">"🌙"</div>
                        <h2>"Nocturne"</h2>
                        <p>"Post-quantum encrypted. No phone, no email."<br/>"Select a chat, or tap ＋ to start one."</p></div>
                    })}
                {move || show_chat_search.get().then(|| view! {
                    <div class="chat-search-bar">
                        <EditField id="chat-search-input" value=chat_search set_value=set_chat_search placeholder="Search in this chat" autocap="none" on_change=Rc::new(move || set_chat_search_idx.set(0)) />
                        <span class="sub">{move || {
                            let q = chat_search.get().to_lowercase();
                            if q.is_empty() { return String::new(); }
                            let n = contacts.get().get(active.get()).map(|c| c.messages.iter().filter(|m| searchable_text(&m.text).map(|t| t.contains(&q)).unwrap_or(false)).count()).unwrap_or(0);
                            format!("{n} found")
                        }}</span>
                        <button class="ghost" aria-label="Previous match" on:click=move |_| jump_chat_search(&contacts, active.get_untracked(), &chat_search.get_untracked(), chat_search_idx.get_untracked(), true, set_chat_search_idx)>"↑"</button>
                        <button class="ghost" aria-label="Next match" on:click=move |_| jump_chat_search(&contacts, active.get_untracked(), &chat_search.get_untracked(), chat_search_idx.get_untracked(), false, set_chat_search_idx)>"↓"</button>
                        <button class="ghost" aria-label="Close search" on:click=move |_| { set_show_chat_search.set(false); set_chat_search.set(String::new()); }>"✕"</button>
                    </div>
                })}
                <div id="msgs" class:hidden=move || contacts.get().is_empty()
                    on:pointerup=move |ev| {
                        // Tap (not scroll/swipe/long-press drag) on the
                        // chat screen dismisses the keyboard.
                        let dx = (ev.client_x() as f64 - touch_x.get_untracked()).abs();
                        let dy = (ev.client_y() as f64 - touch_y.get_untracked()).abs();
                        if dx < 10.0 && dy < 10.0 {
                            let _ = js_sys::eval("var e=document.getElementById('composer-input');if(e&&document.activeElement===e)e.blur();");
                        }
                    }>
                    {move || contacts.get().get(active.get()).map(|contact| {
                        contact.messages.iter().enumerate().map(|(idx, m)| {
                            let quote = preview_text(&m.reply_to);
                            let quote_target = contact.messages.iter().position(|x| x.text == m.reply_to || preview_text(&x.text) == quote);
                            let msg_text = m.text.clone();
                            let msg_text_row = msg_text.clone();
                            let reply_author_row = if m.mine {
                                my_name.get_untracked()
                            } else if contact.note_to_self {
                                "yourself".to_string()
                            } else if contact.group_name.is_some() {
                                // Group messages are stored "Name: text".
                                msg_text.split_once(": ").filter(|(n, _)| n.len() <= 40)
                                    .map(|(n, _)| n.to_string())
                                    .unwrap_or_else(|| contact.bundle.display_name.clone())
                            } else if !contact.name_override.is_empty() {
                                contact.name_override.clone()
                            } else {
                                contact.bundle.display_name.clone()
                            };
                            let reaction = m.reaction.clone();
                            let ticks = if !m.mine { "" } else if m.failed { " ⚠" } else if m.pending { " 🕐" } else if m.seen > 0.0 || m.delivered > 0.0 { " ✓✓" } else { " ✓" };
                            let tick_class = if m.seen > 0.0 { "t seen" } else { "t" };
                            view! {
                            <div class="msg-row" style="width:100%;display:flex"
                                on:contextmenu=move |ev| {
                                    // Desktop/browser: right-click = long-press options.
                                    ev.prevent_default(); ev.stop_propagation();
                                    set_msg_menu_pos.set((ev.client_x(), ev.client_y()));
                                    set_show_msg_info.set(false);
                                    set_selected_msg.set(Some(idx));
                                }
                                on:pointerdown=move |ev| {
                                    if ev.button() != 0 { return; }
                                    set_row_touch.set((ev.client_x() as f64, ev.client_y() as f64));
                                    set_press_ts.set(now_ms());
                                    set_press_pos.set((ev.client_x(), ev.client_y()));
                                    set_press_idx.set(idx);
                                    let started = now_ms();
                                    spawn_local(async move {
                                        sleep_ms(520).await;
                                        // Still pressing same bubble, barely moved: long-press.
                                        if press_idx.get_untracked() == idx
                                            && (press_ts.get_untracked() - started).abs() < 1.0 {
                                            let (px, py) = press_pos.get_untracked();
                                            set_msg_menu_pos.set((px, py));
                                            set_selected_msg.set(Some(idx));
                                            set_press_idx.set(usize::MAX);
                                        }
                                    });
                                }
                                on:pointermove=move |ev| {
                                    let (sx, sy) = row_touch.get_untracked();
                                    let dx = (ev.client_x() as f64) - sx;
                                    let dy = (ev.client_y() as f64) - sy;
                                    if dx.abs() > 10.0 || dy.abs() > 10.0 {
                                        set_press_idx.set(usize::MAX);
                                    }
                                    if dx < 0.0 && dx > -90.0 && dx.abs() > dy.abs() * 1.4 {
                                        let _ = js_sys::eval(&format!("var e=document.getElementById('msg-{idx}');if(e)e.style.transform='translateX({dx}px)'"));
                                    }
                                }
                                on:pointercancel=move |_| {
                                    set_press_idx.set(usize::MAX);
                                    let _ = js_sys::eval(&format!("var e=document.getElementById('msg-{idx}');if(e){{e.style.transition='transform .18s';e.style.transform='';setTimeout(()=>e.style.transition='',200);}}"));
                                }
                                on:pointerup=move |ev| {
                                    set_press_idx.set(usize::MAX);
                                    let _ = js_sys::eval(&format!("var e=document.getElementById('msg-{idx}');if(e){{e.style.transition='transform .18s';e.style.transform='';setTimeout(()=>e.style.transition='',200);}}"));
                                    let (sx, sy) = row_touch.get_untracked();
                                    let dx = (ev.client_x() as f64) - sx;
                                    let dy = (ev.client_y() as f64) - sy;
                                    if dx < -60.0 && dx.abs() > dy.abs() * 1.4 {
                                        set_reply_quote.set(preview_text(&msg_text_row));
                                        set_reply_author.set(reply_author_row.clone());
                                        let _ = js_sys::eval("var e=document.getElementById('composer-input');if(e)e.focus();");
                                    }
                                }>
                            <div id=format!("msg-{idx}") class={
                                    let kind = media_payload(&m.text).map(|(k, _, _)| k).unwrap_or("");
                                    format!("msg {} {}", if m.mine { "me" } else { "them" },
                                        if kind == "sticker" { "sticker-msg" } else if kind == "gif" { "gif-msg" } else { "" })
                                }
                                class:new=move || idx + 1 == contacts.get_untracked().get(active.get_untracked()).map(|c| c.messages.len()).unwrap_or(0)
                                on:contextmenu=move |ev| { ev.prevent_default(); }>
                                {(!quote.is_empty()).then(|| view! { <div class="quote" on:click=move |_| {
                                    if let Some(t) = quote_target {
                                        let _ = js_sys::eval(&format!("var e=document.getElementById('msg-{t}');if(e){{e.scrollIntoView({{behavior:'auto',block:'center'}});e.classList.add('flash');setTimeout(()=>e.classList.remove('flash'),1600);}}"));
                                    }
                                }>{quote}</div> })}
                                <div class="msg-body">
                                {match media_payload(&m.text) {
                                    Some(("audio", src, fwd)) => view! { <span class="msg-content">{fwd.then(|| view! { <span class="sub">"↪ Forwarded"<br/></span> })}<span class="voice-msg"><span>"🎙"</span><audio controls=true preload="metadata" src=src.to_string()></audio></span></span> }.into_any(),
                                    Some(("image", src, fwd)) => view! { <span class="msg-content">{fwd.then(|| view! { <span class="sub">"↪ Forwarded"<br/></span> })}<img class="msg-img" src=src.to_string() alt="Photo" /></span> }.into_any(),
                                    Some(("sticker", src, fwd)) => view! { <span class="msg-content">{fwd.then(|| view! { <span class="sub">"↪ Forwarded"<br/></span> })}<img class="sticker-img" src=src.to_string() alt="Sticker" /></span> }.into_any(),
                                    Some(("gif", src, fwd)) => view! { <span class="msg-content gif-wrap">{fwd.then(|| view! { <span class="sub">"↪ Forwarded"<br/></span> })}<img class="gif-img" src=src.to_string() alt="GIF" /><span class="gif-badge">"GIF"</span></span> }.into_any(),
                                    Some(_) => view! { <span class="msg-content">"📎 Attachment"</span> }.into_any(),
                                    None => view! { <span class="msg-content">{preview_text(&m.text)}</span> }.into_any(),
                                }}
                                <span class=tick_class>{fmt_time(m.ts)}{ticks}" 🔒"</span>
                                </div>
                                {(!reaction.is_empty()).then(|| view! { <span class="reaction">{reaction}</span> })}
                            </div>
                            </div>
                        }}).collect_view()
                    })}
                </div>
                {move || (!notice.get().is_empty()).then(|| view! {
                    <div class="notice-toast">{notice.get()}</div>
                })}
                {move || show_attach.get().then(|| view! {
                    <div class="attach-menu">
                        <button class="attach-row" on:click=move |_| { set_show_attach.set(false); pick_photo(true); }>
                            <span class="attach-icon">"📷"</span>"Camera"
                        </button>
                        <button class="attach-row" on:click=move |_| { set_show_attach.set(false); pick_photo(false); }>
                            <span class="attach-icon">"🖼️"</span>"Photos"
                        </button>
                        <button class="attach-row" on:click={
                            let load = load_gifs_attach;
                            move |_| {
                                set_show_attach.set(false);
                                set_tray_tab.set("gif".into());
                                set_show_create.set(false);
                                set_tray_open.set(true);
                                let _ = js_sys::eval("var e=document.getElementById('composer-input');if(e)e.blur();");
                                if !gif_loaded.get_untracked() { load.with_value(|f| f(String::new())); }
                            }
                        }>
                            <span class="attach-icon">"🎞"</span>"GIF"
                        </button>
                    </div>
                })}
                {move || tray_open.get().then(|| {
                    let on_search = {
                        let load = load_gifs;
                        let load_stickers = load_gstickers;
                        Rc::new(move || {
                            let q = tray_query.get_untracked();
                            spawn_local(async move {
                                sleep_ms(500).await;
                                if tray_query.get_untracked() == q {
                                    if tray_tab.get_untracked() == "gif" {
                                        load.with_value(|f| f(q));
                                    } else {
                                        set_sticker_view.set("giphy".into());
                                        load_stickers.with_value(|f| f(q));
                                    }
                                }
                            });
                        }) as Rc<dyn Fn()>
                    };
                    view! {
                    <div class="tray">
                        <div class="tray-handle" aria-hidden="true"
                            on:pointerdown=move |ev| set_tray_drag_y.set(ev.client_y() as f64)
                            on:pointerup=move |ev| {
                                if (ev.client_y() as f64) - tray_drag_y.get_untracked() > 40.0 {
                                    set_tray_open.set(false);
                                }
                            }></div>
                        <div class="tray-top">
                            <div class="tray-segment" role="tablist" aria-label="Stickers or GIFs">
                                <button class="tray-seg" class:active=move || tray_tab.get() == "gif"
                                    on:pointerdown=move |ev| ev.prevent_default()
                                    on:click={
                                        let load = load_gifs;
                                        move |_| {
                                            set_tray_tab.set("gif".into());
                                            set_show_create.set(false);
                                            if !gif_loaded.get_untracked() {
                                                let term = if tray_query.get_untracked().trim().is_empty() {
                                                    tray_chip.get_untracked()
                                                } else { tray_query.get_untracked() };
                                                load.with_value(|f| f(term));
                                            }
                                        }
                                    }>"GIF"</button>
                                <button class="tray-seg" class:active=move || tray_tab.get() == "sticker"
                                    aria-label="Stickers"
                                    on:pointerdown=move |ev| ev.prevent_default()
                                    on:click={
                                        let load = load_gstickers;
                                        move |_| {
                                            set_tray_tab.set("sticker".into());
                                            if !gsticker_loaded.get_untracked() {
                                                let term = if tray_query.get_untracked().trim().is_empty() {
                                                    tray_chip.get_untracked()
                                                } else { tray_query.get_untracked() };
                                                load.with_value(|f| f(term));
                                            }
                                        }
                                    }>
                                    <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3.5" y="3.5" width="17" height="17" rx="5"/><path d="M3.5 15.5c4 0 5-1 5-5"/></svg>
                                </button>
                            </div>
                            <button class="tray-close" aria-label="Close tray"
                                on:pointerdown=move |ev| ev.prevent_default()
                                on:click=move |_| set_tray_open.set(false)>"✕"</button>
                        </div>
                        <div class="tray-searchrow">
                            <div class="tray-search">
                                <span aria-hidden="true">"🔍"</span>
                                <EditField value=tray_query set_value=set_tray_query
                                    placeholder="Search" autocap="none" on_change=on_search />
                            </div>
                            {["Hi", "Haha", "Love", "Sad", "Wow", "Thanks"].into_iter().map(|chip| {
                                let load = load_gifs;
                                let load_stickers = load_gstickers;
                                view! {
                                    <button class="tray-chip"
                                        class:active=move || tray_chip.get().eq_ignore_ascii_case(chip)
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| {
                                            let next = if tray_chip.get_untracked().eq_ignore_ascii_case(chip) {
                                                String::new()
                                            } else { chip.to_string() };
                                            set_tray_chip.set(next.clone());
                                            if tray_tab.get_untracked() == "gif" {
                                                load.with_value(|f| f(next));
                                            } else {
                                                set_sticker_view.set("giphy".into());
                                                load_stickers.with_value(|f| f(next));
                                            }
                                        }>{chip}</button>
                                }
                            }).collect_view()}
                        </div>
                        {move || (tray_tab.get() == "sticker" && show_create.get()).then(|| {
                            view! {
                            <div class="create-panel">
                                <div class="create-head">
                                    <button class="tray-chip" on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| set_show_create.set(false)>"‹ Back"</button>
                                    <b>"Create sticker"</b>
                                </div>
                                <img class="create-preview" alt="Sticker preview"
                                    src=move || stickers::text_sticker_payload(
                                        &create_text.get(), create_style.get(),
                                        create_colour.get(), create_bg.get())
                                        .trim_start_matches("sticker:").to_string() />
                                <div class="create-field">
                                    <EditField value=create_text set_value=set_create_text
                                        placeholder="Type something fun…" />
                                </div>
                                <div class="create-row">
                                    {stickers::TEXT_STYLES.iter().enumerate().map(|(i, (name, _, _, _))| view! {
                                        <button class="tray-chip" class:active=move || create_style.get() == i
                                            on:pointerdown=move |ev| ev.prevent_default()
                                            on:click=move |_| set_create_style.set(i)>{*name}</button>
                                    }).collect_view()}
                                </div>
                                <div class="create-row">
                                    <span class="create-label">"Text"</span>
                                    {stickers::TEXT_COLOURS.iter().enumerate().map(|(i, c)| view! {
                                        <button class="colour-dot" class:active=move || create_colour.get() == i
                                            style=format!("background:{c}") aria-label="Text colour"
                                            on:pointerdown=move |ev| ev.prevent_default()
                                            on:click=move |_| set_create_colour.set(i)></button>
                                    }).collect_view()}
                                </div>
                                <div class="create-row">
                                    <span class="create-label">"Back"</span>
                                    {stickers::TEXT_BGS.iter().enumerate().map(|(i, c)| view! {
                                        <button class="colour-dot" class:active=move || create_bg.get() == i
                                            style=format!("background:{c}") aria-label="Background colour"
                                            on:pointerdown=move |ev| ev.prevent_default()
                                            on:click=move |_| set_create_bg.set(i)></button>
                                    }).collect_view()}
                                </div>
                                <div class="create-actions">
                                    <button class="tray-chip"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| pick_sticker_photo()>"📷 From photo"</button>
                                    <button class="tray-chip"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click={
                                            move |_| {
                                                let payload = stickers::text_sticker_payload(
                                                    &create_text.get_untracked(), create_style.get_untracked(),
                                                    create_colour.get_untracked(), create_bg.get_untracked());
                                                save_custom.with_value(|f| f(payload));
                                                set_show_create.set(false);
                                                set_sticker_view.set("mine".into());
                                                set_notice.set("Sticker saved ✓".into());
                                            }
                                        }>"Save sticker"</button>
                                    <button class="tray-chip create-send"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| {
                                            let payload = stickers::text_sticker_payload(
                                                &create_text.get_untracked(), create_style.get_untracked(),
                                                create_colour.get_untracked(), create_bg.get_untracked());
                                            save_custom.with_value(|f| f(payload.clone()));
                                            set_show_create.set(false);
                                            send_media.with_value(|f| f(payload));
                                        }>"Send"</button>
                                </div>
                            </div>
                            }
                        })}
                        {move || (tray_tab.get() == "sticker" && !show_create.get()
                            && sticker_view.get() == "giphy").then(|| view! {
                            <div class="gsticker-section">
                                {move || {
                                    let status = gsticker_status.get();
                                    let text = match status.as_str() {
                                        "" => if gsticker_results.get().is_empty() {
                                            "No stickers found — try another search.".to_string()
                                        } else { String::new() },
                                        "loading" => "Loading stickers…".to_string(),
                                        "not-configured" => "Sticker search isn't set up on the relay yet — create your own, or check recents/favourites below.".to_string(),
                                        other => other.to_string(),
                                    };
                                    (!text.is_empty()).then(|| view! {
                                        <div class="tray-status">{text}</div>
                                    })
                                }}
                                <div class="tray-grid sticker-tray-grid gsticker-grid">
                                    <button class="create-tile"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| set_show_create.set(true)>
                                        <span class="create-plus">"＋"</span>
                                        <span>"Create sticker"</span>
                                    </button>
                                    {gsticker_results.get().into_iter().map(|g| {
                                        let send_url = format!("{}{}", relay(), g.url);
                                        let preview = format!("{}{}", relay(), g.preview);
                                        view! {
                                            <button class="sticker-btn gsticker-btn" aria-label=g.title.clone()
                                                on:pointerdown=move |ev| ev.prevent_default()
                                                on:click=move |_| send_remote_media(&send_url, "sticker")>
                                                <img src=preview alt=g.title.clone() loading="lazy" width=g.width height=g.height />
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>
                            </div>
                        })}
                        {move || (tray_tab.get() == "sticker" && !show_create.get()
                            && sticker_view.get() != "giphy").then(|| {
                            view! {
                            <div class="tray-grid sticker-tray-grid">
                                {move || {
                                    let view_name = sticker_view.get();
                                    let q = tray_query.get().trim().to_lowercase();
                                    let term = if q.is_empty() {
                                        tray_chip.get().to_lowercase()
                                    } else { q };
                                    let favs = sticker_favs.get();
                                    let payload_matches = |p: &String| {
                                        term.is_empty() || p.to_lowercase().contains(&term)
                                    };
                                    let items: Vec<String> = match view_name.as_str() {
                                        "recents" => sticker_recents
                                            .get()
                                            .into_iter()
                                            .filter(payload_matches)
                                            .collect(),
                                        "favs" => favs
                                            .iter()
                                            .filter(|&x| payload_matches(x))
                                            .cloned()
                                            .collect(),
                                        _ => custom_stickers
                                            .get()
                                            .into_iter()
                                            .filter(payload_matches)
                                            .collect(),
                                    };
                                    let show_create_tile = term.is_empty()
                                        && view_name == "mine";
                                    let empty_text = if !items.is_empty() || show_create_tile {
                                        String::new()
                                    } else {
                                        match view_name.as_str() {
                                            "recents" => "No recent stickers yet — send one and it lands here.".to_string(),
                                            "favs" => "No favourites yet — tap ☆ on a sticker.".to_string(),
                                            _ => "No stickers of your own yet — create one.".to_string(),
                                        }
                                    };
                                    view! {
                                        {show_create_tile.then(|| view! {
                                            <button class="create-tile"
                                                on:pointerdown=move |ev| ev.prevent_default()
                                                on:click=move |_| set_show_create.set(true)>
                                                <span class="create-plus">"＋"</span>
                                                <span>"Create sticker"</span>
                                            </button>
                                        })}
                                        {items.into_iter().map(|payload| {
                                            let preview = payload.trim_start_matches("sticker:").to_string();
                                            let is_fav = favs.contains(&payload);
                                            let payload_send = payload.clone();
                                            let payload_fav = payload.clone();
                                            view! {
                                                <div class="sticker-cell">
                                                    <button class="sticker-btn" aria-label="Send sticker"
                                                        on:pointerdown=move |ev| ev.prevent_default()
                                                        on:click=move |_| send_media.with_value(|f| f(payload_send.clone()))>
                                                        <img src=preview alt="Sticker" />
                                                    </button>
                                                    <button class="sticker-star" class:on=is_fav
                                                        aria-label="Favourite sticker"
                                                        on:pointerdown=move |ev| ev.prevent_default()
                                                        on:click=move |_| {
                                                            set_sticker_favs.update(|list| {
                                                                if list.contains(&payload_fav) {
                                                                    list.retain(|p| p != &payload_fav);
                                                                } else {
                                                                    list.insert(0, payload_fav.clone());
                                                                    list.truncate(60);
                                                                }
                                                                save_string_list("nocturne.rust.sticker.favs", list);
                                                            });
                                                        }>{if is_fav { "★" } else { "☆" }}</button>
                                                </div>
                                            }
                                        }).collect_view()}
                                        {(!empty_text.is_empty()).then(|| view! {
                                            <div class="tray-empty">{empty_text}</div>
                                        })}
                                    }
                                }}
                            </div>
                            }
                        })}
                        {move || (tray_tab.get() == "gif").then(|| {
                            let _send_media = send_media;
                            view! {
                            <div class="tray-gif-area">
                                {move || {
                                    let status = gif_status.get();
                                    let text = match status.as_str() {
                                        "" => if gif_results.get().is_empty() && gif_loaded.get() {
                                            "No GIFs found — try another search, or upload your own.".to_string()
                                        } else { String::new() },
                                        "loading" => "Loading GIFs…".to_string(),
                                        "not-configured" => "GIF search isn't set up on the relay yet — you can still upload your own GIF.".to_string(),
                                        other => other.to_string(),
                                    };
                                    (!text.is_empty()).then(|| view! {
                                        <div class="tray-status">{text}</div>
                                    })
                                }}
                                {move || if !gif_results.get().is_empty() {
                                    view! {
                                        <div class="gif-masonry">
                                            {gif_results.get().into_iter().map(|g| {
                                                let send_url = format!("{}{}", relay(), g.url);
                                                let preview = format!("{}{}", relay(), g.preview);
                                                view! {
                                                    <button class="gif-cell" aria-label=g.title.clone()
                                                        on:pointerdown=move |ev| ev.prevent_default()
                                                        on:click=move |_| {
                                                            set_tray_open.set(false);
                                                            send_remote_media(&send_url, "gif");
                                                        }>
                                                        <img src=preview alt=g.title.clone() loading="lazy" width=g.width height=g.height />
                                                    </button>
                                                }
                                            }).collect_view()}
                                        </div>
                                    }.into_any()
                                } else {
                                    view! {
                                        <div class="tray-grid gif-tray-grid">
                                            <button class="create-tile"
                                                on:pointerdown=move |ev| ev.prevent_default()
                                                on:click=move |_| pick_gif()>
                                                <span class="create-plus">"⬆"</span>
                                                <span>"Upload GIF"</span>
                                            </button>
                                        </div>
                                    }.into_any()
                                }}
                            </div>
                            }
                        })}
                        {move || ((tray_tab.get() == "gif" && !gif_results.get().is_empty())
                            || (tray_tab.get() == "sticker" && sticker_view.get() == "giphy"
                                && !gsticker_results.get().is_empty()))
                            .then(|| view! {
                                <div class="tray-attrib">"Powered by GIPHY"</div>
                            })}
                        <div class="tray-bottom">
                            {move || if tray_tab.get() == "sticker" {
                                let load = load_gstickers;
                                view! {
                                    <button class="tray-nav" class:active=move || sticker_view.get() == "giphy"
                                        aria-label="Giphy stickers" title="Giphy stickers"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| {
                                            set_sticker_view.set("giphy".into());
                                            if !gsticker_loaded.get_untracked() {
                                                load.with_value(|f| f(String::new()));
                                            }
                                        }>"🎴"</button>
                                    <button class="tray-nav" class:active=move || sticker_view.get() == "recents"
                                        aria-label="Recent stickers" title="Recents"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| set_sticker_view.set("recents".into())>"🕐"</button>
                                    <button class="tray-nav" class:active=move || sticker_view.get() == "favs"
                                        aria-label="Favourite stickers" title="Favourites"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| set_sticker_view.set("favs".into())>"☆"</button>
                                    <button class="tray-nav" class:active=move || sticker_view.get() == "mine"
                                        aria-label="My stickers" title="My stickers"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| set_sticker_view.set("mine".into())>"✎"</button>
                                }.into_any()
                            } else {
                                let load = load_gifs;
                                view! {
                                    {[("🕐", ""), ("😀", "haha"), ("❤️", "love"),
                                      ("😢", "sad"), ("👍", "thanks"), ("🎉", "party")]
                                        .into_iter().map(|(icon, term)| {
                                            view! {
                                                <button class="tray-nav" aria-label=term
                                                    class:active=move || tray_chip.get().eq_ignore_ascii_case(term)
                                                        && (term.is_empty() == tray_chip.get().is_empty())
                                                    on:pointerdown=move |ev| ev.prevent_default()
                                                    on:click=move |_| {
                                                        set_tray_chip.set(term.to_string());
                                                        set_tray_query.set(String::new());
                                                        load.with_value(|f| f(term.to_string()));
                                                    }>{icon}</button>
                                            }
                                        }).collect_view()}
                                    <button class="tray-nav" aria-label="Upload GIF" title="Upload GIF"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| pick_gif()>"⬆"</button>
                                }.into_any()
                            }}
                        </div>
                        <button class="custom-refresh" style="display:none" aria-hidden="true" tabindex="-1"
                            on:click=move |_| {
                                set_custom_stickers.set(load_string_list("nocturne.rust.sticker.custom"));
                                set_show_create.set(false);
                                set_sticker_view.set("mine".into());
                                set_notice.set("Sticker created ✓".into());
                            }></button>
                    </div>
                    }
                })}
                <div id="composer" class:hidden=move || contacts.get().is_empty()
                    class:replying=move || !reply_quote.get().is_empty()
                    class:has-draft=move || !draft.get().trim().is_empty()
                    class:voice-active=move || voice_state.get() != "idle">
                    {move || (!reply_quote.get().is_empty() && voice_state.get() == "idle").then(|| view! {
                        <div class="reply-card-head">
                            <div class="reply-card-text">
                                <div class="reply-card-title">"Replying to "{reply_author.get()}</div>
                                <div class="reply-card-quote">{preview_text(&reply_quote.get())}</div>
                            </div>
                            <button class="reply-card-close" aria-label="Cancel reply"
                                on:pointerdown=move |ev| ev.prevent_default()
                                on:click=move |_| { set_reply_quote.set(String::new()); set_reply_author.set(String::new()); }>"✕"</button>
                        </div>
                    })}
                    {move || match voice_state.get().as_str() {
                        "holding" => view! {
                            <div class="voice-row">
                                <div class="voice-lock-hint" aria-hidden="true">
                                    <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/></svg>
                                    <span>"⌃"</span>
                                </div>
                                <div class="voice-bar">
                                    <span class="voice-dot"></span>
                                    <span id="voice-timer" class="voice-timer">"0:00"</span>
                                    <span class="voice-slide">"‹ Slide to cancel"</span>
                                </div>
                                <button class="gesture-lock" style="display:none" aria-hidden="true" tabindex="-1"
                                    on:click=move |_| set_voice_state.set("locked".into())></button>
                                <button class="gesture-cancel" style="display:none" aria-hidden="true" tabindex="-1"
                                    on:click=move |_| {
                                        set_voice_state.set("idle".into()); set_recording.set(false);
                                        set_notice.set("Voice message cancelled".into());
                                        let _ = js_sys::eval("window.__nvoiceMode='discard';if(window.__nrec&&window.__nrec.state==='recording')window.__nrec.stop();");
                                    }></button>
                                <button class="gesture-release" style="display:none" aria-hidden="true" tabindex="-1"
                                    on:click=move |_| {
                                        let (_, _, started) = mic_touch.get_untracked();
                                        if now_ms() - started < 350.0 {
                                            set_voice_state.set("locked".into());
                                        } else {
                                            set_voice_state.set("idle".into()); set_recording.set(false);
                                            let _ = js_sys::eval("window.__nvoiceMode='send';if(window.__nrec&&window.__nrec.state==='recording')window.__nrec.stop();");
                                        }
                                    }></button>
                                <div class="voice-mic-big" aria-hidden="true">
                                    <svg viewBox="0 0 24 24" width="30" height="30" fill="currentColor"><rect x="9" y="2.5" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0h-2a4.5 4.5 0 0 1-9 0z"/><path d="M11 17.5h2V21h-2z"/></svg>
                                </div>
                            </div>
                        }.into_any(),
                        "locked" => view! {
                            <div class="voice-row">
                                <div class="voice-bar locked">
                                    <span class="voice-dot"></span>
                                    <span id="voice-timer" class="voice-timer">"0:00"</span>
                                    <button class="voice-stop" aria-label="Stop and preview"
                                        on:click=move |_| {
                                            set_voice_state.set("preview".into());
                                            set_recording.set(false);
                                            let secs = js_sys::eval("window.__nvoiceMode='preview';if(window.__nrec&&window.__nrec.state==='recording')window.__nrec.stop();Math.round((Date.now()-(window.__nrecStart||Date.now()))/1000)")
                                                .ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
                                            set_voice_secs.set(secs as u32);
                                        }><svg viewBox="0 0 24 24" width="15" height="15" fill="currentColor" aria-hidden="true"><rect x="5" y="5" width="14" height="14" rx="3"/></svg></button>
                                    <button class="voice-cancel" on:click=move |_| {
                                        set_voice_state.set("idle".into()); set_recording.set(false);
                                        let _ = js_sys::eval("window.__nvoiceMode='discard';if(window.__nrec&&window.__nrec.state==='recording')window.__nrec.stop();");
                                    }>"Cancel"</button>
                                </div>
                                <button class="send-btn voice-send" aria-label="Send voice message"
                                    on:click=move |_| {
                                        set_voice_state.set("idle".into()); set_recording.set(false);
                                        let _ = js_sys::eval("window.__nvoiceMode='send';if(window.__nrec&&window.__nrec.state==='recording')window.__nrec.stop();");
                                    }>"↑"</button>
                            </div>
                        }.into_any(),
                        "preview" => view! {
                            <div class="voice-row">
                                <button class="voice-trash" aria-label="Delete voice message"
                                    on:click=move |_| { set_voice_state.set("idle".into()); let _ = js_sys::eval("window.__nvoiceData=null;"); }>
                                    <svg viewBox="0 0 24 24" width="22" height="22" fill="currentColor"><path d="M4 7h16l-1.2 13a2 2 0 0 1-2 1.8H7.2a2 2 0 0 1-2-1.8L4 7zm3-3h2l1-2h4l1 2h2v2H7V4z"/></svg>
                                </button>
                                <div class="voice-bar preview">
                                    <button class="voice-play" aria-label="Play voice message"
                                        on:click=move |_| { let _ = js_sys::eval("if(window.__nvoiceData){if(window.__nvoiceAudio)window.__nvoiceAudio.pause();window.__nvoiceAudio=new Audio(window.__nvoiceData);window.__nvoiceAudio.play();}"); }>"▶"</button>
                                    <span class="voice-wave">{(0..28).map(|i| {
                                        let h = 6 + ((i * 37) % 18);
                                        view! { <span class="wave-bar" style=format!("height:{h}px")></span> }
                                    }).collect_view()}</span>
                                    <span class="voice-timer">{move || format!("0:{:02}", voice_secs.get())}</span>
                                </div>
                                <button class="send-btn voice-send" aria-label="Send voice message"
                                    on:click=move |_| {
                                        set_voice_state.set("idle".into());
                                        let _ = js_sys::eval("var e=document.getElementById('composer-input');if(e&&window.__nvoiceData&&window.__nvoiceData.length<2500000){e.textContent=window.__nvoiceData;e.dispatchEvent(new Event('input',{bubbles:true}));window.__nvoiceData=null;setTimeout(()=>{var b=document.querySelector('.send-btn.text-send');if(b)b.click();},30);}");
                                    }>"↑"</button>
                            </div>
                        }.into_any(),
                        _ => view! {
                            <div class="composer-row">
                            <button class="composer-plus glass-circle" aria-label="Attach"
                                on:pointerdown=move |ev| ev.prevent_default()
                                on:click=move |_| set_show_attach.update(|v| *v = !*v)>"＋"</button>
                            <div class="composer-pill">
                    <div id="composer-input" class="composer-edit" class:is-empty=move || draft.get().is_empty()
                        contenteditable="true" role="textbox" aria-multiline="true" aria-label="Message"
                        enterkeyhint="send" autocapitalize="sentences" spellcheck="true"
                        data-placeholder=move || contacts.get().get(active.get()).map(|c| {
                            if c.note_to_self { "Message yourself".to_string() }
                            else if let Some(g) = &c.group_name { format!("Message {g}") }
                            else if !c.name_override.is_empty() { format!("Message {}", c.name_override) }
                            else { format!("Message {}", c.bundle.display_name) }
                        }).unwrap_or_else(|| "Message".into())
                        on:input=move |ev| {
                            // contenteditable (not a form control) so iOS
                            // shows no ^ v ✓ form accessory pill.
                            let text = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
                                .map(|e| e.inner_text()).unwrap_or_default();
                            set_draft.set(if text == "\n" { String::new() } else { text });
                            // Typing indicator (encrypted, no presence):
                            // throttled, only while actually typing.
                            if now_ms() - last_typing_sent.get_untracked() > 2500.0 {
                                set_last_typing_sent.set(now_ms());
                                if let Some(target) = contacts.get_untracked().get(active.get_untracked()).cloned() {
                                    if !target.note_to_self && target.group_name.is_none() {
                                        let secret = get("nocturne.rust.identity").unwrap_or_default();
                                        spawn_local(async move {
                                            if let Ok(id) = Identity::import_secret(&secret) {
                                                send_one(&id, &target.bundle, "{\"typing\":true}").await;
                                            }
                                        });
                                    }
                                }
                            }
                        }
                        on:paste=move |ev| {
                            // Plain-text paste only, never rich HTML.
                            ev.prevent_default();
                            let _ = js_sys::eval("var t=(event.clipboardData||window.clipboardData).getData('text/plain');document.execCommand('insertText',false,t);");
                        }
                        on:keydown={
                            move |ev| {
                                let wide = web_sys::window().map(|w| w.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(0.0) >= 900.0).unwrap_or(false);
                                if ev.key() == "Enter" && !ev.shift_key() && wide {
                                    ev.prevent_default();
                                    send_store.with_value(|s| s());
                                }
                            }
                        }></div>
                            {move || draft.get().trim().is_empty().then(|| view! {
                                <span class="composer-icons">
                                <button class="composer-icon-btn" aria-label="Stickers and GIFs"
                                    on:pointerdown=move |ev| ev.prevent_default()
                                    on:click={
                                        let load = load_gstickers_composer;
                                        move |_| {
                                        if tray_open.get_untracked() {
                                            set_tray_open.set(false);
                                            let _ = js_sys::eval("var e=document.getElementById('composer-input');if(e)e.focus();");
                                        } else {
                                            set_tray_tab.set("sticker".into());
                                            set_sticker_view.set("giphy".into());
                                            set_tray_open.set(true);
                                            if !gsticker_loaded.get_untracked() {
                                                load.with_value(|f| f(String::new()));
                                            }
                                            let _ = js_sys::eval("var e=document.getElementById('composer-input');if(e)e.blur();");
                                        }
                                        }
                                    }>
                                    {move || if tray_open.get() {
                                        view! { <svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.7"><rect x="2.5" y="6" width="19" height="12" rx="3"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M6 14h.01M18 14h.01M9 14h6" stroke-linecap="round" stroke-width="2.2"/></svg> }.into_any()
                                    } else {
                                        view! { <svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.7"><rect x="3.5" y="3.5" width="17" height="17" rx="5"/><path d="M3.5 15.5c4 0 5-1 5-5"/></svg> }.into_any()
                                    }}
                                </button>
                                <button class="composer-icon-btn" aria-label="Camera"
                                    on:pointerdown=move |ev| ev.prevent_default()
                                    on:click=move |_| pick_photo(true)>
                                    <svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.7"><path d="M4 8h3l2-2.5h6L17 8h3a1 1 0 0 1 1 1v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V9a1 1 0 0 1 1-1z"/><circle cx="12" cy="13.5" r="3.6"/></svg>
                                </button>
                                <button class="composer-icon-btn mic-btn" aria-label="Hold to record voice message"
                                    on:pointerdown=move |ev| {
                                        ev.prevent_default();
                                        set_mic_touch.set((ev.client_x() as f64, ev.client_y() as f64, now_ms()));
                                        set_voice_state.set("holding".into());
                                        set_recording.set(true);
                                        let _ = js_sys::eval(r#"
                                          window.__nvoiceMode='send';window.__nrecStart=Date.now();
                                          (function(){var sx=event.clientX,sy=event.clientY,done=false;
                                            function mv(e){if(done)return;var dx=e.clientX-sx,dy=e.clientY-sy;
                                              if(dy<-70){done=true;cleanup();var b=document.querySelector('.gesture-lock');if(b)b.click();}
                                              else if(dx<-90){done=true;cleanup();var b=document.querySelector('.gesture-cancel');if(b)b.click();}}
                                            function up(e){if(done)return;done=true;cleanup();var b=document.querySelector('.gesture-release');if(b)b.click();}
                                            function cleanup(){window.removeEventListener('pointermove',mv);window.removeEventListener('pointerup',up);window.removeEventListener('pointercancel',up);}
                                            window.addEventListener('pointermove',mv);window.addEventListener('pointerup',up);window.addEventListener('pointercancel',up);})();
                                          clearInterval(window.__nrecTimer);
                                          window.__nrecTimer=setInterval(()=>{var t=document.getElementById('voice-timer');if(t){var s=Math.floor((Date.now()-window.__nrecStart)/1000);t.textContent=Math.floor(s/60)+':'+String(s%60).padStart(2,'0');}},250);
                                          (async()=>{try{
                                            const stream=await navigator.mediaDevices.getUserMedia({audio:true});
                                            const rec=new MediaRecorder(stream);window.__nrec=rec;const chunks=[];
                                            rec.ondataavailable=e=>chunks.push(e.data);
                                            rec.onstop=()=>{clearInterval(window.__nrecTimer);stream.getTracks().forEach(t=>t.stop());const blob=new Blob(chunks,{type:rec.mimeType||'audio/mp4'});const r=new FileReader();r.onload=()=>{
                                              if(window.__nvoiceMode==='discard')return;
                                              if(window.__nvoiceMode==='preview'){window.__nvoiceData=r.result;return;}
                                              const e=document.getElementById('composer-input');if(e&&r.result.length<2500000){e.textContent=r.result;e.dispatchEvent(new Event('input',{bubbles:true}));setTimeout(()=>{const b=document.querySelector('.send-btn.text-send');if(b)b.click();},30);}
                                            };r.readAsDataURL(blob);};
                                            rec.start();setTimeout(()=>{if(rec.state==='recording')rec.stop();},60000);
                                          }catch(err){}})();
                                        "#);
                                    }
                                    on:pointermove=move |ev| {
                                        if voice_state.get_untracked() == "holding" {
                                            let (sx, sy, _) = mic_touch.get_untracked();
                                            let dx = ev.client_x() as f64 - sx;
                                            let dy = ev.client_y() as f64 - sy;
                                            if dy < -70.0 {
                                                set_voice_state.set("locked".into());
                                            } else if dx < -90.0 {
                                                set_voice_state.set("idle".into()); set_recording.set(false);
                                                set_notice.set("Voice message cancelled".into());
                                                let _ = js_sys::eval("window.__nvoiceMode='discard';if(window.__nrec&&window.__nrec.state==='recording')window.__nrec.stop();");
                                            }
                                        }
                                    }
                                    on:pointerup=move |_| {
                                        if voice_state.get_untracked() == "holding" {
                                            let (_, _, started) = mic_touch.get_untracked();
                                            if now_ms() - started < 350.0 {
                                                // Tap fallback: locked recording.
                                                set_voice_state.set("locked".into());
                                            } else {
                                                set_voice_state.set("idle".into()); set_recording.set(false);
                                                let _ = js_sys::eval("window.__nvoiceMode='send';if(window.__nrec&&window.__nrec.state==='recording')window.__nrec.stop();");
                                            }
                                        }
                                    }
                                    on:pointercancel=move |_| {
                                        if voice_state.get_untracked() == "holding" {
                                            set_voice_state.set("locked".into());
                                        }
                                    }>
                                    <svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><rect x="9" y="2.5" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0"/><path d="M12 17.5V21"/></svg>
                                </button>
                                </span>
                            })}
                            </div>
                            <button class="send-btn text-send" class:hidden=move || draft.get().trim().is_empty()
                                aria-label="Send message"
                                on:pointerdown=move |ev| ev.prevent_default()
                                on:click=move |_| send_store.with_value(|s| s())>"↑"</button>
                            </div>
                        }.into_any(),
                    }}
                </div>
            </section>

            // ---------- Profile & settings ----------
            <section class="screen scroll" id="profile-scroll" class:hidden=move || tab.get() != "profile" || in_chat.get()
                on:pointerdown=move |ev| { set_touch_x.set(ev.client_x() as f64); set_touch_y.set(ev.client_y() as f64); }
                on:pointercancel=move |_| set_touch_x.set(-9999.0)
                on:pointerup=move |ev| {
                    let start = touch_x.get_untracked();
                    let dy = (ev.client_y() as f64 - touch_y.get_untracked()).abs();
                    if (0.0..40.0).contains(&start) && (ev.client_x() as f64) - start > 80.0 && dy < 60.0 { set_profile_page.set("main".into()); }
                }>
                <div class="profile-head" class:hidden=move || profile_page.get() != "main">
                    <h2 class="profile-title">"Profile and settings"</h2>
                    <label class="profile-photo" title="Change photo" on:click=move |_| pick_avatar()>
                        {{
                            let my_id_av = my_id.clone();
                            move || {
                            let a = avatar.get();
                            let src = if a.starts_with("data:") { a } else { default_avatar(&my_id_av) };
                            view! { <img src=src alt="Profile photo" /> }.into_any()
                            }
                        }}
                    </label>
                    <h2 style="margin:12px 0 2px">{move || my_name.get()}</h2>
                    <div class="mono">{my_id.clone()}</div>
                    <button class="edit-photo-btn" on:click=move |_| pick_avatar()>"Edit photo"</button>
                </div>

                {[vec![("🎟️","Invite","Generate a fresh one-time code","invite"),
                      ("👤","Profile","Name and photo","profile"),
                      ("🔑","Recovery words","Your 24 words","recovery")],
                  vec![("🔒","Privacy & security","Encryption, blocked chats","privacy"),
                      ("🔔","Notifications & appearance","Alerts and theme","settings"),
                      ("ℹ️","About & help","Version and guidance","about")]].into_iter().map(|group| {
                    view! {
                    <div class="card options" class:hidden=move || profile_page.get() != "main">
                    {group.into_iter().map(|(icon,title,sub,page)| {
                        let page = page.to_string();
                        view! { <button class="option-row" on:click=move |_| set_profile_page.set(page.clone())>
                            <span class="option-icon">{icon}</span>
                            <span style="flex:1;text-align:left"><b>{title}</b><div class="sub">{sub}</div></span>
                            <span class="chev">"›"</span>
                        </button> }
                    }).collect_view()}
                    </div>
                    }
                }).collect_view()}
                <div class="topbar settings-topbar" class:hidden=move || profile_page.get() == "main">
                    <button class="ghost back" on:click=move |_| set_profile_page.set("main".into())>"‹"</button>
                    <b>{move || match profile_page.get().as_str() {
                        "invite" => "Invite", "profile" => "Profile", "recovery" => "Recovery words",
                        "privacy" => "Privacy & security", "settings" => "Notifications & appearance",
                        _ => "About & help",
                    }}</b><span></span>
                </div>
                <div class="settings-page" class:hidden=move || profile_page.get() != "invite">
                    <p class="sub">"Every invite is fresh and works once. Generate a new code for each person — there is no common code for your profile."</p>
                    {move || (!fresh_invite.get().is_empty()).then(|| {
                        let code = fresh_invite.get();
                        let url = format!("https://nocturne-hv4p.onrender.com/?invite={code}");
                        let svg = qrcode::QrCode::new(url.as_bytes())
                            .map(|qr| qr.render::<qrcode::render::svg::Color>().min_dimensions(220, 220).build())
                            .unwrap_or_default();
                        view! {
                            <div class="invite-wrap">
                                <div class="mono invite-code">{code}</div>
                                <div class="invite-qr" inner_html=svg></div>
                                <p class="sub invite-caption">"Friend scans this with their camera — it opens Nocturne with your invite ready."</p>
                            </div>
                        }
                    })}
                    <button class="btn-primary" on:click={
                        move |_| {
                            spawn_local(async move {
                                let identity = load_identity();
                                let body = serde_json::json!({"identity_id": identity.id()});
                                if let Some(resp) = signed_post(&identity, "/v1/invites/new", &body).await {
                                    if let Ok(data) = resp.json::<serde_json::Value>().await {
                                        if let Some(code) = data.get("invite_code").and_then(|v| v.as_str()) {
                                            set_fresh_invite.set(format!("nocturne-{code}"));
                                        }
                                    }
                                }
                            });
                        }
                    }>"Generate new invite code"</button>
                    <div class="card options">
                    <button class="option-row" on:click=move |_| {
                        let code = fresh_invite.get_untracked();
                        if code.is_empty() {
                            set_notice.set("Generate a code first, then send it.".into());
                            return;
                        }
                        let url = format!("https://nocturne-hv4p.onrender.com/?invite={code}");
                        let text = format!("Join me on Nocturne — private, post-quantum encrypted messaging. Your one-time invite code: {code}");
                        // Web Share where available (iOS/Android share
                        // sheet); otherwise fall back to copying the
                        // invite link, same as the copy option below.
                        let shared = js_sys::eval(&format!(
                            "(function(){{if(navigator.share){{navigator.share({{title:'Nocturne invite',text:{text:?},url:{url:?}}}).catch(function(){{}});return true;}}if(navigator.clipboard){{navigator.clipboard.writeText({url:?});}}return false;}})()"
                        )).ok().and_then(|v| v.as_bool()).unwrap_or(false);
                        if shared {
                            set_notice.set("Choose where to send your invite…".into());
                        } else {
                            set_notice.set("Sharing is not available here — invite link copied ✓".into());
                        }
                    }><span class="option-icon">"📤"</span><span class="row-label">"Send invite"</span><span class="chev">"›"</span></button>
                    <button class="option-row" on:click=move |_| {
                        let code = fresh_invite.get_untracked();
                        if code.is_empty() {
                            set_notice.set("Generate a code first, then copy it.".into());
                            return;
                        }
                        let _ = js_sys::eval(&format!("navigator.clipboard&&navigator.clipboard.writeText({code:?})"));
                        set_notice.set("Invite code copied ✓".into());
                    }><span class="option-icon">"📋"</span><span class="row-label">"Copy invite code"</span></button>
                    </div>
                    <p class="sub">{move || notice.get()}</p>
                </div>
                <div class="settings-page" class:hidden=move || profile_page.get() != "profile">
                    <label class="field-label">"Display name"</label>
                    <div style="display:flex;gap:8px">
                        <EditField value=name_in set_value=set_name_in placeholder="Display name" />
                        <button on:click=save_name>"Save"</button>
                    </div>
                    <label class="field-label">"Profile photo"</label>
                    <p class="sub" style="white-space:normal">"Every new account starts with the same Nocturne moon image. Set your own image any time — it is never replaced unless you remove it."</p>
                    <div class="card options">
                    <button class="option-row" on:click=move |_| pick_avatar()><span class="option-icon">"🖼️"</span><span class="row-label">{move || if avatar.get().starts_with("data:") { "Update photo" } else { "Set your photo" }}</span><span class="chev">"›"</span></button>
                    {move || avatar.get().starts_with("data:").then(|| view! {
                        <button class="option-row danger-row" on:click=move |_| {
                            set("nocturne.rust.avatar", "");
                            set_avatar.set(String::new());
                            set_notice.set("Photo removed — back to the Nocturne default image.".into());
                        }><span class="option-icon">"🗑️"</span><span class="row-label">"Remove photo"</span></button>
                    })}
                    </div>
                    <p class="sub">{move || notice.get()}</p>
                </div>
                <div class="settings-page" class:hidden=move || profile_page.get() != "recovery">
                    <p class="sub">"Your 24 words log you back into this exact account on any device. Anyone with them IS you — keep them offline and secret."</p>
                    <div class="card options"><button class="option-row" on:click=move |_| set_show_recovery.update(|v| *v = !*v)>
                        <span class="option-icon">"🔑"</span><span class="row-label">{move || if show_recovery.get() { "Hide 24 words" } else { "Show 24 words" }}</span><span class="chev">"›"</span>
                    </button></div>
                    {move || show_recovery.get().then(|| {
                        match get("nocturne.rust.phrase") {
                            Some(phrase) => view! { <div class="word-grid">
                                {phrase.split_whitespace().enumerate().map(|(i,w)| view! {
                                    <div class="word"><span>{i+1}</span>{w.to_string()}</div>
                                }).collect_view()}
                            </div> }.into_any(),
                            None => view! { <p class="sub" style="white-space:normal">"This account was created before 24-word recovery. Log out and sign up to get your 24 words."</p> }.into_any(),
                        }
                    })}
                    <p class="sub">{move || notice.get()}</p>
                </div>
                <div class="settings-page" class:hidden=move || profile_page.get() != "privacy">
                    <div class="card info-card">
                    <p class="sub">"Encryption: hybrid X25519 + ML-KEM-768 (PQE), sealed sender, one-time prekeys."</p>
                    <p class="sub">"Relay: nocturne-hv4p.onrender.com (Axum) — ciphertext only, no accounts."</p>
                    <p class="sub">"Storage: identity, contacts and chats live only on this device."</p>
                    </div>
                    <div class="group-label">"⏳ Default disappearing messages"</div>
                    <div class="card options">
                        {[(0u64,"Off"),(300,"5 min"),(3600,"1 hour"),(86400,"1 day"),(604800,"1 week")].iter().map(|(secs,label)| {
                            let secs = *secs;
                            view! { <button class="option-row"
                                on:click=move |_| {
                                    set("nocturne.rust.default_disappear", &secs.to_string());
                                    set_default_timer.set(secs);
                                    let from = now_ms();
                                    set_contacts.update(|list| {
                                        for c in list.iter_mut() {
                                            c.disappear_secs = secs;
                                            c.disappear_from = from;
                                        }
                                        save_contacts(list);
                                    });
                                    let secret = get("nocturne.rust.identity").unwrap_or_default();
                                    spawn_local(async move {
                                        if let Ok(id) = Identity::import_secret(&secret) {
                                            for c in load_contacts().iter().filter(|c| !c.note_to_self) {
                                                let payload = serde_json::json!({"timer": {"secs": secs, "from": from, "group": c.group_name.clone().unwrap_or_default()}}).to_string();
                                                if c.group_name.is_some() {
                                                    for member in &c.members { send_one(&id, member, &payload).await; }
                                                } else {
                                                    send_one(&id, &c.bundle, &payload).await;
                                                }
                                            }
                                        }
                                    });
                                    set_notice.set(if secs == 0 { "Default disappearing: off".into() } else { "Default disappearing on for all chats ⏳".into() });
                                }><span class="row-label">{*label}</span>{move || (default_timer.get() == secs).then(|| view!{<span class="row-check">"✓"</span>})}</button> }
                        }).collect_view()}
                    </div>
                    <div class="card options">
                        <button class="option-row danger-row" on:click=move |_| {
                            set_contacts.set(vec![]); save_contacts_force(&[]);
                            set_notice.set("All chats cleared.".into());
                        }><span class="row-label">"Clear all chats"</span></button>
                        <button class="option-row danger-row" on:click=move |_| {
                            if let Some(s) = storage() {
                                let _ = s.remove_item("nocturne.rust.identity");
                                let _ = s.remove_item("nocturne.rust.prekeys");
                                let _ = s.remove_item("nocturne.rust.contacts");
                                let _ = s.remove_item("nocturne.rust.contacts.bak");
                            }
                            if let Some(w) = web_sys::window() { let _ = w.location().reload(); }
                        }><span class="row-label">"Reset identity"</span></button>
                        <button class="option-row danger-row" on:click=move |_| {
                            if let Some(s) = storage() {
                                let _ = s.remove_item("nocturne.rust.identity");
                                let _ = s.remove_item("nocturne.rust.prekeys");
                            }
                            if let Some(w) = web_sys::window() { let _ = w.location().reload(); }
                        }><span class="row-label">"Log out"</span></button>
                    </div>
                    <p class="sub">{move || notice.get()}</p>
                </div>
                <div class="settings-page" class:hidden=move || profile_page.get() != "settings">
                    <div class="group-label">"Appearance"</div>
                    <div class="card options">
                        <button class="option-row" on:click=move |_| {
                            let next = if theme.get_untracked() == "dark" { "light" } else { "dark" };
                            set("nocturne.rust.theme", next);
                            set_theme.set(next.into());
                        }><span class="option-icon">{move || if theme.get() == "dark" { "☀️" } else { "🌙" }}</span><span class="row-label">"Theme"</span><span class="row-value">{move || if theme.get() == "dark" { "Dark" } else { "Light" }}</span><span class="chev">"›"</span></button>
                    </div>
                    <div class="group-label">"App"</div>
                    <div class="card options">
                        <button class="option-row install-row" on:click=move |_| {
                            let _ = js_sys::eval("window.__nocturneInstall&&window.__nocturneInstall()");
                            set_notice.set("If no install prompt appeared: browser menu → Install app / Add to Home Screen.".into());
                        }><span class="option-icon">"📲"</span><span class="row-label">"Install Nocturne"</span><span class="chev">"›"</span></button>
                        <button class="option-row" disabled=move || push_perm.get() == "granted" on:click={
                            let identity = identity.clone();
                            move |_| {
                                enable_push(&identity);
                                let _ = js_sys::eval("setTimeout(function(){try{window.__nocturnePushPerm=('Notification' in window)?Notification.permission:'unsupported';}catch(_){}},1500)");
                            }
                        }><span class="option-icon">"🔔"</span><span class="row-label">{move || match push_perm.get().as_str() { "granted" => "Push notifications on", "denied" => "Push notifications blocked", _ => "Enable push notifications" }}</span>{move || (push_perm.get() == "granted").then(|| view!{<span class="row-check">"✓"</span>})}</button>
                    </div>
                    <p class="sub">{move || notice.get()}</p>
                </div>
                <div class="settings-page" class:hidden=move || profile_page.get() != "about">
                    <div class="card info-card">
                    <p class="sub">"Nocturne — privacy-first, post-quantum messaging. Pure Rust: Leptos UI, Axum relay, ML-KEM-768 + X25519. No phone, no email, no accounts."</p>
                    <p class="sub">"Version 0.4.0 · build v46 · prototype, unaudited."</p>
                    </div>
                    <div class="group-label">"Help"</div>
                    <div class="card info-card">
                    <p class="sub">"Share your invite code, paste theirs via ＋. Groups include all contacts. Note to self never leaves this device."</p>
                    <p class="sub">"Save your 24 recovery words — they are the only way back in."</p>
                    </div>
                </div>
            </section>

            // ---------- New chat sheet ----------
            {move || show_new.get().then(|| {
                let note_bundle = note_bundle.clone();
                view! {
                    <div class="sheet-backdrop" on:click=move |_| set_show_new.set(false)>
                        <div class="sheet" on:click=move |ev| ev.stop_propagation()>
                            <div style="display:flex;align-items:center"><h3>"New chat"</h3><button class="ghost" style="margin-left:auto;border:0;font-size:20px" on:click=move |_| set_show_new.set(false)>"✕"</button></div>
                            <label class="sub">"Paste their invite code"</label>
                            <EditField value=invite_in set_value=set_invite_in placeholder="nocturne-XXXX-XXXX" autocap="none" multiline=true class="edit-multiline" />
                            <button style="width:100%" on:click=add_contact>"Start encrypted chat"</button>
                            {move || (!notice.get().is_empty()).then(|| view! { <p class="error-text">{notice.get()}</p> })}
                            <button class="ghost" style="width:100%" on:click=move |_| {
                                set_contacts.update(|list| {
                                    if !list.iter().any(|c| c.note_to_self) {
                                        let bundle = serde_json::from_str::<PublicBundle>(
                                            &String::from_utf8(URL_SAFE_NO_PAD.decode(note_bundle.trim_start_matches("nocturne-pq1.")).unwrap_or_default()).unwrap_or_default()
                                        ).unwrap_or(PublicBundle { version: 1, identity_id: "self".into(), display_name: "Note to self".into(), signing_public_key: String::new(), x25519_public_key: String::new(), mlkem_encapsulation_key: String::new(), signature: String::new() });
                                        list.insert(0, Contact { bundle, messages: vec![], unread: 0, group_name: None, members: vec![], note_to_self: true, blocked: false, disappear_secs: default_disappear(), avatar: String::new(), name_override: String::new(), disappear_from: 0.0, verified: false, wallpaper: String::new(), typing_until: 0.0 });
                                        save_contacts(list);
                                    }
                                });
                                set_active.set(0); set_show_new.set(false); set_in_chat.set(true);
                            }>"📝 Note to self"</button>
                            <label class="sub">"New group (all your contacts)"</label>
                            <div style="display:flex;gap:8px">
                                <EditField value=group_name_in set_value=set_group_name_in placeholder="Group name" />
                                <button on:click=move |_| {
                                    let name = group_name_in.get_untracked().trim().to_string();
                                    if name.is_empty() { set_notice.set("Give the group a name.".into()); return; }
                                    set_contacts.update(|list| {
                                        let members: Vec<PublicBundle> = list.iter()
                                            .filter(|c| !c.note_to_self && c.group_name.is_none())
                                            .map(|c| c.bundle.clone()).collect();
                                        if members.len() < 2 { set_notice.set("Add at least 2 contacts first.".into()); return; }
                                        let anchor = members[0].clone();
                                        list.push(Contact { bundle: anchor, messages: vec![], unread: 0,
                                            group_name: Some(name), members, note_to_self: false, blocked: false, disappear_secs: default_disappear(), avatar: String::new(), name_override: String::new(), disappear_from: 0.0, verified: false, wallpaper: String::new(), typing_until: 0.0 });
                                        save_contacts(list);
                                    });
                                    set_group_name_in.set(String::new()); set_show_new.set(false);
                                }>"👥 Create"</button>
                            </div>
                            <p class="sub">{move || notice.get()}</p>
                        </div>
                    </div>
                }
            })}

            {move || selected_msg.get().and_then(|idx| {
                let contact = contacts.get_untracked().get(active.get_untracked()).cloned()?;
                let msg = contact.messages.get(idx).cloned()?;
                let secret_json = get("nocturne.rust.identity").unwrap_or_default();
                Some(view! {
                    <div class="msg-menu-backdrop" on:click=move |_| set_selected_msg.set(None)>
                        <div class="msg-menu-wrap" style=move || {
                            let (x, y) = msg_menu_pos.get();
                            let w = web_sys::window().map(|w| w.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(400.0) as i32).unwrap_or(400);
                            let h = web_sys::window().map(|w| w.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(700.0) as i32).unwrap_or(700);
                            let left = (x - 220).clamp(8, (w - 268).max(8));
                            if y > h / 2 { format!("left:{left}px;bottom:{}px", (h - y + 8).clamp(8, (h - 420).max(8))) }
                            else { format!("left:{left}px;top:{}px", (y + 8).min((h - 420).max(8))) }
                        } on:click=move |ev| ev.stop_propagation()>
                            <div class="reaction-pill">
                                {["👍","❤️","😂","😮","😢","🙏","🎉"].iter().map(|e| {
                                    let e = e.to_string();
                                    let msg_id = msg.id.clone();
                                    let bundle = contact.bundle.clone();
                                    let can_send_note_to_self = contact.note_to_self;
                                    let can_send_group_name = contact.group_name.clone();
                                    let secret_json = secret_json.clone();
                                    view! { <button class="reaction-btn" on:click=move |_| {
                                        let emoji = e.clone();
                                        set_contacts.update(|list| {
                                            if let Some(c) = list.get_mut(active.get_untracked()) {
                                                if let Some(m) = c.messages.get_mut(idx) { m.reaction = emoji.clone(); }
                                            }
                                            save_contacts(list);
                                        });
                                        if !msg_id.is_empty() && !can_send_note_to_self && can_send_group_name.is_none() {
                                            let payload = serde_json::json!({"reaction": {"mid": msg_id, "emoji": emoji}}).to_string();
                                            let bundle = bundle.clone();
                                            let secret_json = secret_json.clone();
                                            spawn_local(async move {
                                                if let Ok(id) = Identity::import_secret(&secret_json) {
                                                    send_one(&id, &bundle, &payload).await;
                                                }
                                            });
                                        }
                                        set_selected_msg.set(None);
                                    }>{e.clone()}</button> }
                                }).collect_view()}
                            </div>
                            <div class="msg-menu-card">
                            <button class="msg-menu-row" on:click={
                                let text = msg.text.clone();
                                let author = if msg.mine {
                                    my_name.get_untracked()
                                } else if contact.note_to_self {
                                    "yourself".to_string()
                                } else if contact.group_name.is_some() {
                                    text.split_once(": ").filter(|(n, _)| n.len() <= 40)
                                        .map(|(n, _)| n.to_string())
                                        .unwrap_or_else(|| contact.bundle.display_name.clone())
                                } else if !contact.name_override.is_empty() {
                                    contact.name_override.clone()
                                } else {
                                    contact.bundle.display_name.clone()
                                };
                                move |_| { set_reply_quote.set(preview_text(&text)); set_reply_author.set(author.clone()); set_selected_msg.set(None); let _ = js_sys::eval("var e=document.getElementById('composer-input');if(e)e.focus();"); }
                            }><span class="msg-menu-icon">"↩"</span>"Reply"</button>
                            <button class="msg-menu-row" on:click={
                                let text = msg.text.clone();
                                move |_| { set_forward_text.set(text.clone()); set_selected_msg.set(None); }
                            }><span class="msg-menu-icon">"↪"</span>"Forward"</button>
                            <button class="msg-menu-row" on:click={
                                let text = msg.text.clone();
                                move |_| {
                                    if media_payload(&text).is_some() || text.contains(";base64,") {
                                        set_notice.set("Media cannot be copied as text.".into());
                                    } else {
                                        let _ = js_sys::eval(&format!("navigator.clipboard&&navigator.clipboard.writeText({text:?})"));
                                        set_notice.set("Copied ✓".into());
                                    }
                                    set_selected_msg.set(None);
                                }
                            }><span class="msg-menu-icon">"⧉"</span>"Copy"</button>
                            <button class="msg-menu-row" on:click=move |_| set_show_msg_info.update(|v| *v = !*v)>
                                <span class="msg-menu-icon">"ℹ️"</span>"Info"</button>
                            {move || show_msg_info.get().then(|| view! {
                                <div class="msg-info">
                                    <p class="sub">{if msg.mine { "Sent: " } else { "Received: " }}{fmt_full(msg.ts)}</p>
                                    <p class="sub">"Delivered: "{fmt_full(msg.delivered)}</p>
                                    <p class="sub">"Seen: "{fmt_full(msg.seen)}</p>
                                    {(msg.timer_secs > 0).then(|| view! { <p class="sub">{if msg.expire_at > 0.0 { format!("Disappears: {}", fmt_full(msg.expire_at)) } else { "Disappears: after it's seen".to_string() }}</p> })}
                                </div>
                            })}
                            <button class="msg-menu-row danger-row" on:click=move |_| {
                                set_contacts.update(|list| {
                                    if let Some(c) = list.get_mut(active.get_untracked()) {
                                        if idx < c.messages.len() { c.messages.remove(idx); }
                                    }
                                    save_contacts(list);
                                });
                                set_selected_msg.set(None);
                                set_notice.set("Message deleted on this device.".into());
                            }><span class="msg-menu-icon">"🗑"</span>"Delete"</button>
                            </div>
                        </div>
                    </div>
                })
            })}

            {move || (!forward_text.get().is_empty()).then(|| {
                let text = forward_text.get_untracked();
                view! {
                    <div class="sheet-backdrop" on:click=move |_| set_forward_text.set(String::new())>
                        <div class="sheet" on:click=move |ev| ev.stop_propagation()>
                            <div style="display:flex;align-items:center"><h3>"Forward to…"</h3><button class="ghost" style="margin-left:auto;border:0;font-size:20px" on:click=move |_| set_forward_text.set(String::new())>"✕"</button></div>
                            {contacts.get_untracked().iter().enumerate().filter(|(_, c)| !c.note_to_self && c.group_name.is_none()).map(|(i, c)| {
                                let bundle = c.bundle.clone();
                                let name = c.bundle.display_name.clone();
                                let text = text.clone();
                                view! { <button class="ghost" style="width:100%;text-align:left" on:click=move |_| {
                                    let secret = get("nocturne.rust.identity").unwrap_or_default();
                                    let bundle = bundle.clone();
                                    let fwd = format!("↪ Forwarded\n{}", text);
                                    let (f_secs, f_from) = contacts.get_untracked().get(i).map(|c| (c.disappear_secs, c.disappear_from)).unwrap_or((0, 0.0));
                                    let f_mid = new_msg_id();
                                    let payload = serde_json::json!({"mid": f_mid.clone(), "text": fwd, "reply_to": "", "sent_ts": now_ms(), "timer_secs": f_secs, "timer_from": f_from, "timer_mode": "seen"}).to_string();
                                    spawn_local(async move {
                                        if let Ok(id) = Identity::import_secret(&secret) { send_one_notify(&id, &bundle, &payload, "", false).await; }
                                    });
                                    set_contacts.update(|list| {
                                        if let Some(c) = list.get_mut(i) {
                                            let f_ts = now_ms(); c.messages.push(ChatMsg { timer_secs: timer_secs_for(f_ts, c.disappear_secs, c.disappear_from), expire_at: 0.0, text: fwd, mine: true, ts: f_ts, id: f_mid.clone(), delivered: 0.0, seen: 0.0, reaction: String::new(), reply_to: String::new(), pending: false, failed: false });
                                        }
                                        save_contacts(list);
                                    });
                                    set_forward_text.set(String::new());
                                    set_notice.set("Forwarded ✓".into());
                                }>{name}</button> }
                            }).collect_view()}
                        </div>
                    </div>
                }
            })}

            {move || show_options.get().then(|| {
                let contact = contacts.get_untracked().get(active.get_untracked()).cloned();
                view! {
                    <section class="screen scroll options-screen"
                        on:pointerdown=move |ev| { set_touch_x.set(ev.client_x() as f64); set_touch_y.set(ev.client_y() as f64); }
                        on:pointercancel=move |_| set_touch_x.set(-9999.0)
                        on:pointerup=move |ev| {
                            let start = touch_x.get_untracked();
                            let dy = (ev.client_y() as f64 - touch_y.get_untracked()).abs();
                            if (0.0..80.0).contains(&start) && (ev.client_x() as f64) - start > 70.0 && dy < 70.0 { set_show_options.set(false); }
                        }>
                            <div class="topbar settings-topbar"><button class="ghost back options-back-btn" aria-label="Back to chat" on:click=move |_| set_show_options.set(false)>"‹"</button><b>"Chat options"</b></div>
                            {contact.clone().filter(|c| !c.note_to_self && c.group_name.is_none()).map(|c| {
                                let sn = safety_number(&my_id, &c.bundle.identity_id);
                                let verified = c.verified;
                                view! {
                                <div class="group-label">"Safety number"</div>
                                <div class="card info-card">
                                <p class="sub">"Compare with them in person or on a trusted call. If it matches on both phones, no one is in the middle."</p>
                                <div class="safety-grid">{sn.split_whitespace().map(|g| view!{<span>{g.to_string()}</span>}).collect_view()}</div>
                                <p class="fingerprint">"Fingerprint: " {c.bundle.identity_id.clone()}</p>
                                </div>
                                <div class="card options"><button class="option-row" on:click=move |_| {
                                    set_contacts.update(|list| {
                                        if let Some(cc) = list.get_mut(active.get_untracked()) { cc.verified = !cc.verified; }
                                        save_contacts(list);
                                    });
                                }><span class="option-icon">"🛡️"</span><span class="row-label">{if verified { "Verified — tap to unmark" } else { "Mark as verified" }}</span>{verified.then(|| view!{<span class="row-check">"✓"</span>})}</button></div>
                            }})}
                            <div class="card options"><button class="option-row" on:click=move |_| {
                                set_show_options.set(false);
                                set_show_chat_search.set(true);
                                let _ = js_sys::eval("setTimeout(()=>{var e=document.getElementById('chat-search-input');if(e)e.focus();},60);");
                            }><span class="option-icon">"🔎"</span><span class="row-label">"Search in chat"</span><span class="chev">"›"</span></button></div>
                            <div class="group-label">"Chat wallpaper"</div>
                            <div class="wallpaper-grid">
                                {[("","Default"),("midnight","Midnight"),("violet","Violet"),("forest","Forest"),("ember","Ember"),("ocean","Ocean")].iter().map(|(key,label)| {
                                    let key = key.to_string();
                                    let key2 = key.clone();
                                    view! { <button class="wallpaper-swatch" data-wp=key.clone()
                                        class:on=move || contacts.get().get(active.get()).map(|c| c.wallpaper == key2).unwrap_or(false)
                                        on:click=move |_| {
                                            let k = key.clone();
                                            set_contacts.update(|list| {
                                                if let Some(c) = list.get_mut(active.get_untracked()) { c.wallpaper = k; }
                                                save_contacts(list);
                                            });
                                        }>{*label}</button> }
                                }).collect_view()}
                            </div>
                            <div class="card options"><button class="option-row danger-row" on:click=move |_| {
                                set_contacts.update(|list| {
                                    if let Some(c) = list.get_mut(active.get_untracked()) { c.messages.clear(); }
                                    save_contacts(list);
                                });
                                set_show_options.set(false);
                            }><span class="row-label">"Clear messages"</span></button></div>
                            <div class="group-label">"⏳ Disappearing messages"</div>
                            <div class="card options">
                                {[(0u64,"Off"),(300,"5 min"),(3600,"1 hour"),(86400,"1 day"),(604800,"1 week")].iter().map(|(secs,label)| {
                                    let secs = *secs;
                                    view! { <button class="option-row"
                                        on:click=move |_| {
                                            let from = now_ms();
                                            let target = contacts.get_untracked().get(active.get_untracked()).cloned();
                                            set_contacts.update(|list| {
                                                if let Some(c) = list.get_mut(active.get_untracked()) {
                                                    c.disappear_secs = secs;
                                                    c.disappear_from = from;
                                                }
                                                save_contacts(list);
                                            });
                                            // Sync the timer to the other side so
                                            // messages expire on BOTH phones.
                                            if let Some(target) = target {
                                                if !target.note_to_self {
                                                    let secret = get("nocturne.rust.identity").unwrap_or_default();
                                                    spawn_local(async move {
                                                        if let Ok(id) = Identity::import_secret(&secret) {
                                                            let payload = serde_json::json!({"timer": {"secs": secs, "from": from, "group": target.group_name.clone().unwrap_or_default()}}).to_string();
                                                            if target.group_name.is_some() {
                                                                for member in &target.members {
                                                                    send_one(&id, member, &payload).await;
                                                                }
                                                            } else {
                                                                send_one(&id, &target.bundle, &payload).await;
                                                            }
                                                        }
                                                    });
                                                }
                                            }
                                            set_notice.set(if secs == 0 { "Disappearing messages off".into() } else { "Disappearing messages on ⏳ — applies to new messages on both sides".into() });
                                        }><span class="row-label">{*label}</span>{move || (contacts.get().get(active.get()).map(|c| c.disappear_secs).unwrap_or(0) == secs).then(|| view!{<span class="row-check">"✓"</span>})}</button> }
                                }).collect_view()}
                            </div>
                            <div class="card options"><button class="option-row" class:hidden=move || contacts.get().get(active.get()).map(|c| c.note_to_self).unwrap_or(false) on:click=move |_| {
                                set_contacts.update(|list| {
                                    if let Some(c) = list.get_mut(active.get_untracked()) { c.blocked = !c.blocked; }
                                    save_contacts(list);
                                });
                                set_show_options.set(false);
                            }><span class="row-label">"Block / unblock"</span></button>
                            <button class="option-row danger-row" on:click=move |_| {
                                set_contacts.update(|list| {
                                    let i = active.get_untracked();
                                    if i < list.len() { list.remove(i); }
                                    save_contacts(list);
                                });
                                set_show_options.set(false);
                                set_in_chat.set(false);
                            }><span class="row-label">"Delete chat"</span></button></div>
                    </section>
                }
            })}

            // ---------- Bottom bar ----------
            <nav class="tabbar" class:hidden=move || in_chat.get()>
                <button class="tab" aria-label="Chats" class:on=move || tab.get() == "chats" on:click=move |_| { set_tab.set("chats".into()); set_in_chat.set(false); let _ = js_sys::eval("var e=document.querySelector('.chatlist');if(e)e.scrollTop=0;"); }>
                    <span class="tabicon"><svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 11.5a8.38 8.38 0 0 1-.9 3.8 8.5 8.5 0 0 1-7.6 4.7 8.38 8.38 0 0 1-3.8-.9L3 21l1.9-5.7a8.38 8.38 0 0 1-.9-3.8 8.5 8.5 0 0 1 4.7-7.6 8.38 8.38 0 0 1 3.8-.9h.5a8.48 8.48 0 0 1 8 8v.5z"/></svg></span>
                    <span class="tab-label">"Chats"</span>
                </button>
                <button class="tab" aria-label="You" class:on=move || tab.get() == "profile" on:click=move |_| { set_tab.set("profile".into()); set_in_chat.set(false); set_profile_page.set("main".into()); let _ = js_sys::eval("requestAnimationFrame(()=>{var e=document.getElementById('profile-scroll');if(e)e.scrollTop=0;});"); }>
                    <span class="tabicon tab-avatar">{move || {
                        let a = avatar.get();
                        let src = if a.starts_with("data:") { a } else { default_avatar("") };
                        view! { <img src=src alt="" /> }
                    }}</span>
                    <span class="tab-label">"You"</span>
                </button>
            </nav>
        </div>
    }.into_any()
}

fn main() {
    console_error_panic_hook::set_once();
    if let Some(splash) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("splash"))
    {
        splash.remove();
    }
    mount_to_body(App);
}
