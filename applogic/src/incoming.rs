//! Incoming envelope handling, notifications, chat search
//! jump, wallpaper styles and media pickers.

use crate::state::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use nocturne_coreclient::{
    decrypt_with_prekey_authenticated, seen_expire_at, Envelope, Identity, PrekeySecret,
    PublicBundle,
};
use std::rc::Rc;

pub fn notify(title: &str, body: &str) {
    if let Some(window) = web_sys::window() {
        if window.document().map(|d| d.hidden()).unwrap_or(false) {
            let _ = js_sys::eval(&format!(
                "if(window.Notification&&Notification.permission==='granted')new Notification({title:?},{{body:{body:?}}})"
            ));
        }
    }
}

pub fn ui_state() -> serde_json::Value {
    get("nocturne.ui_state")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}
pub fn chat_is_open(contact_id: &str, group_name: Option<&str>) -> bool {
    let st = ui_state();
    if !st.get("in_chat").and_then(|v| v.as_bool()).unwrap_or(false) {
        return false;
    }
    match group_name {
        Some(g) => st.get("group").and_then(|v| v.as_str()) == Some(g),
        None => {
            st.get("active_id").and_then(|v| v.as_str()) == Some(contact_id)
                && st
                    .get("group")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .is_empty()
        }
    }
}

pub fn wallpaper_style(key: &str) -> String {
    match key {
        "midnight" => "background:linear-gradient(180deg,#1d2a52,#0b1026 55%,#141c3d);background-color:#141c3d;background-size:100% 100%;background-repeat:no-repeat".into(),
        "violet" => "background:linear-gradient(180deg,#3a2066,#241445 55%,#2c1852);background-color:#2c1852;background-size:100% 100%;background-repeat:no-repeat".into(),
        "forest" => "background:linear-gradient(180deg,#14402a,#0c2418 55%,#10351f);background-color:#10351f;background-size:100% 100%;background-repeat:no-repeat".into(),
        "ember" => "background:linear-gradient(180deg,#4a2410,#2a1408 55%,#3a1c0c);background-color:#3a1c0c;background-size:100% 100%;background-repeat:no-repeat".into(),
        "ocean" => "background:linear-gradient(180deg,#0e3a4d,#08222e 55%,#0b2f40);background-color:#0b2f40;background-size:100% 100%;background-repeat:no-repeat".into(),
        _ => String::new(),
    }
}

pub fn jump_chat_search(
    contacts: &ReadSignal<Vec<Contact>>,
    active: usize,
    query: &str,
    current: usize,
    backwards: bool,
    set_idx: WriteSignal<usize>,
) {
    let q = query.to_lowercase();
    if q.is_empty() {
        return;
    }
    let hits: Vec<usize> = contacts
        .get_untracked()
        .get(active)
        .map(|c| {
            c.messages
                .iter()
                .enumerate()
                .filter(|(_, m)| {
                    searchable_text(&m.text)
                        .map(|t| t.contains(&q))
                        .unwrap_or(false)
                })
                .map(|(i, _)| i)
                .collect()
        })
        .unwrap_or_default();
    if hits.is_empty() {
        return;
    }
    let next = if backwards {
        if current == 0 {
            hits.len() - 1
        } else {
            current - 1
        }
    } else if current + 1 >= hits.len() {
        0
    } else {
        current + 1
    };
    set_idx.set(next);
    let target = hits[next];
    let _ = js_sys::eval(&format!(
        "var e=document.getElementById('msg-{target}');if(e){{e.scrollIntoView({{behavior:'auto',block:'center'}});e.classList.add('flash');setTimeout(()=>e.classList.remove('flash'),1600);}}"
    ));
}

