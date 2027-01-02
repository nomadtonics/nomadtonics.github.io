//! Onboarding: sign-up, recovery-word save/verify, log-in.

use crate::components::{line_icon, EditField};
use leptos::prelude::*;
use nocturne_applogic::state::*;
use nocturne_coreclient::Identity;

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
                <div class="empty-icon gold big" style="margin:0 auto">{line_icon("moon")}</div>
                <h1 style="text-align:center;margin:6px 0">"Nocturne"</h1>
                <p class="sub" style="text-align:center;white-space:normal">"Privacy-first, post-quantum messaging. No phone, no email."</p>
                {get("nocturne.rust.pending_invite").filter(|c| !c.is_empty()).map(|_| view! {
                    <p class="sub" style="text-align:center;white-space:normal;color:#e8c476">"You've been invited 🎉 Sign up (or log in) and you'll be connected to your friend automatically."</p>
                })}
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
                        <h3 class="icon-head">{line_icon("key")}" Save your 24 recovery words"</h3>
                        <p class="sub" style="white-space:normal">"Write these 24 words in order, offline. They are the only way to log back in — anyone with them IS you."</p>
                        <div class="word-grid">
                            {move || new_key.get().split_whitespace().enumerate().map(|(i,w)| view! {
                                <div class="word"><span>{i+1}</span>{w.to_string()}</div>
                            }).collect_view()}
                        </div>
                        <button class="ghost" style="width:100%;margin-top:8px" on:click=move |_| {
                            let key = new_key.get_untracked();
                            let _ = js_sys::eval(&format!("navigator.clipboard&&navigator.clipboard.writeText({key:?})"));
                        }>{line_icon("copy")}" Copy 24 words"</button>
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
                                        set("nocturne.rust.phrase", &raw.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase());
                                        if let Some(w) = web_sys::window() { let _ = w.location().reload(); }
                                    }
                                    Err(_) => set_error.set("Those 24 words don't check out — verify spelling and order.".into()),
                                }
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
