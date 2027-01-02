//! Profile and settings subpages.

use crate::components::EditField;
use crate::context::Ui;
use leptos::prelude::*;
use leptos::task::spawn_local;
use nocturne_applogic::incoming::*;
use nocturne_applogic::state::*;
use nocturne_coreclient::Identity;

fn sig_icon(name: &str) -> AnyView {
    let d=match name{
  "person"=>"M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm-7 8c1-3.5 3.8-5 7-5s6 1.5 7 5",
  "key"=>"M14 10a4 4 0 1 0-4 4c.5 0 1-.1 1.4-.3L20 22l2-2-3-3 2-2-3.5-3.5A4 4 0 0 0 14 10Z",
  "palette"=>"M12 3a9 9 0 1 0 0 18c1.2 0 2-.8 2-2 0-1.4 1-2 2.4-2H18a3 3 0 0 0 3-3c0-6-4-11-9-11Z",
  "chat"=>"M21 12a8 8 0 0 1-8 8H4l2-3a8 8 0 1 1 15-5Z",
  "bell"=>"M18 16H6c1.5-1.5 2-3 2-6a4 4 0 0 1 8 0c0 3 .5 4.5 2 6ZM10 19a2 2 0 0 0 4 0",
  "lock"=>"M7 11V8a5 5 0 0 1 10 0v3M6 11h12v10H6zM12 15v3",
  "invite"=>"M12 5v14M5 12h14M19 5a14 14 0 0 1 0 14M5 5a14 14 0 0 0 0 14",
  "help"=>"M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM9.5 9.5A2.5 2.5 0 1 1 12 12v1M12 17h.01",
  "photo"=>"M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M9 9h.01",
  "trash"=>"M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6",
  "share"=>"M12 15V4M8 7l4-4 4 4M5 13v7h14v-7",
  "copy"=>"M9 9h11v11H9zM5 15H4V4h11v1",
  "install"=>"M12 4v11M7 11l5 5 5-5M5 20h14",
  "sun"=>"M12 17a5 5 0 1 0 0-10 5 5 0 0 0 0 10ZM12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5 19 19M19 5l-1.5 1.5M6.5 17.5 5 19",
  "moon"=>"M20 15A8.5 8.5 0 1 1 9 4a7 7 0 0 0 11 11Z",
  _=>"M12 12h.01"};
    view!{<svg class="sig-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d=d/></svg>}.into_any()
}

#[component]
pub(crate) fn Settings(ui: Ui) -> impl IntoView {
    let Ui {
        identity,
        name_in,
        set_name_in,
        my_name,
        contacts,
        set_contacts,
        notice,
        set_notice,
        avatar,
        set_avatar,
        show_recovery,
        set_show_recovery,
        tab,
        set_tab,
        in_chat,
        profile_page,
        set_profile_page,
        fresh_invite,
        set_fresh_invite,
        theme,
        set_theme,
        default_timer,
        set_default_timer,
        push_perm,
        touch_x,
        set_touch_x,
        touch_y,
        set_touch_y,
        my_id,
        save_name,
        ..
    } = ui;
    view! {
            <section class="screen scroll" id="profile-scroll" class:hidden=move || tab.get() != "profile" || in_chat.get()
                on:pointerdown=move |ev| { set_touch_x.set(ev.client_x() as f64); set_touch_y.set(ev.client_y() as f64); }
                on:pointercancel=move |_| set_touch_x.set(-9999.0)
                on:pointerup=move |ev| {
                    let start = touch_x.get_untracked();
                    let dy = (ev.client_y() as f64 - touch_y.get_untracked()).abs();
                    if (0.0..40.0).contains(&start) && (ev.client_x() as f64) - start > 80.0 && dy < 60.0 { set_profile_page.set("main".into()); }
                }>
                <div class="sig-nav" class:hidden=move || profile_page.get() != "main"><button class="ghost back sig-back" aria-label="Back to chats" on:click=move |_| set_tab.set("chats".into())>"‹"</button><b>"Settings"</b><span></span></div>
                <div class="card options sig-profile-card" class:hidden=move || profile_page.get() != "main">
                    <button class="option-row sig-profile-row" on:click=move |_| set_profile_page.set("profile".into())>
                        <span class="sig-profile-photo" on:click=move |ev| { ev.stop_propagation(); view_avatar(); }>
                        {{ let my_id_av=my_id.clone(); move || { let a=avatar.get(); let src=if a.starts_with("data:"){a}else{default_avatar(&my_id_av)}; view!{<img src=src alt="Profile photo"/>}.into_any() } }}
                        </span>
                        <span class="sig-profile-text"><b>{move || my_name.get()}</b><span class="sub mono">{my_id.clone()}</span></span>
                        <span class="chev">"›"</span>
                    </button>
                </div>
                {[vec![("key","Account","recovery")],
                  vec![("palette","Appearance","appearance"),("chat","Chats","chats"),("bell","Notifications","notifications"),("lock","Privacy","privacy")],
                  vec![("invite","Invite friends","invite"),("help","Help","about")]].into_iter().map(|group| {
                    view! {
                    <div class="card options" class:hidden=move || profile_page.get() != "main">
                    {group.into_iter().map(|(icon,title,page)| {
                        let page=page.to_string();
                        view!{<button class="option-row" on:click=move |_| set_profile_page.set(page.clone())>{sig_icon(icon)}<span class="row-label">{title}</span><span class="chev">"›"</span></button>}
                    }).collect_view()}
                    </div>
                    }
                }).collect_view()}
                <div class="topbar settings-topbar" class:hidden=move || profile_page.get() == "main">
                    <button class="ghost back" on:click=move |_| set_profile_page.set("main".into())>"‹"</button>
                    <b>{move || match profile_page.get().as_str() {
                        "invite" => "Invite friends", "profile" => "Profile", "recovery" => "Account", "chats" => "Chats",
                        "privacy" => "Privacy", "notifications" => "Notifications", "appearance" => "Appearance",
                        _ => "Help",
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
                                let mut made = false;
                                if let Some(resp) = signed_post(&identity, "/v1/invites/new", &body).await {
                                    if let Ok(data) = resp.json::<serde_json::Value>().await {
                                        if let Some(code) = data.get("invite_code").and_then(|v| v.as_str()) {
                                            set_fresh_invite.set(format!("nocturne-{code}"));
                                            made = true;
                                        }
                                    }
                                }
                                if !made {
                                    set_notice.set("Could not create an invite — relay may be waking up; wait a few seconds and try again.".into());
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
                    }>{sig_icon("share")}<span class="row-label">"Send invite"</span><span class="chev">"›"</span></button>
                    <button class="option-row" on:click=move |_| {
                        let code = fresh_invite.get_untracked();
                        if code.is_empty() {
                            set_notice.set("Generate a code first, then copy it.".into());
                            return;
                        }
                        let _ = js_sys::eval(&format!("navigator.clipboard&&navigator.clipboard.writeText({code:?})"));
                        set_notice.set("Invite code copied ✓".into());
                    }>{sig_icon("copy")}<span class="row-label">"Copy invite code"</span></button>
                    </div>
                    <p class="sub">{move || notice.get()}</p>
                </div>
                <div class="settings-page" class:hidden=move || profile_page.get() != "profile">
                    <div class="chat-settings-head">
                        <span class="cs-avatar" on:click=move |_| view_avatar()>
                        {{ let my_id_av=my_id.clone(); move || { let a=avatar.get(); let src=if a.starts_with("data:"){a}else{default_avatar(&my_id_av)}; view!{<img src=src alt="Profile photo"/>}.into_any() } }}
                        </span>
                        <b>{move || my_name.get()}</b>
                        <span class="sub mono">{my_id.clone()}</span>
                    </div>
                    <label class="field-label">"Display name"</label>
                    <div style="display:flex;gap:8px">
                        <EditField value=name_in set_value=set_name_in placeholder="Display name" />
                        <button on:click=move |_| save_name.with_value(|f| f())>"Save"</button>
                    </div>
                    <label class="field-label">"Profile photo"</label>
                    <p class="sub" style="white-space:normal">"Every new account starts with the same Nocturne moon image. Set your own image any time — it is never replaced unless you remove it."</p>
                    <div class="card options">
                    <button class="option-row" on:click=move |_| pick_avatar()>{sig_icon("photo")}<span class="row-label">{move || if avatar.get().starts_with("data:") { "Update photo" } else { "Set your photo" }}</span><span class="chev">"›"</span></button>
                    {move || avatar.get().starts_with("data:").then(|| view! {
                        <button class="option-row danger-row" on:click=move |_| {
                            set("nocturne.rust.avatar", "");
                            set_avatar.set(String::new());
                            set_notice.set("Photo removed — back to the Nocturne default image.".into());
                        }>{sig_icon("trash")}<span class="row-label">"Remove photo"</span></button>
                    })}
                    </div>
                    <p class="sub">{move || notice.get()}</p>
                </div>
                <div class="settings-page" class:hidden=move || profile_page.get() != "recovery">
                    <div class="group-label">"Nocturne ID"</div>
                    <div class="card options"><button class="option-row" on:click={
                        let idc = my_id.clone();
                        move |_| { let _ = js_sys::eval(&format!("navigator.clipboard&&navigator.clipboard.writeText({idc:?})")); set_notice.set("Nocturne ID copied ✓".into()); }
                    }>{sig_icon("copy")}<span class="row-label mono">{my_id.clone()}</span></button></div>
                    <div class="group-label">"Recovery"</div>
                    <p class="sub">"Your 24 words log you back into this exact account on any device. Anyone with them IS you — keep them offline and secret."</p>
                    <div class="card options"><button class="option-row" on:click=move |_| set_show_recovery.update(|v| *v = !*v)>
                        {sig_icon("key")}<span class="row-label">{move || if show_recovery.get() { "Hide 24 words" } else { "Show 24 words" }}</span><span class="chev">"›"</span>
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
                    <div class="group-label">"Default disappearing messages"</div>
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
                                    set_notice.set(if secs == 0 { "Default disappearing: off".into() } else { "Default disappearing on for all chats".into() });
                                }><span class="row-label">{*label}</span>{move || (default_timer.get() == secs).then(|| view!{<span class="row-check">"✓"</span>})}</button> }
                        }).collect_view()}
                    </div>
                    <div class="group-label">"Blocked"</div>
                    <div class="card options">
                        {move || {
                            let blocked: Vec<_> = contacts.get().into_iter().enumerate().filter(|(_, c)| c.blocked).collect();
                            if blocked.is_empty() {
                                view! { <p class="sub" style="padding:12px 0">"No blocked contacts."</p> }.into_any()
                            } else {
                                blocked.into_iter().map(|(i, c)| {
                                    let name = if !c.name_override.is_empty() { c.name_override.clone() } else { c.bundle.display_name.clone() };
                                    view! { <button class="option-row" on:click=move |_| {
                                        set_contacts.update(|list| { if let Some(cc) = list.get_mut(i) { cc.blocked = false; } save_contacts(list); });
                                        set_notice.set("Unblocked.".into());
                                    }><span class="row-label">{name}</span><span class="row-value">"Unblock"</span></button> }
                                }).collect_view().into_any()
                            }
                        }}
                    </div>
                    <div class="group-label">"Data"</div>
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
                <div class="settings-page" class:hidden=move || profile_page.get() != "notifications" && profile_page.get() != "appearance">
                    <div class="group-label" class:hidden=move || profile_page.get() != "appearance">"Theme"</div>
                    <div class="card options" class:hidden=move || profile_page.get() != "appearance">
                        {[("light","Light","sun"),("dark","Dark","moon")].iter().map(|(key,label,icon)| {
                            let key = key.to_string();
                            let key2 = key.clone();
                            view! { <button class="option-row" on:click=move |_| {
                                set("nocturne.rust.theme", &key);
                                set_theme.set(key.clone());
                            }>{sig_icon(icon)}<span class="row-label">{*label}</span>{move || (theme.get() == key2).then(|| view!{<span class="row-check">"✓"</span>})}</button> }
                        }).collect_view()}
                    </div>
                    <p class="sub sig-footer" class:hidden=move || profile_page.get() != "appearance">"Chat colours and wallpapers are set per chat from chat settings."</p>
                    <div class="group-label" class:hidden=move || profile_page.get() != "notifications">"Notifications"</div>
                    <div class="card options" class:hidden=move || profile_page.get() != "notifications">
                        <button class="option-row install-row" on:click=move |_| {
                            let _ = js_sys::eval("window.__nocturneInstall&&window.__nocturneInstall()");
                            set_notice.set("If no install prompt appeared: browser menu → Install app / Add to Home Screen.".into());
                        }>{sig_icon("install")}<span class="row-label">"Install Nocturne"</span><span class="chev">"›"</span></button>
                        <button class="option-row" disabled=move || push_perm.get() == "granted" on:click={
                            let identity = identity.clone();
                            move |_| {
                                enable_push(&identity);
                                let _ = js_sys::eval("setTimeout(function(){try{window.__nocturnePushPerm=('Notification' in window)?Notification.permission:'unsupported';}catch(_){}},1500)");
                            }
                        }>{sig_icon("bell")}<span class="row-label">{move || match push_perm.get().as_str() { "granted" => "Push notifications on", "denied" => "Push notifications blocked", _ => "Enable push notifications" }}</span>{move || (push_perm.get() == "granted").then(|| view!{<span class="row-check">"✓"</span>})}</button>
                    </div>
                    <p class="sub">{move || notice.get()}</p>
                </div>
                <div class="settings-page" class:hidden=move || profile_page.get() != "chats">
                    <div class="card options">
                        <button class="option-row" on:click=move |_| set_profile_page.set("invite".into())>{sig_icon("invite")}<span class="row-label">"Invite friends"</span><span class="chev">"›"</span></button>
                        <button class="option-row" on:click=move |_| set_profile_page.set("privacy".into())>{sig_icon("lock")}<span class="row-label">"Disappearing messages"</span><span class="row-value">{move || match default_timer.get(){0=>"Off",300=>"5 min",3600=>"1 hour",86400=>"1 day",_=>"1 week"}}</span><span class="chev">"›"</span></button>
                        <button class="option-row" on:click=move |_| set_profile_page.set("appearance".into())>{sig_icon("palette")}<span class="row-label">"Theme"</span><span class="row-value">{move || if theme.get()=="dark"{"Dark"}else{"Light"}}</span><span class="chev">"›"</span></button>
                    </div>
                    <p class="sub sig-footer">"Chats are sorted by latest message. Wallpapers are set per chat from chat options."</p>
                </div>
                <div class="settings-page" class:hidden=move || profile_page.get() != "about">
                    <div class="card info-card">
                    <p class="sub">"Nocturne — privacy-first, post-quantum messaging. Pure Rust: Leptos UI, Axum relay, ML-KEM-768 + X25519. No phone, no email, no accounts."</p>
                    <p class="sub">"Version 0.4.0 · build v57 · prototype, unaudited."</p>
                    </div>
                    <div class="group-label">"Help"</div>
                    <div class="card info-card">
                    <p class="sub">"Share your invite code, paste theirs via ＋. Pick group members in New message. Note to self never leaves this device."</p>
                    <p class="sub">"Save your 24 recovery words — they are the only way back in."</p>
                    </div>
                </div>
            </section>
    }
}