pub fn handle_incoming(
    raw: &str,
    my_id: &str,
    set_contacts: WriteSignal<Vec<Contact>>,
    identity: &Rc<Identity>,
) {
    let Ok(item) = serde_json::from_str::<serde_json::Value>(raw) else {
        return;
    };
    let Some(env_raw) = item.get("envelope").and_then(|v| v.as_str()) else {
        return;
    };
    let Ok(envelope) = serde_json::from_str::<Envelope>(env_raw) else {
        return;
    };
    let mut secrets = load_prekeys();
    let Some(secret_json) = secrets.remove(&envelope.prekey_id) else {
        return;
    };
    save_prekeys(&secrets);
    let Ok(secret) = PrekeySecret::import_secret(&secret_json) else {
        return;
    };
    if let Ok((sender, raw_text, _authenticated)) =
        decrypt_with_prekey_authenticated(my_id, secret, &envelope)
    {
        let parsed = serde_json::from_str::<serde_json::Value>(&raw_text).ok();
        // Receipts and reactions update existing messages, no new bubble.
        if let Some(v) = &parsed {
            if let Some(r) = v.get("receipt") {
                let mid = r
                    .get("mid")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string();
                let kind = r
                    .get("kind")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string();
                // v27: recipient syncs the expiry they stamped at
                // first view; both copies delete at that instant.
                let receipt_expire = r.get("expire_at").and_then(|t| t.as_f64()).unwrap_or(0.0);
                set_contacts.update(|list| {
                    for c in list.iter_mut() {
                        for m in c.messages.iter_mut() {
                            if m.id == mid && !mid.is_empty() {
                                if kind == "view_once" {
                                    m.viewed = true;
                                } else if kind == "seen" {
                                    if m.seen == 0.0 {
                                        m.seen = now_ms();
                                    }
                                    if m.delivered == 0.0 {
                                        m.delivered = m.seen;
                                    }
                                    // First seen receipt wins (groups:
                                    // first reader starts sender clock;
                                    // each device runs its own).
                                    if m.timer_secs > 0 && m.expire_at == 0.0 {
                                        let sane = receipt_expire > 0.0
                                            && receipt_expire < now_ms() + 8.0 * 86_400_000.0;
                                        m.expire_at = if sane {
                                            receipt_expire
                                        } else {
                                            seen_expire_at(m.seen, m.timer_secs)
                                        };
                                    }
                                } else if m.delivered == 0.0 {
                                    m.delivered = now_ms();
                                }
                            }
                        }
                    }
                    save_contacts(list);
                });
                return;
            }
            if let Some(r) = v.get("profile") {
                let av = r
                    .get("avatar")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string();
                let new_name = r
                    .get("name")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string();
                if let Some(token) = r.get("push_token").and_then(|t| t.as_str()) {
                    remember_their_push_token(&sender.identity_id, token);
                }
                let sid = sender.identity_id.clone();
                let t_secs = r.get("timer_secs").and_then(|t| t.as_u64());
                let t_from = r.get("timer_from").and_then(|t| t.as_f64()).unwrap_or(0.0);
                set_contacts.update(|list| {
                    for c in list.iter_mut() {
                        if c.bundle.identity_id == sid && c.group_name.is_none() {
                            c.avatar = av.clone();
                            if !new_name.is_empty() {
                                c.name_override = new_name.clone();
                            }
                            // v25: profile sync no longer overwrites the
                            // disappearing timer. It carried the SENDER's
                            // timer for this chat, so a peer with timer
                            // off silently cancelled a 1-hour timer set
                            // on this side. Timer changes travel only in
                            // explicit timer payloads.
                            let _ = (t_secs, t_from);
                        }
                    }
                    save_contacts(list);
                });
                return;
            }
            if let Some(r) = v.get("timer") {
                let secs = r.get("secs").and_then(|t| t.as_u64()).unwrap_or(0);
                let from = r.get("from").and_then(|t| t.as_f64()).unwrap_or(0.0);
                let gname = r
                    .get("group")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string();
                let sid = sender.identity_id.clone();
                set_contacts.update(|list| {
                    for c in list.iter_mut() {
                        let hit = if gname.is_empty() {
                            c.bundle.identity_id == sid && c.group_name.is_none()
                        } else {
                            c.group_name.as_deref() == Some(gname.as_str())
                        };
                        if hit && from >= c.disappear_from {
                            c.disappear_secs = secs;
                            c.disappear_from = from;
                        }
                    }
                    save_contacts(list);
                });
                return;
            }
            if v.get("typing").is_some() {
                let sid = sender.identity_id.clone();
                set_contacts.update(|list| {
                    for c in list.iter_mut() {
                        if c.bundle.identity_id == sid && c.group_name.is_none() {
                            c.typing_until = now_ms() + 4000.0;
                        }
                    }
                });
                return;
            }
            if let Some(r) = v.get("edit") {
                // v54: only the original sender may edit — apply
                // solely to their (not-mine) message in their chat.
                let mid = r
                    .get("mid")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string();
                let new_text = r
                    .get("text")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string();
                let gname = r
                    .get("group")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string();
                let sid = sender.identity_id.clone();
                let sname = sender.display_name.clone();
                if !mid.is_empty() && !new_text.is_empty() && media_payload(&new_text).is_none() {
                    set_contacts.update(|list| {
                        for c in list.iter_mut() {
                            let hit = if gname.is_empty() {
                                c.bundle.identity_id == sid && c.group_name.is_none()
                            } else {
                                c.group_name.as_deref() == Some(gname.as_str())
                            };
                            if !hit {
                                continue;
                            }
                            for m in c.messages.iter_mut() {
                                if m.id == mid && !m.mine {
                                    m.text = if gname.is_empty() {
                                        new_text.clone()
                                    } else {
                                        format!("{sname}: {new_text}")
                                    };
                                    m.edited = true;
                                }
                            }
                        }
                        save_contacts(list);
                    });
                }
                return;
            }
            if let Some(r) = v.get("reaction") {
                let mid = r
                    .get("mid")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string();
                let emoji = r
                    .get("emoji")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string();
                set_contacts.update(|list| {
                    for c in list.iter_mut() {
                        for m in c.messages.iter_mut() {
                            if m.id == mid && !mid.is_empty() {
                                m.reaction = emoji.clone();
                            }
                        }
                    }
                    save_contacts(list);
                });
                return;
            }
        }
        let msg_view_once = parsed
            .as_ref()
            .and_then(|v| v.get("view_once"))
            .and_then(|t| t.as_bool())
            .unwrap_or(false);
        let sent_ts = parsed
            .as_ref()
            .and_then(|v| v.get("sent_ts"))
            .and_then(|t| t.as_f64())
            .filter(|t| *t > 0.0)
            .map(|t| t.min(now_ms()))
            .unwrap_or_else(now_ms);
        let msg_timer = parsed.as_ref().and_then(|v| {
            let secs = v.get("timer_secs")?.as_u64()?;
            let from = v.get("timer_from").and_then(|t| t.as_f64()).unwrap_or(0.0);
            Some((secs, from))
        });
        let (text, group, mid, reply_to) = match &parsed {
            Some(v) if v.get("group").is_some() => (
                v.get("text")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string(),
                Some(v.get("group").cloned().unwrap_or_default()),
                v.get("mid")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string(),
                String::new(),
            ),
            Some(v) if v.get("mid").is_some() => (
                v.get("text")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string(),
                None,
                v.get("mid")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string(),
                v.get("reply_to")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default()
                    .to_string(),
            ),
            _ => (raw_text.clone(), None, String::new(), String::new()),
        };
        if let Some(group) = group {
            let gname = group
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("Group")
                .to_string();
            let members: Vec<PublicBundle> = group
                .get("members")
                .and_then(|m| serde_json::from_value(m.clone()).ok())
                .unwrap_or_default();
            let display = format!("{}: {}", sender.display_name, text);
            // v27: unseen never expires — no drop-on-arrival however
            // long it sat queued; clock starts at first view.
            let recv_timer = msg_timer
                .map(|(secs, from)| timer_secs_for(sent_ts, secs, from))
                .unwrap_or(0);
            let group_open = chat_is_open(&sender.identity_id, Some(&gname));
            let recv_seen = if group_open { now_ms() } else { 0.0 };
            let recv_expire = seen_expire_at(recv_seen, recv_timer);
            if group_open && !mid.is_empty() {
                let identity = identity.clone();
                let sender_bundle = sender.clone();
                let receipt = serde_json::json!({"receipt": {"mid": mid, "kind": "seen", "expire_at": recv_expire}}).to_string();
                spawn_local(async move {
                    send_one(&identity, &sender_bundle, &receipt).await;
                });
            }
            set_contacts.update(|list| {
                if let Some(c) = list
                    .iter_mut()
                    .find(|c| c.group_name.as_deref() == Some(&gname))
                {
                    if let Some((secs, from)) = msg_timer {
                        c.disappear_secs = secs;
                        c.disappear_from = from;
                    }
                    c.messages.push(ChatMsg {
                        timer_secs: recv_timer,
                        expire_at: recv_expire,
                        text: display,
                        mine: false,
                        ts: sent_ts,
                        id: mid.clone(),
                        delivered: 0.0,
                        seen: recv_seen,
                        reaction: String::new(),
                        reply_to: String::new(),
                        pending: false,
                        failed: false,
                        edited: false,
                        view_once: msg_view_once,
                        viewed: false,
                        sender_id: sender.identity_id.clone(),
                    });
                    if !group_open {
                        c.unread += 1;
                    }
                } else {
                    list.push(Contact {
                        bundle: sender.clone(),
                        messages: vec![ChatMsg {
                            timer_secs: recv_timer,
                            expire_at: recv_expire,
                            text: display,
                            mine: false,
                            ts: sent_ts,
                            id: mid.clone(),
                            delivered: 0.0,
                            seen: recv_seen,
                            reaction: String::new(),
                            reply_to: String::new(),
                            pending: false,
                            failed: false,
                            edited: false,
                            view_once: msg_view_once,
                            viewed: false,
                            sender_id: sender.identity_id.clone(),
                        }],
                        unread: 1,
                        group_name: Some(gname),
                        members,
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
                    });
                }
                save_contacts(list);
            });
            notify(&sender.display_name, &preview_text(&text));
            return;
        }
        // v27: unseen never expires (see group path).
        let recv_timer = msg_timer
            .map(|(secs, from)| timer_secs_for(sent_ts, secs, from))
            .unwrap_or(0);
        let open_now = chat_is_open(&sender.identity_id, None);
        let recv_seen = if open_now { now_ms() } else { 0.0 };
        let recv_expire = seen_expire_at(recv_seen, recv_timer);
        if !open_now {
            notify(&sender.display_name, &preview_text(&text));
        }
        if !mid.is_empty() {
            let identity = identity.clone();
            let sender_bundle = sender.clone();
            let kind = if open_now { "seen" } else { "delivered" };
            let receipt = serde_json::json!({"receipt": {"mid": mid, "kind": kind, "expire_at": recv_expire}}).to_string();
            spawn_local(async move {
                send_one(&identity, &sender_bundle, &receipt).await;
            });
        }
        set_contacts.update(|list| {
            if list
                .iter()
                .any(|c| c.bundle.identity_id == sender.identity_id && c.blocked)
            {
                return;
            }
            if let Some(c) = list
                .iter_mut()
                .find(|c| c.bundle.identity_id == sender.identity_id)
            {
                if let Some((secs, from)) = msg_timer {
                    c.disappear_secs = secs;
                    c.disappear_from = from;
                }
                c.messages.push(ChatMsg {
                    timer_secs: recv_timer,
                    expire_at: recv_expire,
                    text,
                    mine: false,
                    ts: sent_ts,
                    id: mid.clone(),
                    delivered: 0.0,
                    seen: recv_seen,
                    reaction: String::new(),
                    reply_to: reply_to.clone(),
                    pending: false,
                    failed: false,
                    edited: false,
                    view_once: msg_view_once,
                    viewed: false,
                    sender_id: sender.identity_id.clone(),
                });
                if !open_now {
                    c.unread += 1;
                }
            } else {
                list.push(Contact {
                    bundle: sender.clone(),
                    messages: vec![ChatMsg {
                        timer_secs: recv_timer,
                        expire_at: recv_expire,
                        text,
                        mine: false,
                        ts: sent_ts,
                        id: mid.clone(),
                        delivered: 0.0,
                        seen: recv_seen,
                        reaction: String::new(),
                        reply_to: reply_to.clone(),
                        pending: false,
                        failed: false,
                        edited: false,
                        view_once: msg_view_once,
                        viewed: false,
                        sender_id: sender.identity_id.clone(),
                    }],
                    unread: 1,
                    group_name: None,
                    members: vec![],
                    note_to_self: false,
                    blocked: false,
                    disappear_secs: msg_timer
                        .map(|(secs, _)| secs)
                        .unwrap_or_else(default_disappear),
                    avatar: String::new(),
                    name_override: String::new(),
                    disappear_from: msg_timer.map(|(_, from)| from).unwrap_or(0.0),
                    verified: false,
                    wallpaper: String::new(),
                    pinned: false,
                    archived: false,
                    muted: false,
                    typing_until: 0.0,
                });
            }
            save_contacts(list);
        });
    }
}

