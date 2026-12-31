//! Bottom Chats/You tab bar.

use crate::context::Ui;
use leptos::prelude::*;
use nocturne_applogic::state::*;

#[component]
pub(crate) fn TabBar(ui: Ui) -> impl IntoView {
    let Ui {
        avatar,
        tab,
        set_tab,
        in_chat,
        set_in_chat,
        set_profile_page,
        ..
    } = ui;
    view! {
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
    }
}
