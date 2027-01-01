//! Chats home: search + conversation list.

use crate::components::{line_icon, EditField};
use crate::context::Ui;
use leptos::prelude::*;
use leptos::task::spawn_local;
use nocturne_applogic::state::*;
use nocturne_coreclient::{Identity, PublicBundle};

#[component]
pub(crate) fn ChatList(ui: Ui) -> impl IntoView {
    let Ui {
        contacts,
        set_contacts,
        set_active,
        status,
        avatar,
        set_tab,
        tab,
        set_show_new,
        in_chat,
        set_in_chat,
        search,
        set_search,
        row_touch,
        set_row_touch,
        identity_secret,
        set_profile_page,
        ..
    } = ui;
    let (show_archived, set_show_archived) = signal(false);
    view! {
            <section class="screen chats-screen" class:hidden=move || tab.get() != "chats" || in_chat.get()>
                <div class="signal-head">
                    <button class="head-avatar" aria-label="Settings" on:click=move |_| { set_profile_page.set("main".into()); set_tab.set("profile".into()); }>
                        {move || { let a = avatar.get(); let src = if a.starts_with("data:") { a } else { default_avatar("") };
                            view! { <img src=src alt="" /> } }}
                    </button>
                    <h1 class="brand-gold">"Nocturne"</h1>
                    <span style="flex:1"></span>
                    <button class="head-icon" aria-label="New chat" on:click=move |_| set_show_new.set(true)>
                        <svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>
                    </button>
                </div>
                <div class="search-row">
                    <div class="search-wrap">
                        <EditField value=search set_value=set_search placeholder="Search" autocap="none" />
                        {move || (!search.get().is_empty()).then(|| view! {
                            <button class="search-clear" aria-label="Clear search" on:click=move |_| set_search.set(String::new())>"✕"</button>
                        })}
                    </div>
                </div>
                {move || status.get().contains("reconnecting").then(|| view! {
                    <div class="conn-banner">"● Reconnecting to relay… messages will arrive when it wakes"</div>
                })}
                {move || show_archived.get().then(|| view! {
                    <div class="archived-head"><button class="ghost back" aria-label="Back to chats" on:click=move |_| set_show_archived.set(false)>"‹"</button><b>"Archived"</b></div>
                })}
                <div class="chatlist">
                    {move || {
                        let query = search.get().to_lowercase();
                        let mut list: Vec<(usize, Contact)> = contacts.get().into_iter().enumerate()
                            .filter(|(_, c)| (c.archived == show_archived.get() || !query.is_empty()) && (query.is_empty()
                                || c.bundle.display_name.to_lowercase().contains(&query)
                                || c.group_name.as_deref().unwrap_or_default().to_lowercase().contains(&query)))
                            .collect();
                        // Latest activity first, live on send/receive.
                        list.sort_by(|a, b| {
                            b.1.pinned.cmp(&a.1.pinned).then_with(|| {
                                let ta = a.1.messages.last().map(|m| m.ts).unwrap_or(0.0);
                                let tb = b.1.messages.last().map(|m| m.ts).unwrap_or(0.0);
                                tb.partial_cmp(&ta).unwrap_or(std::cmp::Ordering::Equal)
                            })
                        });
                        if list.is_empty() && !query.is_empty() {
                            view! { <div class="empty"><div class="empty-icon">{line_icon("search")}</div>
                                <p>"No chats match your search."</p>
                                <button class="ghost" on:click=move |_| set_search.set(String::new())>"Clear search"</button>
                            </div> }.into_any()
                        } else if list.is_empty() {
                            view! { <div class="empty"><div class="empty-icon gold">{line_icon("moon")}</div>
                                <p>"No chats yet."</p>
                                <button on:click=move |_| set_show_new.set(true)>"＋ Start a chat"</button>
                            </div> }.into_any()
                        } else {
                            list.iter().map(|(i, contact)| { let i = *i;
                                let name = if contact.note_to_self { "Note to self".to_string() }
                                    else if let Some(g) = &contact.group_name { g.clone() }
                                    else if !contact.name_override.is_empty() { contact.name_override.clone() } else { contact.bundle.display_name.clone() };
                                let last = contact.messages.last().map(|m| preview_text(&m.text)).unwrap_or_else(|| "No messages yet".into());
                                let unread = contact.unread;
                                let last_ts = contact.messages.last().map(|m| fmt_time(m.ts)).unwrap_or_default();
                                let contact_avatar = if contact.avatar.starts_with("data:") { contact.avatar.clone() }
                                    else if contact.note_to_self { default_avatar(&format!("self-{}", contact.bundle.identity_id)) }
                                    else if let Some(g) = &contact.group_name { default_avatar(&format!("group-{g}")) }
                                    else { default_avatar(&contact.bundle.identity_id) };
                                let (swipe_dx, set_swipe_dx) = signal(0.0f64);
                                let (swipe_base, set_swipe_base) = signal(0.0f64);
                                let pinned = contact.pinned;
                                let muted = contact.muted;
                                let archived = contact.archived;
                                view! {
                                    <div class="swipe-wrap">
                                        <div class="swipe-actions">
                                            <button class="swipe-act act-pin" aria-label="Pin or unpin chat" on:click=move |_| {
                                                set_swipe_dx.set(0.0);
                                                set_contacts.update(|list| { if let Some(c) = list.get_mut(i) { c.pinned = !c.pinned; } save_contacts(list); });
                                            }>{line_icon("pin")}<span>{if pinned { "Unpin" } else { "Pin" }}</span></button>
                                            <button class="swipe-act act-mute" aria-label="Mute or unmute chat" on:click=move |_| {
                                                set_swipe_dx.set(0.0);
                                                set_contacts.update(|list| { if let Some(c) = list.get_mut(i) { c.muted = !c.muted; } save_contacts(list); });
                                            }>{line_icon(if muted { "bell" } else { "mute" })}<span>{if muted { "Unmute" } else { "Mute" }}</span></button>
                                            <button class="swipe-act act-archive" aria-label="Archive or unarchive chat" on:click=move |_| {
                                                set_swipe_dx.set(0.0);
                                                set_contacts.update(|list| { if let Some(c) = list.get_mut(i) { c.archived = !c.archived; } save_contacts(list); });
                                            }>{line_icon("archive")}<span>{if archived { "Unarchive" } else { "Archive" }}</span></button>
                                        </div>
                                    <div class="contact" style=move || format!("transform:translateX({}px)", swipe_dx.get())
                                        on:pointerdown=move |ev| {
                                            set_row_touch.set((ev.client_x() as f64, ev.client_y() as f64));
                                            set_swipe_base.set(swipe_dx.get_untracked());
                                        }
                                        on:pointermove=move |ev| {
                                            let (sx, sy) = row_touch.get_untracked();
                                            if sx < -9000.0 { return; }
                                            let dx = ev.client_x() as f64 - sx;
                                            let dy = ev.client_y() as f64 - sy;
                                            if dx.abs() > 8.0 && dx.abs() > dy.abs() {
                                                set_swipe_dx.set((swipe_base.get_untracked() + dx).clamp(-168.0, 0.0));
                                            }
                                        }
                                        on:pointercancel=move |_| {
                                            set_row_touch.set((-9999.0, -9999.0));
                                            set_swipe_dx.set(if swipe_dx.get_untracked() < -84.0 { -168.0 } else { 0.0 });
                                        }
                                        on:pointerup={
                                        let secret_json = identity_secret.clone();
                                        move |ev| {
                                        let (sx, sy) = row_touch.get_untracked();
                                        let moved = (ev.client_x() as f64 - sx).abs();
                                        if moved > 12.0 || (ev.client_y() as f64 - sy).abs() > 12.0 {
                                            // Swipe end: snap open/closed.
                                            set_swipe_dx.set(if swipe_dx.get_untracked() < -84.0 { -168.0 } else { 0.0 });
                                            return;
                                        }
                                        if swipe_dx.get_untracked() < -10.0 {
                                            set_swipe_dx.set(0.0);
                                            return;
                                        }
                                        set_active.set(i);
                                        set_in_chat.set(true);
                                        let mut seen_ids: Vec<(String, f64, String)> = vec![];
                                        let mut members: Vec<PublicBundle> = vec![];
                                        let mut bundle = None;
                                        set_contacts.update(|list| {
                                            if let Some(c) = list.get_mut(i) {
                                                c.unread = 0;
                                                bundle = Some(c.bundle.clone());
                                                members = c.members.clone();
                                                for m in c.messages.iter_mut() {
                                                    if !m.mine && !m.id.is_empty() && m.seen == 0.0 {
                                                        let expire_at = stamp_seen(m, now_ms());
                                                        seen_ids.push((m.id.clone(), expire_at, m.sender_id.clone()));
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
                                                        for (mid, expire_at, sender_id) in seen_ids {
                                                            let target = members.iter().find(|b| b.identity_id == sender_id).cloned().unwrap_or_else(|| bundle.clone());
                                                            let payload = serde_json::json!({"receipt": {"mid": mid, "kind": "seen", "expire_at": expire_at}}).to_string();
                                                            send_one(&id, &target, &payload).await;
                                                        }
                                                    }
                                                });
                                            }
                                        }
                                    }}>
                                        <div class="avatar"><img src=contact_avatar.clone() alt="" style="width:100%;height:100%;object-fit:cover;border-radius:50%"/></div>
                                        <div style="min-width:0;flex:1"><b>{name}</b><div class="sub">{last}</div></div>
                                        <div class="row-meta"><span class="row-time">{last_ts}</span><span class="row-flags">{pinned.then(|| line_icon("pin"))}{muted.then(|| line_icon("mute"))}</span>
                                        {(unread > 0).then(|| view! { <span class="badge" class:badge-muted=muted>{unread}</span> })}</div>
                                    </div>
                                    </div>
                                }
                            }).collect_view().into_any()
                        }
                    }}
                    {move || {
                        let n = contacts.get().iter().filter(|c| c.archived).count();
                        (n > 0 && search.get().is_empty() && !show_archived.get()).then(|| view! {
                            <button class="archived-row" on:click=move |_| set_show_archived.set(true)>
                                <span class="archived-icon">{line_icon("archive")}</span><span class="row-label">"Archived"</span><span class="sub">{n}</span>
                            </button>
                        })
                    }}
                </div>
            </section>

    }
}