pub async fn sleep_ms(ms: u32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            let _ =
                window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms as i32);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

pub async fn gloo_timers_sleep() {
    sleep_ms(15000).await;
}

/// Photo picking without hidden <input type=file> in the DOM:
/// iOS shows its ^ v ✓ keyboard accessory pill when multiple form
/// controls exist in the page; creating the input on demand (and
/// removing it after) keeps the composer the only form control.
pub fn pick_photo(camera: bool) {
    let capture = if camera {
        "i.capture='environment';"
    } else {
        ""
    };
    let _ = js_sys::eval(&format!(
        r#"
      const i=document.createElement('input');i.type='file';i.accept='image/*';{capture}
      i.style.display='none';document.body.appendChild(i);
      i.onchange=()=>{{const f=i.files[0];i.remove();if(!f)return;
        const img=new Image();img.onload=()=>{{const sc=Math.min(1,900/Math.max(img.width,img.height));
        const c=document.createElement('canvas');c.width=Math.round(img.width*sc);c.height=Math.round(img.height*sc);
        c.getContext('2d').drawImage(img,0,0,c.width,c.height);
        const e=document.getElementById('composer-input');
        if(e){{e.textContent=c.toDataURL('image/jpeg',0.82);e.dispatchEvent(new Event('input',{{bubbles:true}}));
        const b=document.querySelector('.send-btn');if(b)b.click();}}}};
        img.src=URL.createObjectURL(f);}};
      i.click();
    "#
    ));
}

