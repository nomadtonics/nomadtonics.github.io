//! Chat screen: header, search, messages, attach menu.

use crate::components::{line_icon, EditField};
use crate::context::Ui;
use crate::views::composer::Composer;
use crate::views::tray::Tray;
use leptos::prelude::*;
use leptos::task::spawn_local;
use nocturne_applogic::incoming::*;
use nocturne_applogic::state::*;
use std::rc::Rc;

#[component]
pub(crate) fn ChatScreen(ui: Ui) -> impl IntoView {
    let tray_ui = ui.clone();
    let composer_ui = ui.clone();
    let Ui {
        my_name,
        contacts,
        set_contacts,
        active,
        status,
        notice,
        avatar,
        in_chat,
        set_in_chat,
        search: _,
        show_options,
        set_show_options,
        show_attach,
        set_show_attach,
        set_tray_open,
        set_tray_tab,
        set_show_create,
        gif_loaded,
        show_chat_search,
        set_show_chat_search,
        chat_search,
        set_chat_search,
        chat_search_idx,
        set_chat_search_idx,
        set_show_msg_info,
        set_selected_msg,
        set_msg_menu_pos,
        set_reply_quote,
        set_reply_author,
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
        load_gifs_attach,
        view_once_next,
        set_view_once_next,
        identity_secret,
        ..
    } = ui;
    view! {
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
                                if secs > 0 { format!("Encrypted · {}", timer_label(secs)) } else { "Encrypted".to_string() }
                            }}</span>
                        </span>
                    </button>
                    <span style="flex:1"></span>
                    <button class="glass-btn head-search" aria-label="Search in chat" on:click=move |_| set_show_chat_search.set(true)>
                        <svg viewBox="0 0 24 24" width="21" height="21" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="m21 21-4.3-4.3"/></svg>
                    </button>
                </div>
                {move || contacts.get().is_empty().then(|| view! {
                        <div class="empty"><div class="empty-icon gold big">{line_icon("moon")}</div>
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
                            let day = fmt_day(m.ts);
                            let prev_day = if idx == 0 { String::new() } else { fmt_day(contact.messages[idx-1].ts) };
                            let show_day = day != prev_day && !day.is_empty();
                            let sender_label = if !m.mine && contact.group_name.is_some() {
                                m.text.split_once(": ").filter(|(n,_)| n.len() <= 40).map(|(n,_)| n.to_string()).unwrap_or_default()
                            } else { String::new() };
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
                            let ticks = if !m.mine { "" } else if m.failed { " !" } else if m.pending { " …" } else if m.seen > 0.0 || m.delivered > 0.0 { " ✓✓" } else { " ✓" };
                            let tick_class = if m.seen > 0.0 { "t seen" } else { "t" };
                            view! {
                            {show_day.then(|| view! { <div class="date-sep"><span>{day}</span></div> })}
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
                                {(!sender_label.is_empty()).then(|| view! { <div class="sender-label">{sender_label}</div> })}
                                <div class="msg-body">
                                {if m.view_once {
                                    let viewed = m.viewed;
                                    let mine = m.mine;
                                    let src = media_payload(&m.text).map(|(_, src, _)| src.to_string()).unwrap_or_default();
                                    let mid = m.id.clone();
                                    let bundle = contact.bundle.clone();
                                    let is_group = contact.group_name.is_some();
                                    let secret_json = identity_secret.clone();
                                    let (viewing, set_viewing) = signal(false);
                                    view! { <span class="msg-content">
                                        {viewing.get().then(|| view! {
                                            <span class="vo-overlay">
                                                <img src=src.clone() alt="View once media" />
                                                <button class="vo-close" aria-label="Close view once media" on:click=move |_| {
                                                    set_viewing.set(false);
                                                    // Wipe media from this copy for good.
                                                    set_contacts.update(|list| {
                                                        if let Some(c) = list.get_mut(active.get_untracked()) {
                                                            if let Some(mm) = c.messages.get_mut(idx) {
                                                                mm.text = String::new();
                                                                mm.viewed = true;
                                                            }
                                                        }
                                                        save_contacts(list);
                                                    });
                                                    if !is_group && !mid.is_empty() {
                                                        let secret_json = secret_json.clone();
                                                        let bundle = bundle.clone();
                                                        let payload = serde_json::json!({"receipt": {"mid": mid, "kind": "view_once"}}).to_string();
                                                        spawn_local(async move {
                                                            if let Ok(id) = nocturne_coreclient::Identity::import_secret(&secret_json) {
                                                                send_one(&id, &bundle, &payload).await;
                                                            }
                                                        });
                                                    }
                                                }>{line_icon("x")}</button>
                                            </span>
                                        })}
                                        {if viewed {
                                            view! { <span class="vo-label">{line_icon("eye-off")}<span>{if mine { "Viewed" } else { "Photo viewed" }}</span></span> }.into_any()
                                        } else if mine {
                                            view! { <span class="vo-label">{line_icon("eye")}<span>"View once photo"</span></span> }.into_any()
                                        } else {
                                            view! { <button class="vo-open" on:click=move |_| set_viewing.set(true)>{line_icon("eye")}<span>"View once photo"</span></button> }.into_any()
                                        }}
                                    </span> }.into_any()
                                } else { match media_payload(&m.text) {
                                    Some(("audio", src, fwd)) => view! { <span class="msg-content">{fwd.then(|| view! { <span class="sub">"Forwarded"<br/></span> })}<span class="voice-msg"><span class="voice-ic">{line_icon("mic")}</span><audio controls=true preload="metadata" src=src.to_string()></audio></span></span> }.into_any(),
                                    Some(("image", src, fwd)) => view! { <span class="msg-content">{fwd.then(|| view! { <span class="sub">"Forwarded"<br/></span> })}<img class="msg-img" src=src.to_string() alt="Photo" /></span> }.into_any(),
                                    Some(("sticker", src, fwd)) => view! { <span class="msg-content">{fwd.then(|| view! { <span class="sub">"Forwarded"<br/></span> })}<img class="sticker-img" src=src.to_string() alt="Sticker" /></span> }.into_any(),
                                    Some(("gif", src, fwd)) => view! { <span class="msg-content gif-wrap">{fwd.then(|| view! { <span class="sub">"Forwarded"<br/></span> })}<img class="gif-img" src=src.to_string() alt="GIF" /><span class="gif-badge">"GIF"</span></span> }.into_any(),
                                    Some(_) => view! { <span class="msg-content vo-label">{line_icon("attach")}<span>"Attachment"</span></span> }.into_any(),
                                    None => view! { <span class="msg-content">{preview_text(&m.text)}</span> }.into_any(),
                                } }}
                                <span class=tick_class>{if m.edited { "Edited · " } else { "" }}{fmt_time(m.ts)}{ticks}</span>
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
                            <span class="attach-icon">{line_icon("camera")}</span>"Camera"
                        </button>
                        <button class="attach-row" on:click=move |_| { set_show_attach.set(false); pick_photo(false); }>
                            <span class="attach-icon">{line_icon("photo")}</span>"Photos"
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
                            <span class="attach-icon">{line_icon("gif")}</span>"GIF"
                        </button>
                        <button class="attach-row" aria-pressed=move || view_once_next.get()
                            on:click=move |_| set_view_once_next.update(|v| *v = !*v)>
                            <span class="attach-icon">{line_icon("eye")}</span>"View once"
                            {move || view_once_next.get().then(|| view! { <span class="row-check">"✓"</span> })}
                        </button>
                        <p class="sub attach-note">"View once applies to the next photo or GIF."</p>
                    </div>
                })}
                <Tray ui=tray_ui />
                <Composer ui=composer_ui />
            </section>
    }
}
