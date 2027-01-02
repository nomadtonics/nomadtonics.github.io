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
use nocturne_coreclient::{
    disappearing_expired, encrypt_to_prekey, extract_invite_code, seen_expire_at, Identity,
    PrekeyPublic, PublicBundle,
};
use std::rc::Rc;

mod components;
mod context;
mod views;

use context::Ui;
use nocturne_applogic::incoming::*;
use nocturne_applogic::state::*;
use views::chat::ChatScreen;
use views::chat_list::ChatList;
use views::onboarding::Onboarding;
use views::settings::Settings;
use views::sheets::Sheets;

#[component]
fn App() -> impl IntoView {
    // Invite link (?invite=nocturne-XXXX-XXXX): persist it BEFORE
    // anything else, so it survives sign-up, log-in and reloads.
    // A friend opening the link must land connected to the inviter,
    // not on an empty chat list with the code buried in a sheet.
    if let Some(search) = web_sys::window().and_then(|w| w.location().search().ok()) {
        if let Some(code) = search
            .trim_start_matches('?')
            .split('&')
            .find_map(|kv| kv.strip_prefix("invite="))
        {
            if let Some(code) = extract_invite_code(code) {
                set("nocturne.rust.pending_invite", &format!("nocturne-{code}"));
            }
        }
    }
    let pending_invite = get("nocturne.rust.pending_invite").unwrap_or_default();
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
    let (invite_in, set_invite_in) = signal(pending_invite.clone());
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
    let (show_new, set_show_new) = signal(!pending_invite.is_empty());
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
    let (editing_idx, set_editing_idx) = signal(Option::<usize>::None);
    let (view_once_next, set_view_once_next) = signal(false);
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
            // Short invite resolved via relay. Accept the bare code,
            // the full link, or the whole share message pasted in.
            let Some(code) = extract_invite_code(&trimmed) else {
                set_notice.set(
                    "That does not contain an invite code — it looks like nocturne-XXXX-XXXX."
                        .into(),
                );
                return;
            };
            spawn_local(async move {
                let url = format!("{}/v1/invite/{code}", relay());
                match Request::get(&url).send().await {
                    Ok(resp) => {
                        let bundle = resp.json::<serde_json::Value>().await.ok().and_then(|v| {
                            serde_json::from_value::<PublicBundle>(v.get("bundle")?.clone()).ok()
                        });
                        match bundle {
                            Some(bundle) if bundle.identity_id == my_id => {
                                // Own invite: clear pending but do NOT
                                // ack — the code stays alive for the
                                // friend it was made for.
                                remove("nocturne.rust.pending_invite");
                                set_invite_in.set(String::new());
                                set_show_new.set(false);
                                set_notice.set("That is your own invite — send it to your friend; it still works for them.".into());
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
                                                pinned: false,
                                                archived: false,
                                                muted: false,
                                                typing_until: 0.0,
                                            },
                                        );
                                    }
                                    save_contacts(list);
                                });
                                set_active.set(0);
                                set_search.set(String::new());
                                set_invite_in.set(String::new());
                                remove("nocturne.rust.pending_invite");
                                set_notice.set("Contact added ✓".into());
                                set_show_new.set(false);
                                set_tab.set("chats".into());
                                set_in_chat.set(true);
                                // Joined: consume the one-time invite.
                                let ack_url = format!("{}/v1/invite/{code}/ack", relay());
                                spawn_local(async move {
                                    let _ = Request::post(&ack_url).send().await;
                                });
                            }
                            _ => set_notice
                                .set("Invite not found — ask your friend for a fresh code.".into()),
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
                        pinned: false,
                        archived: false,
                        muted: false,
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

    // Pending invite from a link: join automatically on entry
    // (fresh sign-up, log-in, or already logged in). The New
    // message sheet is open underneath, so a failure is visible
    // with the code filled in instead of silently doing nothing.
    if !pending_invite.is_empty() {
        add_contact(());
    }

    let send = {
        let identity = identity.clone();
        move || {
            let text = draft.get_untracked().trim().to_string();
            if text.is_empty() {
                return;
            }
            // v54 message edit: update own bubble + sync an edit
            // payload to the other side (Signal-style, text only).
            if let Some(edit_idx) = editing_idx.get_untracked() {
                set_editing_idx.set(None);
                set_draft.set(String::new());
                let _ = js_sys::eval("var e=document.getElementById('composer-input');if(e){e.textContent='';e.focus();}");
                let Some(contact) = contacts
                    .get_untracked()
                    .get(active.get_untracked())
                    .cloned()
                else {
                    return;
                };
                let mut edit_mid = String::new();
                set_contacts.update(|list| {
                    if let Some(c) = list.get_mut(active.get_untracked()) {
                        if let Some(m) = c.messages.get_mut(edit_idx) {
                            if m.mine && media_payload(&m.text).is_none() {
                                m.text = text.clone();
                                m.edited = true;
                                edit_mid = m.id.clone();
                            }
                        }
                    }
                    save_contacts(list);
                });
                if !edit_mid.is_empty() && !contact.note_to_self {
                    let identity = identity.clone();
                    let payload = serde_json::json!({"edit": {"mid": edit_mid, "text": text, "group": contact.group_name.clone().unwrap_or_default()}}).to_string();
                    spawn_local(async move {
                        if contact.group_name.is_some() {
                            for member in &contact.members {
                                send_one(&identity, member, &payload).await;
                            }
                        } else {
                            send_one(&identity, &contact.bundle, &payload).await;
                        }
                    });
                }
                set_notice.set("Message edited".into());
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
            // v54 view-once: armed from the attach menu, applies
            // to the next photo/GIF only, then disarms.
            let is_view_once = view_once_next.get_untracked()
                && matches!(
                    media_payload(&text).map(|(k, _, _)| k),
                    Some("image") | Some("gif")
                );
            if is_view_once {
                set_view_once_next.set(false);
            }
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
                edited: false,
                view_once: is_view_once,
                viewed: false,
                sender_id: String::new(),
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
                        "view_once": is_view_once,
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
                let payload = serde_json::json!({"mid": mid, "text": text, "reply_to": reply_to, "sent_ts": now_ms(), "timer_secs": contact.disappear_secs, "timer_from": contact.disappear_from, "timer_mode": "seen", "view_once": is_view_once}).to_string();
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

    let send_store: StoredValue<Rc<dyn Fn()>, LocalStorage> =
        StoredValue::new_local(Rc::new(send.clone()));
    let load_gifs: StoredValue<Rc<dyn Fn(String)>, LocalStorage> =
        StoredValue::new_local(Rc::new(move |term: String| {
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
    let send_media: StoredValue<Rc<dyn Fn(String)>, LocalStorage> =
        StoredValue::new_local(Rc::new(move |payload: String| {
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
    let save_custom: StoredValue<Rc<dyn Fn(String)>, LocalStorage> =
        StoredValue::new_local(Rc::new(move |payload: String| {
            set_custom_stickers.update(|list| {
                list.retain(|p| p != &payload);
                list.insert(0, payload);
                list.truncate(24);
                save_string_list("nocturne.rust.sticker.custom", list);
            });
        }));
    let load_gifs_attach = load_gifs;
    let load_gstickers: StoredValue<Rc<dyn Fn(String)>, LocalStorage> =
        StoredValue::new_local(Rc::new(move |term: String| {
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
    let add_contact: StoredValue<Rc<dyn Fn()>, LocalStorage> =
        StoredValue::new_local(Rc::new(move || add_contact(())));
    let save_name: StoredValue<Rc<dyn Fn()>, LocalStorage> =
        StoredValue::new_local(Rc::new(move || save_name(())));
    let ui = Ui {
        identity: identity.clone(),
        name_in,
        set_name_in,
        my_name,
        contacts,
        set_contacts,
        active,
        set_active,
        draft,
        set_draft,
        invite_in,
        set_invite_in,
        status,
        notice,
        set_notice,
        avatar,
        set_avatar,
        show_recovery,
        set_show_recovery,
        group_name_in,
        set_group_name_in,
        tab,
        set_tab,
        show_new,
        set_show_new,
        in_chat,
        set_in_chat,
        search,
        set_search,
        show_options,
        set_show_options,
        show_attach,
        set_show_attach,
        set_recording,
        voice_state,
        set_voice_state,
        voice_secs,
        set_voice_secs,
        tray_open,
        set_tray_open,
        tray_tab,
        set_tray_tab,
        tray_query,
        set_tray_query,
        tray_chip,
        set_tray_chip,
        sticker_view,
        set_sticker_view,
        sticker_recents,
        sticker_favs,
        set_sticker_favs,
        custom_stickers,
        set_custom_stickers,
        show_create,
        set_show_create,
        create_text,
        set_create_text,
        create_style,
        set_create_style,
        create_colour,
        set_create_colour,
        create_bg,
        set_create_bg,
        gif_results,
        gif_status,
        gif_loaded,
        tray_drag_y,
        set_tray_drag_y,
        gsticker_results,
        gsticker_status,
        gsticker_loaded,
        mic_touch,
        set_mic_touch,
        show_chat_search,
        set_show_chat_search,
        chat_search,
        set_chat_search,
        chat_search_idx,
        set_chat_search_idx,
        last_typing_sent,
        set_last_typing_sent,
        show_msg_info,
        set_show_msg_info,
        profile_page,
        set_profile_page,
        fresh_invite,
        set_fresh_invite,
        theme,
        set_theme,
        default_timer,
        set_default_timer,
        push_perm,
        selected_msg,
        set_selected_msg,
        msg_menu_pos,
        set_msg_menu_pos,
        reply_quote,
        set_reply_quote,
        reply_author,
        set_reply_author,
        editing_idx,
        set_editing_idx,
        view_once_next,
        set_view_once_next,
        forward_text,
        set_forward_text,
        touch_x,
        set_touch_x,
        touch_y,
        set_touch_y,
        row_touch,
        set_row_touch,
        press_ts,
        set_press_ts,
        press_pos,
        set_press_pos,
        press_idx,
        set_press_idx,
        my_id,
        note_bundle,
        identity_secret,
        os_class,
        send_store,
        load_gifs,
        load_gifs_attach,
        load_gstickers,
        load_gstickers_composer,
        send_media,
        save_custom,
        add_contact,
        save_name,
    };
    let os_class = ui.os_class;
    let tab = ui.tab;
    let theme = ui.theme;
    view! {
        <div class=move || format!("app {os_class} tab-{} theme-{}", tab.get(), theme.get())>
            <ChatList ui=ui.clone() />
            <ChatScreen ui=ui.clone() />
            <Settings ui=ui.clone() />
            <Sheets ui=ui.clone() />
            {let _ = ui;}
        </div>
    }
    .into_any()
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