/// Upload own GIF (≤900 KB so the encrypted envelope stays well
/// inside relay body/queue caps), sent as a `gif:` payload.
pub fn pick_gif() {
    let _ = js_sys::eval(
        r#"
      const i=document.createElement('input');i.type='file';i.accept='image/gif';
      i.style.display='none';document.body.appendChild(i);
      i.onchange=()=>{const f=i.files[0];i.remove();if(!f)return;
        if(f.size>900000){alert('That GIF is over 900 KB — pick a smaller one.');return;}
        const r=new FileReader();r.onload=()=>{
          const e=document.getElementById('composer-input');
          if(e){e.textContent='gif:'+r.result;e.dispatchEvent(new Event('input',{bubbles:true}));
          const b=document.querySelector('.send-btn.text-send');if(b)b.click();
          const t=document.querySelector('.tray-close');if(t)t.click();}};
        r.readAsDataURL(f);};
      i.click();
    "#,
    );
}

/// Create a sticker from a photo (v23): square-cropped 512px PNG
/// with a white die-cut border, saved to the custom sticker list
/// in localStorage; the tray's hidden refresh button reloads it.
pub fn pick_sticker_photo() {
    let _ = js_sys::eval(
        r#"
      const i=document.createElement('input');i.type='file';i.accept='image/*';
      i.style.display='none';document.body.appendChild(i);
      i.onchange=()=>{const f=i.files[0];i.remove();if(!f)return;
        const img=new Image();img.onload=()=>{
          const c=document.createElement('canvas');c.width=c.height=512;
          const x=c.getContext('2d');
          x.beginPath();x.arc(256,256,252,0,7);x.fillStyle='#fff';x.fill();
          x.save();x.beginPath();x.arc(256,256,238,0,7);x.clip();
          const sc=Math.max(476/img.width,476/img.height);
          x.drawImage(img,256-img.width*sc/2,256-img.height*sc/2,img.width*sc,img.height*sc);
          x.restore();
          const payload='sticker:'+c.toDataURL('image/png');
          if(payload.length>700000){alert('That photo made too big a sticker — try another.');return;}
          let list=[];try{list=JSON.parse(localStorage.getItem('nocturne.rust.sticker.custom')||'[]');}catch(e){}
          list=list.filter(p=>p!==payload);list.unshift(payload);list=list.slice(0,24);
          localStorage.setItem('nocturne.rust.sticker.custom',JSON.stringify(list));
          const b=document.querySelector('.custom-refresh');if(b)b.click();
        };img.src=URL.createObjectURL(f);};
      i.click();
    "#,
    );
}

