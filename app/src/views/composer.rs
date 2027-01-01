//! Signal-style composer and voice states.

use crate::context::Ui;
use leptos::prelude::*;
use leptos::task::spawn_local;
use nocturne_applogic::incoming::*;
use nocturne_applogic::state::*;
use nocturne_coreclient::Identity;
use wasm_bindgen::JsCast;

#[component]
pub(crate) fn Composer(ui: Ui) -> impl IntoView {
    let Ui {
        set_recording,
        contacts,
        active,
        draft,
        set_draft,
        set_notice,
        set_show_attach,
        voice_state,
        set_voice_state,
        voice_secs,
        set_voice_secs,
        tray_open,
        set_tray_open,
        set_tray_tab,
        set_sticker_view,
        gsticker_loaded,
        mic_touch,
        set_mic_touch,
        last_typing_sent,
        set_last_typing_sent,
        reply_quote,
        set_reply_quote,
        reply_author,
        set_reply_author,
        editing_idx,
        set_editing_idx,
        send_store,
        load_gstickers_composer,
        ..
    } = ui;
    view! {
                <div id="composer" class:hidden=move || contacts.get().is_empty()
                    class:replying=move || !reply_quote.get().is_empty()
                    class:has-draft=move || !draft.get().trim().is_empty()
                    class:voice-active=move || voice_state.get() != "idle">
                    {move || (editing_idx.get().is_some() && voice_state.get() == "idle").then(|| view! {
                        <div class="reply-card-head">
                            <div class="reply-card-text">
                                <div class="reply-card-title">"Editing message"</div>
                                <div class="reply-card-quote">"Tap send to save your edit"</div>
                            </div>
                            <button class="reply-card-close" aria-label="Cancel edit"
                                on:pointerdown=move |ev| ev.prevent_default()
                                on:click=move |_| {
                                    set_editing_idx.set(None);
                                    set_draft.set(String::new());
                                    let _ = js_sys::eval("var e=document.getElementById('composer-input');if(e)e.textContent='';");
                                }>"✕"</button>
                        </div>
                    })}
                    {move || (!reply_quote.get().is_empty() && editing_idx.get().is_none() && voice_state.get() == "idle").then(|| view! {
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
    }
}
