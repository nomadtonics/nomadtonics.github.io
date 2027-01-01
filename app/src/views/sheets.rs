//! New-chat, message-menu, forward and chat-options sheets.

use crate::components::{line_icon, EditField};
use crate::context::Ui;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use leptos::prelude::*;
use leptos::task::spawn_local;
use nocturne_applogic::state::*;
use nocturne_coreclient::{safety_number, Identity, PublicBundle};

#[component]
pub(crate) fn Sheets(ui: Ui) -> impl IntoView {
    let Ui {
        my_name,
        contacts,
        set_contacts,
        active,
        set_active,
        invite_in,
        set_invite_in,
        notice,
        set_notice,
        avatar: _,
        group_name_in,
        set_group_name_in,
        show_new,
        set_show_new,
        set_in_chat,
        search: _,
        show_options,
        set_show_options,
        set_show_chat_search,
        show_msg_info,
        set_show_msg_info,
        selected_msg,
        set_selected_msg,
        msg_menu_pos,
        set_reply_quote,
        set_reply_author,
        forward_text,
        set_forward_text,
        editing_idx: _,
        set_editing_idx,
        set_draft,
        touch_x,
        set_touch_x,
        touch_y,
        set_touch_y,
        my_id,
        set_tab,
        set_profile_page,
        note_bundle,
        identity_secret,
        add_contact,
        ..
    } = ui;
    view! {
            {move || show_new.get().then(|| {
                let note_bundle = note_bundle.clone();
                let identity_secret = identity_secret.clone();
                let (nq, set_nq) = signal(String::new());
                let (picked, set_picked) = signal(Vec::<usize>::new());
                view! {
                    <section class="screen scroll newchat-screen">
                        <div class="sig-nav newchat-nav">
                            <button class="ghost back" aria-label="Back" on:click=move |_| set_show_new.set(false)>"‹"</button>
                            <b>"New message"</b><span></span>
                        </div>
                        <div class="search-row" style="padding:0 0 8px">
                            <div class="search-wrap">
                                <EditField value=nq set_value=set_nq placeholder="Search" autocap="none" />
                            </div>
                        </div>
                        <div class="card options">
                            <button class="option-row" on:click=move |_| {
                                let _ = js_sys::eval("var e=document.getElementById('new-group-name');if(e){e.scrollIntoView({behavior:'smooth',block:'center'});e.focus();}");
                            }><span class="nc-icon">{line_icon("group")}</span><span class="row-label">"New group"</span></button>
                            <button class="option-row" on:click=move |_| {
                                set_contacts.update(|list| {
                                    if !list.iter().any(|c| c.note_to_self) {
                                        let bundle = serde_json::from_str::<PublicBundle>(
                                            &String::from_utf8(URL_SAFE_NO_PAD.decode(note_bundle.trim_start_matches("nocturne-pq1.")).unwrap_or_default()).unwrap_or_default()
                                        ).unwrap_or(PublicBundle { version: 1, identity_id: "self".into(), display_name: "Note to self".into(), signing_public_key: String::new(), x25519_public_key: String::new(), mlkem_encapsulation_key: String::new(), signature: String::new() });
                                        list.insert(0, Contact { bundle, messages: vec![], unread: 0, group_name: None, members: vec![], note_to_self: true, blocked: false, disappear_secs: default_disappear(), avatar: String::new(), name_override: String::new(), disappear_from: 0.0, verified: false, wallpaper: String::new(), pinned: false, archived: false, muted: false, typing_until: 0.0 });
                                        save_contacts(list);
                                    }
                                });
                                let idx = contacts.get_untracked().iter().position(|c| c.note_to_self).unwrap_or(0);
                                set_active.set(idx); set_show_new.set(false); set_in_chat.set(true);
                            }><span class="nc-icon">{line_icon("note")}</span><span class="row-label">"Note to self"</span></button>
                        </div>
                        <div class="group-label">"Nocturne contacts"</div>
                        <div class="card options">
                            {move || {
                                let q = nq.get().to_lowercase();
                                let rows: Vec<_> = contacts.get().into_iter().enumerate()
                                    .filter(|(_, c)| !c.note_to_self && (q.is_empty()
                                        || c.bundle.display_name.to_lowercase().contains(&q)
                                        || c.group_name.as_deref().unwrap_or_default().to_lowercase().contains(&q)))
                                    .collect();
                                if rows.is_empty() {
                                    view! { <p class="sub" style="padding:12px 0">"No contacts yet — add someone with their invite code below."</p> }.into_any()
                                } else {
                                    rows.into_iter().map(|(i, c)| {
                                        let name = if let Some(g) = &c.group_name { g.clone() }
                                            else if !c.name_override.is_empty() { c.name_override.clone() }
                                            else { c.bundle.display_name.clone() };
                                        let av = if c.avatar.starts_with("data:") { c.avatar.clone() }
                                            else if let Some(g) = &c.group_name { default_avatar(&format!("group-{g}")) }
                                            else { default_avatar(&c.bundle.identity_id) };
                                        view! {
                                            <button class="option-row nc-contact" on:click={
                                                let secret_json = identity_secret.clone();
                                                move |_| {
                                                // Opening from New message is a first
                                                // view too: stamp seen so the
                                                // disappearing clock starts.
                                                let mut seen_ids: Vec<(String, f64, String)> = vec![];
                                                let mut members: Vec<PublicBundle> = vec![];
                                                let mut anchor = None;
                                                set_contacts.update(|list| {
                                                    if let Some(cc) = list.get_mut(i) {
                                                        cc.unread = 0; cc.archived = false;
                                                        anchor = Some(cc.bundle.clone());
                                                        members = cc.members.clone();
                                                        for m in cc.messages.iter_mut() {
                                                            if !m.mine && !m.id.is_empty() && m.seen == 0.0 {
                                                                let expire_at = stamp_seen(m, now_ms());
                                                                seen_ids.push((m.id.clone(), expire_at, m.sender_id.clone()));
                                                            }
                                                        }
                                                    }
                                                    save_contacts(list);
                                                });
                                                if !seen_ids.is_empty() {
                                                    let secret_json = secret_json.clone();
                                                    spawn_local(async move {
                                                        if let Ok(id) = Identity::import_secret(&secret_json) {
                                                            for (mid, expire_at, sender_id) in seen_ids {
                                                                let target = members.iter().find(|b| b.identity_id == sender_id).cloned().or_else(|| anchor.clone());
                                                                if let Some(bundle) = target {
                                                                    let payload = serde_json::json!({"receipt": {"mid": mid, "kind": "seen", "expire_at": expire_at}}).to_string();
                                                                    send_one(&id, &bundle, &payload).await;
                                                                }
                                                            }
                                                        }
                                                    });
                                                }
                                                set_active.set(i); set_show_new.set(false); set_in_chat.set(true);
                                            }}>
                                                <span class="nc-avatar"><img src=av alt="" /></span>
                                                <span class="row-label">{name}</span>
                                            </button>
                                        }
                                    }).collect_view().into_any()
                                }
                            }}
                        </div>
                        <div class="group-label">"Add by invite code"</div>
                        <div class="card options nc-invite">
                            <EditField value=invite_in set_value=set_invite_in placeholder="nocturne-XXXX-XXXX" autocap="none" multiline=true class="edit-multiline" />
                            <button class="btn-primary" style="width:100%" on:click=move |_| add_contact.with_value(|f| f())>"Start encrypted chat"</button>
                            {move || (!notice.get().is_empty()).then(|| view! { <p class="error-text">{notice.get()}</p> })}
                        </div>
                        <div class="group-label" id="new-group-name">"New group"</div>
                        <div class="card options nc-invite">
                            <p class="sub">"Pick who joins — only selected contacts are added."</p>
                            {move || {
                                let rows: Vec<_> = contacts.get().into_iter().enumerate()
                                    .filter(|(_, c)| !c.note_to_self && c.group_name.is_none())
                                    .collect();
                                if rows.is_empty() {
                                    view! { <p class="sub" style="padding:8px 0">"Add a contact first, then create a group."</p> }.into_any()
                                } else {
                                    rows.into_iter().map(|(i, c)| {
                                        let name = if !c.name_override.is_empty() { c.name_override.clone() } else { c.bundle.display_name.clone() };
                                        let av = if c.avatar.starts_with("data:") { c.avatar.clone() } else { default_avatar(&c.bundle.identity_id) };
                                        view! {
                                            <button class="option-row nc-contact" aria-pressed=move || picked.get().contains(&i)
                                                on:click=move |_| set_picked.update(|list| {
                                                    if list.contains(&i) { list.retain(|x| *x != i); } else { list.push(i); }
                                                })>
                                                <span class="nc-avatar"><img src=av alt="" /></span>
                                                <span class="row-label">{name}</span>
                                                <span class="pick-check" class:on=move || picked.get().contains(&i)>{line_icon("check")}</span>
                                            </button>
                                        }
                                    }).collect_view().into_any()
                                }
                            }}
                            <div style="display:flex;gap:8px">
                                <EditField value=group_name_in set_value=set_group_name_in placeholder="Group name" />
                                <button on:click=move |_| {
                                    let name = group_name_in.get_untracked().trim().to_string();
                                    if name.is_empty() { set_notice.set("Give the group a name.".into()); return; }
                                    let chosen = picked.get_untracked();
                                    if chosen.is_empty() { set_notice.set("Pick at least one member.".into()); return; }
                                    let mut created = false;
                                    set_contacts.update(|list| {
                                        let members: Vec<PublicBundle> = chosen.iter()
                                            .filter_map(|i| list.get(*i))
                                            .filter(|c| !c.note_to_self && c.group_name.is_none())
                                            .map(|c| c.bundle.clone()).collect();
                                        if members.is_empty() { return; }
                                        let anchor = members[0].clone();
                                        list.push(Contact { bundle: anchor, messages: vec![], unread: 0,
                                            group_name: Some(name), members, note_to_self: false, blocked: false, disappear_secs: default_disappear(), avatar: String::new(), name_override: String::new(), disappear_from: 0.0, verified: false, wallpaper: String::new(), pinned: false, archived: false, muted: false, typing_until: 0.0 });
                                        save_contacts(list);
                                        created = true;
                                    });
                                    if created { set_group_name_in.set(String::new()); set_picked.set(Vec::new()); set_show_new.set(false); }
                                }>{move || format!("Create ({})", picked.get().len())}</button>
                            </div>
                        </div>
                        <div class="card options">
                            <button class="option-row" on:click=move |_| {
                                set_show_new.set(false);
                                set_profile_page.set("invite".into());
                                set_tab.set("profile".into());
                            }><span class="nc-icon">{line_icon("mail")}</span><span class="row-label">"Invite to Nocturne"</span><span class="chev">"›"</span></button>
                        </div>
                    </section>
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
                            }><span class="msg-menu-icon">{line_icon("reply")}</span>"Reply"</button>
                            {(msg.mine && media_payload(&msg.text).is_none() && !msg.view_once).then(|| view! {
                            <button class="msg-menu-row" on:click={
                                let text = msg.text.clone();
                                move |_| {
                                    set_editing_idx.set(Some(idx));
                                    set_draft.set(text.clone());
                                    set_selected_msg.set(None);
                                    let t = text.replace('\\', "\\\\").replace('`', "\\`").replace('$', "\\$");
                                    let _ = js_sys::eval(&format!("var e=document.getElementById('composer-input');if(e){{e.textContent=`{t}`;e.focus();}}"));
                                }
                            }><span class="msg-menu-icon">{line_icon("edit")}</span>"Edit"</button>
                            })}
                            <button class="msg-menu-row" class:hidden=msg.view_once on:click={
                                let text = msg.text.clone();
                                move |_| { set_forward_text.set(text.clone()); set_selected_msg.set(None); }
                            }><span class="msg-menu-icon">{line_icon("forward")}</span>"Forward"</button>
                            <button class="msg-menu-row" on:click={
                                let text = msg.text.clone();
                                move |_| {
                                    if msg.view_once || media_payload(&text).is_some() || text.contains(";base64,") {
                                        set_notice.set("Media cannot be copied as text.".into());
                                    } else {
                                        let _ = js_sys::eval(&format!("navigator.clipboard&&navigator.clipboard.writeText({text:?})"));
                                        set_notice.set("Copied ✓".into());
                                    }
                                    set_selected_msg.set(None);
                                }
                            }><span class="msg-menu-icon">{line_icon("copy")}</span>"Copy"</button>
                            <button class="msg-menu-row" on:click=move |_| set_show_msg_info.update(|v| *v = !*v)>
                                <span class="msg-menu-icon">{line_icon("info")}</span>"Info"</button>
                            {move || show_msg_info.get().then(|| view! {
                                <div class="msg-info">
                                    <p class="sub">{if msg.mine { "Sent: " } else { "Received: " }}{fmt_full(msg.ts)}</p>
                                    <p class="sub">"Delivered: "{fmt_full(msg.delivered)}</p>
                                    <p class="sub">"Seen: "{fmt_full(msg.seen)}</p>
                                    {(msg.timer_secs > 0).then(|| view! { <p class="sub">{if msg.expire_at > 0.0 { format!("Disappears: {}", fmt_full(msg.expire_at)) } else { "Disappears: after it's seen".to_string() }}</p> })}
                                    {msg.edited.then(|| view! { <p class="sub">"Edited"</p> })}
                                    {msg.view_once.then(|| view! { <p class="sub">{if msg.viewed { "View once · Viewed" } else { "View once · Not viewed yet" }}</p> })}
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
                            }><span class="msg-menu-icon">{line_icon("trash")}</span>"Delete"</button>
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
                                            let f_ts = now_ms(); c.messages.push(ChatMsg { timer_secs: timer_secs_for(f_ts, c.disappear_secs, c.disappear_from), expire_at: 0.0, text: fwd, mine: true, ts: f_ts, id: f_mid.clone(), delivered: 0.0, seen: 0.0, reaction: String::new(), reply_to: String::new(), pending: false, failed: false, edited: false, view_once: false, viewed: false, sender_id: String::new() });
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
                            <div class="topbar settings-topbar"><button class="ghost back options-back-btn" aria-label="Back to chat" on:click=move |_| set_show_options.set(false)>"‹"</button><b>"Chat settings"</b><span></span></div>
                            {contact.clone().map(|c| {
                                let name = if c.note_to_self { "Note to self".to_string() }
                                    else if let Some(g) = &c.group_name { g.clone() }
                                    else if !c.name_override.is_empty() { c.name_override.clone() }
                                    else { c.bundle.display_name.clone() };
                                let av = if c.avatar.starts_with("data:") { c.avatar.clone() } else { default_avatar(&c.bundle.identity_id) };
                                view! {
                                    <div class="chat-settings-head">
                                        <span class="cs-avatar"><img src=av alt="" /></span>
                                        <b>{name}</b>
                                        <span class="sub mono">{c.bundle.identity_id.clone()}</span>
                                    </div>
                                    <div class="card options">
                                        <button class="option-row" on:click=move |_| {
                                            set_contacts.update(|list| { if let Some(cc) = list.get_mut(active.get_untracked()) { cc.muted = !cc.muted; } save_contacts(list); });
                                        }><span class="option-icon">{line_icon("mute")}</span><span class="row-label">"Mute notifications"</span>{move || contacts.get().get(active.get()).map(|c| c.muted).unwrap_or(false).then(|| view!{<span class="row-check">"✓"</span>})}</button>
                                        <button class="option-row" on:click=move |_| {
                                            set_contacts.update(|list| { if let Some(cc) = list.get_mut(active.get_untracked()) { cc.pinned = !cc.pinned; } save_contacts(list); });
                                        }><span class="option-icon">{line_icon("pin")}</span><span class="row-label">"Pin chat"</span>{move || contacts.get().get(active.get()).map(|c| c.pinned).unwrap_or(false).then(|| view!{<span class="row-check">"✓"</span>})}</button>
                                        <button class="option-row" on:click=move |_| {
                                            set_contacts.update(|list| { if let Some(cc) = list.get_mut(active.get_untracked()) { cc.archived = !cc.archived; } save_contacts(list); });
                                            set_show_options.set(false); set_in_chat.set(false);
                                        }><span class="option-icon">{line_icon("archive")}</span><span class="row-label">{move || if contacts.get().get(active.get()).map(|c| c.archived).unwrap_or(false) { "Unarchive chat" } else { "Archive chat" }}</span></button>
                                    </div>
                                }
                            })}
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
                                }><span class="option-icon">{line_icon("shield")}</span><span class="row-label">{if verified { "Verified — tap to unmark" } else { "Mark as verified" }}</span>{verified.then(|| view!{<span class="row-check">"✓"</span>})}</button></div>
                            }})}
                            <div class="card options"><button class="option-row" on:click=move |_| {
                                set_show_options.set(false);
                                set_show_chat_search.set(true);
                                let _ = js_sys::eval("setTimeout(()=>{var e=document.getElementById('chat-search-input');if(e)e.focus();},60);");
                            }><span class="option-icon">{line_icon("search")}</span><span class="row-label">"Search in chat"</span><span class="chev">"›"</span></button></div>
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
                            <div class="group-label">"Disappearing messages"</div>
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
                                            set_notice.set(if secs == 0 { "Disappearing messages off".into() } else { "Disappearing messages on — applies to new messages on both sides".into() });
                                        }><span class="row-label">{*label}</span>{move || (contacts.get().get(active.get()).map(|c| c.disappear_secs).unwrap_or(0) == secs).then(|| view!{<span class="row-check">"✓"</span>})}</button> }
                                }).collect_view()}
                            </div>
                            <div class="card options"><button class="option-row" class:hidden=move || contacts.get().get(active.get()).map(|c| c.note_to_self).unwrap_or(false) on:click=move |_| {
                                set_contacts.update(|list| {
                                    if let Some(c) = list.get_mut(active.get_untracked()) { c.blocked = !c.blocked; }
                                    save_contacts(list);
                                });
                                set_show_options.set(false);
                            }><span class="row-label">{move || if contacts.get().get(active.get()).map(|c| c.blocked).unwrap_or(false) { "Unblock" } else { "Block" }}</span></button>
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
    }
}