/// Download a provider GIF/sticker through the relay proxy (never a direct
/// hotlink), cap it, and send the bytes encrypted as a `gif:`
/// payload via the composer, like an uploaded GIF.
pub fn send_remote_media(url: &str, kind: &str) {
    let url = url.replace('\\', "\\\\").replace('\'', "\\'");
    let _ = js_sys::eval(&format!(
        r#"
      (async()=>{{try{{
        const r=await fetch('{url}');
        if(!r.ok)throw new Error('fetch');
        const blob=await r.blob();
        if(blob.size>900000){{alert('That GIF is over 900 KB — pick a smaller one.');return;}}
        const rd=new FileReader();rd.onload=()=>{{
          const e=document.getElementById('composer-input');
          if(e){{e.textContent='{kind}:'+rd.result;e.dispatchEvent(new Event('input',{{bubbles:true}}));
          const b=document.querySelector('.send-btn.text-send');if(b)b.click();}}}};
        rd.readAsDataURL(blob);
      }}catch(err){{alert('Could not download that GIF — try another.');}}}})();
    "#
    ));
}

pub fn view_avatar() {
    let _ = js_sys::eval(
        r#"
      const src=localStorage.getItem('nocturne.rust.avatar')||'';
      const o=document.createElement('div');
      o.style.cssText='position:fixed;inset:0;z-index:200;background:rgba(3,4,10,.96);display:grid;place-items:center';
      o.innerHTML=src&&src.startsWith('data:')
        ? '<img style="max-width:100vw;max-height:100dvh;object-fit:contain">'
        : '<div style="font-size:160px;color:#e8c476">&#9790;</div>';
      if(src&&src.startsWith('data:'))o.querySelector('img').src=src;
      const x=document.createElement('button');x.textContent='✕';
      x.style.cssText='position:absolute;top:calc(14px + env(safe-area-inset-top));right:16px;width:44px;height:44px;border-radius:50%;background:rgba(28,36,68,.9);color:#fff;border:1px solid rgba(255,255,255,.2);font-size:18px';
      o.appendChild(x);o.onclick=()=>o.remove();
      document.body.appendChild(o);
    "#,
    );
}

pub fn pick_avatar() {
    // Signal-style crop: drag to position, pinch or slider to
    // zoom, circular mask, save cropped 256px DP (syncs to
    // contacts on open via profile sync).
    let _ = js_sys::eval(
        r#"
      const i=document.createElement('input');i.type='file';i.accept='image/*';
      i.style.display='none';document.body.appendChild(i);
      i.onchange=()=>{const f=i.files[0];i.remove();if(!f)return;
        const img=new Image();
        img.onload=()=>{
          const S=Math.min(innerWidth-48,340);
          const o=document.createElement('div');
          o.style.cssText='position:fixed;inset:0;z-index:200;background:rgba(3,4,10,.97);display:flex;flex-direction:column;align-items:center;justify-content:center;gap:18px;color:#f4f6ff;font-family:system-ui';
          o.innerHTML='<div style="font-size:18px;font-weight:700">Position photo</div>'
            +'<div class="crop-box" style="position:relative;width:'+S+'px;height:'+S+'px;overflow:hidden;border-radius:50%;touch-action:none;box-shadow:0 0 0 2px rgba(232,196,118,.7)"></div>'
            +'<input class="crop-zoom" type="range" min="1" max="3" step="0.01" value="1" style="width:'+S+'px">'
            +'<div style="display:flex;gap:12px"><button class="crop-cancel" style="padding:12px 26px;border-radius:999px;background:#232c52;color:#fff;border:0">Cancel</button>'
            +'<button class="crop-save" style="padding:12px 26px;border-radius:999px;background:linear-gradient(150deg,#5b6cff,#7c5cff);color:#fff;border:0;font-weight:700">Save</button></div>'
            +'<div style="color:#a3abd0;font-size:13px">Drag to position · pinch or slide to zoom</div>';
          document.body.appendChild(o);
          const box=o.querySelector('.crop-box');
          const im=document.createElement('img');im.src=img.src;im.draggable=false;
          im.style.cssText='position:absolute;left:0;top:0;user-select:none;-webkit-user-drag:none;pointer-events:none';
          box.appendChild(im);
          let zoom=1,ox=0,oy=0;
          const base=S/Math.min(img.width,img.height);
          function clamp(){
            const w=img.width*base*zoom,h=img.height*base*zoom;
            ox=Math.min(0,Math.max(S-w,ox));oy=Math.min(0,Math.max(S-h,oy));
          }
          function draw(){
            clamp();
            im.style.width=(img.width*base*zoom)+'px';
            im.style.height=(img.height*base*zoom)+'px';
            im.style.transform='translate('+ox+'px,'+oy+'px)';
          }
          ox=(S-img.width*base)/2;oy=(S-img.height*base)/2;draw();
          const ptrs=new Map();let lastD=0;
          box.addEventListener('pointerdown',e=>{box.setPointerCapture(e.pointerId);ptrs.set(e.pointerId,[e.clientX,e.clientY]);});
          box.addEventListener('pointermove',e=>{
            if(!ptrs.has(e.pointerId))return;
            const prev=ptrs.get(e.pointerId);ptrs.set(e.pointerId,[e.clientX,e.clientY]);
            if(ptrs.size===1){ox+=e.clientX-prev[0];oy+=e.clientY-prev[1];draw();}
            else if(ptrs.size===2){
              const p=[...ptrs.values()];
              const d=Math.hypot(p[0][0]-p[1][0],p[0][1]-p[1][1]);
              if(lastD>0){zoom=Math.min(3,Math.max(1,zoom*d/lastD));
                o.querySelector('.crop-zoom').value=zoom;draw();}
              lastD=d;
            }
          });
          const end=e=>{ptrs.delete(e.pointerId);lastD=0;};
          box.addEventListener('pointerup',end);box.addEventListener('pointercancel',end);
          o.querySelector('.crop-zoom').addEventListener('input',e=>{zoom=parseFloat(e.target.value);draw();});
          o.querySelector('.crop-cancel').onclick=()=>o.remove();
          o.querySelector('.crop-save').onclick=()=>{
            const c=document.createElement('canvas');c.width=c.height=256;
            const x=c.getContext('2d');const k=256/S;
            x.drawImage(img,0,0,img.width,img.height,ox*k,oy*k,img.width*base*zoom*k,img.height*base*zoom*k);
            localStorage.setItem('nocturne.rust.avatar',c.toDataURL('image/jpeg',0.85));
            o.remove();location.reload();
          };
        };
        img.src=URL.createObjectURL(f);};
      i.click();
    "#,
    );
}
